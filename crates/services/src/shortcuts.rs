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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Resize {
    Inwards,
    Outwards,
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
    LastWorkspace,
    MoveToPreviousWorkspace,
    MoveToNextWorkspace,
    MoveToLastWorkspace,
    MoveToOutput(Way),
    /// The arrows make the window larger, or smaller, until the keys are let
    /// go.
    Resizing(Resize),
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

/// What begins a command that is to have the person's own folders, and what
/// after that one of the person's.
const OWN: &str = "bek-session --own ";
const SHELL: &str = "sh -c ";

/// What a shortcut is for: those of one are shown together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Windows,
    Workspaces,
    Desktop,
    Pictures,
    Programs,
}

impl Group {
    pub const ALL: [Self; 5] =
        [Self::Windows, Self::Workspaces, Self::Desktop, Self::Pictures, Self::Programs];

    /// Its name's key in the settings' words.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Windows => "keys-of-windows",
            Self::Workspaces => "keys-of-workspaces",
            Self::Desktop => "keys-of-desktop",
            Self::Pictures => "keys-of-pictures",
            Self::Programs => "keys-of-programs",
        }
    }
}

/// A shortcut the settings show: the key of its name in their words, its
/// keys as the desktop comes, and what it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub name: &'static str,
    pub group: Group,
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
        let key = self.key.as_ref().map(|key| match key.as_str() {
            "grave" => "`".to_owned(),
            "equal" => "=".to_owned(),
            "minus" => "-".to_owned(),
            "space" => "Space".to_owned(),
            one if one.chars().count() == 1 => one.to_uppercase(),
            key => key.replace('_', " "),
        });
        let held = self.modifiers.iter().map(|modifier| format!("{modifier:?}"));
        held.chain(key).collect::<Vec<_>>().join(" + ")
    }
}

/// Something the shell is asked to do.
fn act(act: &str) -> Does {
    Does::Spawn(format!("bek-shell do {act}"))
}

/// A program run. The compositor's own folders are not the person's programs'.
fn run(command: &str) -> Does {
    Does::Spawn(format!("{OWN}{command}"))
}

/// Those a person may change, in the order they are shown. Where Ubuntu has
/// keys for the same, these are they.
#[must_use]
pub fn all() -> Vec<Shortcut> {
    let groups: [(Group, &[Listed]); 5] = [
        (Group::Windows, &windows()),
        (Group::Workspaces, &workspaces()),
        (Group::Desktop, &desktop()),
        (Group::Pictures, &pictures()),
        (Group::Programs, &programs()),
    ];
    let shortcut = |group: Group, (name, written, does): &Listed| Shortcut {
        name,
        group,
        keys: keys(written),
        does: does.clone(),
    };
    groups.iter().flat_map(|(group, all)| all.iter().map(|one| shortcut(*group, one))).collect()
}

/// A shortcut as it is listed here: its name, its keys, what it does.
type Listed = (&'static str, &'static str, Does);

fn windows() -> [Listed; 18] {
    [
        ("switch-windows", "Alt+Tab", act("switch-next")),
        ("switch-back", "Alt+Shift+Tab", act("switch-previous")),
        ("switch-same", "Alt+grave", act("switch-same")),
        ("close-window", "Alt+F4", Does::Close),
        ("minimize", "Super+h", Does::Minimize),
        ("maximize", "Super+Up", act("maximize")),
        ("restore", "Super+Down", act("restore")),
        ("half-left", "Super+Left", Does::Move(Way::Left)),
        ("half-right", "Super+Right", Does::Move(Way::Right)),
        ("half-top", "Super+Ctrl+Up", Does::Move(Way::Up)),
        ("half-bottom", "Super+Ctrl+Down", Does::Move(Way::Down)),
        ("display-left", "Super+Shift+Left", Does::MoveToOutput(Way::Left)),
        ("display-right", "Super+Shift+Right", Does::MoveToOutput(Way::Right)),
        ("show-desktop", "Super+d", act("show-desktop")),
        ("fill-screen", "Super+F11", Does::Fullscreen),
        ("resize", "Alt+F8", Does::Resizing(Resize::Outwards)),
        ("window-menu", "Alt+space", act("window-menu")),
        ("tiling", "Super+y", Does::ToggleTiling),
    ]
}

fn workspaces() -> [Listed; 5] {
    [
        ("workspaces", "Super+w", act("workspaces")),
        ("workspace-before", "Super+Ctrl+Left", Does::PreviousWorkspace),
        ("workspace-after", "Super+Ctrl+Right", Does::NextWorkspace),
        ("window-before", "Super+Shift+Page_Up", Does::MoveToPreviousWorkspace),
        ("window-after", "Super+Shift+Page_Down", Does::MoveToNextWorkspace),
    ]
}

