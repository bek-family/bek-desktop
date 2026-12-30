//! What the person asked for on the shell's pages, done.

use std::ffi::OsString;
use std::time::{Duration, Instant};

use bek_services::notifying::Gone;
use bek_services::power::Light;
use bek_services::{ServiceError, aside, network, openers, programs, sound};
use bek_surface::{Stand, Toplevel};

use super::acts::run_aside;
use super::sounding::{is_running, run_app};
use super::{Shell, Waiting, came};
use crate::news::News;
use crate::order::{Menu, Order, Popup, ShareTo};
use crate::pages::panel::TOP_HEIGHT;
use crate::pages::toasts::OWN;
use crate::shots;

/// How long a program begun is waited for: the slowest, a browser out of a
/// snap the first time, takes about ten seconds.
const OPENS_WITHIN: Duration = Duration::from_secs(20);
/// What Bek apps' names on the bus and `.desktop` files begin with.
const BEK: &str = "dev.bek.";

impl Shell {
    pub(super) fn done(&mut self, order: Order) {
        match order {
            Order::Act(act) => self.act(act),
            Order::Toggle(popup) => self.toggle(popup),
            Order::Close => self.close(),
            Order::Launch { program, exec } => self.launch(&program, exec.as_deref()),
            Order::Click(program) => self.click(&program),
            Order::Raise(window) => self.wayland.raise(&window),
            Order::CloseWindow(window) => self.wayland.ask_to_close(&window),
            Order::Stand(window, stand) => self.wayland.stand(&window, stand),
            Order::Run { command, terminal } => self.run(command, terminal),
            Order::Paste(_) | Order::DropClip(_) | Order::PinClip(..) | Order::ClearClips => {
                self.done_to_clips(&order);
            }
            Order::GoTo(space) => self.wayland.go_to(&space),
            Order::Pin { program, on } => self.prefer(|preferences| {
                preferences.pinned.retain(|own| *own != program);
                if on {
                    preferences.pinned.push(program);
                }
            }),
            Order::Dark(on) => self.prefer(|preferences| {
                use bek_protocol::Theme::{Dark, Light};
                preferences.theme = if on { Dark } else { Light };
            }),
            Order::Quiet(on) => {
                self.state.hushed_until = 0;
                self.prefer(|preferences| preferences.quiet = on);
            }
            Order::Settings(page) => {
                self.close();
                let words = vec!["bek-settings".into(), page.into()];
                self.open_program("dev.bek.settings".to_owned(), words);
            }
            order => self.done_to_services(order),
        }
    }

    fn done_to_services(&mut self, order: Order) {
        match order {
            Order::Volume(side, percent) => self.set_volume(side, percent),
            Order::Mute(side) => self.mute(side, false),
            Order::ChooseSound(side, name) => {
                self.aside("sound-failed", move || sound::choose(side, &name));
            }
            Order::Light(percent) => self.set_light(Light::Screen, percent),
            Order::Profile(name) => {
                self.set_profile(name);
            }
            Order::End(end) => self.end(end),
            Order::Turn(turn) => self.turn(turn),
            Order::Press(id, action) => self.press(id, &action),
            Order::PutAway(id) => self.put_away(id, Gone::Dismissed),
            Order::PutAllAway => {
                let ids: Vec<u32> = self.state.notices.iter().map(|it| it.notice.id).collect();
                for id in ids {
                    self.put_away(id, Gone::Dismissed);
                }
            }
            Order::Tray(..) | Order::TrayChoice(..) => self.done_to_tray(order),
            Order::Share(to) => self.share(to),
            Order::Rang(answer) => self.answer_ring(answer),
            Order::Shoot(at, size) => self.cut((at, size)),
            order => self.answered(order),
        }
    }

    /// What the person was asked answered.
    fn answered(&mut self, order: Order) {
        match order {
            Order::Password(password) => {
                let post = self.post.clone();
                if let Some(request) = &self.request {
                    request.try_password(password, move |right| post.put(News::Right(right)));
                }
            }
            Order::Refuse => {
                if let Some(request) = self.request.take() {
                    request.refuse();
                }
                self.close_ask();
            }
            Order::Same(yes) => {
                if let Some(say) = self.question.take() {
                    // The device may have given it up meanwhile.
                    _ = say.send(yes);
                }
                self.close_ask();
            }
            order => self.done_to_networks(order),
        }
    }

    fn set_profile(&self, name: String) {
        if let Some(power) = self.services.power.clone() {
            let post = self.post.clone();
            self.aside("end-failed", move || {
                power.set_profile(&name)?;
                post.put(News::Battery(power.battery(), power.profile()));
                Ok(())
            });
        }
    }

    fn done_to_networks(&mut self, order: Order) {
        let network = self.services.network.clone();
        let ask = |ask: fn(&network::Network, Order) -> bek_services::Result<()>, order: Order| {
            if let Some(network) = network {
                self.aside("network-failed", move || ask(&network, order));
            }
        };
        match order {
            Order::Join(name, key) => self.join(name, key),
            Order::Wifi(_) | Order::LookForNetworks | Order::ForgetNetwork(_) => {
                ask(asked_of_network, order);
            }
            order => self.done_to_devices(order),
        }
    }

