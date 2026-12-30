//! What the app asks of the phone that its window does, or that takes the
//! person: leave, a file picked, another app opened, a link, something
//! copied, shared, or put behind the windows.

use std::path::{Component, Path, PathBuf};
use std::time::Instant;

use apphost::{Offer, PickAsk, Picked};
use bek_protocol::bus::{Shared, app_id};
use bek_protocol::{Preferences, Sense, folders};
use bek_services::aside;
use bek_services::portal::{self, Dialog};
use bek_surface::Content;
use bek_surface::words::{language_of, t};

use super::events::SECRET_STAYS;
use super::{Running, Window};
use crate::cover::Why;
use crate::inbox::Message;

/// Something to be opened, once the compositor gives leave for it to come to
/// the front.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opens {
    Link(String),
    App { name: String, argument: Option<String> },
}

impl Window {
    /// What the app asked for since its last update done.
    pub(super) fn answer(&mut self) {
        let Some(Running { app, .. }) = &mut self.running else {
            return;
        };
        self.reach.answer(app);
        let (name, preferences) = (&self.package.manifest.name, &self.preferences);
        let leave = |sense: Sense| preferences.allows(name, sense);
        let asks = self.media.answer(app, &leave);
        let title = self.package.manifest.title(language_of(&preferences.locale()));
        self.media.tell_bus(self.reach.connection.as_ref(), (&app_id(name), title));
        self.hand_out();
        if let Some(sense) = asks.filter(|_| self.cover.is_none()) {
            self.cover_with(Why::Asks(sense));
        }
    }

    fn hand_out(&mut self) {
        let Some(Running { app, .. }) = &mut self.running else {
            return;
        };
        let copied = app.take_copied();
        let picks = app.take_pick_asks();
        let shared = app.take_share();
        let wallpaper = app.take_wallpaper_offer();
        let link = app.take_link().map(Opens::Link);
        let argument = app.take_open_argument();
        let other = app.take_open_request().map(|name| Opens::App { name, argument });
        if let Some(copied) = copied {
            self.secret_until = copied.secret.then(|| Instant::now() + SECRET_STAYS);
            self.wayland.copy(Content { secret: copied.secret, ..Content::text(copied.text) });
        }
        for ask in picks {
            self.pick(ask);
        }
        if let Some(offer) = shared {
            self.share(offer);
        }
        if let Some(picture) = wallpaper {
            let path = picture.to_string_lossy().into_owned();
            self.reach.ask(|shell, _| shell.set_wallpaper(&path));
        }
        for opens in link.into_iter().chain(other) {
            self.opens = Some(opens);
            self.wayland.ask_token(Some(self.id));
        }
    }

    /// Leave came: what was to be opened is, and may come to the front.
    pub(super) fn hand_on(&mut self, token: &str) {
        let token = Some(token).filter(|token| !token.is_empty());
        let opened = match self.opens.take() {
            Some(Opens::Link(link)) => portal::open(link.as_ref(), token),
            Some(Opens::App { name, argument }) => open_app(&name, argument.as_deref(), token),
            None => return,
        };
        if let Err(error) = opened {
            log::warn!("nothing opened: {error}");
        }
    }

    /// The person's own file dialog, for the app's picker.
    fn pick(&self, ask: PickAsk) {
        let Some(connection) = self.reach.connection.clone() else {
            return self.post.put(Message::Picked(ask.id(), Picked::Cancelled));
        };
        let (title, post) =
            (if saves(&ask) { t("save-file") } else { t("pick-file") }, self.post.clone());
        aside("picking", move || {
            let picked = portal::pick(&connection, &title, &dialog_of(&ask));
            let picked = match picked {
                Ok(files) if files.is_empty() => Picked::Cancelled,
                Ok(files) => fetched(&ask, &files),
                Err(error) => Picked::Failed(error.to_string()),
            };
            post.put(Message::Picked(ask.id(), picked));
        });
    }

