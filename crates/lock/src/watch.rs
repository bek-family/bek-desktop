//! What locks the screen by itself: nobody there for a while, the computer
//! about to sleep, its lid shut, logind asked to. It begins the lock's own
//! process, and begins it again should that end without the password: the
//! compositor keeps the screen locked meanwhile.

use std::io::{BufRead as _, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use bek_protocol::Preferences;
use bek_protocol::bus::{Said, ShellProxy};
use bek_services::aside;
use bek_services::object::Object;
use bek_services::power::{End, Power};
use bek_surface::{Loop, Waker, Wayland, What};
use zbus::blocking::Connection;
use zbus::zvariant::OwnedFd;

use crate::held;
use crate::screen::LOCKED;

const NAME: &str = "dev.bek.Lock";
const PATH: &str = "/dev/bek/Lock";
const INTERFACE: &str = "dev.bek.Lock1";
/// How long after the lock the monitors go dark, with nobody there.
const DARK_AFTER: Duration = Duration::from_secs(20);
/// How soon a lock that ended by itself is begun again.
const AGAIN_AFTER: Duration = Duration::from_millis(300);
const MINUTE: Duration = Duration::from_secs(60);

enum News {
    Lock,
    /// The lock covers the screen; the lock ended, by the password or not.
    Locked,
    Ended(bool),
    /// The computer is about to sleep, or is awake.
    Sleeps(bool),
    LidShut,
    Preferences,
}

/// What nobody being there for a while brings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    Lock,
    Dark,
    Sleep,
}

/// Each while, and what it brings; none for what the person turned off.
fn whiles(preferences: &Preferences) -> Vec<(Duration, Then)> {
    let lock = MINUTE * preferences.lock.after_minutes;
    let sleep = MINUTE * preferences.sleep_after_minutes;
    let all = [
        (preferences.lock.after_minutes > 0).then_some((lock, Then::Lock)),
        (preferences.lock.after_minutes > 0).then_some((lock + DARK_AFTER, Then::Dark)),
        (preferences.sleep_after_minutes > 0).then_some((sleep, Then::Sleep)),
    ];
    all.into_iter().flatten().collect()
}

struct Service(Box<dyn Fn(News) + Send + Sync>);

#[zbus::interface(name = "dev.bek.Lock1")]
impl Service {
    fn lock(&self) {
        (self.0)(News::Lock);
    }
}

/// The watcher that runs asked to lock.
///
/// # Errors
///
/// When none runs.
pub fn ask() -> Result<(), Box<dyn std::error::Error>> {
    let session = Connection::session()?;
    Ok(Object::new(&session, NAME, PATH, INTERFACE)?.call("Lock", &())?)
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

struct Watcher {
    wayland: Wayland,
    post: Post,
    preferences: Preferences,
    whiles: Vec<(Duration, Then)>,
    power: Option<Power>,
    /// The lock runs.
    locked: bool,
    /// When a lock that failed is begun again.
    again: Option<Instant>,
    /// What keeps the computer awake until the screen is covered.
    held: Option<OwnedFd>,
}

/// The session watched until it ends.
///
/// # Errors
///
/// When there is no compositor, or it goes.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let (mut loops, wayland) = Loop::connect()?;
    let (sender, inbox) = channel();
    let post = Post(sender, loops.waker());
    let preferences = Preferences::read();
    let mut watcher = Watcher {
        wayland,
        post,
        whiles: whiles(&preferences),
        preferences,
        power: None,
        locked: false,
        again: None,
        held: None,
    };
    let session = watcher.join_session();
    watcher.join_system();
    // The seat is told of only as the loop first turns.
    loops.wait(&mut watcher.wayland, Some(Instant::now() + Duration::from_millis(200)))?;
    watcher.watch_idle();
    if held::is_left() {
        watcher.lock();
    }
    loop {
        for event in loops.wait(&mut watcher.wayland, watcher.again)? {
            if let What::Idle { which, on } = event.what {
                watcher.idle(which, on);
            }
        }
        watcher.read(&inbox);
        _ = &session;
    }
}

impl Watcher {
    fn join_session(&self) -> Option<Connection> {
        let session = Connection::session().map_err(|error| log::error!("no bus: {error}")).ok()?;
        let post = self.post.clone();
        let service = Service(Box::new(move |news| post.put(news)));
        let named =
            session.object_server().at(PATH, service).and_then(|_| session.request_name(NAME));
        if let Err(error) = named {
            log::error!("nobody can ask for the lock: {error}");
        }
        let (shell, post) = (ShellProxy::new(&session).ok()?, self.post.clone());
        aside("preferences", move || {
            for changed in shell.receive_changed().into_iter().flatten() {
                let said = changed.args().ok().and_then(|args| Said::named(args.what));
                if said == Some(Said::Preferences) {
                    post.put(News::Preferences);
                }
            }
        });
        Some(session)
    }

