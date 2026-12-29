//! The shell: its surfaces, the state they are made from, and its loop.

mod acts;
mod came;
mod opening;
mod ordered;
mod sounding;

use std::collections::VecDeque;
use std::ffi::OsString;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use bek_protocol::Preferences;
use bek_protocol::bus::Shared;
use bek_services::bluetooth::Bluez;
use bek_services::cosmic::Keyboard;
use bek_services::leave::Request;
use bek_services::network::Network;
use bek_services::notifying::Notifying;
use bek_services::power::{Light, Power};
use bek_services::tones::Sounding;
use bek_services::tray::Tray;
use bek_surface::look::{Look, fonts};
use bek_surface::words::{language_of, speak};
use bek_surface::{Event, Loop, Picture, SurfaceId, Wayland, What};
use render::{Color, Fonts};
use zbus::blocking::Connection;

use crate::alarms;
use crate::art::Gallery;
use crate::bus::Shelf;
use crate::ground::Ground;
use crate::news::{self, News, Post};
use crate::order::{Order, Popup};
use crate::pages::leave::Leave;
use crate::pages::level::Level;
use crate::pages::panel::Panel;
use crate::pages::ring::Ring;
use crate::pages::toasts::Toasts;
use crate::sheet::{AnySheet, Sheet};
use crate::state::{Shows, State};

const WORDS: [(&str, &str); 3] = [
    ("en", include_str!("../i18n/en.ftl")),
    ("uz", include_str!("../i18n/uz.ftl")),
    ("ru", include_str!("../i18n/ru.ftl")),
];

/// What is over the windows, and closes as the person clicks elsewhere.
struct Opened {
    /// What it was opened as; none for what opens by itself.
    popup: Option<Popup>,
    sheet: Box<dyn AnySheet>,
}

/// The surfaces that are open, but the grounds.
#[derive(Default)]
struct Sheets {
    /// One on each monitor, by its name.
    panels: Vec<(String, Sheet<Panel>)>,
    opened: Option<Opened>,
    toasts: Option<Sheet<Toasts>>,
    /// Until when it shows, beside it.
    level: Option<(Sheet<Level>, Instant)>,
    ring: Option<Sheet<Ring>>,
    leave: Option<Sheet<Leave>>,
}

impl Sheets {
    fn all(&mut self) -> Vec<&mut dyn AnySheet> {
        fn any<S: AnySheet>(sheet: &mut S) -> &mut dyn AnySheet {
            sheet
        }
        let mut sheets: Vec<&mut dyn AnySheet> =
            self.panels.iter_mut().map(|(_, panel)| any(panel)).collect();
        if let Some(opened) = &mut self.opened {
            sheets.push(&mut *opened.sheet);
        }
        sheets.extend(self.toasts.as_mut().map(any));
        sheets.extend(self.level.as_mut().map(|(level, _)| any(level)));
        sheets.extend(self.ring.as_mut().map(any));
        sheets.extend(self.leave.as_mut().map(any));
        sheets
    }
}

/// What is done once there is leave for a window to come to the front.
enum Waiting {
    /// A command run as a program.
    Run(String, Vec<OsString>),
    /// A notification's action pressed.
    Press(u32, String),
}

/// What a picture of the screen is taken for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shooting {
    Whole,
    /// A part, to be picked on it.
    Part,
}

/// The system's services; each none where the computer has none.
#[derive(Default)]
struct Services {
    session: Option<Connection>,
    network: Option<Network>,
    bluez: Option<Bluez>,
    power: Option<Power>,
    tray: Option<Tray>,
    notifying: Option<Notifying>,
}

/// The shell.
struct Shell {
    wayland: Wayland,
    fonts: Fonts,
    look: Look,
    state: State,
    /// The state is not as the pages were told.
    untold: bool,
    gallery: Gallery,
    post: Post,
    shelf: Arc<Shelf>,
    services: Services,
    grounds: Vec<Ground>,
    on: Sheets,
    /// The surfaces under what is opened that take the clicks beside it.
    catchers: Vec<SurfaceId>,
    behind: Color,
    request: Option<Request>,
    question: Option<std::sync::mpsc::Sender<bool>>,
    waiting: VecDeque<Waiting>,
    shooting: Option<Shooting>,
    shot: Option<Arc<Picture>>,
    shared: (String, Shared),
    tone: Option<Sounding>,
    /// Where along the panel the person clicked last.
    clicked: f32,
}