    /// What the app shares: the shell asks with whom; without it, it is on
    /// the clipboard.
    fn share(&mut self, offer: Offer) {
        let files = offer.files.into_iter().map(|file| (file.at, file.name)).collect();
        let shared = Shared { words: offer.words, files };
        if !self.reach.has_shell() || !self.reach.share(&shared) {
            let files = shared.files.into_iter().map(|(at, _)| at).collect();
            self.wayland.copy(Content { text: shared.words, files, ..Content::default() });
        }
    }

    /// The file the app's page names so dragged out of its window: one of
    /// those it sees.
    pub(super) fn take_out(&mut self, name: &str) {
        let sees = self.package.manifest.needs("files");
        match file_in(&folders::shared(), name).filter(|_| sees) {
            Some(file) => self.wayland.drag(self.id, Content::files(vec![file])),
            None => log::warn!("{name} is no file the app sees"),
        }
    }

    /// The person said whether the app may use what it asked for, and that is
    /// kept: they are asked once.
    pub(super) fn allow(&mut self, sense: Sense, allowed: bool) {
        let name = self.package.manifest.name.clone();
        let kept = Preferences::change(|all| {
            all.allowed.entry(name.clone()).or_default().insert(sense, allowed);
        });
        match kept {
            Ok(preferences) => self.preferences = preferences,
            Err(error) => {
                log::error!("what was allowed is not kept: {error}");
                self.preferences.allowed.entry(name).or_default().insert(sense, allowed);
            }
        }
        self.reach.ask(|shell, _| shell.say_changed("preferences"));
        let (cameras, microphone) = self.offered();
        if let Some(Running { app, .. }) = &mut self.running {
            app.come_forward(cameras, microphone);
        }
        if sense == Sense::Location {
            self.ask_place();
        }
        self.answer();
    }

    /// What of the computer there is for the app, as the person lets it.
    fn offered(&self) -> (apphost::Cameras, bool) {
        let manifest = &self.package.manifest;
        let may = |need: &str, sense: Sense| {
            manifest.needs(need) && self.preferences.allows(&manifest.name, sense) != Some(false)
        };
        let films = may("camera", Sense::Camera);
        let cameras = if films { crate::media::cameras() } else { apphost::Cameras::default() };
        (cameras, may("microphone", Sense::Microphone))
    }

    /// The computer's place looked for, for an app that is to know it, once
    /// the person lets it.
    pub(super) fn ask_place(&mut self) {
        let manifest = &self.package.manifest;
        if !manifest.needs("location") {
            return;
        }
        match self.preferences.allows(&manifest.name, Sense::Location) {
            None if self.cover.is_none() => self.cover_with(Why::Asks(Sense::Location)),
            Some(true) => {
                let (id, post) = (app_id(&manifest.name), self.post.clone());
                aside("place", move || {
                    let found = bek_services::place::find(&id);
                    let found = found.map_err(|error| log::info!("no place: {error}"));
                    post.put(Message::Place(found.ok()));
                });
            }
            _ => {}
        }
    }
}

/// The file `name` (`Pictures/a.jpg`) of the shared folders, which are links
/// in `root`; none for one that is not in the folder it says, by whatever way
/// or link.
fn file_in(root: &Path, name: &str) -> Option<PathBuf> {
    let Some(Component::Normal(folder)) = Path::new(name).components().next() else {
        return None;
    };
    let folder = root.join(folder).canonicalize().ok()?;
    let file = root.join(name).canonicalize().ok()?;
    (file.is_file() && file.starts_with(folder)).then_some(file)
}

