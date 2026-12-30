//! What the person prefers, in one file every program of the desktop reads
//! (`~/.config/bek-desktop/preferences.json`) and each writes whole; who
//! changed it says so on the bus ([`crate::bus::Said::Preferences`]).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{KeepError, folders, kept};

/// Light pages or dark ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

/// The colour of what is chosen and pressed: one of the design's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    /// Bek's own.
    #[default]
    Sea,
    Blue,
    Iris,
    Pink,
    Amber,
}

impl Accent {
    pub const ALL: [Self; 5] = [Self::Sea, Self::Blue, Self::Iris, Self::Pink, Self::Amber];

    /// It on a light page, or on a dark one: `0xRRGGBB`.
    #[must_use]
    pub fn colour(self, dark: bool) -> u32 {
        let (light, on_dark) = match self {
            Self::Sea => (0x00_665d, 0x83_e8d0),
            Self::Blue => (0x34_5b9f, 0xa7_c9ff),
            Self::Iris => (0x65_45a6, 0xd6_c1ff),
            Self::Pink => (0xa8_2a5c, 0xff_b0cb),
            Self::Amber => (0x90_4916, 0xff_d096),
        };
        if dark { on_dark } else { light }
    }
}

/// What of the computer senses the person: what an app is asked leave for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sense {
    Camera,
    Microphone,
    Location,
}

/// What an app is let do, by what it asked: yes or no; not there, not asked
/// yet.
pub type Allowed = BTreeMap<Sense, bool>;

/// Where notifications show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    #[default]
    TopRight,
    BottomRight,
}

/// Where the programs kept at hand and those open stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Panel {
    /// In a dock of their own at the screen's foot, what else a panel has
    /// along its top: as Ubuntu has them.
    #[default]
    Dock,
    /// All on one panel along the screen's foot.
    Bar,
}

/// The programs' dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools, reason = "each is a switch of the settings")]
pub struct Dock {
    pub panel: Panel,
    /// Out of the way while a window is where it stands; it comes as the
    /// pointer reaches the screen's foot.
    pub hides: bool,
    /// How large its icons are, in the page's pixels.
    pub icon: u32,
    /// Only the windows of the workspace that shows are on it, and are gone
    /// through by Alt+Tab.
    pub here: bool,
    pub trash: bool,
}

impl Dock {
    /// The least and the most its icons are large.
    pub const LEAST: u32 = 24;
    pub const MOST: u32 = 64;
}

impl Default for Dock {
    fn default() -> Self {
        Self { panel: Panel::default(), hides: true, icon: 40, here: false, trash: true }
    }
}

/// When the screen is locked by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lock {
    /// Minutes nobody is there before it is; 0 for never.
    pub after_minutes: u32,
    pub before_sleep: bool,
}

impl Default for Lock {
    fn default() -> Self {
        Self { after_minutes: 10, before_sleep: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_excessive_bools, reason = "each is a switch of the settings")]
pub struct Preferences {
    pub theme: Theme,
    pub accent: Accent,
    /// Text's size, in percent.
    pub text_percent: u16,
    /// Whether what moves, moves.
    pub motion: bool,
    /// The language of Bek's own words; empty for the session's.
    pub language: String,
    /// The picture behind the windows; none for Bek's own.
    pub wallpaper: Option<PathBuf>,
    /// The programs kept on the panel, by their `.desktop` files' names.
    pub pinned: Vec<String>,
    /// None until the shell first began: it then has it as GNOME did.
    pub dock: Option<Dock>,
    /// Whether what was copied is kept, to be pasted again.
    pub clips: bool,
    /// Nothing shows or sounds as it comes.
    pub quiet: bool,
    pub corner: Corner,
    pub lock: Lock,
    /// Minutes nobody is there before the computer sleeps; 0 for never.
    pub sleep_after_minutes: u32,
    pub clock_seconds: bool,
    /// How busy the computer is, on the panel along the top.
    pub meters: bool,
    /// What each Bek app is let do.
    pub allowed: BTreeMap<String, Allowed>,
}

impl Default for Preferences {
    fn default() -> Self {
        let pinned = ["firefox_firefox", "org.gnome.Nautilus", "dev.bek.files", "dev.bek.notes"];
        Self {
            theme: Theme::default(),
            accent: Accent::default(),
            text_percent: 100,
            motion: true,
            language: String::new(),
            wallpaper: None,
            pinned: pinned.map(str::to_owned).to_vec(),
            dock: None,
            clips: true,
            quiet: false,
            corner: Corner::default(),
            lock: Lock::default(),
            sleep_after_minutes: 0,
            clock_seconds: false,
            meters: true,
            allowed: BTreeMap::new(),
        }
    }
}

impl Preferences {
    #[must_use]
    pub fn path() -> PathBuf {
        folders::config().join("preferences.json")
    }

    #[must_use]
    pub fn read() -> Self {
        kept::read(&Self::path())
    }

    /// `change` made to them as they are on the disk now, so that what
    /// another program changed meanwhile stays.
    ///
    /// # Errors
    ///
    /// When they cannot be written.
    pub fn change(change: impl FnOnce(&mut Self)) -> Result<Self, KeepError> {
        let mut now = Self::read();
        change(&mut now);
        kept::write(&Self::path(), &now)?;
        Ok(now)
    }

    #[must_use]
    pub fn is_dark(&self) -> bool {
        self.theme == Theme::Dark
    }

    /// The dock as the person has it.
    #[must_use]
    pub fn dock(&self) -> Dock {
        self.dock.unwrap_or_default()
    }

    /// The person's locale: what they chose, else the session's.
    #[must_use]
    pub fn locale(&self) -> String {
        if !self.language.is_empty() {
            return self.language.clone();
        }
        let names = ["LC_ALL", "LC_MESSAGES", "LANG"];
        let said =
            names.iter().find_map(|name| std::env::var(name).ok().filter(|it| !it.is_empty()));
        locale_of(&said.unwrap_or_default())
    }

    /// Whether `app` may use `sense`; none, when the person was not asked.
    #[must_use]
    pub fn allows(&self, app: &str, sense: Sense) -> Option<bool> {
        self.allowed.get(app)?.get(&sense).copied()
    }
}

/// A POSIX locale as the web names it: `uz-UZ` of `uz_UZ.UTF-8@latin`.
fn locale_of(posix: &str) -> String {
    let name = posix.split(['.', '@']).next().unwrap_or_default();
    if matches!(name, "" | "C" | "POSIX") { "en-US".to_owned() } else { name.replace('_', "-") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_file_does_not_say_is_as_usual() {
        let read: Preferences = serde_json::from_str(r#"{"theme": "dark", "new": 1}"#).unwrap();
        assert!(read.is_dark());
        assert_eq!(read, Preferences { theme: Theme::Dark, ..Preferences::default() });
    }

    #[test]
    fn a_locale_is_named_as_the_web_names_it() {
        let named = ["uz_UZ.UTF-8", "ru_RU", "C.UTF-8", ""].map(locale_of);
        assert_eq!(named, ["uz-UZ", "ru-RU", "en-US", "en-US"]);
    }

    #[test]
    fn an_app_is_let_only_what_the_person_said() {
        let written = r#"{"allowed": {"camera": {"camera": true, "microphone": false}}}"#;
        let read: Preferences = serde_json::from_str(written).unwrap();
        assert_eq!(read.allows("camera", Sense::Camera), Some(true));
        assert_eq!(read.allows("camera", Sense::Microphone), Some(false));
        assert_eq!(read.allows("camera", Sense::Location), None);
        assert_eq!(read.allows("notes", Sense::Camera), None);
    }
}
