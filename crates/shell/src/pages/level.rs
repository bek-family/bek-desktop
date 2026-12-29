//! How loud or how bright it is now, shown for a moment as a key changes it.

use bek_sdk::ui::{App, Node, icon, progress};

use super::STYLE;
use crate::sheet::{Desk, Face, desk};

pub const SIZE: (u32, u32) = (300, 84);

/// What changed: its icon, how much of it there is, and words in the place of
/// that, for what is on or off.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub icon: &'static str,
    pub percent: Option<u32>,
    pub words: String,
}

#[derive(Default)]
pub struct Level {
    pub desk: Desk,
    pub shown: Shown,
}

impl Face for Level {
    desk!();
}

impl App for Level {
    type Msg = ();

    fn view(&self) -> Node<()> {
        let Shown { icon: glyph, percent, words } = &self.shown;
        let how = percent.map(|percent| progress(percent as f32 / 100.0));
        let said = percent.map_or_else(|| words.clone(), |percent| percent.to_string());
        let card = Node::new("x-level")
            .attr("id", "level")
            .child(icon(glyph))
            .child_if(how)
            .child(Node::new("b").text(said));
        Node::new("x-popup").class("middle").child(card)
    }

    fn update(&mut self, (): ()) {}

    fn style() -> &'static str {
        STYLE
    }
}
