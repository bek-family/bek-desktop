//! The settings' window: what the services say put on the page, and what
//! the person sets given to them.

mod doing;

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use bek_protocol::Preferences;
use bek_services::bluetooth::{Bluetooth, Bluez};
use bek_services::cosmic::{Keyboard, Pointing};
use bek_services::icons::Drawn;
use bek_services::installed::Installed;
use bek_services::network::{Network, Networks};
use bek_services::power::{Battery, Light, Power};
use bek_services::programs::{self, Program};
use bek_services::sound::{self, Sound};
use bek_services::store::Offer;
use bek_services::{aside, shortcuts, themes};
use bek_surface::look::{Look, fonts};
use bek_surface::words::{language_of, speak};
use bek_surface::{
    Event, Head, Loop, Reader, SurfaceId, Waker, Wayland, What, Widgets, WindowPlace,
};
use render::Fonts;
use zbus::blocking::Connection;

use crate::layouts::{self, Known};
use crate::pages::{Page, shortcuts::pressed};
use crate::settings::{Settings, State};

const WORDS: [(&str, &str); 3] = [
    ("en", include_str!("../i18n/en.ftl")),
    ("uz", include_str!("../i18n/uz.ftl")),
    ("ru", include_str!("../i18n/ru.ftl")),
];
/// The settings on the bus, and to the compositor.
const ID: &str = "dev.bek.settings";
const PATH: &str = "/dev/bek/settings";
const SIZE: (u32, u32) = (980, 720);
const LEAST: (u32, u32) = (760, 480);
/// How long monitors set anew wait for the person to say that they are seen.
const TRIES: Duration = Duration::from_secs(15);
/// How long what was done is said.
const SAID: Duration = Duration::from_secs(4);
/// How long a service is let say all it has to say before it is read again.
const SETTLES: Duration = Duration::from_millis(80);

