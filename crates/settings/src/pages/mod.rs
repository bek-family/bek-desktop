//! The settings' pages, each a part of the desktop.

pub mod displays;
pub mod installed;
pub mod keyboard;
pub mod language;
pub mod look;
pub mod network;
pub mod notifications;
pub mod pointer;
pub mod power;
pub mod programs;
pub mod shortcuts;
pub mod sound;
pub mod store;

use bek_sdk::ui::{ListTile, Node, caption, chip, chips, section, switch};

use crate::asked::Asked;
use crate::settings::Msg;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Look,
    Displays,
    Keyboard,
    Pointer,
    Shortcuts,
    Sound,
    Network,
    Bluetooth,
    Power,
    Notifications,
    Programs,
    Language,
    /// What the person installed themselves.
    Installed,
    Store,
}

impl Page {
    pub const ALL: [Self; 14] = [
        Self::Look,
        Self::Displays,
        Self::Keyboard,
        Self::Pointer,
        Self::Shortcuts,
        Self::Sound,
        Self::Network,
        Self::Bluetooth,
        Self::Power,
        Self::Notifications,
        Self::Programs,
        Self::Language,
        Self::Installed,
        Self::Store,
    ];

    /// Its name on the command line, and its words' key.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Look => "look",
            Self::Displays => "displays",
            Self::Keyboard => "keyboard",
            Self::Pointer => "pointer",
            Self::Shortcuts => "shortcuts",
            Self::Sound => "sound",
            Self::Network => "network",
            Self::Bluetooth => "bluetooth",
            Self::Power => "power",
            Self::Notifications => "notifications",
            Self::Programs => "programs",
            Self::Language => "language",
            Self::Installed => "installed",
            Self::Store => "store",
        }
    }

    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.name() == name)
    }

    #[must_use]
    pub fn icon(self) -> &'static str {
        match self {
            Self::Look => "palette",
            Self::Displays => "devices",
            Self::Keyboard => "dialpad",
            Self::Pointer => "swipe_up",
            Self::Shortcuts => "bolt",
            Self::Sound => "volume_up",
            Self::Network => "wifi",
            Self::Bluetooth => "bluetooth",
            Self::Power => "battery_full",
            Self::Notifications => "notifications",
            Self::Programs => "apps",
            Self::Language => "language",
            Self::Installed => "widgets",
            Self::Store => "storefront",
        }
    }
}

fn ask(asked: Asked) -> Msg {
    Msg::Ask(asked)
}

/// A row with a switch at its end.
fn switched(title: String, about: String, on: bool, turned: fn(bool) -> Asked) -> Node<Msg> {
    let tile = ListTile::new(title).trailing(switch(on, move |on| ask(turned(on))));
    let tile = if about.is_empty() { tile } else { tile.subtitle(about) };
    tile.into()
}

/// Rows under their name.
fn group(name: String, rows: Vec<Node<Msg>>) -> Vec<Node<Msg>> {
    vec![caption(name), section(rows)]
}

/// One of a few, as chips under a name.
fn chosen<T: Copy + PartialEq>(
    name: String,
    all: &[(T, String)],
    now: T,
    chooses: impl Fn(T) -> Msg,
) -> Node<Msg> {
    let each = all.iter().map(|(one, title)| chip(title.clone(), *one == now, chooses(*one)));
    Node::new("x-choice").child(Node::new("b").text(name)).child(chips(each))
}
