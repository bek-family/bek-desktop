//! The keys that do something wherever the person is: those the desktop
//! comes with, and what the person has in their place. The compositor reads
//! them as RON (`defaults`, `custom`, `system_actions`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Result, cosmic};

/// A key held while another is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Modifier {
    Super,
    Ctrl,
    Alt,
    Shift,
}

/// Keys pressed together: `key` by its name to X11 (`Left`, `q`), none for
/// the modifiers alone.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Keys {
    pub modifiers: Vec<Modifier>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "bare")]
    pub key: Option<String>,
}

/// A key's name as the compositor has it: the bare word, with no `Some`.
mod bare {
    use serde::{Deserialize as _, Deserializer, Serializer};

    #[allow(clippy::ref_option, reason = "serde gives it so")]
    pub fn serialize<S: Serializer>(key: &Option<String>, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(key.as_deref().unwrap_or_default())
    }

    pub fn deserialize<'d, D: Deserializer<'d>>(from: D) -> Result<Option<String>, D::Error> {
        String::deserialize(from).map(Some)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

/// What keys do, as the compositor names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Does {
    /// Nothing: a key the desktop comes with taken away.
    Disable,
    Close,
    Maximize,
    Minimize,
    Fullscreen,
    Focus(Way),
    Move(Way),
    Workspace(u8),
    MoveToWorkspace(u8),
    PreviousWorkspace,
    NextWorkspace,
    MoveToPreviousWorkspace,
    MoveToNextWorkspace,
    MoveToOutput(Way),
    ToggleTiling,
    ToggleWindowFloating,
    ToggleOrientation,
    ToggleStacking,
    SwapWindow,
    ZoomIn,
    ZoomOut,
    Spawn(String),
}

pub type Bound = BTreeMap<Keys, Does>;

/// A shortcut the settings show: the key of its name in their words, its
/// keys as the desktop comes, and what it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub name: &'static str,
    pub keys: Keys,
    pub does: Does,
}

/// `Super+Shift+q` as keys.
#[must_use]
pub fn keys(written: &str) -> Keys {
    let mut keys = Keys::default();
    for part in written.split('+') {
        match part {
            "Super" => keys.modifiers.push(Modifier::Super),
            "Ctrl" => keys.modifiers.push(Modifier::Ctrl),
            "Alt" => keys.modifiers.push(Modifier::Alt),
            "Shift" => keys.modifiers.push(Modifier::Shift),
            key => keys.key = Some(key.to_owned()),
        }
    }
    keys
}

impl Keys {
    /// As a person reads them: `Super + Shift + Q`.
    #[must_use]
    pub fn said(&self) -> String {
        let key = self.key.as_ref().map(|key| {
            let one = key.chars().count() == 1;
            if one { key.to_uppercase() } else { key.replace('_', " ") }
        });
        let held = self.modifiers.iter().map(|modifier| format!("{modifier:?}"));
        held.chain(key).collect::<Vec<_>>().join(" + ")
    }
}

/// Those a person may change, in the order they are shown.
#[must_use]
pub fn all() -> Vec<Shortcut> {
    let act = |act: &str| Does::Spawn(format!("bek-shell do {act}"));
    // The compositor's own folders are not the person's programs'.
    let run = |command: &str| Does::Spawn(format!("bek-session --own {command}"));
    let listed = [
        ("launcher", "Super", act("launcher")),
        ("switch-windows", "Alt+Tab", act("switch-next")),
        ("switch-back", "Alt+Shift+Tab", act("switch-previous")),
        ("workspaces", "Super+w", act("workspaces")),
        ("workspace-before", "Super+Ctrl+Left", Does::PreviousWorkspace),
        ("workspace-after", "Super+Ctrl+Right", Does::NextWorkspace),
        ("close-window", "Super+q", Does::Close),
        ("maximize", "Super+m", Does::Maximize),
        ("fill-screen", "Super+F11", Does::Fullscreen),
        ("tiling", "Super+y", Does::ToggleTiling),
        ("next-layout", "Super+space", act("next-layout")),
        ("lock", "Super+Escape", run("bek-lock")),
        ("quick", "Super+s", act("quick")),
        ("notifications", "Super+n", act("notifications")),
        ("screenshot", "Print", act("screenshot")),
        ("screenshot-window", "Alt+Print", act("screenshot-window")),
        ("screenshot-area", "Shift+Print", act("screenshot-area")),
        ("files", "Super+e", run("xdg-open .")),
        ("terminal", "Super+t", run("xdg-terminal-exec")),
        ("settings", "Super+i", run("bek-settings")),
        ("log-out", "Super+Shift+Escape", act("power")),
    ];
    let shortcut = |(name, written, does): (&'static str, &str, Does)| Shortcut {
        name,
        keys: keys(written),
        does,
    };
    listed.map(shortcut).to_vec()
}