/// What comes from elsewhere.
enum News {
    Show(Page, String),
    Sound(Sound),
    Networks(Networks),
    Bluetooth(Bluetooth),
    Power(Option<Battery>, Option<String>),
    Programs(Vec<Program>),
    Layouts(Vec<Known>),
    /// What the person installed, and the icon of each, by its key.
    Installed(Vec<Installed>, Vec<(String, Drawn)>),
    /// The packages that would go with the one of that key.
    GoesWith(String, Vec<String>),
    /// It was taken away, or was not.
    Uninstalled(String),
    Offers(Option<Vec<Offer>>),
    /// The app's install or removal is over.
    Settled(String),
    Preferences,
    Said(&'static str),
    /// The network's password was not right.
    Refused(String),
}

#[derive(Clone)]
struct Post(Sender<News>, Waker);

impl Post {
    fn put(&self, news: News) {
        if self.0.send(news).is_ok() {
            self.1.wake();
        }
    }
}

/// The settings on the bus: opened again, they show the page asked for.
struct Service(Post);

#[zbus::interface(name = "dev.bek.Settings1")]
impl Service {
    fn show(&self, page: &str, token: String) {
        self.0.put(News::Show(Page::named(page).unwrap_or_default(), token));
    }
}

#[derive(Default)]
struct Services {
    session: Option<Connection>,
    network: Option<Network>,
    bluez: Option<Bluez>,
    power: Option<Power>,
}

struct Window {
    wayland: Wayland,
    id: SurfaceId,
    fonts: Fonts,
    page: Widgets<Settings>,
    reader: Reader,
    post: Post,
    services: Services,
    /// The monitors as they were before what is tried, and until when it is.
    before: Option<(Vec<Head>, Instant)>,
    said_until: Option<Instant>,
    done: bool,
}

/// The settings shown at `page`, until they are closed.
///
/// # Errors
///
/// When there is no compositor, or it goes.
pub fn run(page: Page) -> Result<(), Box<dyn std::error::Error>> {
    let (mut loops, wayland) = Loop::connect()?;
    let (sender, inbox) = channel();
    let post = Post(sender, loops.waker());
    let Some(session) = claim(page, &post) else {
        return Ok(());
    };
    let mut window = Window::open((wayland, &loops), page, (post, session));
    while !window.done {
        let until = window.next_wake();
        for event in loops.wait(&mut window.wayland, until)? {
            window.happened(&event);
        }
        window.read(&inbox);
        window.go_on();
        window.draw();
    }
    Ok(())
}

/// The bus, with the settings on it; none, when they are open already, and
/// were asked to show the page.
#[allow(clippy::option_option, reason = "no bus, and settings open, are two answers")]
fn claim(page: Page, post: &Post) -> Option<Option<Connection>> {
    let Ok(session) = Connection::session() else {
        return Some(None);
    };
    let flags = zbus::fdo::RequestNameFlags::DoNotQueue.into();
    let served = session.object_server().at(PATH, Service(post.clone()));
    if served.is_ok() && session.request_name_with_flags(ID, flags).is_ok() {
        return Some(Some(session));
    }
    let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
    let shown = session.call_method(
        Some(ID),
        PATH,
        Some("dev.bek.Settings1"),
        "Show",
        &(page.name(), token),
    );
    match shown {
        Ok(_) => None,
        Err(error) => {
            log::warn!("the settings open do not answer: {error}");
            Some(Some(session))
        }
    }
}

impl Window {
    fn open(
        (mut wayland, loops): (Wayland, &Loop),
        page: Page,
        (post, session): (Post, Option<Connection>),
    ) -> Self {
        let preferences = Preferences::read();
        let look = Look::of(&preferences);
        speak(language_of(&preferences.locale()), &WORDS);
        let title = bek_surface::words::t("settings");
        let id = wayland.open_window(&WindowPlace {
            app: ID.to_owned(),
            title: title.clone(),
            size: SIZE,
            least: LEAST,
            maximized: false,
        });
        if !wayland.watch_heads() {
            log::warn!("the compositor does not let its monitors be set");
        }
        let state = State {
            preferences,
            keyboard: Keyboard::read(),
            mouse: Pointing::read(Pointing::MOUSE),
            touchpad: Pointing::read(Pointing::TOUCHPAD),
            tiling: themes::is_tiling(),
            light: Power::light(Light::Screen),
            shortcuts: shortcuts::custom(),
            ..State::default()
        };
        let mut settings = Settings { state, ..Settings::default() };
        settings.go(page);
        let mut window = Self {
            wayland,
            id,
            fonts: fonts(look),
            page: Widgets::new(settings, look.window(true)),
            reader: Reader::new(&title, &loops.waker()),
            post,
            services: Services { session, ..Services::default() },
            before: None,
            said_until: None,
            done: false,
        };
        window.follow();
        window
    }

    /// The services followed, each on a thread of its own.
    fn follow(&mut self) {
        let post = self.post.clone();
        let read = || Sound::read().unwrap_or_default();
        follow(&post, "sound", sound::watch, read, News::Sound);
        let own = post.clone();
        aside("layouts", move || own.put(News::Layouts(layouts::all())));
        self.read_programs();
        if let Some(session) = self.services.session.clone() {
            let own = post.clone();
            aside("preferences", move || heed_preferences(&session, &own));
        }
        let Ok(system) = Connection::system() else {
            return log::warn!("no system bus");
        };
        if let Ok(network) = Network::new(&system) {
            let own = network.clone();
            let read = move || own.read();
            follow(&post, "networks", |told| network.watch(told), read, News::Networks);
            self.services.network = Some(network);
        }
        let bluez = Bluez::new(&system);
        let own = bluez.clone();
        follow(&post, "bluetooth", |told| bluez.watch(told), move || own.read(), News::Bluetooth);
        self.services.bluez = Some(bluez);
        if let Ok(power) = Power::new(&system) {
            let own = power.clone();
            let read = move || (own.battery(), own.profile());
            let news = |(battery, profile)| News::Power(battery, profile);
            follow(&post, "power", |told| power.watch(told), read, news);
            self.services.power = Some(power);
        }
    }

    fn read_programs(&self) {
        let post = self.post.clone();
        let language = language_of(&self.page.app().state.preferences.locale());
        aside("programs", move || post.put(News::Programs(programs::all(language))));
    }

