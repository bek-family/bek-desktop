//! What the services say, and what the bus asks, done.

use std::sync::Arc;
use std::time::Instant;

use bek_protocol::Preferences;
use bek_protocol::bus::Said;
use bek_services::bluetooth::{Bluez, Question};
use bek_services::cosmic::Keyboard;
use bek_services::icons::Drawn;
use bek_services::network::Network;
use bek_services::notices::{self, Poster};
use bek_services::notifying::{self, Gone, Notice, Notifying, Weight};
use bek_services::power::Power;
use bek_services::tray::{Item, Tray};
use bek_services::{aside, leave, themes};
use bek_surface::look::Look;
use bek_surface::words::{language_of, speak, t};
use bek_surface::{Output, Picture, Toplevel};
use zbus::blocking::Connection;
use zbus::zvariant::OwnedFd;

use super::{Shell, Shooting, WORDS};
use crate::news::{self, News};
use crate::order::Order;
use crate::pages::leave::Ask;
use crate::pages::shoot::Shoot;
use crate::pages::toasts::OWN;
use crate::state::{InTray, Kept, Shows};
use crate::{bus, ground, shots, takers};

/// The most notifications kept: the oldest go first.
const MOST: usize = 100;

impl Shell {
    /// The buses reached, and each service that is there.
    ///
    /// # Errors
    ///
    /// When another shell has the session's.
    pub(super) fn connect(&mut self) -> zbus::Result<()> {
        match Connection::session() {
            Ok(session) => self.join_session(session)?,
            Err(error) => log::error!("no session bus: {error}"),
        }
        match Connection::system() {
            Ok(system) => self.join_system(&system),
            Err(error) => log::warn!("no system bus: {error}"),
        }
        Ok(())
    }

    fn join_session(&mut self, session: Connection) -> zbus::Result<()> {
        bus::begin(&session, self.shelf.clone(), self.post.clone())?;
        let post = self.post.clone();
        let notifying = Notifying::begin(&session, move |news| post.put(News::Notice(news)));
        self.services.notifying =
            notifying.map_err(|error| log::error!("no notifications: {error}")).ok();
        let (post, own) = (self.post.clone(), Arc::new(std::sync::OnceLock::<Tray>::new()));
        let there = own.clone();
        let tray = Tray::begin(&session, move || {
            if let Some(tray) = there.get() {
                let (tray, post) = (tray.clone(), post.clone());
                aside("tray", move || post.put(News::Tray(tray.read())));
            }
        });
        let tray = tray.map_err(|error| log::error!("no tray: {error}")).ok();
        if let Some(tray) = &tray {
            _ = own.set(tray.clone());
        }
        news::follow_session(&session, tray.clone(), &self.post);
        self.services.tray = tray;
        self.services.session = Some(session);
        Ok(())
    }

    fn join_system(&mut self, system: &Connection) {
        let (Ok(network), Ok(power)) = (Network::new(system), Power::new(system)) else {
            return;
        };
        let bluez = Bluez::new(system);
        news::follow_system(&network, &bluez, &power, &self.post);
        let (own, post) = (bluez.clone(), self.post.clone());
        // Where there is no Bluetooth, the bus looks for its service for long
        // before it says so.
        aside("a Bluetooth agent", move || {
            let ask = move |question| post.put(News::Question(question));
            if let Err(error) = own.answer_with(ask) {
                log::info!("no Bluetooth: {error}");
            }
        });
        let post = self.post.clone();
        let locale = self.state.preferences.locale().replace('-', "_");
        if let Err(error) = leave::begin(system, &locale, move |news| post.put(News::Leave(news))) {
            log::warn!("nobody asks for an administrator's password: {error}");
        }
        self.services.network = Some(network);
        self.services.buttons = hold_buttons(&power);
        self.services.power = Some(power);
        self.services.bluez = Some(bluez);
    }

