//! The desktop's theme given to every other program: the compositor's window
//! frames, and GTK's and Qt's programs, which ask GNOME's settings and the
//! portal. In Bek's session those settings are a layer of its own
//! (`session/dconf`), so that GNOME's stay as they are.

use std::process::{Command, Stdio};

use bek_protocol::{Accent, Preferences};

use crate::{Result, ServiceError, cosmic};

const INTERFACE: &str = "org.gnome.desktop.interface";
const WINDOWS: &str = "org.gnome.desktop.wm.preferences";
/// The buttons of the windows that draw their own frames, as Bek's frames
/// have them. Ubuntu asks for them only in the session of its own name: GNOME
/// has the last alone.
const BUTTONS: &str = ":minimize,maximize,close";

/// The person's preferences, as the other programs understand them.
///
/// # Errors
///
/// When the compositor's settings cannot be written.
pub fn apply(preferences: &Preferences) -> Result<()> {
    let dark = preferences.is_dark();
    cosmic::write(cosmic::MODE, "is_dark", &dark)?;
    for (name, dark) in [(cosmic::LIGHT, false), (cosmic::DARK, true)] {
        let hint = colour(preferences.accent.colour(dark));
        cosmic::write_text(name, "window_hint", &format!("Some({hint})"))?;
    }
    for (key, value) in settings_of(preferences) {
        set(INTERFACE, key, &value);
    }
    set(WINDOWS, "button-layout", BUTTONS);
    Ok(())
}

/// GNOME's settings as they are for these preferences.
fn settings_of(preferences: &Preferences) -> [(&'static str, String); 5] {
    let dark = preferences.is_dark();
    let said =
        |dark_word: &str, light_word: &str| (if dark { dark_word } else { light_word }).to_owned();
    let accent = match preferences.accent {
        Accent::Sea => "teal",
        Accent::Blue => "blue",
        Accent::Iris => "purple",
        Accent::Pink => "pink",
        Accent::Amber => "orange",
    };
    [
        ("color-scheme", said("prefer-dark", "prefer-light")),
        ("gtk-theme", said("Adwaita-dark", "Adwaita")),
        ("accent-color", accent.to_owned()),
        ("text-scaling-factor", (f64::from(preferences.text_percent) / 100.0).to_string()),
        ("enable-animations", preferences.motion.to_string()),
    ]
}

/// One of GNOME's settings set, in the layer of this session; nothing in a
/// session that has none, whose settings are GNOME's own.
fn set(schema: &str, key: &str, value: &str) {
    if std::env::var_os("DCONF_PROFILE").is_none() {
        return log::info!("{key} is left as it is: this session has no settings of its own");
    }
    let mut command = Command::new("gsettings");
    command.args(["set", schema, key, value]).stdin(Stdio::null()).stderr(Stdio::null());
    if !command.status().is_ok_and(|status| status.success()) {
        log::warn!("GTK's programs are not told of {key}");
    }
}

/// A colour as the compositor's settings have it.
fn colour(hex: u32) -> String {
    let part = |shift: u32| f64::from((hex >> shift) & 0xff) / 255.0;
    format!("(red:{:.4},green:{:.4},blue:{:.4})", part(16), part(8), part(0))
}

/// Whether the compositor lays windows side by side by itself.
#[must_use]
pub fn is_tiling() -> bool {
    cosmic::read(cosmic::COMP, "autotile").unwrap_or(false)
}

/// # Errors
///
/// When it cannot be written.
pub fn set_tiling(on: bool) -> Result<()> {
    cosmic::write(cosmic::COMP, "autotile", &on)
        .map_err(|error| ServiceError::Answer(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dark_desktop_is_dark_for_gtk_too() {
        let mut preferences = Preferences::default();
        assert_eq!(settings_of(&preferences)[0].1, "prefer-light");
        preferences.theme = bek_protocol::Theme::Dark;
        preferences.text_percent = 125;
        let settings = settings_of(&preferences);
        assert_eq!((&*settings[0].1, &*settings[3].1), ("prefer-dark", "1.25"));
    }

    #[test]
    fn a_colour_is_written_as_the_compositor_reads_it() {
        assert_eq!(colour(0x00_665d), "(red:0.0000,green:0.4000,blue:0.3647)");
    }
}
