//! The lock: every monitor covered, the keys heard, the password checked,
//! and the screen given back once it is right.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use bek_protocol::{Preferences, folders};
use bek_services::cosmic::Keyboard;
use bek_services::power::Power;
use bek_services::{aside, person};
use bek_surface::look::{Look, fonts};
use bek_surface::words::{language_of, speak};
use bek_surface::{Event, Key, Keysym, Loop, SurfaceId, Waker, Wayland, What, Widgets};
use render::{Bitmap, Fonts};

use crate::check;
use crate::face::{At, Face, Shown};
use crate::held::{self, Held};
use crate::typed::Typed;

pub const WORDS: [(&str, &str); 3] = [
    ("en", include_str!("../i18n/en.ftl")),
    ("uz", include_str!("../i18n/uz.ftl")),
    ("ru", include_str!("../i18n/ru.ftl")),
];
/// What the lock says on its output once the screen is covered, for the
/// watcher to let the computer sleep.
pub const LOCKED: &str = "locked";
/// The longest wait after wrong passwords.
const LONGEST: u64 = 60;

/// How long the next password waits after so many wrong ones, in seconds.
fn wait_after(wrong: u32) -> u64 {
    // Two are anybody's slips.
    match wrong {
        0..=2 => 0,
        more => (1_u64 << (more - 3).min(6)).saturating_mul(2).min(LONGEST),
    }
}

enum News {
    /// Whether the password was right.
    Right(bool),
    Ground(SurfaceId, Bitmap),
    Battery(Option<bek_services::power::Battery>),
}

struct Screen {
    wayland: Wayland,
    fonts: Fonts,
    pages: BTreeMap<SurfaceId, Widgets<Face>>,
    shown: Shown,
    layouts: Vec<String>,
    typed: Typed,
    wrong: u32,
    /// When the next password is taken.
    waits: Option<Instant>,
    preferences: Preferences,
    sender: Sender<News>,
    waker: Waker,
    done: bool,
}

/// The screen locked, until the password is right, here or in the lock that
/// already runs.
///
/// # Errors
///
/// When the compositor does not lock it: another lock has it, say.
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let held = match held::take(|| println!("{LOCKED}")) {
        Ok(Some(held)) => Some(held),
        Ok(None) => return Ok(()),
        Err(error) => {
            log::warn!("another lock would not know of this one: {error}");
            None
        }
    };
    cover()?;
    Ok(held.map_or(Ok(()), Held::open)?)
}

/// The screen covered, until the password is right.
fn cover() -> Result<(), Box<dyn std::error::Error>> {
    let (mut loops, mut wayland) = Loop::connect()?;
    let preferences = Preferences::read();
    speak(language_of(&preferences.locale()), &WORDS);
    let (sender, inbox) = channel();
    let shown = Shown {
        now: jiff::Zoned::now().datetime(),
        person: person::called().unwrap_or_default(),
        ..Shown::default()
    };
    wayland.lock()?;
    let mut screen = Screen {
        wayland,
        fonts: fonts(Look::default()),
        pages: BTreeMap::new(),
        shown,
        layouts: Keyboard::read().called(),
        typed: Typed::default(),
        wrong: 0,
        waits: None,
        preferences,
        sender,
        waker: loops.waker(),
        done: false,
    };
    screen.follow_battery();
    while !screen.done {
        let until = screen.next_wake();
        for event in loops.wait(&mut screen.wayland, until)? {
            screen.happened(&event)?;
        }
        screen.go_on(&inbox);
        screen.draw();
    }
    screen.wayland.unlock();
    Ok(())
}

