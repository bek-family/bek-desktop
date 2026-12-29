//! The compositor's settings, as it reads them: a file each, in RON, in a
//! folder of Bek's own, so that a COSMIC installed beside is not touched.
//! The files are written here as their format says, and none of the
//! compositor's own code is linked.

use std::fs;
use std::path::PathBuf;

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

fn path(name: &str, key: &str) -> PathBuf {
    folders::compositor().join("cosmic").join(name).join("v1").join(key)
}

/// What `key` of the settings `name` says: the person's own, else the
/// desktop's.
#[must_use]
pub fn read<T: DeserializeOwned>(name: &str, key: &str) -> Option<T> {
    let usual = PathBuf::from(folders::DEFAULTS).join("cosmic").join(name).join("v1").join(key);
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
