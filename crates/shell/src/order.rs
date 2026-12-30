//! What a person asks for on any page of the shell, for the shell to do.

use bek_protocol::bus::Act;
use bek_services::bluetooth::Device;
use bek_services::network::Key;
use bek_services::players::Turn;
use bek_services::power::End;
use bek_services::sound::Side;
use bek_services::tray::Item;
use bek_surface::{Stand, ToplevelId, WorkspaceId};

/// What opens over the windows, one at a time.
#[derive(Clone, Debug, PartialEq)]
pub enum Popup {
    Launcher,
    /// The same, for a command to be written.
    Run,
    Quick,
    /// The notifications, and the month.
    Centre,
    Power,
    Workspaces,
    /// What was copied.
    Clips,
    /// A menu, where the person clicked.
    Menu(Menu),
}

/// What a menu is of.
#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    /// A program on the panel, by its id: its windows and its actions.
    Program(String),
    /// A program of the tray.
    Tray(Item),
    /// The ground behind the windows.
    Ground,
    /// A window, by the keyboard.
    Window(ToplevelId),
}

/// Where something shared goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShareTo {
    /// A Bek app, by its name.
    App(String),
    Folder,
    Clipboard,
}

/// Something asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    Act(Act),
    /// What is over the windows opened, or closed when it is open.
    Toggle(Popup),
    Close,
    /// A program begun, by one of its actions' commands if there is one.
    Launch {
        program: String,
        exec: Option<String>,
    },
    /// A program of the panel clicked: begun, shown, or put away.
    Click(String),
    Raise(ToplevelId),
    CloseWindow(ToplevelId),
    /// A window made to stand so.
    Stand(ToplevelId, Stand),
    /// A command, as a shell has it; in a terminal, if it is to be seen.
    Run {
        command: String,
        terminal: bool,
    },
    GoTo(WorkspaceId),
    Pin {
        program: String,
        on: bool,
    },
    /// What was copied, by its number: pasted now; taken out; or kept for good.
    Paste(u64),
    DropClip(u64),
    PinClip(u64, bool),
    ClearClips,
    Volume(Side, u32),
    Mute(Side),
    ChooseSound(Side, String),
    Light(u32),
    Wifi(bool),
    LookForNetworks,
    Join(String, Key),
    ForgetNetwork(String),
    Bluetooth(bool),
    LookForDevices(bool),
    JoinDevice(Device),
    LeaveDevice(Device),
    Dark(bool),
    Quiet(bool),
    Profile(String),
    End(End),
    Turn(Turn),
    /// A notification's action pressed, by its name; or it put away.
    Press(u32, String),
    PutAway(u32),
    PutAllAway,
    Tray(Item),
    TrayChoice(Item, i32),
    Password(String),
    Refuse,
    Share(ShareTo),
    /// What rings answered, in the bus's words.
    Rang(&'static str),
    /// A part of the screen kept as a picture, in the page's pixels: left,
    /// top, width, height.
    Shoot((f32, f32), (f32, f32)),
    /// A device's question answered.
    Same(bool),
    /// The settings opened, at a page of theirs.
    Settings(&'static str),
}
