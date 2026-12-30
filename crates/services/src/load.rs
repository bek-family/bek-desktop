//! How busy the computer is: its processor and its graphics card in percent,
//! its memory and its swap by how much of them is used. Nothing says when any
//! of it changes, so it is read every two seconds, and told of only when what
//! is shown of it is other.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use crate::aside;

/// How often it is read: seldom enough to cost nothing, often enough to be
/// what the computer does now.
const EVERY: Duration = Duration::from_secs(2);
/// The first is told sooner: the processor's needs two readings.
const FIRST: Duration = Duration::from_millis(500);
/// The graphics cards and what is plugged in them.
const CARDS: &str = "/sys/class/drm";
/// The maker's number of NVIDIA's cards, whose driver says how busy they are
/// only to its own program.
const NVIDIA: &str = "0x10de";
/// No percent: what the card does is not known.
const UNKNOWN: u8 = u8::MAX;

/// How much of something is used, and how much there is, in kibibytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Room {
    pub used: u64,
    pub all: u64,
}

impl Room {
    /// As it is shown: `7.5` of `30`, in gigabytes of 1024³ bytes, as the
    /// memory's makers count them.
    #[must_use]
    #[allow(clippy::cast_precision_loss, reason = "no memory is so large")]
    pub fn gigabytes(self) -> (String, String) {
        let of = |kibibytes: u64| kibibytes as f64 / f64::from(1 << 20);
        (format!("{:.1}", of(self.used)), format!("{:.0}", of(self.all)))
    }
}

/// How busy the computer is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Load {
    /// In percent, all its cores together.
    pub processor: u8,
    /// Of the card the monitors are on; none where it does not say.
    pub graphics: Option<u8>,
    pub memory: Room,
    /// None where there is no swap.
    pub swap: Option<Room>,
}

impl Load {
    /// Whether the person would see the same.
    fn looks_as(&self, other: &Self) -> bool {
        let shown = |load: &Self| {
            let rooms = (load.memory.gigabytes(), load.swap.map(Room::gigabytes));
            (load.processor, load.graphics, rooms)
        };
        shown(self) == shown(other)
    }
}

/// It is read while this is kept.
#[derive(Debug)]
pub struct Watching {
    _ends: Sender<()>,
}

/// `tell` is told how busy the computer is, each time that is other.
#[must_use]
pub fn watch(mut tell: impl FnMut(Load) + Send + 'static) -> Watching {
    let (ends, ended) = channel::<()>();
    aside("the load", move || {
        let card = Card::of_monitors(Path::new(CARDS));
        let (mut ticks, mut told, mut wait) = (Ticks::read(), None::<Load>, FIRST);
        while ended.recv_timeout(wait) == Err(RecvTimeoutError::Timeout) {
            wait = EVERY;
            let now = Ticks::read();
            let (memory, swap) = rooms(&read("/proc/meminfo"));
            let graphics = card.as_ref().and_then(Card::busy);
            let load = Load { processor: now.busy_since(ticks), graphics, memory, swap };
            ticks = now;
            if !told.is_some_and(|told| told.looks_as(&load)) {
                tell(load);
                told = Some(load);
            }
        }
    });
    Watching { _ends: ends }
}

/// A file of the system's; empty where it is not there.
fn read(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// How long the processor worked since the computer began, and how long there
/// was, in the system's ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Ticks {
    busy: u64,
    all: u64,
}

impl Ticks {
    fn read() -> Self {
        Self::of(&read("/proc/stat"))
    }

    /// Of `/proc/stat`: its first line is of all the cores. The fourth and
    /// the fifth are what it rested and what it waited for a disk; those after
    /// the eighth are counted among the first already.
    fn of(stat: &str) -> Self {
        let line = stat.lines().next().unwrap_or_default();
        let parts = line.split_whitespace().skip(1).take(8);
        let parts: Vec<u64> = parts.filter_map(|part| part.parse().ok()).collect();
        let all = parts.iter().sum();
        let rested: u64 = parts.iter().skip(3).take(2).sum();
        Self { busy: all - rested, all }
    }

    /// In percent. What it waited for may be counted back a little.
    fn busy_since(self, before: Self) -> u8 {
        let all = self.all.saturating_sub(before.all).max(1);
        let busy = self.busy.saturating_sub(before.busy).min(all);
        u8::try_from((busy * 100 + all / 2) / all).unwrap_or(100)
    }
}

/// The memory and the swap, of `/proc/meminfo`. What only keeps files at hand
/// is free: it is given up as soon as a program needs it.
fn rooms(meminfo: &str) -> (Room, Option<Room>) {
    let of = |name: &str| {
        let line = meminfo.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(':'));
        let number = line.and_then(|line| line.split_whitespace().next()?.parse::<u64>().ok());
        number.unwrap_or(0)
    };
    let room =
        |all: &str, free: &str| Room { used: of(all).saturating_sub(of(free)), all: of(all) };
    let swap = room("SwapTotal", "SwapFree");
    (room("MemTotal", "MemAvailable"), (swap.all > 0).then_some(swap))
}

/// The graphics card asked how busy it is.
enum Card {
    /// The file AMD's driver says it in.
    File(PathBuf),
    /// NVIDIA's own program, which goes on saying it.
    Program(Child, Arc<AtomicU8>),
}