    pub(super) fn came(&mut self, news: News) {
        self.untold = true;
        match news {
            News::Programs(programs) => self.state.programs = programs.into(),
            News::Sound(sound) => self.state.sound = sound,
            News::Networks(networks) => {
                // It has another password now, and that is right.
                self.state.refused.take_if(|name| networks.is_on(name));
                self.state.networks = networks;
            }
            News::Bluetooth(bluetooth) => self.state.bluetooth = bluetooth,
            News::Battery(battery, profile) => {
                self.battery_low(battery);
                (self.state.battery, self.state.profile) = (battery, profile);
            }
            // One may be on its way still as it is turned off.
            News::Load(load) => self.state.load = self.services.load.is_some().then_some(load),
            News::Playing(playing) => self.state.playing = playing,
            News::Tray(items) => self.fill_tray(items),
            News::Drawn(named, drawn) => self.gallery.came(named, drawn),
            News::ClipDrawn(id, drawn, size) => self.clip_drawn(id, drawn, size),
            News::Notice(notifying::News::Posted(notice)) => self.posted(*notice),
            News::Notice(notifying::News::TakenAway(id)) => self.put_away(id, Gone::TakenAway),
            News::Said(said) => self.said(said),
            news => {
                self.untold = false;
                self.asked(news);
            }
        }
    }

