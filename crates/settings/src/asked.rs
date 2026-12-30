//! What a person sets on a page, for the window to do.

use bek_protocol::{Accent, Corner, Dock, Sense};
use bek_services::bluetooth::Device;
use bek_services::cosmic::{Keyboard, Pointing};
use bek_services::network::Key;
use bek_services::shortcuts::Keys;
use bek_services::sound::Side;
use bek_surface::Head;

/// One of the person's preferences changed.
#[derive(Clone, Debug, PartialEq)]
pub enum Preference {
    Dark(bool),
    Accent(Accent),
    Text(u16),
    Motion(bool),
    /// None for Bek's own picture.
    OwnWallpaper,
    Language(String),
    Corner(Corner),
    Quiet(bool),
    Seconds(bool),
    Meters(bool),
    Dock(Dock),
    Clips(bool),
    LockAfter(u32),
    LockBeforeSleep(bool),
    SleepAfter(u32),
    Allow(String, Sense, bool),
}

/// Something asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Prefer(Preference),
    /// A picture for behind the windows, picked in the file dialog.
    PickWallpaper,
    Keyboard(Keyboard),
    /// The mouse's or the touchpad's, by its key.
    Pointing(&'static str, Pointing),
    Tiling(bool),
    /// The monitors set so, for the person to say within a while that they
    /// see them.
    Heads(Vec<Head>),
    KeepHeads(bool),
    Volume(Side, u32),
    Mute(Side),
    ChooseSound(Side, String),
    Light(u32),
    Wifi(bool),
    Look,
    Join(String, Key),
    Forget(String),
    Bluetooth(bool),
    JoinDevice(Device),
    LeaveDevice(Device),
    ForgetDevice(Device),
    Profile(String),
    /// The next keys pressed are the shortcut's of that name.
    Press(Option<&'static str>),
    ShortcutsBack,
    /// The person's command of these keys taken away.
    DropCommand(Keys),
    /// Which program opens a kind of files: the kind's name, the program.
    Opener(&'static str, String),
    /// What the person installed looked for; what would go with one of it, by
    /// its key; and it taken away.
    Installed,
    Weigh(String),
    Uninstall(String),
    Store,
    Install(String),
    Remove(String),
}
