//! The shell: its surfaces, the state they are made from, and its loop.

mod acts;
mod came;
mod docking;
mod moving;
mod opening;
mod ordered;
mod past;
mod rates;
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
use bek_services::gnome;
use bek_services::leave::Request;
use bek_services::load::{self, Watching};
use bek_services::network::Network;
use bek_services::notifying::Notifying;
use bek_services::power::{Light, Power};
use bek_services::tones::Sounding;
use bek_services::tray::Tray;
use bek_surface::look::{Look, fonts};
use bek_surface::words::{language_of, speak};
use bek_surface::{Event, LayerPlace, Loop, Output, Picture, SurfaceId, ToplevelId, Wayland, What};
use render::{Color, Fonts};
use zbus::blocking::Connection;
use zbus::zvariant::OwnedFd;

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
    place: LayerPlace,
}

/// Where the person clicked last: on which monitor, and where on the surface
/// there.
#[derive(Default)]
struct Clicked {
    at: (f32, f32),
    output: Option<Output>,
}

/// The surfaces that are open, but the grounds.
#[derive(Default)]
struct Sheets {
    /// One on each monitor, by its name.
    panels: Vec<(String, Sheet<Panel>)>,
    /// One on each too, where the programs have their own.
    docks: Vec<docking::Dock>,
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
        sheets.extend(self.docks.iter_mut().map(|dock| any(&mut dock.sheet)));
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
    /// The computer's own buttons kept for the shell, while it runs.
    buttons: Option<OwnedFd>,
    tray: Option<Tray>,
    notifying: Option<Notifying>,
    /// How busy the computer is, while the panel says it.
    load: Option<Watching>,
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
    /// The surfaces under what is opened that take the clicks beside it, and
    /// the monitor each is on.
    catchers: Vec<(SurfaceId, Output)>,
    /// What is on its way in or out.
    moving: Vec<moving::Moving>,
    past: past::Past,
    behind: Color,
    request: Option<Request>,
    question: Option<std::sync::mpsc::Sender<bool>>,
    waiting: VecDeque<Waiting>,
    /// The windows put away for the desktop to be seen, the last used first.
    aside: Vec<ToplevelId>,
    /// What the picture asked for is for, and the monitor it is of.
    shooting: Option<(Shooting, Option<Output>)>,
    shot: Option<Arc<Picture>>,
    shared: (String, Shared),
    tone: Option<Sounding>,
    clicked: Clicked,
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
    shell.begin()?;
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

impl Shell {
    fn new(wayland: Wayland, post: Post) -> Self {
        let preferences = Preferences::read();
        let look = Look::of(&preferences);
        let language = language_of(&preferences.locale());
        speak(language, &WORDS);
        let light = Power::light(Light::Screen);
        let now = jiff::Zoned::now().datetime();
        let state = State {
            preferences,
            language,
            light,
            now,
            layouts: Keyboard::read().called(),
            ..State::default()
        };
        Self {
            wayland,
            fonts: fonts(look),
            look,
            state,
            untold: true,
            gallery: Gallery::new(post.clone()),
            post,
            shelf: Arc::new(Shelf::read()),
            services: Services::default(),
            grounds: Vec::new(),
            on: Sheets::default(),
            catchers: Vec::new(),
            moving: Vec::new(),
            past: past::Past::default(),
            behind: Color::rgb(0),
            request: None,
            question: None,
            waiting: VecDeque::new(),
            aside: Vec::new(),
            shooting: None,
            shot: None,
            shared: Default::default(),
            tone: None,
            clicked: Clicked::default(),
        }
    }

    /// The surfaces laid, and the services followed.
    ///
    /// # Errors
    ///
    /// When another shell runs.
    fn begin(&mut self) -> zbus::Result<()> {
        if !self.wayland.watch_toplevels() {
            log::warn!("the compositor does not tell of its windows");
        }
        if !self.wayland.watch_workspaces() {
            log::warn!("the compositor has no workspaces to tell of");
        }
        if !self.wayland.watch_heads() {
            log::warn!("the compositor does not let its monitors be set");
        }
        self.connect()?;
        self.take_gnome();
        self.begin_clips();
        self.dress();
        self.watch_load();
        news::read_programs(self.state.language, &self.post);
        self.lay();
        Ok(())
    }

    /// The first time the desktop begins, it is as the person had GNOME.
    fn take_gnome(&mut self) {
        if self.state.preferences.dock.is_some() {
            return;
        }
        match Preferences::change(gnome::take_dock) {
            Ok(now) => self.state.preferences = now,
            Err(error) => log::error!("the dock is not kept: {error}"),
        }
        if gnome::take_layouts() {
            self.state.layouts = Keyboard::read().called();
        }
    }

    /// How busy the computer is read while the panel says it, and not else.
    fn watch_load(&mut self) {
        if !self.state.has_meters() {
            (self.services.load, self.state.load) = (None, None);
        } else if self.services.load.is_none() {
            let post = self.post.clone();
            self.services.load = Some(load::watch(move |load| post.put(News::Load(load))));
        }
    }

    /// The panels laid anew: they are elsewhere now, or otherwise.
    fn lay_again(&mut self) {
        for (_, panel) in std::mem::take(&mut self.on.panels) {
            self.wayland.close(panel.id);
        }
        for dock in std::mem::take(&mut self.on.docks) {
            self.undock(&dock);
        }
        self.lay();
    }

