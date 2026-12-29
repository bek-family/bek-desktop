//! A Bek page in a Wayland window, for every program of the desktop: the
//! compositor spoken to ([`Wayland`]), what a person does told as events, a
//! page kept on the window's buffer drawn only where it changed
//! ([`PageView`]), and pages of widgets for programs that draw their own
//! ([`Widgets`]).

mod buffers;
mod clipboard;
mod content;
mod event;
mod handlers;
mod input;
mod keys;
mod latin;
pub mod look;
mod loops;
mod offers;
mod outputs;
mod surfaces;
mod toplevels;
mod typing;
mod view;
mod wayland;
mod widgets;
pub mod words;
mod workspaces;

pub use content::Content;
pub use event::{Button, Event, Key, Modifiers, SurfaceId, What};
pub use loops::{Loop, Waker};
pub use outputs::Output;
pub use smithay_client_toolkit::seat::keyboard::Keysym;
pub use surfaces::{Edges, Hold, LayerPlace, Level, WindowPlace};
pub use toplevels::{Toplevel, ToplevelId};
pub use view::{Answer, PageView, Parts, Shows};
pub use wayland::{Error, Wayland};
pub use widgets::{Fill, Widgets};
pub use workspaces::{Workspace, WorkspaceId};
