//! What a person does to a window, and what the compositor says of it, as
//! the programs hear it.

use smithay_client_toolkit::seat::keyboard::Keysym;

use crate::{Clip, Content, Picture};

/// A window, a panel or a lock's screen of a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SurfaceId(pub(crate) u32);

/// Something that happened, and to which of the program's surfaces, when it
/// was to one.
#[derive(Clone, Debug)]
pub struct Event {
    pub surface: Option<SurfaceId>,
    pub what: What,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

/// The keys held while another is pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "each is held or not")]
pub struct Modifiers {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub logo: bool,
}

/// A key pressed, or held long enough to be pressed again.
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub symbol: Keysym,
    /// What it types in the layout in force.
    pub text: Option<String>,
    /// The letter it has on a Latin keyboard, whatever the layout: what a
    /// shortcut is named by.
    pub letter: Option<char>,
    pub held: Modifiers,
    pub repeated: bool,
}

#[derive(Clone, Debug)]
pub enum What {
    /// Its size, its scale or its standing is another; it is to be drawn.
    Changed,
    /// The compositor is ready for its next frame.
    Frame,
    /// The person closes the window.
    Close,
    /// The compositor took the surface away: its monitor is gone.
    Gone,
    /// It has the keyboard, or not any more.
    Keyboard(bool),
    Key(Key),
    KeyUp(Key),
    /// The modifiers held are others.
    Held(Modifiers),
    /// The pointer is at a place of the surface, in its own pixels.
    Pointer {
        at: (f32, f32),
    },
    PointerLeft,
    Press {
        button: Button,
        at: (f32, f32),
    },
    Release {
        button: Button,
        at: (f32, f32),
    },
    /// Scrolled by the wheel (`steps` of it) or by two fingers (`by`, in the
    /// surface's pixels); `ended` as the fingers are lifted.
    Scroll {
        at: (f32, f32),
        by: (f32, f32),
        steps: (f32, f32),
        ended: bool,
    },
    /// A finger on a touch screen, by its number.
    TouchDown {
        finger: i32,
        at: (f32, f32),
    },
    TouchMoved {
        finger: i32,
        at: (f32, f32),
    },
    TouchUp {
        finger: i32,
    },
    /// The touch was something of the compositor's.
    TouchTaken,
    /// What an input method writes: letters in the making, shown but not the
    /// field's yet; letters done; letters around the caret taken back.
    Composing(String),
    Typed(String),
    TakeBack {
        before: usize,
        after: usize,
    },
    /// Something dragged is over the surface; dropped there, `Dropped` brings
    /// it.
    DragOver {
        at: (f32, f32),
    },
    DragLeft,
    Dropped {
        at: (f32, f32),
        content: Content,
    },
    /// What the program began to drag was dropped somewhere, or nowhere.
    DragEnded,
    /// What was asked for by `paste` came.
    Pasted(Content),
    /// Any program copied something, or what was copied is gone with who did
    /// (`watch_copied`).
    Copied(Option<Clip>),
    /// Leave to put a window in front came (`ask_token`).
    Token(String),
    /// The monitors are others.
    Outputs,
    /// The windows open, or the workspaces, are others.
    Toplevels,
    /// A window is elsewhere, or as large as it was not.
    ToplevelMoved,
    Workspaces,
    /// Another of the keyboard's layouts types.
    Layout,
    /// Nobody was there for one of the whiles watched, or someone is back.
    Idle {
        which: usize,
        on: bool,
    },
    /// The picture asked for came, or could not be taken.
    Captured(Option<std::sync::Arc<Picture>>),
    /// The monitors are set otherwise; and whether what was asked for is.
    Heads,
    HeadsSet(bool),
    /// The screen is locked, and the lock's surfaces are shown.
    Locked,
    /// The compositor refused the lock, or ended it.
    LockEnded,
}
