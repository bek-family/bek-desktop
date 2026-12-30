//! The D-Bus interfaces between the shell and the apps. The shell is
//! `dev.bek.Shell`; each app that runs is `dev.bek.app.<name>`'s
//! `dev.bek.App1`, and the `org.freedesktop.Application` of its own name
//! (`dev.bek.<name>`), as every program that opens once is.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const SHELL: &str = "dev.bek.Shell";
pub const SHELL_PATH: &str = "/dev/bek/Shell";

/// What the shell is asked to do: by a shortcut (`bek-shell do <name>`), by
/// the settings, by an app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Act {
    Launcher,
    SwitchNext,
    SwitchPrevious,
    /// The windows of the program in front alone.
    SwitchSame,
    SwitchSameBack,
    /// Every window put away, or those put away so brought back.
    ShowDesktop,
    Maximize,
    Restore,
    WindowMenu,
    Workspaces,
    /// A command written and run.
    Run,
    NextLayout,
    PreviousLayout,
    VolumeUp,
    VolumeDown,
    Mute,
    MuteMicrophone,
    BrighterScreen,
    DimmerScreen,
    BrighterKeys,
    DimmerKeys,
    PlayPause,
    PlayNext,
    PlayPrevious,
    PlayStop,
    Touchpad,
    Wifi,
    Bluetooth,
    Browser,
    Mail,
    Screenshot,
    ScreenshotWindow,
    ScreenshotArea,
    Power,
    Lock,
    LogOut,
    Sleep,
    Notifications,
    Quick,
    /// What was copied, to be pasted again.
    Clipboard,
    /// The program of the panel at that place, from 1 to 9, clicked; and
    /// begun anew, whether it is open or not.
    #[serde(skip)]
    Program(u8),
    #[serde(skip)]
    NewWindow(u8),
}

/// What the names of the acts that have a place begin with.
const PROGRAM: &str = "program-";
const NEW_WINDOW: &str = "new-window-";

impl Act {
    /// All but those of a program by its place.
    pub const ALL: [Self; 40] = [
        Self::Launcher,
        Self::SwitchNext,
        Self::SwitchPrevious,
        Self::SwitchSame,
        Self::SwitchSameBack,
        Self::ShowDesktop,
        Self::Maximize,
        Self::Restore,
        Self::WindowMenu,
        Self::Workspaces,
        Self::Run,
        Self::NextLayout,
        Self::PreviousLayout,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::Mute,
        Self::MuteMicrophone,
        Self::BrighterScreen,
        Self::DimmerScreen,
        Self::BrighterKeys,
        Self::DimmerKeys,
        Self::PlayPause,
        Self::PlayNext,
        Self::PlayPrevious,
        Self::PlayStop,
        Self::Touchpad,
        Self::Wifi,
        Self::Bluetooth,
        Self::Browser,
        Self::Mail,
        Self::Screenshot,
        Self::ScreenshotWindow,
        Self::ScreenshotArea,
        Self::Power,
        Self::Lock,
        Self::LogOut,
        Self::Sleep,
        Self::Notifications,
        Self::Quick,
        Self::Clipboard,
    ];

    /// Its name on the bus and on the command line: `volume-up`,
    /// `program-3`.
    #[must_use]
    pub fn name(self) -> String {
        if let Self::Program(place) = self {
            return format!("{PROGRAM}{place}");
        }
        if let Self::NewWindow(place) = self {
            return format!("{NEW_WINDOW}{place}");
        }
        let named = serde_json::to_value(self).ok();
        named.and_then(|name| name.as_str().map(str::to_owned)).unwrap_or_default()
    }

    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let placed = |begins: &str, act: fn(u8) -> Self| {
            let place = name.strip_prefix(begins)?.parse().ok()?;
            (1..=9).contains(&place).then(|| act(place))
        };
        let own = Self::ALL.into_iter().find(|act| act.name() == name);
        own.or_else(|| placed(PROGRAM, Self::Program))
            .or_else(|| placed(NEW_WINDOW, Self::NewWindow))
    }
}

/// What the shell or the settings tell everyone has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    Preferences,
    Contacts,
    Apps,
    Alarms,
}

impl Said {
    const ALL: [Self; 4] = [Self::Preferences, Self::Contacts, Self::Apps, Self::Alarms];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Preferences => "preferences",
            Self::Contacts => "contacts",
            Self::Apps => "apps",
            Self::Alarms => "alarms",
        }
    }

    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|said| said.name() == name)
    }
}

/// An alarm an app sets, or a moment it asks to be woken at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alarm {
    /// When, in milliseconds since 1970.
    pub at_millis: i64,
    pub label: String,
    pub detail: String,
    /// Its tone's name; empty for the usual one.
    pub tone: String,
    pub timer: bool,
    pub snooze_minutes: u8,
}

/// What an app shares, or is given: words, files, or both.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shared {
    pub words: Option<String>,
    /// Each file, and what it is called.
    pub files: Vec<(PathBuf, String)>,
}