    fn join(&self, name: String, key: network::Key) {
        let Some(network) = self.services.network.clone() else {
            return;
        };
        let post = self.post.clone();
        aside("a network", move || match network.join(&name, &key) {
            Ok(()) => {}
            Err(ServiceError::WrongWord) => post.put(News::Refused(name)),
            Err(error) => {
                log::warn!("{name} is not joined: {error}");
                post.put(News::Failed("network-failed"));
            }
        });
    }

    fn done_to_devices(&self, order: Order) {
        let Some(bluez) = self.services.bluez.clone() else {
            return;
        };
        self.aside("bluetooth-failed", move || match order {
            Order::Bluetooth(on) => bluez.turn(on),
            Order::LookForDevices(on) => bluez.look(on),
            Order::JoinDevice(device) => bluez.join(&device),
            Order::LeaveDevice(device) => bluez.leave(&device),
            _ => Ok(()),
        });
    }

    fn done_to_tray(&self, order: Order) {
        let Some(tray) = self.services.tray.clone() else {
            return;
        };
        let output = self.clicked.output.as_ref();
        let (left, top) = output.map_or((0, 0), |output| output.at);
        let foot = top + output.map_or(0, |output| output.size.1);
        let down = if self.state.has_dock() { top + TOP_HEIGHT as i32 } else { foot };
        let at = (left + self.clicked.at.0 as i32, down);
        self.aside("tray-failed", move || match order {
            Order::Tray(item) => tray.press(&item, at),
            Order::TrayChoice(item, id) => tray.choose(&item, id),
            _ => Ok(()),
        });
    }

    /// The tray program's own menu asked for: it comes as news.
    pub(super) fn ask_menu(&self, item: bek_services::tray::Item) {
        if let Some(tray) = self.services.tray.clone() {
            let post = self.post.clone();
            self.aside("tray-failed", move || {
                let choices = tray.menu(&item)?;
                post.put(News::TrayMenu(choices));
                Ok(())
            });
        }
    }

    /// Leave asked for, for `waiting` to come to the front; done without it,
    /// where there is none to be had.
    fn leave_for(&mut self, waiting: Waiting) {
        self.waiting.push_back(waiting);
        let panel = self.on.panels.first().map(|(_, panel)| panel.id);
        if !self.wayland.ask_token(panel) {
            self.has_leave("");
        }
    }

    pub(super) fn has_leave(&mut self, token: &str) {
        match self.waiting.pop_front() {
            Some(Waiting::Run(id, words)) => {
                if let Err(error) = programs::run(&id, &words, Some(token)) {
                    log::error!("{id} does not open: {error}");
                    self.state.beginning.retain(|it| it.id != id);
                    self.untold = true;
                    self.failed("open-failed");
                }
            }
            Some(Waiting::Press(id, action)) => {
                if let Some(notifying) = &self.services.notifying {
                    notifying.pressed(id, &action, token);
                }
                self.put_away(id, Gone::Dismissed);
            }
            None => {}
        }
    }

    fn launch(&mut self, id: &str, exec: Option<&str>) {
        let program = self.state.programs.iter().find(|program| program.id == id);
        let words =
            program.map(|program| programs::command(program, exec.unwrap_or(&program.exec), &[]));
        // Clicked again while it opens, it is still the one window; one of its
        // actions is asked for by itself.
        let begins = exec.is_none() && self.state.begins(id);
        if let Some(words) = words.filter(|_| !begins) {
            self.open_program(id.to_owned(), words);
        }
    }

    /// The program `id` run by `words`, and shown on the panel to be on its
    /// way.
    fn open_program(&mut self, id: String, words: Vec<OsString>) {
        self.state.begin(&id, Instant::now() + OPENS_WITHIN);
        self.untold = true;
        self.leave_for(Waiting::Run(id, words));
    }

    /// A command run as a shell has it; one that is to be seen, in a terminal
    /// that stays once it is done.
    fn run(&mut self, command: String, terminal: bool) {
        let words: Vec<OsString> = if terminal {
            let stays = format!("{command}; exec \"${{SHELL:-sh}}\"");
            ["xdg-terminal-exec", "sh", "-c"]
                .map(OsString::from)
                .into_iter()
                .chain([stays.into()])
                .collect()
        } else {
            vec!["sh".into(), "-c".into(), command.into()]
        };
        self.leave_for(Waiting::Run("command".to_owned(), words));
    }

    /// The panel's program at `place`, from 1: clicked, or begun `anew`.
    pub(super) fn at_place(&mut self, place: u8, anew: bool) {
        let at = usize::from(place).saturating_sub(1);
        let Some(program) = self.state.on_panel().into_iter().nth(at) else {
            return;
        };
        if anew { self.launch(&program.id, None) } else { self.click(&program.id) }
    }