    /// The panels of the monitors that are there no more closed.
    fn clear_gone(&mut self, outputs: &[Output]) {
        let gone = |name: &str| outputs.iter().all(|output| output.name != name);
        for (name, sheet) in &self.on.panels {
            if gone(name) {
                self.wayland.close(sheet.id);
            }
        }
        self.on.panels.retain(|(name, _)| !gone(name));
        // One whose monitor is of another size now is laid again.
        let other = |dock: &docking::Dock| outputs.iter().all(|output| *output != dock.output);
        let docks = std::mem::take(&mut self.on.docks);
        let (left, kept): (Vec<_>, Vec<_>) = docks.into_iter().partition(other);
        self.on.docks = kept;
        for dock in &left {
            self.undock(dock);
        }
        for ground in self.grounds.iter().filter(|ground| gone(&ground.output.name)) {
            self.wayland.close(ground.id);
        }
        self.grounds.retain(|ground| !gone(&ground.output.name));
    }

    /// A panel and a ground on each monitor there is, and on no other.
    fn lay(&mut self) {
        let outputs = self.wayland.outputs();
        self.clear_gone(&outputs);
        for output in outputs {
            if self.grounds.iter().all(|ground| ground.output.name != output.name) {
                match Ground::open(&mut self.wayland, output.clone()) {
                    Ok(ground) => self.grounds.push(ground),
                    Err(error) => log::error!("no ground: {error}"),
                }
            }
            let docked = self.on.docks.iter().any(|dock| dock.output.name == output.name);
            if self.state.has_dock() && !docked {
                match self.dock(&output) {
                    Ok(dock) => self.on.docks.push(dock),
                    Err(error) => log::error!("no dock: {error}"),
                }
            }
            if self.on.panels.iter().all(|(name, _)| *name != output.name) {
                match self.panel(&output) {
                    Ok(panel) => self.on.panels.push((output.name, panel)),
                    Err(error) => log::error!("no panel: {error}"),
                }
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
            // A paste's keys have a layout of their own for a moment.
            What::Layout if self.past.types() => {}
            What::Layout => {
                self.state.layout = self.wayland.layout() as usize;
                self.untold = true;
            }
            What::Captured(picture) => self.captured(picture.clone()),
            What::Token(token) => self.has_leave(token),
            What::Copied(clip) => self.copied(clip.clone()),
            What::Heads => self.heads_changed(),
            What::HeadsSet(false) => log::warn!("the monitors stay as they are"),
            what => {
                if let Some(id) = event.surface {
                    self.on_surface(id, what);
                }
            }
        }
    }

    fn on_surface(&mut self, id: SurfaceId, what: &What) {
        if matches!(what, What::Keyboard(false)) {
            self.keyboard_left(id);
        }
        if self.catchers.iter().any(|(own, _)| *own == id) {
            return self.caught(id, what);
        }
        if self.at_edge(id, what) {
            return;
        }
        self.at_dock(id, what);
        if self.grounds.iter().any(|ground| ground.id == id) {
            return self.on_ground(id, what);
        }
        if let What::Press { at, .. } = what {
            self.clicked = Clicked { at: *at, output: self.output_of(id) };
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
        if let Some(content) = answer.drag {
            self.wayland.drag(id, content);
        }
        if answer.paste {
            self.wayland.paste();
        }
        if answer.back && self.on.opened.as_ref().is_some_and(|opened| opened.sheet.id() == id) {
            self.close();
        }
    }

    /// The monitor a panel, a dock or a ground is on.
    fn output_of(&self, id: SurfaceId) -> Option<Output> {
        let panel = self.on.panels.iter().find(|(_, panel)| panel.id == id);
        let dock = self.on.docks.iter().find(|dock| dock.sheet.id == id);
        let ground = self.grounds.iter().find(|ground| ground.id == id);
        let name = panel
            .map(|(name, _)| name)
            .or(dock.map(|dock| &dock.output.name))
            .or(ground.map(|ground| &ground.output.name))?;
        self.wayland.outputs().into_iter().find(|output| output.name == *name)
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
        self.paste_due();
        self.see_docks();
        if std::mem::take(&mut self.untold) {
            self.pile();
            let state = Rc::new(self.state.clone());
            for sheet in self.on.all() {
                sheet.tell(&state);
            }
        }
    }

    fn next_wake(&mut self) -> Option<Instant> {
        let wayland = &self.wayland;
        let sheets = self.on.all().into_iter().filter_map(|sheet| sheet.next_wake(wayland)).min();
        let moves = [self.next_move(), self.next_slide(), self.next_paste()];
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
        let begun = self.state.beginning.iter().map(|it| it.until).min();
        let until = [sheets, level, begun, self.next_ring(), Some(minute)];
        until.into_iter().chain(moves).flatten().chain(shown).min()
    }

    fn draw(&mut self) {
        let moved = [self.move_on(), self.slide_docks()];
        for sheet in self.on.all() {
            sheet.draw(&mut self.wayland, &mut self.fonts, &mut self.gallery);
        }
        // Those drawn anew are shown where they are now, too.
        for id in moved.into_iter().flatten() {
            self.wayland.settle(id);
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