impl Screen {
    fn put(&self) -> impl Fn(News) + Send + 'static {
        let (sender, waker) = (self.sender.clone(), self.waker.clone());
        move |news| {
            if sender.send(news).is_ok() {
                waker.wake();
            }
        }
    }

    fn follow_battery(&self) {
        let put = self.put();
        aside("battery", move || {
            let Ok(power) = zbus::blocking::Connection::system()
                .map_err(Into::into)
                .and_then(|system| Power::new(&system))
            else {
                return;
            };
            put(News::Battery(power.battery()));
            let own = power.clone();
            power.watch(move || put(News::Battery(own.battery())));
        });
    }

    fn happened(&mut self, event: &Event) -> Result<(), Box<dyn std::error::Error>> {
        match (&event.what, event.surface) {
            (What::Locked, _) => {
                // The watcher waits for this line; without one, nobody does.
                println!("{LOCKED}");
            }
            (What::LockEnded, _) => return Err("the compositor does not lock the screen".into()),
            (What::Changed, Some(id)) => self.resize(id),
            (What::Gone, Some(id)) => _ = self.pages.remove(&id),
            (What::Key(key), _) => self.key(key),
            (What::Held(_) | What::Layout, _) => {}
            (what, Some(id)) => {
                if let Some(page) = self.pages.get_mut(&id) {
                    let answer = page.happened(&mut self.fonts, what);
                    if let Some(pointer) = answer.pointer {
                        self.wayland.set_pointer(pointer);
                    }
                    if page.change(|face| std::mem::take(&mut face.pressed)) {
                        self.give();
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn resize(&mut self, id: SurfaceId) {
        let (Some(size), scale) = (self.wayland.pixels(id), self.wayland.scale(id)) else {
            return;
        };
        let shown = self.shown.clone();
        let page = self.pages.entry(id).or_insert_with(|| {
            Widgets::new(Face { shown, ..Face::default() }, Look::default().window(true))
        });
        page.resize(size, scale);
        self.paint(id, size);
    }

    /// The person's picture for a monitor of `size` read on a thread of its
    /// own: the monitor is covered before it is there.
    fn paint(&self, id: SurfaceId, size: (u32, u32)) {
        let own = folders::defaults().join("wallpaper.jpg");
        let paths: Vec<PathBuf> = self.preferences.wallpaper.iter().cloned().chain([own]).collect();
        let put = self.put();
        aside("the ground", move || {
            let picture = paths.iter().find_map(|path| {
                image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()
            });
            let filter = image::imageops::FilterType::Triangle;
            let rgba = picture.map(|it| it.resize_to_fill(size.0, size.1, filter).into_rgba8());
            if let Some(bitmap) =
                rgba.and_then(|it| Bitmap::from_rgba(size.0, size.1, it.into_raw()))
            {
                put(News::Ground(id, bitmap));
            }
        });
    }

    fn key(&mut self, key: &Key) {
        self.shown.capitals = key.symbol == Keysym::Caps_Lock && !self.shown.capitals
            || key.symbol != Keysym::Caps_Lock && self.shown.capitals;
        if self.shown.at == At::Checking {
            return;
        }
        match key.symbol {
            Keysym::Return | Keysym::KP_Enter => self.give(),
            Keysym::BackSpace if key.held.control => self.typed.clear(),
            Keysym::BackSpace => self.typed.erase(),
            Keysym::Escape => self.typed.clear(),
            _ if key.held.control || key.held.alt || key.held.logo => {}
            _ => {
                if let Some(text) = &key.text {
                    self.typed.write(text);
                    if self.waits.is_none() {
                        self.shown.at = At::Waiting;
                    }
                }
            }
        }
        self.shown.letters = self.typed.count();
    }

    /// What is written given to be checked, unless it is to wait.
    fn give(&mut self) {
        if self.typed.count() == 0 || self.waits.is_some() || self.shown.at == At::Checking {
            return;
        }
        let password = self.typed.take();
        (self.shown.at, self.shown.letters) = (At::Checking, 0);
        let put = self.put();
        aside("password", move || put(News::Right(check::ask(&password))));
    }

    fn go_on(&mut self, inbox: &Receiver<News>) {
        while let Ok(news) = inbox.try_recv() {
            match news {
                News::Right(true) => self.done = true,
                News::Right(false) => {
                    self.wrong += 1;
                    let wait = Duration::from_secs(wait_after(self.wrong));
                    self.waits = (!wait.is_zero()).then(|| Instant::now() + wait);
                    self.shown.at = At::Wrong(wait.as_secs());
                }
                News::Ground(id, bitmap) => {
                    if let Some(page) = self.pages.get_mut(&id) {
                        let number = page.pictures.insert(bitmap);
                        page.change(|face| face.ground = Some(number));
                    }
                }
                News::Battery(battery) => self.shown.battery = battery,
            }
        }
        if let Some(until) = self.waits {
            let left = until.saturating_duration_since(Instant::now());
            self.shown.at = At::Wrong(left.as_secs_f64().ceil() as u64);
            self.waits.take_if(|_| left.is_zero());
        }
        self.shown.now = jiff::Zoned::now().datetime();
        let layout = self.layouts.get(self.wayland.layout() as usize);
        self.shown.layout = layout.filter(|_| self.layouts.len() > 1).cloned();
        for page in self.pages.values_mut() {
            page.go_on(&mut self.fonts);
            let shown = &self.shown;
            if !page.app().is_as(shown) {
                page.change(|face| face.shown = shown.clone());
            }
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        let now = jiff::Zoned::now();
        let minute = u64::try_from(60 - now.second()).unwrap_or(1);
        let ticks = if self.waits.is_some() { 1 } else { minute };
        let paced =
            |(id, page): (&SurfaceId, &Widgets<_>)| self.wayland.paced(*id, page.next_wake());
        let pages = self.pages.iter().filter_map(paced);
        pages.chain([Instant::now() + Duration::from_secs(ticks)]).min()
    }

    fn draw(&mut self) {
        for (id, page) in &mut self.pages {
            if !self.wayland.is_ready(*id) || !page.wants_drawing() {
                continue;
            }
            let change = page.draw(&mut self.fonts);
            if let (Some(change), Some(canvas)) = (change, page.view().canvas()) {
                self.wayland.show(*id, canvas, &change);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bek_surface::words::keys;

    #[test]
    fn each_wrong_password_waits_longer_up_to_a_minute() {
        let waits: Vec<u64> = (0..12).map(wait_after).collect();
        assert_eq!(waits, [0, 0, 0, 2, 4, 8, 16, 32, 60, 60, 60, 60]);
    }

    #[test]
    fn each_language_has_every_word() {
        let [en, uz, ru] = WORDS.map(|(_, words)| keys(words));
        assert_eq!((&uz, &ru), (&en, &en));
    }
}