    fn happened(&mut self, event: &Event) {
        match &event.what {
            What::Changed => {
                if let Some(size) = self.wayland.pixels(self.id) {
                    self.page.resize(size, self.wayland.scale(self.id));
                }
            }
            What::Close | What::Gone => self.done = true,
            What::Heads => {
                let heads = self.wayland.heads();
                self.page.change(|settings| settings.state.heads = heads);
            }
            What::HeadsSet(true) => {}
            What::HeadsSet(false) => {
                self.before = None;
                self.page.change(|settings| settings.trying = None);
                self.say("displays-failed");
            }
            What::Key(key) if self.page.app().pressing.is_some() => self.keys_pressed(key),
            What::Key(key) if is_enter(key) && self.page.app().joining.is_some() => {
                self.page.send(crate::settings::Msg::Join);
            }
            What::Key(key) if is_enter(key) && self.page.app().command.is_some() => {
                self.page.send(crate::settings::Msg::CommandDone);
            }
            what => self.done_to_page(what),
        }
    }

    fn keys_pressed(&mut self, key: &bek_surface::Key) {
        let alone = key.symbol == bek_surface::Keysym::Escape
            && key.held == bek_surface::Modifiers::default();
        let (name, command) = (self.page.app().pressing, self.page.app().command.clone());
        if alone {
            self.page.send(crate::settings::Msg::Ask(crate::asked::Asked::Press(None)));
        } else if let (Some(name), Some(keys)) = (name, pressed(key)) {
            self.page.send(crate::settings::Msg::Ask(crate::asked::Asked::Press(None)));
            match command {
                Some(command) => self.keep_command(command.trim(), keys),
                None => self.change_shortcut(name, keys),
            }
        }
    }

    fn done_to_page(&mut self, what: &What) {
        if let What::Keyboard(on) = what {
            self.reader.set_focused(*on);
        }
        let answer = self.page.happened(&mut self.fonts, what);
        if let Some(pointer) = answer.pointer {
            self.wayland.set_pointer(pointer);
        }
        if let Some(content) = answer.copy {
            self.wayland.copy(content);
        }
        if let Some(content) = answer.drag {
            self.wayland.drag(self.id, content);
        }
        if answer.paste {
            self.wayland.paste();
        }
    }

    fn read(&mut self, inbox: &Receiver<News>) {
        while let Ok(news) = inbox.try_recv() {
            self.came(news);
        }
        let asked = if self.page.app().asked.is_empty() {
            Vec::new()
        } else {
            self.page.change(|settings| std::mem::take(&mut settings.asked))
        };
        for asked in asked {
            self.does(asked);
        }
    }

    fn came(&mut self, news: News) {
        match news {
            News::Show(page, token) => {
                self.wayland.activate(self.id, token);
                self.page.change(|settings| settings.go(page));
            }
            News::Preferences => self.look_again(),
            News::Said(key) => self.say(key),
            News::Refused(name) => {
                self.page.change(|settings| settings.refused(name));
                if self.page.app().page != Page::Network {
                    self.say("wrong-word");
                }
            }
            News::Settled(name) => {
                self.page.change(|settings| settings.state.busy.retain(|own| *own != name));
                self.read_programs();
                self.does(crate::asked::Asked::Store);
            }
            News::Installed(installed, icons) => self.show_installed(installed, icons),
            News::Uninstalled(key) => {
                self.page.change(|settings| settings.state.busy.retain(|own| *own != key));
                self.read_programs();
                self.does(crate::asked::Asked::Installed);
            }
            news => self.page.change(|settings| told(settings, news)),
        }
    }

    fn say(&mut self, key: &str) {
        let said = bek_surface::words::t(key);
        self.page.change(|settings| settings.said = Some(said));
        self.said_until = Some(Instant::now() + SAID);
    }

    /// The preferences read again, and the page as they have it.
    fn look_again(&mut self) {
        let preferences = Preferences::read();
        let look = Look::of(&preferences);
        self.fonts.set_text_scale(look.text);
        speak(language_of(&preferences.locale()), &WORDS);
        self.wayland.set_title(self.id, &bek_surface::words::t("settings"));
        self.page.set_shows(look.window(true));
        self.page.change(|settings| settings.state.preferences = preferences);
    }