/// Another Bek app opened with something for it.
fn open_app(name: &str, argument: Option<&str>, token: Option<&str>) -> bek_services::Result<()> {
    let own = std::env::current_exe()?;
    let mut command = std::process::Command::new(own);
    command.arg(name).stdin(std::process::Stdio::null());
    if let Some(argument) = argument {
        command.args(["--argument", argument]);
    }
    match token {
        Some(token) => command.env("XDG_ACTIVATION_TOKEN", token),
        None => command.env_remove("XDG_ACTIVATION_TOKEN"),
    };
    let mut child = command.spawn()?;
    aside("another app", move || _ = child.wait());
    Ok(())
}

fn saves(ask: &PickAsk) -> bool {
    matches!(ask, PickAsk::Save { .. })
}

fn dialog_of(ask: &PickAsk) -> Dialog {
    match ask {
        PickAsk::Open { types, .. } => Dialog::Open { many: false, types: types.clone() },
        PickAsk::CopyIn { types, .. } => Dialog::Open { many: true, types: types.clone() },
        PickAsk::Save { name, .. } => Dialog::Save { name: name.clone() },
    }
}

/// What the app asked the picker for, of the files the person picked.
fn fetched(ask: &PickAsk, files: &[PathBuf]) -> Picked {
    let name = |file: &Path| file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let done = || match ask {
        PickAsk::Open { .. } => {
            let file = files.first().ok_or(std::io::ErrorKind::NotFound)?;
            if std::fs::metadata(file)?.len() > apphost::MAX_PICKED as u64 {
                return Err(std::io::ErrorKind::FileTooLarge.into());
            }
            Ok(Picked::Opened { name: name(file), data: std::fs::read(file)? })
        }
        PickAsk::Save { data, .. } => {
            let file = files.first().ok_or(std::io::ErrorKind::NotFound)?;
            std::fs::write(file, data)?;
            Ok(Picked::Saved(name(file)))
        }
        PickAsk::CopyIn { folder, .. } => {
            let copied = files.iter().map(|file| apphost::copy_into(file, folder, &name(file)));
            Ok(Picked::Copied(copied.collect::<Result<_, _>>()?))
        }
    };
    done().unwrap_or_else(|error: std::io::Error| Picked::Failed(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_file_of_the_shared_folders_is_dragged_out() {
        let home = std::env::temp_dir().join(format!("bek-taken-{}", std::process::id()));
        let (persons, shared) = (home.join("Rasmlar"), home.join("shared"));
        std::fs::create_dir_all(persons.join("Yoz")).unwrap();
        std::fs::create_dir_all(&shared).unwrap();
        std::fs::write(persons.join("Yoz/a.jpg"), b"a").unwrap();
        std::fs::write(home.join("secret"), b"s").unwrap();
        std::os::unix::fs::symlink(&persons, shared.join("Pictures")).unwrap();
        std::os::unix::fs::symlink(home.join("secret"), persons.join("link")).unwrap();
        let there = file_in(&shared, "Pictures/Yoz/a.jpg");
        assert_eq!(there, persons.join("Yoz/a.jpg").canonicalize().ok());
        let secret = home.join("secret").to_string_lossy().into_owned();
        let not = ["Pictures/Yoz", "Pictures/../secret", "../secret", "Pictures/link", &secret, ""];
        for name in not {
            assert_eq!(file_in(&shared, name), None, "{name}");
        }
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn what_is_picked_is_read_and_what_is_saved_is_written() {
        let folder = std::env::temp_dir().join(format!("bek-picked-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.txt");
        let save = PickAsk::Save { id: 1, name: "a.txt".to_owned(), data: b"salom".to_vec() };
        assert_eq!(fetched(&save, std::slice::from_ref(&file)), Picked::Saved("a.txt".to_owned()));
        let open = PickAsk::Open { id: 2, types: Vec::new() };
        let opened = Picked::Opened { name: "a.txt".to_owned(), data: b"salom".to_vec() };
        assert_eq!(fetched(&open, &[file]), opened);
        let gone = fetched(&open, &[folder.join("none")]);
        assert!(matches!(gone, Picked::Failed(_)), "{gone:?}");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