/// The shell run until the session ends.
///
/// # Errors
///
/// When there is no compositor, or it goes.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let (mut loops, wayland) = Loop::connect()?;
    let (post, inbox) = Post::new(loops.waker());
    let mut shell = Shell::new(wayland, post);
    shell.begin();
    loop {
        let until = shell.next_wake();
        for event in loops.wait(&mut shell.wayland, until)? {
            shell.happened(&event);
        }
        shell.read(&inbox);
        shell.go_on();
        shell.draw();
    }
}

/// How the person's preferences have pages look.
fn look_of(preferences: &Preferences) -> Look {
    Look {
        dark: preferences.is_dark(),
        text: f32::from(preferences.text_percent.clamp(50, 300)) / 100.0,
        pace: preferences.motion.then_some(1.0),
    }
}

/// The keyboard's layouts as the panel says them, two letters each.
fn layouts() -> Vec<String> {
    let name = |(layout, _): (String, String)| match layout.as_str() {
        "us" | "gb" => "en".to_owned(),
        _ => layout,
    };
    Keyboard::read().layouts().into_iter().map(name).collect()
}

impl Shell {
    fn new(wayland: Wayland, post: Post) -> Self {
        let preferences = Preferences::read();
        let look = look_of(&preferences);
        let language = language_of(&preferences.locale());
        speak(language, &WORDS);
        let light = Power::light(Light::Screen);
        let now = jiff::Zoned::now().datetime();
        let state =
            State { preferences, language, light, now, layouts: layouts(), ..State::default() };
        let shelf = Shelf::default();
        if let (Ok(mut alarms), Ok(mut contacts)) = (shelf.alarms.lock(), shelf.contacts.lock()) {
            *alarms = alarms::Alarms::read();
            *contacts = crate::contacts::Contacts::read();
        }
        Self {
            wayland,
            fonts: fonts(look),
            look,
            state,
            untold: true,
            gallery: Gallery::new(post.clone()),
            post,
            shelf: Arc::new(shelf),
            services: Services::default(),
            grounds: Vec::new(),
            on: Sheets::default(),
            catchers: Vec::new(),
            behind: Color::rgb(0),
            request: None,
            question: None,
            waiting: VecDeque::new(),
            shooting: None,
            shot: None,
            shared: Default::default(),
            tone: None,
            clicked: 0.0,
        }
    }

    fn begin(&mut self) {
        if !self.wayland.watch_toplevels() {
            log::warn!("the compositor does not tell of its windows");
        }
        if !self.wayland.watch_workspaces() {
            log::warn!("the compositor has no workspaces to tell of");
        }
        self.connect();
        news::read_programs(self.state.language, &self.post);
        self.lay();
    }

    /// A panel and a ground on each monitor there is, and on no other.
    fn lay(&mut self) {
        let outputs = self.wayland.outputs();
        let gone = |name: &str| outputs.iter().all(|output| output.name != name);
        for (name, sheet) in &self.on.panels {
            if gone(name) {
                self.wayland.close(sheet.id);
            }
        }
        self.on.panels.retain(|(name, _)| !gone(name));
        for ground in self.grounds.iter().filter(|ground| gone(&ground.output.name)) {
            self.wayland.close(ground.id);
        }
        self.grounds.retain(|ground| !gone(&ground.output.name));
        for output in outputs {
            if self.on.panels.iter().any(|(name, _)| *name == output.name) {
                continue;
            }
            match Ground::open(&mut self.wayland, output.clone()) {
                Ok(ground) => self.grounds.push(ground),
                Err(error) => log::error!("no ground: {error}"),
            }
            match self.panel(&output) {
                Ok(panel) => self.on.panels.push((output.name, panel)),
                Err(error) => log::error!("no panel: {error}"),
            }
        }
    }