/// The keyboard's own buttons, and what is as every desktop has it: not a
/// person's to change here.
fn others() -> Vec<(&'static str, Does)> {
    let act = |act: &str| Does::Spawn(format!("bek-shell do {act}"));
    vec![
        ("Alt+F4", Does::Close),
        ("Super+Tab", act("switch-next")),
        ("Super+Shift+Tab", act("switch-previous")),
        ("Super+Left", Does::Focus(Way::Left)),
        ("Super+Right", Does::Focus(Way::Right)),
        ("Super+Up", Does::Focus(Way::Up)),
        ("Super+Down", Does::Focus(Way::Down)),
        ("Super+Shift+Left", Does::Move(Way::Left)),
        ("Super+Shift+Right", Does::Move(Way::Right)),
        ("Super+Shift+Up", Does::Move(Way::Up)),
        ("Super+Shift+Down", Does::Move(Way::Down)),
        ("Super+Ctrl+Shift+Left", Does::MoveToPreviousWorkspace),
        ("Super+Ctrl+Shift+Right", Does::MoveToNextWorkspace),
        ("Super+Alt+Shift+Left", Does::MoveToOutput(Way::Left)),
        ("Super+Alt+Shift+Right", Does::MoveToOutput(Way::Right)),
        ("Super+g", Does::ToggleWindowFloating),
        ("Super+o", Does::ToggleOrientation),
        ("Super+equal", Does::ZoomIn),
        ("Super+minus", Does::ZoomOut),
        ("XF86AudioRaiseVolume", act("volume-up")),
        ("XF86AudioLowerVolume", act("volume-down")),
        ("XF86AudioMute", act("mute")),
        ("XF86AudioMicMute", act("mute-microphone")),
        ("XF86MonBrightnessUp", act("brighter-screen")),
        ("XF86MonBrightnessDown", act("dimmer-screen")),
        ("XF86KbdBrightnessUp", act("brighter-keys")),
        ("XF86KbdBrightnessDown", act("dimmer-keys")),
        ("XF86AudioPlay", act("play-pause")),
        ("XF86AudioNext", act("play-next")),
        ("XF86AudioPrev", act("play-previous")),
        ("XF86PowerOff", act("power")),
    ]
}

/// All the desktop comes with, as its `defaults` file has them.
#[must_use]
pub fn defaults() -> Bound {
    let own = all().into_iter().map(|shortcut| (shortcut.keys, shortcut.does));
    let others = others().into_iter().map(|(written, does)| (keys(written), does));
    let to = |number: u8| {
        let go = (keys(&format!("Super+{number}")), Does::Workspace(number));
        [go, (keys(&format!("Super+Shift+{number}")), Does::MoveToWorkspace(number))]
    };
    own.chain(others).chain((1..=9).flat_map(to)).collect()
}

/// What the person has in the place of the desktop's.
#[must_use]
pub fn custom() -> Bound {
    cosmic::read(cosmic::SHORTCUTS, "custom").unwrap_or_default()
}

/// The keys `shortcut` has now: the person's, else its own; none, when the
/// person took them away.
#[must_use]
pub fn keys_of(shortcut: &Shortcut, custom: &Bound) -> Option<Keys> {
    let own = custom.iter().find(|(_, does)| **does == shortcut.does);
    match own {
        Some((keys, _)) => Some(keys.clone()),
        None if custom.contains_key(&shortcut.keys) => None,
        None => Some(shortcut.keys.clone()),
    }
}

/// `shortcut` done by `keys` from now on; the ones it had do nothing, and
/// what `keys` did is done by none.
#[must_use]
pub fn changed(mut custom: Bound, shortcut: &Shortcut, keys: Keys) -> Bound {
    custom.retain(|_, does| *does != shortcut.does);
    if keys == shortcut.keys {
        custom.remove(&keys);
    } else {
        custom.insert(shortcut.keys.clone(), Does::Disable);
        custom.insert(keys, shortcut.does.clone());
    }
    custom
}

/// The person's kept, which the compositor heeds at once.
///
/// # Errors
///
/// When they cannot be written.
pub fn keep(custom: &Bound) -> Result<()> {
    cosmic::write(cosmic::SHORTCUTS, "custom", custom)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file the desktop comes with; written anew by the test with
    /// `BEK_WRITE` set.
    const FILE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../session/cosmic/com.system76.CosmicSettings.Shortcuts/v1/defaults"
    );

    #[test]
    fn the_desktops_file_has_the_shortcuts_the_settings_show() {
        if std::env::var_os("BEK_WRITE").is_some() {
            let pretty = ron::ser::PrettyConfig::new().depth_limit(1);
            let text = ron::ser::to_string_pretty(&defaults(), pretty).unwrap();
            std::fs::create_dir_all(std::path::Path::new(FILE).parent().unwrap()).unwrap();
            std::fs::write(FILE, text + "\n").unwrap();
        }
        let written: Bound = ron::from_str(&std::fs::read_to_string(FILE).unwrap()).unwrap();
        assert_eq!(written, defaults());
    }

    #[test]
    fn keys_are_written_as_the_compositor_reads_them() {
        let bound = Bound::from([(keys("Super+Shift+q"), Does::Focus(Way::Left))]);
        let text = ron::to_string(&bound).unwrap();
        assert_eq!(text, r#"{(modifiers:[Super,Shift],key:"q"):Focus(Left)}"#);
        assert_eq!(keys("Super+Shift+q").said(), "Super + Shift + Q");
    }

    #[test]
    fn a_shortcut_changed_leaves_its_old_keys_and_comes_back_to_them() {
        let close = all().into_iter().find(|it| it.name == "close-window").unwrap();
        let own = changed(Bound::new(), &close, keys("Super+x"));
        assert_eq!(keys_of(&close, &own), Some(keys("Super+x")));
        assert_eq!(own.get(&close.keys), Some(&Does::Disable));
        assert_eq!(changed(own, &close, close.keys.clone()), Bound::new());
    }

    #[test]
    fn keys_given_to_another_shortcut_are_the_first_ones_no_more() {
        let shortcuts = all();
        let find = |name: &str| shortcuts.iter().find(|it| it.name == name).unwrap();
        let (close, tiling) = (find("close-window"), find("tiling"));
        let own = changed(Bound::new(), tiling, close.keys.clone());
        assert_eq!(keys_of(close, &own), None);
        assert_eq!(keys_of(tiling, &own), Some(close.keys.clone()));
    }
}