fn desktop() -> [Listed; 11] {
    [
        ("launcher", "Super", act("launcher")),
        ("run", "Alt+F2", act("run")),
        ("quick", "Super+s", act("quick")),
        ("clipboard", "Super+v", act("clipboard")),
        ("notifications", "Super+n", act("notifications")),
        ("next-layout", "Super+space", act("next-layout")),
        ("displays", "Super+p", run("bek-settings displays")),
        ("zoom-in", "Super+Alt+equal", Does::ZoomIn),
        ("zoom-out", "Super+Alt+minus", Does::ZoomOut),
        ("lock", "Super+l", run("bek-lock")),
        ("log-out", "Ctrl+Alt+Delete", act("power")),
    ]
}

fn pictures() -> [Listed; 3] {
    [
        ("screenshot-area", "Print", act("screenshot-area")),
        ("screenshot", "Shift+Print", act("screenshot")),
        ("screenshot-window", "Alt+Print", act("screenshot-window")),
    ]
}

fn programs() -> [Listed; 3] {
    [
        ("files", "Super+e", run("xdg-open .")),
        ("terminal", "Ctrl+Alt+t", run("xdg-terminal-exec")),
        ("settings", "Super+i", run("bek-settings")),
    ]
}

/// Other keys for the same, as other desktops have them, and what is not
/// shown to be changed: of windows, of workspaces, of the desktop.
fn others() -> impl Iterator<Item = (&'static str, Does)> {
    let windows = [
        ("Super+Tab", act("switch-next")),
        ("Super+Shift+Tab", act("switch-previous")),
        ("Alt+Shift+grave", act("switch-same-back")),
        ("Super+grave", act("switch-same")),
        ("Super+Shift+grave", act("switch-same-back")),
        ("Super+q", Does::Close),
        ("Alt+F10", Does::Maximize),
        ("Ctrl+Alt+d", act("show-desktop")),
        ("Super+Shift+Up", Does::MoveToOutput(Way::Up)),
        ("Super+Shift+Down", Does::MoveToOutput(Way::Down)),
        ("Super+Ctrl+Alt+Left", Does::Focus(Way::Left)),
        ("Super+Ctrl+Alt+Right", Does::Focus(Way::Right)),
        ("Super+Ctrl+Alt+Up", Does::Focus(Way::Up)),
        ("Super+Ctrl+Alt+Down", Does::Focus(Way::Down)),
        ("Super+g", Does::ToggleWindowFloating),
        ("Super+o", Does::ToggleOrientation),
    ];
    windows.into_iter().chain(other_workspaces()).chain(other_desktop())
}

