//! What comes to the shell from elsewhere: the services, each watched on a
//! thread of its own, and the bus.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use bek_protocol::bus::{Act, Alarm, Said, Shared};
use bek_services::bluetooth::{Bluetooth, Bluez, Question};
use bek_services::icons::Drawn;
use bek_services::load::Load;
use bek_services::network::{Network, Networks};
use bek_services::players::{self, Playing};
use bek_services::power::{Battery, Power};
use bek_services::programs::Program;
use bek_services::sound::{self, Sound};
use bek_services::tray::{Choice, Item, Tray};
use bek_services::{leave, notifying};
use bek_surface::Waker;
use zbus::blocking::Connection;

use crate::art::Named;

/// How long a service is let say all it has to say before it is read again:
/// most say a change in many parts.
const SETTLES: Duration = Duration::from_millis(60);

#[derive(Debug)]
pub enum News {
    Act(Act),
    Share(String, Shared),
    /// An alarm of the app's is to ring now.
    Ring(String, Alarm),
    Dismiss(String),
    TryTone(String),
    /// The alarms, or the moments to wake at, are others.
    Alarms,
    Hush(i64),
    Said(Said),
    Programs(Vec<Program>),
    Sound(Sound),
    Networks(Networks),
    Bluetooth(Bluetooth),
    Question(Question),
    Battery(Option<Battery>, Option<String>),
    Load(Load),
    Playing(Option<Playing>),
    Tray(Vec<Item>),
    TrayMenu(Vec<Choice>),
    Notice(notifying::News),
    Leave(leave::News),
    /// Whether the password was right.
    Right(bool),
    Drawn(Named, Option<Drawn>),
    /// A copied picture, by its number, and its size on the page.
    ClipDrawn(u64, Drawn, (u32, u32)),
    /// The picture behind the windows of a monitor so large.
    Ground((u32, u32), Option<Drawn>),
    /// The computer is awake again: its clock went on meanwhile.
    Awake,
    /// The network's password was not right.
    Refused(String),
    /// What could not be done, in the person's words' key.
    Failed(&'static str),
    /// A picture of the screen is kept in a file.
    Shot(std::path::PathBuf),
}

/// Where news is put, from any thread.
#[derive(Clone)]
pub struct Post {
    sender: Sender<News>,
    waker: Waker,
}

impl Post {
    pub fn new(waker: Waker) -> (Self, Receiver<News>) {
        let (sender, receiver) = channel();
        (Self { sender, waker }, receiver)
    }

    pub fn put(&self, news: News) {
        if self.sender.send(news).is_ok() {
            self.waker.wake();
        }
    }
}

/// Something read now, and again each time `watch` says it changed.
fn follow<T: 'static>(
    (post, name): (&Post, &'static str),
    watch: impl FnOnce(Box<dyn FnMut() + Send>),
    read: impl Fn() -> T + Send + 'static,
    news: fn(T) -> News,
) {
    let (tell, told) = channel();
    watch(Box::new(move || _ = tell.send(())));
    let post = post.clone();
    bek_services::aside(name, move || {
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

/// The session's services followed.
pub fn follow_session(session: &Connection, tray: Option<Tray>, post: &Post) {
    follow((post, "sound"), sound::watch, read_sound, News::Sound);
    let bus = session.clone();
    let read = move || players::playing(&bus);
    follow((post, "playing"), |told| players::watch(session, told), read, News::Playing);
    if let Some(tray) = tray {
        post.put(News::Tray(tray.read()));
    }
}

fn read_sound() -> Sound {
    Sound::read().unwrap_or_else(|error| {
        log::info!("no sound: {error}");
        Sound::default()
    })
}

/// The system's services followed.
pub fn follow_system(network: &Network, bluez: &Bluez, power: &Power, post: &Post) {
    let own = network.clone();
    let read = move || own.read();
    follow((post, "networks"), |told| network.watch(told), read, News::Networks);
    let own = bluez.clone();
    let read = move || own.read();
    follow((post, "bluetooth"), |told| bluez.watch(told), read, News::Bluetooth);
    let own = power.clone();
    let read = move || (own.battery(), own.profile());
    let news = |(battery, profile)| News::Battery(battery, profile);
    follow((post, "battery"), |told| power.watch(told), read, news);
    let own = post.clone();
    power.on_sleep(move |sleeps| {
        if !sleeps {
            own.put(News::Awake);
        }
    });
}

/// The programs read again: some may have come or gone.
pub fn read_programs(language: &'static str, post: &Post) {
    let post = post.clone();
    let read = move || post.put(News::Programs(bek_services::programs::all(language)));
    bek_services::aside("programs", read);
}
