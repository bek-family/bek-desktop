//! What happens to the window, and what comes to the app from elsewhere.

use std::time::{Duration, Instant};

use apphost::{App, Given, Offer, Offered};
use bek_protocol::bus::{Said, Shared};
use bek_protocol::{Preferences, folders};
use bek_surface::look::Look;
use bek_surface::words::language_of;
use bek_surface::{Answer, Content, Event, Parts, What};

use super::{Running, Window};
use crate::cover::speak_in;
use crate::inbox::Message;

impl Window {
    pub(super) fn happened(&mut self, event: &Event) {
        match &event.what {
            What::Changed => self.resize(),
            What::Frame => self.shown_at = None,
            What::Close | What::Gone => self.done = true,
            What::Token(token) => self.hand_on(token),
            What::Dropped { content, .. } => self.dropped(content),
            What::Pasted(content) if content.text.is_none() => self.dropped(content),
            what => {
                if let What::Keyboard(on) = what {
                    self.reader.set_focused(*on);
                }
                self.done_to_page(what);
            }
        }
    }

    /// Something a person did, done to the page: what is over the app's, or
    /// the app's.
    fn done_to_page(&mut self, what: &What) {
        let answer = if let Some(cover) = &mut self.cover {
            cover.happened(&mut self.fonts, what)
        } else if let Some(Running { app, view }) = &mut self.running {
            let (document, images) = app.page();
            let mut parts = Parts { document, images, fonts: &mut self.fonts };
            let mut answer = view.happened(&mut parts, what, Instant::now());
            // Back at an app's first page leaves it on a phone; a window is
            // closed by its button.
            if answer.back && page::back(app.page().0) {
                answer.back = false;
            }
            answer
        } else {
            return;
        };
        self.heed(answer);
        if let What::Key(key) = what
            && key.symbol == bek_surface::Keysym::F11
            && !key.repeated
        {
            let on = !self.wayland.is_fullscreen(self.id);
            self.wayland.set_fullscreen(self.id, on);
        }
    }

    fn heed(&mut self, answer: Answer) {
        if let Some(pointer) = answer.pointer {
            self.wayland.set_pointer(pointer);
        }
        if let Some(content) = answer.copy {
            self.wayland.copy(content);
        }
        if let Some(content) = answer.drag {
            self.wayland.drag(self.id, content);
        }
        if let Some(name) = answer.file {
            self.take_out(&name);
        }
        if answer.paste {
            self.wayland.paste();
        }
    }

    /// Files or a picture dropped or pasted on the page: shared with the app,
    /// as another app shares them; words go to the field in focus.
    fn dropped(&mut self, content: &Content) {
        if let Some((kind, bytes)) = &content.picture {
            let ending = kind.rsplit('/').next().unwrap_or("png");
            let file = std::env::temp_dir().join(format!("bek-{}.{ending}", std::process::id()));
            match std::fs::write(&file, bytes) {
                Ok(()) => self.give(Shared::files([file])),
                Err(error) => log::warn!("{}: {error}", file.display()),
            }
        } else if !content.files.is_empty() {
            self.give(Shared::files(content.files.clone()));
        } else if content.text.is_some() {
            self.done_to_page(&What::Pasted(content.clone()));
        }
    }

    pub(super) fn came(&mut self, message: Message) {
        match message {
            Message::Forward(token) => self.wayland.activate(self.id, token),
            Message::Shared(shared) => self.give(shared),
            Message::Said(said) => self.changed(said),
            message => {
                if self.running.is_some() {
                    self.reach_app(message);
                } else {
                    log::info!("nobody to hear of {message:?}");
                }
            }
        }
    }