fn other_workspaces() -> [(&'static str, Does); 16] {
    [
        ("Super+Page_Up", Does::PreviousWorkspace),
        ("Super+Page_Down", Does::NextWorkspace),
        ("Super+Home", Does::Workspace(1)),
        ("Super+End", Does::LastWorkspace),
        ("Ctrl+Alt+Left", Does::PreviousWorkspace),
        ("Ctrl+Alt+Right", Does::NextWorkspace),
        ("Super+Alt+Left", Does::PreviousWorkspace),
        ("Super+Alt+Right", Does::NextWorkspace),
        ("Super+Shift+Home", Does::MoveToWorkspace(1)),
        ("Super+Shift+End", Does::MoveToLastWorkspace),
        ("Super+Ctrl+Shift+Left", Does::MoveToPreviousWorkspace),
        ("Super+Ctrl+Shift+Right", Does::MoveToNextWorkspace),
        ("Ctrl+Alt+Shift+Left", Does::MoveToPreviousWorkspace),
        ("Ctrl+Alt+Shift+Right", Does::MoveToNextWorkspace),
        ("Super+Alt+Shift+Left", Does::MoveToPreviousWorkspace),
        ("Super+Alt+Shift+Right", Does::MoveToNextWorkspace),
    ]
}

fn other_desktop() -> [(&'static str, Does); 9] {
    [
        ("Super+a", act("launcher")),
        ("Super+m", act("notifications")),
        ("Super+Shift+space", act("previous-layout")),
        ("Super+equal", Does::ZoomIn),
        ("Super+minus", Does::ZoomOut),
        ("Super+Escape", run("bek-lock")),
        ("Super+Shift+Escape", act("power")),
        ("Super+Shift+s", act("screenshot-area")),
        ("Super+t", run("xdg-terminal-exec")),
    ]
}

/// The buttons a keyboard has for something.
fn buttons() -> Vec<(&'static str, Does)> {
    vec![
        ("XF86AudioRaiseVolume", act("volume-up")),
        ("XF86AudioLowerVolume", act("volume-down")),
        ("XF86AudioMute", act("mute")),
        ("XF86AudioMicMute", act("mute-microphone")),
        ("XF86MonBrightnessUp", act("brighter-screen")),
        ("XF86MonBrightnessDown", act("dimmer-screen")),
        ("XF86KbdBrightnessUp", act("brighter-keys")),
        ("XF86KbdBrightnessDown", act("dimmer-keys")),
        ("XF86AudioPlay", act("play-pause")),
        ("XF86AudioPause", act("play-pause")),
        ("XF86AudioStop", act("play-stop")),
        ("XF86AudioNext", act("play-next")),
        ("XF86AudioPrev", act("play-previous")),
        ("XF86AudioMedia", run("bek-run music")),
        ("XF86Calculator", run("bek-run calculator")),
        ("XF86WWW", act("browser")),
        ("XF86HomePage", act("browser")),
        ("XF86Mail", act("mail")),
        ("XF86Explorer", run("xdg-open .")),
        ("XF86Search", act("launcher")),
        ("XF86Tools", run("bek-settings")),
        ("XF86Display", run("bek-settings displays")),
        ("XF86TouchpadToggle", act("touchpad")),
        ("XF86WLAN", act("wifi")),
        ("XF86Bluetooth", act("bluetooth")),
        ("XF86ScreenSaver", run("bek-lock")),
        ("XF86Sleep", act("sleep")),
        ("XF86Suspend", act("sleep")),
        ("XF86PowerOff", act("power")),
    ]
}

/// What the numbers do: the programs of the panel by their places, begun
/// anew with Ctrl, and the workspaces with Alt, and with Shift for the window.
fn numbers() -> impl Iterator<Item = (Keys, Does)> {
    (1..=9).flat_map(|number: u8| {
        [
            (keys(&format!("Super+{number}")), act(&format!("program-{number}"))),
            (keys(&format!("Super+Ctrl+{number}")), act(&format!("new-window-{number}"))),
            (keys(&format!("Super+Alt+{number}")), Does::Workspace(number)),
            (keys(&format!("Super+Shift+{number}")), Does::MoveToWorkspace(number)),
        ]
    })
}

fn every() -> impl Iterator<Item = (Keys, Does)> {
    let own = all().into_iter().map(|shortcut| (shortcut.keys, shortcut.does));
    let others = others().chain(buttons());
    own.chain(others.map(|(written, does)| (keys(written), does))).chain(numbers())
}

/// All the desktop comes with, as its `defaults` file has them.
#[must_use]
pub fn defaults() -> Bound {
    every().collect()
}

/// The commands the person has keys for, by their keys.
#[must_use]
pub fn commands(custom: &Bound) -> Vec<(Keys, String)> {
    let command = |does: &Does| match does {
        Does::Spawn(all) => unquoted(all.strip_prefix(OWN)?.strip_prefix(SHELL)?),
        _ => None,
    };
    custom.iter().filter_map(|(keys, does)| Some((keys.clone(), command(does)?))).collect()
}

/// `command`, whatever a shell understands, run by `keys` from now on.
#[must_use]
pub fn with_command(mut custom: Bound, command: &str, keys: Keys) -> Bound {
    custom.insert(keys, run(&format!("{SHELL}{}", quoted(command))));
    custom
}

/// The person's shortcuts as the desktop comes with them again; their own
/// commands stay.
#[must_use]
pub fn back(custom: &Bound) -> Bound {
    let own = commands(custom).into_iter();
    own.fold(Bound::new(), |all, (keys, command)| with_command(all, &command, keys))
}

/// `words` as one word of the shell's.
fn quoted(words: &str) -> String {
    format!("'{}'", words.replace('\'', r"'\''"))
}

fn unquoted(word: &str) -> Option<String> {
    let inside = word.strip_prefix('\'')?.strip_suffix('\'')?;
    Some(inside.replace(r"'\''", "'"))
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
    fn no_keys_do_two_things() {
        let mut seen = Bound::new();
        for (keys, does) in every() {
            let before = seen.insert(keys.clone(), does.clone());
            assert_eq!(before, None, "{} does {does:?} too", keys.said());
        }
    }

    #[test]
    fn a_persons_command_is_kept_whatever_is_in_it_and_as_the_others_go_back() {
        let command = "echo 'salom' > ~/a.txt && kooha";
        let own = with_command(Bound::new(), command, keys("Super+Shift+r"));
        let does = &own[&keys("Super+Shift+r")];
        let whole = r"bek-session --own sh -c 'echo '\''salom'\'' > ~/a.txt && kooha'";
        assert_eq!(*does, Does::Spawn(whole.to_owned()));
        let shortcuts = all();
        let lock = shortcuts.iter().find(|it| it.name == "lock").unwrap();
        let own = changed(own, lock, keys("Super+x"));
        assert_eq!(commands(&own), [(keys("Super+Shift+r"), command.to_owned())]);
        assert_eq!(back(&own).len(), 1);
        assert_eq!(keys_of(lock, &back(&own)), Some(keys("Super+l")));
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