    /// What does not change the state by itself.
    fn asked(&mut self, news: News) {
        match news {
            News::Act(act) => self.act(act),
            News::Share(app, shared) => {
                let takers = takers::of(&shared, &app, self.state.language);
                self.shared = (app, shared);
                self.show_share(takers);
            }
            News::Ring(app, alarm) => self.ring_now(&app, alarm),
            News::Dismiss(app) => self.dismiss(&app),
            News::TryTone(name) => self.try_tone(&name),
            News::Hush(until) => (self.state.hushed_until, self.untold) = (until, true),
            News::TrayMenu(choices) => self.fill_menu(choices),
            news @ (News::Question(_) | News::Leave(_) | News::Right(_)) => self.questioned(news),
            News::Ground(size, drawn) => {
                for ground in &self.grounds {
                    ground.show(&mut self.wayland, size, drawn.as_ref());
                }
            }
            News::Failed(why) => self.failed(why),
            News::Refused(name) => {
                (self.state.refused, self.untold) = (Some(name), true);
                self.failed("wrong-word");
            }
            News::Shot(path) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let opens = path.to_string_lossy().into_owned();
                self.say(OWN, t("shot-kept"), name, Some(opens));
            }
            // Awake, it looks at the time again by itself.
            _ => {}
        }
    }

    /// Something the person is asked, and what came of it.
    fn questioned(&mut self, news: News) {
        match news {
            News::Question(Question::Same(number, say)) => {
                self.question = Some(say);
                self.ask(Ask::Same(number));
            }
            News::Question(Question::Show(words)) => self.ask(Ask::Type(words)),
            News::Leave(leave::News::Asked(request)) => {
                let (message, user) = (request.message.clone(), request.user.clone());
                self.request = Some(*request);
                self.ask(Ask::Password { message, user });
            }
            News::Leave(leave::News::GivenUp) | News::Right(true) => {
                self.request = None;
                self.close_ask();
            }
            News::Right(false) => {
                if let Some(sheet) = &mut self.on.leave {
                    sheet.page.change(crate::pages::leave::Leave::was_wrong);
                }
            }
            _ => {}
        }
    }

    fn said(&mut self, said: Said) {
        match said {
            Said::Preferences => self.look_again(),
            Said::Apps => news::read_programs(self.state.language, &self.post),
            Said::Contacts | Said::Alarms => {}
        }
    }

    /// The pages as the person prefers them now.
    pub(super) fn look_again(&mut self) {
        let was = std::mem::replace(&mut self.state.preferences, Preferences::read());
        let now = self.state.preferences.clone();
        self.look = Look::of(&now);
        self.fonts.set_text_scale(self.look.text);
        (self.state.layouts, self.untold) = (Keyboard::read().called(), true);
        let language = language_of(&now.locale());
        if language != self.state.language {
            self.state.language = language;
            speak(language, &WORDS);
            news::read_programs(language, &self.post);
        }
        if was.dock() != now.dock() {
            self.lay_again();
        }
        self.watch_load();
        if !now.clips {
            self.done_to_clips(&Order::ClearClips);
        }
        for sheet in self.on.all() {
            sheet.set_look(self.look);
        }
        let look = |of: &Preferences| (of.theme, of.accent, of.text_percent, of.motion);
        if look(&was) != look(&now) {
            self.dress();
        }
        if was.wallpaper != now.wallpaper {
            let sizes = self.grounds.iter().filter_map(|ground| self.wayland.pixels(ground.id));
            for size in sizes {
                ground::paint(now.wallpaper.as_ref(), size, &self.post);
            }
        }
    }

    /// The other programs told of the theme.
    pub(super) fn dress(&self) {
        let preferences = self.state.preferences.clone();
        self.aside("theme-failed", move || themes::apply(&preferences));
    }

    /// The windows as the compositor has them, the one used last first.
    pub(super) fn windows_changed(&mut self) {
        let mut windows = self.wayland.toplevels();
        let place = |window: &Toplevel| {
            let before = self.state.windows.iter().position(|own| own.id == window.id);
            (!window.active, before.unwrap_or(0))
        };
        windows.sort_by_key(place);
        (self.state.windows, self.untold) = (windows, true);
        self.state.let_begun_go(Instant::now());
    }

    fn fill_tray(&mut self, items: Vec<Item>) {
        let was = std::mem::take(&mut self.state.tray);
        let own = |item: Item| {
            if let Some(same) = was.iter().find(|there| there.item == item) {
                return same.clone();
            }
            let icon = match &item.picture {
                Some(picture) => self.gallery.give(picture.clone()),
                None if !item.icon_folder.is_empty() => in_folder(&item),
                None => item.icon.clone(),
            };
            InTray { item, icon }
        };
        self.state.tray = items.into_iter().map(own).collect();
        for gone in was.iter().filter(|gone| self.state.tray.iter().all(|it| it.icon != gone.icon))
        {
            self.gallery.forget(&gone.icon);
        }
    }

    /// A notification come: shown, unless it is quiet, and kept.
    fn posted(&mut self, notice: Notice) {
        let urgent = notice.weight == Weight::Urgent;
        let shows = match notice.stays {
            _ if self.state.is_quiet() && !urgent => Shows::No,
            Some(stays) => Shows::Until(Instant::now() + stays),
            None => Shows::Always,
        };
        self.chime(&notice);
        let picture = notice.picture.clone().map(|picture| self.gallery.give(picture));
        let kept = Kept { notice, picture, came: jiff::Zoned::now().datetime(), shows };
        let notices = &mut self.state.notices;
        if let Some(same) = notices.iter_mut().find(|it| it.notice.id == kept.notice.id) {
            let before = std::mem::replace(same, kept);
            before.picture.iter().for_each(|name| self.gallery.forget(name));
        } else {
            notices.insert(0, kept);
        }
        for old in notices.split_off(notices.len().min(MOST)) {
            old.picture.iter().for_each(|name| self.gallery.forget(name));
        }
    }

    /// The person saw those that show: they are only kept from now on.
    pub(super) fn seen(&mut self) {
        for kept in &mut self.state.notices {
            kept.shows = Shows::No;
        }
        self.untold = true;
    }

    pub(super) fn put_away(&mut self, id: u32, why: Gone) {
        let notices = &mut self.state.notices;
        let Some(at) = notices.iter().position(|kept| kept.notice.id == id) else {
            return;
        };
        let gone = notices.remove(at);
        gone.picture.iter().for_each(|name| self.gallery.forget(name));
        if let Some(notifying) = &self.services.notifying {
            notifying.gone(id, why);
        }
        self.untold = true;
    }

    /// A notification of the desktop's own; `opens` is what it is opened
    /// with.
    pub(super) fn say(&self, app: &str, title: String, text: String, opens: Option<String>) {
        let Some(session) = self.services.session.clone() else {
            return;
        };
        let app = app.to_owned();
        aside("a notification", move || {
            let notice = notices::Notice {
                app: &app,
                title: &title,
                text: &text,
                opens: opens.as_deref(),
                ..notices::Notice::default()
            };
            if let Err(error) = Poster::new(&session).and_then(|poster| poster.post(notice)) {
                log::warn!("nothing is told: {error}");
            }
        });
    }

    pub(super) fn failed(&self, why: &'static str) {
        self.say(OWN, t(why), String::new(), None);
    }

    /// The person told once as the battery gets low.
    fn battery_low(&self, now: Option<bek_services::power::Battery>) {
        const LOW: [u32; 2] = [15, 5];
        let (Some(was), Some(now)) = (self.state.battery, now) else {
            return;
        };
        let passed = LOW.iter().any(|low| was.percent > *low && now.percent <= *low);
        if passed && !now.charging {
            self.say(OWN, t("battery-low"), format!("{}%", now.percent), None);
        }
    }

    /// The picture of the screen came.
    pub(super) fn captured(&mut self, picture: Option<Arc<Picture>>) {
        let shooting = self.shooting.take();
        let Some(picture) = picture else {
            return self.failed("shot-failed");
        };
        match shooting {
            Some((Shooting::Whole, _)) => {
                self.shutter();
                shots::keep(picture, None, shot_name(), &self.post);
            }
            Some((Shooting::Part, of)) => self.pick_part(picture, of),
            None => {}
        }
    }

    /// The part is picked on the monitor the picture is of.
    fn pick_part(&mut self, picture: Arc<Picture>, of: Option<Output>) {
        let Picture { width, height, ref rgba } = *picture;
        let screen = self.gallery.give(Drawn { width, height, rgba: rgba.clone() });
        let size = of.as_ref().map_or((1, 1), |output| output.size);
        let size = (size.0.unsigned_abs(), size.1.unsigned_abs());
        let place = bek_surface::LayerPlace {
            name: "bek-shoot".to_owned(),
            level: bek_surface::Level::Over,
            edges: bek_surface::Edges::ALL,
            keeps: -1,
            keyboard: bek_surface::Hold::Always,
            output: of,
            ..bek_surface::LayerPlace::default()
        };
        let shoot = Shoot { screen, size, ..Shoot::default() };
        self.put(shoot, &place, (None, render::Color::rgb(0).with_alpha(0)));
        self.shot = Some(picture);
    }
}

/// The buttons that turn the computer off or have it sleep, as the shortcuts
/// have them from now on: by itself the system turns off at once. A desktop
/// in a window leaves them to the one around it.
fn hold_buttons(power: &Power) -> Option<OwnedFd> {
    const BUTTONS: &str = "handle-power-key:handle-suspend-key:handle-hibernate-key";
    if std::env::var_os("BEK_NESTED").is_some() {
        return None;
    }
    let held = power.hold(BUTTONS, "Bek asks what to do", "block");
    held.map_err(|error| log::warn!("the power button does as the system has it: {error}")).ok()
}

/// A picture's file's name: the moment it was taken.
pub(super) fn shot_name() -> String {
    jiff::Zoned::now().strftime("%Y-%m-%d %H-%M-%S").to_string()
}

/// The icon of an item that has a folder of its own for them.
fn in_folder(item: &Item) -> String {
    let folder = std::path::Path::new(&item.icon_folder);
    let files = ["svg", "png"].map(|kind| folder.join(format!("{}.{kind}", item.icon)));
    let file = files.into_iter().find(|file| file.is_file());
    file.map_or_else(|| item.icon.clone(), |file| file.to_string_lossy().into_owned())
}