    fn reach_app(&mut self, message: Message) {
        let Some(Running { app, view }) = &mut self.running else {
            return;
        };
        match message {
            Message::Argument(argument) => app.give_argument(argument),
            Message::Wake => {
                if let Err(error) = app.wake() {
                    return self.stopped(&error);
                }
                self.answer();
            }
            Message::AlarmAnswered(answer) => {
                app.answer_alarm(answer);
                self.reach.tell_alarm(app);
                app.refresh();
            }
            Message::Picked(id, picked) => _ = app.answer_pick(id, picked),
            Message::Place(place) => self.reach.set_place(app, place),
            Message::Skip(skip) => {
                app.skip(skip);
                app.refresh();
            }
            Message::PlayPause => self.media.play_pause(app),
            Message::Made(id, made) => app.film_made(id, made),
            Message::FilmPicture(picture, size, rgba) => {
                if app.put_film_picture(picture, size, rgba) {
                    view.invalidate();
                }
            }
            Message::Forward(_) | Message::Shared(_) | Message::Said(_) => {}
        }
    }

    /// `shared` given to the app: as another app shares it, when its manifest
    /// takes it; a file it does not take is one it is opened with.
    fn give(&mut self, shared: Shared) {
        let manifest = &self.package.manifest;
        let files = shared.files.into_iter().map(|(at, name)| Offered::new(at, name)).collect();
        let offer = Offer { words: shared.words, files };
        let Some(Running { app, .. }) = &mut self.running else {
            return;
        };
        if !offer.is_taken_by(manifest) {
            if manifest.needs("files")
                && let Some(first) = offer.files.first()
            {
                open_with(app, first);
            }
            return;
        }
        let data = folders::data_of(&manifest.name);
        match apphost::share_into(&data, &offer.files, false) {
            Ok(files) => app.give_shared(Given { words: offer.words, files }),
            Err(error) => log::warn!("what was shared did not come: {error}"),
        }
    }

    /// Something every program is told of: the person's preferences, the
    /// contacts.
    fn changed(&mut self, said: Said) {
        match said {
            Said::Preferences => {
                let was = std::mem::replace(&mut self.preferences, Preferences::read());
                if was != self.preferences {
                    self.look_again();
                }
            }
            Said::Contacts => {
                if let Some(Running { app, .. }) = &mut self.running {
                    self.reach.tell_people(app);
                    app.refresh();
                }
            }
            Said::Alarms => {
                if let Some(Running { app, .. }) = &mut self.running {
                    self.reach.tell_alarm(app);
                    app.refresh();
                }
            }
            Said::Apps => {}
        }
    }

    /// The page as the person has it from now on: its theme, its language,
    /// its text's size.
    fn look_again(&mut self) {
        self.look = Look::of(&self.preferences);
        self.fonts.set_text_scale(self.look.text);
        let language = language_of(&self.preferences.locale());
        speak_in(language);
        self.wayland.set_title(self.id, self.package.manifest.title(language));
        if let Some(Running { app, view }) = &mut self.running {
            app.set_context(crate::phone::context(&self.preferences));
            app.refresh();
            view.set_shows(self.look.window(self.made_wide));
            view.invalidate();
        }
        if let Some(cover) = &mut self.cover {
            cover.set_shows(self.look.window(false));
        }
    }
}

/// `app` opened with a file: its path among the shared ones, where it is
/// copied first when it is none of them, as what a phone's person picks is.
fn open_with(app: &mut App, file: &Offered) {
    let root = folders::shared();
    let within = |folder: &str| {
        let real = std::fs::canonicalize(root.join(folder)).ok()?;
        let inside = std::fs::canonicalize(&file.at).ok()?;
        let rest = inside.strip_prefix(real).ok()?;
        Some(format!("{folder}/{}", rest.to_string_lossy()))
    };
    let path = folders::SHARED.iter().find_map(|(folder, _)| within(folder)).or_else(|| {
        let folder = match apphost::kind_of(&file.name) {
            "pictures" => "Pictures",
            "videos" => "Movies",
            _ => "Documents",
        };
        let kept = apphost::copy_into(&file.at, &root.join(folder), &file.name);
        kept.map(|name| format!("{folder}/{name}")).map_err(|error| log::warn!("{error}")).ok()
    });
    if let Some(path) = path {
        app.give_argument(path);
    }
}

/// How long a password stays on the clipboard.
pub const SECRET_STAYS: Duration = Duration::from_secs(30);
