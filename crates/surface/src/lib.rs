//! A Bek page in a Wayland window, for every program of the desktop: the
//! compositor spoken to ([`Wayland`]), what a person does told as events, a
//! page kept on the window's buffer drawn only where it changed
//! ([`PageView`]), and pages of widgets for programs that draw their own
//! ([`Widgets`]).

mod buffers;
mod capture;
mod clip;
mod clipboard;
mod content;
mod copied;
mod event;
mod handlers;
mod heads;
mod idle;
mod inhibit;
mod input;
mod keys;
mod latin;
mod layouts;
pub mod look;
mod loops;
mod offers;
mod outputs;
mod pressing;
mod reader;
mod screens;
mod surfaces;
mod toplevels;
mod typing;
mod view;
mod wayland;
mod widgets;
pub mod words;
mod workspaces;

pub use capture::{Picture, Shot};
pub use clip::Clip;
pub use content::{Content, file_of, uri_of};
pub use event::{Button, Event, Key, Modifiers, SurfaceId, What};
pub use heads::{Head, Mode, Turned};
pub use loops::{Loop, Waker};
pub use outputs::Output;
pub use reader::{Act, Reader};
pub use smithay_client_toolkit::seat::keyboard::Keysym;
pub use surfaces::{Edges, Hold, LayerPlace, Level, WindowPlace};
pub use toplevels::{Stand, Toplevel, ToplevelId};
pub use view::{Answer, PageView, Parts, Shows};
pub use wayland::{Error, Wayland};
pub use widgets::{Fill, Widgets};
pub use workspaces::{Workspace, WorkspaceId};