impl Card {
    /// The card a monitor is plugged in. Another is let be: a laptop's second
    /// one sleeps, and would be woken by being asked.
    fn of_monitors(cards: &Path) -> Option<Self> {
        let folder = with_monitor(cards)?.join("device");
        let file = folder.join("gpu_busy_percent");
        if file.is_file() {
            return Some(Self::File(file));
        }
        if read(folder.join("vendor")).trim() != NVIDIA {
            return None;
        }
        let place = fs::canonicalize(&folder).ok()?;
        Self::ask_nvidia(place.file_name()?.to_str()?)
    }

    /// NVIDIA's program is begun once: to begin it each time would cost more
    /// than all the rest.
    fn ask_nvidia(place: &str) -> Option<Self> {
        let mut command = Command::new("nvidia-smi");
        command
            .args(["--query-gpu=utilization.gpu", "--format=csv,noheader,nounits"])
            .args([format!("--id={place}"), format!("--loop={}", EVERY.as_secs())])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let begun = command.spawn();
        let mut child =
            begun.map_err(|error| log::info!("the graphics card is not asked: {error}")).ok()?;
        let (said, busy) = (child.stdout.take()?, Arc::new(AtomicU8::new(UNKNOWN)));
        let own = busy.clone();
        aside("the graphics card", move || {
            for line in BufReader::new(said).lines().map_while(Result::ok) {
                own.store(percent(&line).unwrap_or(UNKNOWN), Ordering::Relaxed);
            }
            own.store(UNKNOWN, Ordering::Relaxed);
        });
        Some(Self::Program(child, busy))
    }

    fn busy(&self) -> Option<u8> {
        match self {
            Self::File(file) => percent(&read(file)),
            Self::Program(_, busy) => {
                Some(busy.load(Ordering::Relaxed)).filter(|busy| *busy != UNKNOWN)
            }
        }
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        if let Self::Program(child, _) = self {
            _ = child.kill();
            _ = child.wait();
        }
    }
}

fn percent(said: &str) -> Option<u8> {
    said.trim().parse().ok().filter(|percent| *percent <= 100)
}

/// The first card that has a monitor: `card1` where `card1-DP-1` says it is
/// connected.
fn with_monitor(cards: &Path) -> Option<PathBuf> {
    let there = fs::read_dir(cards).ok()?.filter_map(Result::ok);
    let mut names: Vec<String> =
        there.filter_map(|entry| entry.file_name().into_string().ok()).collect();
    names.sort();
    let on = |name: &&String| read(cards.join(name).join("status")).trim() == "connected";
    let plug = names.iter().filter(|name| name.contains('-')).find(on)?;
    Some(cards.join(plug.split('-').next()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_processor_is_as_busy_as_it_was_since_the_last_time() {
        let before = Ticks::of("cpu  100 0 50 800 50 0 0 0 40 0\ncpu0 1 1 1 1\n");
        assert_eq!(before, Ticks { busy: 150, all: 1000 });
        let now = Ticks::of("cpu  130 10 60 940 60 0 0 0 60 0\n");
        assert_eq!(now.busy_since(before), 25);
        assert_eq!(before.busy_since(before), 0, "no time went by");
        assert_eq!(Ticks::of("").busy_since(before), 0);
    }

    #[test]
    fn what_keeps_files_at_hand_is_free_memory() {
        let said = "MemTotal:       31916244 kB\nMemFree:         1000000 kB\n\
                    MemAvailable:   24642736 kB\nSwapCached: 5 kB\n\
                    SwapTotal:      16777208 kB\nSwapFree:       13630144 kB\n";
        let (memory, swap) = rooms(said);
        assert_eq!(memory.gigabytes(), ("6.9".to_owned(), "30".to_owned()));
        assert_eq!(swap.unwrap().gigabytes(), ("3.0".to_owned(), "16".to_owned()));
        assert_eq!(rooms("MemTotal: 8 kB\nSwapTotal: 0 kB\n").1, None);
    }

    #[test]
    fn what_looks_the_same_is_not_told_again() {
        let load = |used| Load { memory: Room { used, all: 9 << 20 }, ..Load::default() };
        assert!(load(1 << 20).looks_as(&load((1 << 20) + 90)));
        assert!(!load(1 << 20).looks_as(&load(2 << 20)));
        assert!(!load(0).looks_as(&Load { graphics: Some(0), ..load(0) }));
    }

    #[test]
    fn the_card_asked_is_the_one_with_a_monitor() {
        let cards = std::env::temp_dir().join(format!("bek-cards-{}", std::process::id()));
        for (name, says) in [("card0-eDP-1", "disconnected"), ("card1-DP-2", "connected")] {
            fs::create_dir_all(cards.join(name)).unwrap();
            fs::write(cards.join(name).join("status"), format!("{says}\n")).unwrap();
        }
        let device = cards.join("card1/device");
        fs::create_dir_all(&device).unwrap();
        assert_eq!(with_monitor(&cards), Some(cards.join("card1")));
        assert!(Card::of_monitors(&cards).is_none(), "it does not say");
        fs::write(device.join("gpu_busy_percent"), "37\n").unwrap();
        assert_eq!(Card::of_monitors(&cards).and_then(|card| card.busy()), Some(37));
        fs::remove_dir_all(&cards).unwrap();
    }

    #[test]
    fn a_card_that_says_no_number_is_not_known() {
        assert_eq!(
            ["7", " 100\n", "[N/A]", "101", ""].map(percent),
            [Some(7), Some(100), None, None, None]
        );
    }
}
