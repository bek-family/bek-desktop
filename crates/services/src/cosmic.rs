//! The compositor's settings, as it reads them: a file each, in RON, in a
//! folder of Bek's own, so that a COSMIC installed beside is not touched.
//! The files are written here as their format says, and none of the
//! compositor's own code is linked.

use std::fs;
use std::path::{Path, PathBuf};

use bek_protocol::folders;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{Result, ServiceError};

/// The compositor's own settings, its shortcuts, and the theme's two looks.
pub const COMP: &str = "com.system76.CosmicComp";
pub const SHORTCUTS: &str = "com.system76.CosmicSettings.Shortcuts";
pub const MODE: &str = "com.system76.CosmicTheme.Mode";
pub const LIGHT: &str = "com.system76.CosmicTheme.Light";
pub const DARK: &str = "com.system76.CosmicTheme.Dark";
pub const TOOLKIT: &str = "com.system76.CosmicTk";

/// The keyboard: its layouts and how a key held repeats.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keyboard {
    pub rules: String,
    pub model: String,
    /// Layouts and their variants, each list apart by commas: `us,uz,ru`.
    pub layout: String,
    pub variant: String,
    pub options: Option<String>,
    /// Milliseconds before a key held is pressed again, and how many times
    /// a second it then is.
    pub repeat_delay: u32,
    pub repeat_rate: u32,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            rules: String::new(),
            model: String::new(),
            layout: "us".to_owned(),
            variant: String::new(),
            options: None,
            repeat_delay: 600,
            repeat_rate: 25,
        }
    }
}