impl Shared {
    #[must_use]
    pub fn files(files: impl IntoIterator<Item = PathBuf>) -> Self {
        let name = |path: &Path| {
            path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
        };
        let files = files.into_iter().map(|path| {
            let name = name(&path);
            (path, name)
        });
        Self { words: None, files: files.collect() }
    }
}

/// The shell, as the apps and the settings call it. Its richer arguments are
/// JSON of the types here.
#[zbus::proxy(
    interface = "dev.bek.Shell1",
    default_service = "dev.bek.Shell",
    default_path = "/dev/bek/Shell",
    gen_async = false,
    blocking_name = "ShellProxy"
)]
pub trait Shell {
    /// An [`Act`], by its name.
    fn act(&self, name: &str) -> zbus::Result<()>;
    /// What an app shares, for the person to say with whom.
    fn share(&self, app: &str, shared: &str) -> zbus::Result<()>;
    /// The app's alarm set (an [`Alarm`]), or taken away with "".
    fn set_alarm(&self, app: &str, alarm: &str) -> zbus::Result<()>;
    /// The app's alarm rung now, or its tone tried.
    fn ring(&self, app: &str, alarm: &str) -> zbus::Result<()>;
    fn try_tone(&self, name: &str) -> zbus::Result<()>;
    fn dismiss(&self, app: &str) -> zbus::Result<()>;
    /// When the app's alarm rings, and when a snoozed one rings again, in
    /// milliseconds since 1970; 0 for never.
    fn alarm_of(&self, app: &str) -> zbus::Result<(i64, i64)>;
    /// The app woken at a moment, whether it is open or not; 0 for no more.
    fn wake_at(&self, app: &str, at_millis: i64) -> zbus::Result<()>;
    /// Nothing shows or sounds until a moment; 0 for no more.
    fn hush(&self, until_millis: i64) -> zbus::Result<()>;
    /// The person's contacts, JSON; and one kept, or changed.
    fn contacts(&self) -> zbus::Result<String>;
    fn keep_contact(&self, contact: &str) -> zbus::Result<()>;
    fn remove_contact(&self, number: &str) -> zbus::Result<()>;
    /// A picture for behind the windows.
    fn set_wallpaper(&self, path: &str) -> zbus::Result<()>;
    /// Something changed, by its name ([`Said`]): told to everyone.
    fn say_changed(&self, what: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    fn changed(&self, what: &str) -> zbus::Result<()>;
}

/// An app that runs, as the shell calls it.
#[zbus::proxy(
    interface = "dev.bek.App1",
    default_path = "/dev/bek/App",
    gen_async = false,
    blocking_name = "AppProxy"
)]
pub trait App {
    /// Something shared with it ([`Shared`], JSON), and leave to come to
    /// the front.
    fn give(&self, shared: &str, token: &str) -> zbus::Result<()>;
    /// The moment it asked to be woken at has come.
    fn wake(&self) -> zbus::Result<()>;
    /// What was pressed as its alarm rang: `stop`, `again`, `minute-more`,
    /// `rest`.
    fn alarm_answered(&self, answer: &str) -> zbus::Result<()>;
    /// The next song, or the one before.
    fn skip(&self, next: bool) -> zbus::Result<()>;
}

/// Any program that opens once.
#[zbus::proxy(
    interface = "org.freedesktop.Application",
    gen_async = false,
    blocking_name = "ApplicationProxy"
)]
pub trait Application {
    fn activate(
        &self,
        platform: std::collections::HashMap<&str, zbus::zvariant::Value<'_>>,
    ) -> zbus::Result<()>;
    fn open(
        &self,
        uris: &[&str],
        platform: std::collections::HashMap<&str, zbus::zvariant::Value<'_>>,
    ) -> zbus::Result<()>;
    fn activate_action(
        &self,
        name: &str,
        parameter: &[zbus::zvariant::Value<'_>],
        platform: std::collections::HashMap<&str, zbus::zvariant::Value<'_>>,
    ) -> zbus::Result<()>;
}

pub const APP_PATH: &str = "/dev/bek/App";

/// The app's name on the bus and to the compositor, and its `.desktop`
/// file's: `dev.bek.notes`. A dash is no part of a name there.
#[must_use]
pub fn app_id(name: &str) -> String {
    format!("dev.bek.{}", name.replace('-', "_"))
}

/// The path of an application's object, by its name.
#[must_use]
pub fn application_path(id: &str) -> String {
    format!("/{}", id.replace('.', "/").replace('-', "_"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_act_is_found_by_its_name() {
        for act in Act::ALL {
            assert_eq!(Act::named(&act.name()), Some(act));
        }
        assert_eq!(Act::VolumeUp.name(), "volume-up");
        assert_eq!(Act::named(&Act::Program(3).name()), Some(Act::Program(3)));
        assert_eq!(Act::named("new-window-9"), Some(Act::NewWindow(9)));
        for none in ["volume", "program-0", "program-10", "new-window-"] {
            assert_eq!(Act::named(none), None, "{none}");
        }
    }

    #[test]
    fn an_app_is_named_as_the_bus_lets_names_be() {
        assert_eq!(app_id("todo-cs"), "dev.bek.todo_cs");
        assert_eq!(application_path(&app_id("notes")), "/dev/bek/notes");
    }
}