    fn happened(&mut self, event: &Event) {
        match &event.what {
            What::Outputs => self.lay(),
            What::Toplevels => self.windows_changed(),
            What::Workspaces => {
                self.state.workspaces = self.wayland.workspaces();
                self.untold = true;
            }
            What::Layout => {
                self.state.layout = self.wayland.layout() as usize;
                self.untold = true;
            }
            What::Captured(picture) => self.captured(picture.clone()),
            What::Token(token) => self.has_leave(token),
            what => {
                if let Some(id) = event.surface {
                    self.on_surface(id, what);
                }
            }
        }
    }

    fn on_surface(&mut self, id: SurfaceId, what: &What) {
        if self.catchers.contains(&id) {
            return self.caught(id, what);
        }
        if self.grounds.iter().any(|ground| ground.id == id) {
            return self.on_ground(id, what);
        }
        if let What::Press { at, .. } = what {
            self.clicked = at.0;
        }
        let sheet = self.on.all().into_iter().find(|sheet| sheet.id() == id);
        let Some(sheet) = sheet else {
            return;
        };
        let answer = sheet.happened(&self.wayland, &mut self.fonts, what);
        if let Some(pointer) = answer.pointer {
            self.wayland.set_pointer(pointer);
        }
        if let Some(content) = answer.copy {
            self.wayland.copy(content);
        }
        if answer.paste {
            self.wayland.paste();
        }
        if answer.back && self.on.opened.as_ref().is_some_and(|opened| opened.sheet.id() == id) {
            self.close();
        }
    }

    /// What came from elsewhere, and what the person asked for, done.
    fn read(&mut self, inbox: &Receiver<News>) {
        while let Ok(news) = inbox.try_recv() {
            self.came(news);
        }
        let orders: Vec<Order> =
            self.on.all().into_iter().flat_map(AnySheet::take_orders).collect();
        for order in orders {
            self.done(order);
        }
    }

    /// What is due done.
    fn go_on(&mut self) {
        for sheet in self.on.all() {
            sheet.go_on(&mut self.fonts);
        }
        let now = jiff::Zoned::now().datetime();
        let same = now.minute() == self.state.now.minute() && now.hour() == self.state.now.hour();
        let seconds = self.state.preferences.clock_seconds;
        if !same || (seconds && now.second() != self.state.now.second()) {
            self.state.now = now;
            self.untold = true;
        }
        self.ring_due();
        self.let_go();
        if std::mem::take(&mut self.untold) {
            self.pile();
            let state = Rc::new(self.state.clone());
            for sheet in self.on.all() {
                sheet.tell(&state);
            }
        }
    }

    fn next_wake(&mut self) -> Option<Instant> {
        let sheets = self.on.all().into_iter().filter_map(|sheet| sheet.next_wake()).min();
        let level = self.on.level.as_ref().map(|(_, until)| *until);
        let shown = self.state.notices.iter().filter_map(|kept| match kept.shows {
            Shows::Until(until) => Some(until),
            Shows::No | Shows::Always => None,
        });
        let now = jiff::Zoned::now();
        let turn = if self.state.preferences.clock_seconds { 1 } else { 60 - now.second() };
        let left = Duration::from_secs(u64::try_from(turn).unwrap_or(1));
        let part = Duration::from_nanos(u64::try_from(now.subsec_nanosecond()).unwrap_or(0));
        let minute = Instant::now() + left.saturating_sub(part);
        let until = [sheets, level, self.next_ring(), Some(minute)];
        until.into_iter().flatten().chain(shown).min()
    }

    fn draw(&mut self) {
        for sheet in self.on.all() {
            sheet.draw(&mut self.wayland, &mut self.fonts, &mut self.gallery);
        }
    }
}

#[cfg(test)]
mod tests {
    use bek_surface::words::keys;

    use super::WORDS;

    #[test]
    fn each_language_has_every_word() {
        let [en, uz, ru] = WORDS.map(|(_, words)| keys(words));
        assert_eq!((&uz, &ru), (&en, &en));
    }
}