    fn join_system(&mut self) {
        let power = Connection::system().map_err(Into::into).and_then(|system| Power::new(&system));
        let power = match power {
            Ok(power) => power,
            Err(error) => return log::warn!("the screen is not locked before a sleep: {error}"),
        };
        let post = self.post.clone();
        power.on_sleep(move |sleeps| post.put(News::Sleeps(sleeps)));
        let post = self.post.clone();
        power.on_lock(move || post.put(News::Lock));
        let post = self.post.clone();
        power.on_lid(move || post.put(News::LidShut));
        self.power = Some(power);
        self.hold();
    }

    /// Sleep put off from now on until the screen is covered.
    fn hold(&mut self) {
        let Some(power) = &self.power else {
            return;
        };
        let held = power.hold("sleep", "the screen is locked first", "delay");
        self.held = held.map_err(|error| log::warn!("sleep does not wait: {error}")).ok();
    }

    fn watch_idle(&mut self) {
        self.whiles = whiles(&self.preferences);
        let whiles: Vec<Duration> = self.whiles.iter().map(|(long, _)| *long).collect();
        if let Err(error) = self.wayland.watch_idle(&whiles) {
            log::error!("the screen is not locked by itself: {error}");
        }
    }

    fn idle(&mut self, which: usize, on: bool) {
        match self.whiles.get(which).map(|(_, then)| *then) {
            Some(Then::Lock) if on => self.lock(),
            Some(Then::Dark) => {
                if let Err(error) = self.wayland.light_screens(!on) {
                    log::info!("the monitors stay lit: {error}");
                }
            }
            Some(Then::Sleep) if on => {
                if let Some(power) = self.power.clone() {
                    aside("sleep", move || {
                        if let Err(error) = power.end(End::Sleep) {
                            log::warn!("the computer does not sleep: {error}");
                        }
                    });
                }
            }
            _ => {}
        }
    }

    fn read(&mut self, inbox: &Receiver<News>) {
        while let Ok(news) = inbox.try_recv() {
            match news {
                News::Lock | News::LidShut => self.lock(),
                News::Locked => {
                    self.say_locked(true);
                    // The computer may sleep now.
                    self.held = None;
                }
                News::Ended(right) => {
                    self.locked = false;
                    if right {
                        self.say_locked(false);
                        self.hold();
                    } else {
                        log::error!("the lock ended by itself, and is begun again");
                        self.again = Some(Instant::now() + AGAIN_AFTER);
                    }
                }
                News::Sleeps(true) if self.preferences.lock.before_sleep => self.lock(),
                News::Sleeps(true) => self.held = None,
                News::Sleeps(false) => self.hold(),
                News::Preferences => {
                    self.preferences = Preferences::read();
                    if whiles(&self.preferences) != self.whiles {
                        self.watch_idle();
                    }
                }
            }
        }
        if self.again.take_if(|at| *at <= Instant::now()).is_some() {
            self.lock();
        }
    }

    fn say_locked(&self, locked: bool) {
        if let Some(power) = &self.power {
            power.say_locked(locked);
        }
    }

    /// The lock begun, unless it runs.
    fn lock(&mut self) {
        if self.locked {
            // It sleeps with the screen covered already.
            self.held = None;
            return;
        }
        match begin() {
            Ok(child) => {
                (self.locked, self.again) = (true, None);
                let post = self.post.clone();
                aside("the lock", move || follow(child, &post));
            }
            Err(error) => {
                log::error!("the screen is not locked: {error}");
                self.again = Some(Instant::now() + AGAIN_AFTER);
            }
        }
    }
}

fn begin() -> std::io::Result<Child> {
    let own = std::env::current_exe()?;
    Command::new(own).arg("--screen").stdin(Stdio::null()).stdout(Stdio::piped()).spawn()
}

/// The lock's process listened to, to its end.
fn follow(mut child: Child, post: &Post) {
    let lines = child.stdout.take().map(|out| BufReader::new(out).lines());
    for line in lines.into_iter().flatten().map_while(Result::ok) {
        if line == LOCKED {
            post.put(News::Locked);
        }
    }
    post.put(News::Ended(child.wait().is_ok_and(|ended| ended.success())));
}

#[cfg(test)]
mod tests {
    use super::*;
    use bek_protocol::Lock;

    #[test]
    fn nobody_being_there_locks_then_darkens_then_sleeps() {
        let lock = Lock { after_minutes: 5, before_sleep: true };
        let mut preferences =
            Preferences { lock, sleep_after_minutes: 30, ..Preferences::default() };
        let brings: Vec<_> = whiles(&preferences).into_iter().map(|(_, then)| then).collect();
        assert_eq!(brings, [Then::Lock, Then::Dark, Then::Sleep]);
        assert_eq!(whiles(&preferences)[1].0, MINUTE * 5 + DARK_AFTER);
        preferences.lock.after_minutes = 0;
        assert_eq!(whiles(&preferences), [(MINUTE * 30, Then::Sleep)]);
    }
}