    fn go_on(&mut self) {
        let now = Instant::now();
        self.page.go_on(&mut self.fonts);
        if self.said_until.take_if(|until| *until <= now).is_some() {
            self.page.change(|settings| settings.said = None);
        }
        if let Some((_, until)) = &self.before {
            let left = until.saturating_duration_since(now).as_secs_f64().ceil() as u64;
            if left == 0 {
                self.does(crate::asked::Asked::KeepHeads(false));
            } else if self.page.app().trying != Some(left) {
                self.page.change(|settings| settings.trying = Some(left));
            }
        }
        let asked = self.reader.wants();
        for act in self.reader.take_acts() {
            self.page.act(&mut self.fonts, act);
        }
        if asked {
            self.reader.read(self.page.document(), self.page.view().viewport());
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        let trying = self.before.as_ref().map(|_| Instant::now() + Duration::from_millis(250));
        let page = self.wayland.paced(self.id, self.page.next_wake());
        [page, self.said_until, trying].into_iter().flatten().min()
    }

    fn draw(&mut self) {
        if !self.wayland.is_ready(self.id) || !self.page.wants_drawing() {
            return;
        }
        let change = self.page.draw(&mut self.fonts);
        let caret = self.page.caret(&mut self.fonts);
        self.reader.read(self.page.document(), self.page.view().viewport());
        if let (Some(change), Some(canvas)) = (change, self.page.view().canvas()) {
            self.wayland.show(self.id, canvas, &change);
        }
        self.wayland.set_typing(caret.map(|it| it.0), caret.is_some_and(|it| it.1));
    }
}

fn is_enter(key: &bek_surface::Key) -> bool {
    use bek_surface::Keysym;
    matches!(key.symbol, Keysym::Return | Keysym::KP_Enter)
}

/// Something read now, and again each time `watch` says it changed.
fn follow<T: 'static>(
    post: &Post,
    name: &'static str,
    watch: impl FnOnce(Box<dyn FnMut() + Send>),
    read: impl Fn() -> T + Send + 'static,
    news: fn(T) -> News,
) {
    let (tell, told) = channel();
    watch(Box::new(move || _ = tell.send(())));
    let post = post.clone();
    aside(name, move || {
        loop {
            post.put(news(read()));
            if told.recv().is_err() {
                return;
            }
            std::thread::sleep(SETTLES);
            while told.try_recv().is_ok() {}
        }
    });
}

/// What a service said of the computer put on the page.
fn told(settings: &mut Settings, news: News) {
    let state = &mut settings.state;
    match news {
        News::Sound(sound) => state.sound = sound,
        News::Networks(networks) => {
            // It has another password now, and that is right.
            state.refused.take_if(|name| networks.is_on(name));
            state.networks = networks;
        }
        News::Bluetooth(bluetooth) => state.bluetooth = bluetooth,
        News::Power(battery, profile) => {
            (state.battery, state.profile) = (battery, profile);
        }
        News::Programs(programs) => state.programs = programs,
        News::Layouts(layouts) => state.layouts = layouts,
        News::GoesWith(key, names) => {
            let asked = settings.leaving.as_mut().filter(|it| it.key == key);
            if let Some(leaving) = asked {
                leaving.with = Some(names);
            }
        }
        News::Offers(offers) => {
            state.store_failed = offers.is_none();
            state.offers = offers.or(state.offers.take());
        }
        _ => {}
    }
}

/// Told as another program changes the preferences.
fn heed_preferences(session: &Connection, post: &Post) {
    use bek_protocol::bus::{Said, ShellProxy};
    let Ok(changes) = ShellProxy::new(session).and_then(|shell| shell.receive_changed()) else {
        return;
    };
    for changed in changes {
        let said = changed.args().ok().and_then(|args| Said::named(args.what));
        if said == Some(Said::Preferences) {
            post.put(News::Preferences);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use bek_surface::words::keys;

    use super::*;

    #[test]
    fn each_language_has_every_word_and_each_shortcut_a_name() {
        let [en, uz, ru] = WORDS.map(|(_, words)| keys(words));
        assert_eq!((&uz, &ru), (&en, &en));
        let named: HashSet<&str> = en.into_iter().collect();
        for shortcut in shortcuts::all() {
            assert!(named.contains(&*format!("does-{}", shortcut.name)), "{}", shortcut.name);
        }
        for page in Page::ALL {
            assert!(named.contains(page.name()), "{}", page.name());
        }
    }
}