    /// The program that opens `kind` begun: the person's browser, their mail.
    pub(super) fn open_for(&mut self, kind: &str) {
        let opener = openers::opener(&self.state.programs, kind);
        if let Some(id) = opener.map(|program| program.id.clone()) {
            self.click(&id);
        }
    }

    /// A program of the panel clicked: begun when it is not open; its window
    /// shown, or put away when it is in front; of several, which is asked.
    fn click(&mut self, id: &str) {
        let program = self.state.on_panel().into_iter().find(|program| program.id == id);
        let windows = program.map(|program| program.windows).unwrap_or_default();
        self.close();
        match &windows[..] {
            [] => self.launch(id, None),
            [one] if one.active => self.wayland.stand(&one.id(), Stand::Minimized),
            [one] => self.wayland.raise(&one.id()),
            many if many.iter().any(|window| window.active) => {
                self.toggle(Popup::Menu(Menu::Program(id.to_owned())));
            }
            many => {
                // The one of them used last.
                let is_own = |window: &&Toplevel| many.iter().any(|own| own.id == window.id);
                if let Some(last) = self.state.windows.iter().find(is_own) {
                    self.wayland.raise(&last.id());
                }
            }
        }
    }

    /// A notification's action pressed: its program told, if it runs; a Bek
    /// app that does not is opened with what the notification says.
    fn press(&mut self, id: u32, action: &str) {
        let kept = self.state.notices.iter().find(|kept| kept.notice.id == id);
        let Some(notice) = kept.map(|kept| kept.notice.clone()) else {
            return;
        };
        self.close();
        let session = self.services.session.as_ref();
        let runs = session.is_some_and(|session| is_running(session, &notice.entry));
        let app = notice.entry.strip_prefix(BEK).filter(|_| !runs && action == "default");
        let words: Option<Vec<OsString>> = match (&notice.opens, app) {
            // Its name there has no dash (`app_id`); no app of Bek's has one.
            (opens, Some(app)) => {
                let with = opens.iter().flat_map(|opens| ["--argument".into(), opens.into()]);
                Some(["bek-run".into(), app.into()].into_iter().chain(with).collect())
            }
            (Some(file), None) if notice.entry == OWN => Some(vec!["xdg-open".into(), file.into()]),
            _ => None,
        };
        match words {
            Some(words) => {
                self.put_away(id, Gone::Dismissed);
                self.open_program(notice.entry, words);
            }
            None => self.leave_for(Waiting::Press(id, action.to_owned())),
        }
    }

    fn share(&mut self, to: ShareTo) {
        let (_, shared) = std::mem::take(&mut self.shared);
        match to {
            ShareTo::App(name) => {
                let json = serde_json::to_string(&shared).unwrap_or_default();
                run_app(&name, vec!["--shared".into(), json.into()], None);
            }
            ShareTo::Folder => {
                let Some((path, _)) = shared.files.first() else {
                    return;
                };
                let (uri, session) = (bek_surface::uri_of(path), self.services.session.clone());
                self.aside("open-failed", move || show_in_folder(session.as_ref(), &uri));
            }
            ShareTo::Clipboard => {
                let uris = shared.files.iter().map(|(path, _)| bek_surface::uri_of(path));
                let uris: Vec<String> = uris.collect();
                if uris.is_empty() {
                    shots::copy_words(shared.words.unwrap_or_default());
                } else {
                    shots::copy_files(&uris);
                }
            }
        }
    }

    /// The part drawn on the screen's picture kept.
    fn cut(&mut self, drawn: ((f32, f32), (f32, f32))) {
        let Some(picture) = self.shot.take() else {
            return;
        };
        let id = self.on.opened.as_ref().map(|opened| opened.sheet.id());
        let size = id.and_then(|id| self.wayland.size(id)).unwrap_or((1, 1));
        self.close();
        self.shutter();
        let cut = shots::cut_of(drawn, size, &picture);
        shots::keep(picture, Some(cut), came::shot_name(), &self.post);
    }
}

fn asked_of_network(network: &network::Network, order: Order) -> bek_services::Result<()> {
    match order {
        Order::Wifi(on) => network.turn_wifi(on),
        Order::LookForNetworks => {
            network.look();
            Ok(())
        }
        Order::ForgetNetwork(name) => network.forget(&name),
        _ => Ok(()),
    }
}

/// A file shown in the person's file manager, among those beside it.
fn show_in_folder(
    session: Option<&zbus::blocking::Connection>,
    uri: &str,
) -> bek_services::Result<()> {
    let none = || std::io::Error::from(std::io::ErrorKind::NotConnected);
    let session = session.ok_or_else(none)?;
    let name = "org.freedesktop.FileManager1";
    let manager =
        bek_services::object::Object::new(session, name, "/org/freedesktop/FileManager1", name)?;
    let shown = manager.call("ShowItems", &([uri], ""));
    if shown.is_err() {
        // No file manager on the bus: the folder is opened by whichever has
        // folders.
        let folder = uri.rsplit_once('/').map_or(uri, |(folder, _)| folder);
        run_aside("xdg-open", &[folder]);
    }
    Ok(())
}