/// How a pointer moves, and what a touchpad's fingers do: none is as the
/// device has it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pointing {
    pub state: Standing,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acceleration: Option<Acceleration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub click_method: Option<ClickMethod>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disable_while_typing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_handed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll_config: Option<Scrolling>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tap_config: Option<Tapping>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Standing {
    #[default]
    Enabled,
    Disabled,
    DisabledOnExternalMouse,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Acceleration {
    pub profile: Option<Profile>,
    /// From -1 to 1.
    pub speed: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Profile {
    Flat,
    Adaptive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClickMethod {
    ButtonAreas,
    Clickfinger,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scrolling {
    pub method: Option<ScrollMethod>,
    pub natural_scroll: Option<bool>,
    pub scroll_button: Option<u32>,
    pub scroll_factor: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScrollMethod {
    NoScroll,
    TwoFinger,
    Edge,
    OnButtonDown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tapping {
    pub enabled: bool,
    pub button_map: Option<TapButtons>,
    pub drag: bool,
    pub drag_lock: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TapButtons {
    LeftRightMiddle,
    LeftMiddleRight,
}

impl Pointing {
    pub const MOUSE: &str = "input_default";
    pub const TOUCHPAD: &str = "input_touchpad";

    /// A mouse's, or a touchpad's: as the compositor has it, when nothing is
    /// written.
    #[must_use]
    pub fn read(key: &str) -> Self {
        read(COMP, key).unwrap_or_else(|| Self::usual(key))
    }

    fn usual(key: &str) -> Self {
        if key != Self::TOUCHPAD {
            return Self::default();
        }
        let tap = Tapping {
            enabled: true,
            button_map: Some(TapButtons::LeftRightMiddle),
            drag: true,
            drag_lock: false,
        };
        Self {
            click_method: Some(ClickMethod::Clickfinger),
            disable_while_typing: Some(true),
            tap_config: Some(tap),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn speed(&self) -> f64 {
        self.acceleration.as_ref().map_or(0.0, |acceleration| acceleration.speed)
    }

    pub fn set_speed(&mut self, speed: f64) {
        let speed = speed.clamp(-1.0, 1.0);
        self.acceleration.get_or_insert_default().speed = speed;
    }

    /// Whether what is scrolled follows the fingers.
    #[must_use]
    pub fn is_natural(&self) -> bool {
        self.scroll_config.as_ref().and_then(|it| it.natural_scroll).unwrap_or(false)
    }

    pub fn set_natural(&mut self, on: bool) {
        self.scroll_config.get_or_insert_default().natural_scroll = Some(on);
    }

    #[must_use]
    pub fn taps(&self) -> bool {
        self.tap_config.as_ref().is_some_and(|tap| tap.enabled)
    }

    pub fn set_taps(&mut self, on: bool) {
        let usual = Self::usual(Self::TOUCHPAD).tap_config;
        if let Some(tap) = self.tap_config.take().or(usual) {
            self.tap_config = Some(Tapping { enabled: on, ..tap });
        }
    }
}

impl Keyboard {
    pub const KEY: &str = "xkb_config";

    #[must_use]
    pub fn read() -> Self {
        read(COMP, Self::KEY).unwrap_or_default()
    }

    /// Its layouts, each with its variant.
    #[must_use]
    pub fn layouts(&self) -> Vec<(String, String)> {
        let mut variants = self.variant.split(',');
        let layouts = self.layout.split(',').filter(|layout| !layout.is_empty());
        layouts
            .map(|layout| (layout.to_owned(), variants.next().unwrap_or_default().to_owned()))
            .collect()
    }

    /// Its layouts as a panel says them, two letters each: `en`, `uz`.
    #[must_use]
    pub fn called(&self) -> Vec<String> {
        let name = |(layout, _): (String, String)| match layout.as_str() {
            "us" | "gb" => "en".to_owned(),
            _ => layout,
        };
        self.layouts().into_iter().map(name).collect()
    }

    pub fn set_layouts(&mut self, layouts: &[(String, String)]) {
        let list = |of: fn(&(String, String)) -> &str| {
            layouts.iter().map(of).collect::<Vec<_>>().join(",")
        };
        self.layout = list(|(layout, _)| layout);
        self.variant = list(|(_, variant)| variant);
    }
}

/// A setting's file in a folder of them. The compositor's library has each
/// kind's by the version of its format.
fn path_in(folder: &Path, name: &str, key: &str) -> PathBuf {
    let version = if matches!(name, LIGHT | DARK) { "v2" } else { "v1" };
    folder.join("cosmic").join(name).join(version).join(key)
}

fn path(name: &str, key: &str) -> PathBuf {
    path_in(&folders::compositor(), name, key)
}

/// Whether the person has that setting of their own, not only the desktop's.
#[must_use]
pub fn is_own(name: &str, key: &str) -> bool {
    path(name, key).is_file()
}

/// What `key` of the settings `name` says: the person's own, else the
/// desktop's.
#[must_use]
pub fn read<T: DeserializeOwned>(name: &str, key: &str) -> Option<T> {
    let usual = path_in(&folders::defaults(), name, key);
    let text = fs::read_to_string(path(name, key)).or_else(|_| fs::read_to_string(usual)).ok()?;
    ron::from_str(&text).map_err(|error| log::warn!("{name} {key}: {error}")).ok()
}

/// `key` of the settings `name` set, which the compositor sees at once.
///
/// # Errors
///
/// When it cannot be written.
pub fn write<T: Serialize>(name: &str, key: &str, value: &T) -> Result<()> {
    let text = ron::to_string(value).map_err(|error| ServiceError::Answer(error.to_string()))?;
    write_text(name, key, &text)
}

/// The same, of a value written as RON already.
///
/// # Errors
///
/// When it cannot be written.
pub fn write_text(name: &str, key: &str, text: &str) -> Result<()> {
    let path = path(name, key);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // Moved into its place whole, as the compositor's own library does.
    let beside = path.with_file_name(format!(".{key}.{}", std::process::id()));
    fs::write(&beside, text)?;
    Ok(fs::rename(beside, path)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_themes_the_desktop_comes_with_are_where_the_compositor_looks() {
        let session = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../session"));
        for name in [LIGHT, DARK] {
            assert!(path_in(session, name, "window_hint").is_file(), "{name}");
        }
        assert!(path_in(session, SHORTCUTS, "defaults").is_file());
    }

    #[test]
    fn a_touchpad_is_written_as_the_compositor_reads_it() {
        let mut touchpad = Pointing::usual(Pointing::TOUCHPAD);
        touchpad.set_natural(true);
        touchpad.set_speed(3.0);
        touchpad.set_taps(false);
        let text = ron::to_string(&touchpad).unwrap();
        assert!(
            text.contains("state:Enabled,acceleration:Some((profile:None,speed:1.0))"),
            "{text}"
        );
        assert!(text.contains("natural_scroll:Some(true)") && text.contains("(enabled:false"));
        assert_eq!(ron::from_str::<Pointing>(&text).unwrap(), touchpad);
    }

    #[test]
    fn a_keyboard_is_written_as_the_compositor_reads_it() {
        let text = r#"(rules:"",model:"",layout:"us,uz,ru",variant:",latin,",options:Some("grp:alt_shift_toggle"),repeat_delay:600,repeat_rate:25)"#;
        let mut keyboard: Keyboard = ron::from_str(text).unwrap();
        assert_eq!(ron::to_string(&keyboard).unwrap(), text);
        let layouts = keyboard.layouts();
        assert_eq!(layouts[1], ("uz".to_owned(), "latin".to_owned()));
        assert_eq!(layouts.len(), 3);
        keyboard.set_layouts(&layouts[1..]);
        assert_eq!((&*keyboard.layout, &*keyboard.variant), ("uz,ru", "latin,"));
    }
}
