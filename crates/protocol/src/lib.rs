//! What the desktop's programs know of each other: where each thing is kept
//! ([`folders`]), the person's preferences, one file for all of them
//! ([`Preferences`]), and the D-Bus interfaces between the shell and the
//! apps ([`bus`]).

pub mod bus;
pub mod entry;
pub mod folders;
mod kept;
mod preferences;

pub use kept::{KeepError, read, write};
pub use preferences::{Accent, Allowed, Corner, Dock, Lock, Panel, Preferences, Sense, Theme};
