//! What was copied, to be pasted again: chosen by a click, by the arrows and
//! Enter, or found by what it says.

use bek_sdk::ui::{App, Node, icon, search};
use bek_surface::words::t;
use bek_surface::{Key, Keysym};

use super::{STYLE, over, round};
use crate::clips::KeptClip;
use crate::order::Order;
use crate::sheet::{Desk, Face, desk};

pub const SIZE: (u32, u32) = (440, 600);
/// The most of its words a line shows.
const WORDS: usize = 240;

#[derive(Default)]
pub struct Past {
    pub desk: Desk,
    words: String,
    chosen: usize,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Nothing,
    Beside,
    Typed(String),
    Order(Order),
}

impl Past {
    fn found(&self) -> Vec<&KeptClip> {
        let words = self.words.trim().to_lowercase();
        let has = |kept: &&KeptClip| words.is_empty() || said(kept).to_lowercase().contains(&words);
        self.desk.state.clips.iter().filter(has).collect()
    }

    fn chosen(&self) -> Option<u64> {
        self.found().get(self.chosen).map(|kept| kept.id)
    }

    fn step(&mut self, by: isize) {
        let last = self.found().len().saturating_sub(1);
        self.chosen = self.chosen.saturating_add_signed(by).min(last);
    }
}

/// What it says: its words, or its files' names.
fn said(kept: &KeptClip) -> String {
    let files = kept.clip.files();
    if files.is_empty() {
        return kept.clip.text().unwrap_or_default();
    }
    let names = files.iter().filter_map(|file| file.file_name());
    names.map(|name| name.to_string_lossy()).collect::<Vec<_>>().join(", ")
}

impl Face for Past {
    desk!();

    fn told(&mut self) {
        self.step(0);
    }

    fn key(&mut self, key: &Key) -> bool {
        match key.symbol {
            Keysym::Down => self.step(1),
            Keysym::Up => self.step(-1),
            Keysym::Return | Keysym::KP_Enter => {
                self.desk.orders.extend(self.chosen().map(Order::Paste));
            }
            // In the words it takes a letter, until there are none.
            Keysym::Delete if self.words.is_empty() => {
                self.desk.orders.extend(self.chosen().map(Order::DropClip));
            }
            _ => return false,
        }
        true
    }
}

impl App for Past {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        let found = self.found();
        let list = if found.is_empty() {
            Node::new("p").class("empty").text(t("nothing-copied"))
        } else {
            let each = found.iter().enumerate();
            Node::new("x-past").children(each.map(|(at, kept)| self.line(at, kept)))
        };
        let clear = round("delete_sweep", t("clear"), Msg::Order(Order::ClearClips));
        let head = Node::new("x-hbox")
            .class("titled")
            .child(Node::new("h2").text(t("clipboard")))
            .child(clear);
        let field = search((&self.words, &t("find-copied")), Msg::Typed).focus();
        let card = Node::new("x-popcard")
            .child(head)
            .child(field)
            .child(Node::new("x-scroll").child(list));
        over("middle past", card, (Msg::Beside, Msg::Nothing))
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Nothing => {}
            Msg::Beside => self.desk.order(Order::Close),
            Msg::Typed(words) => (self.words, self.chosen) = (words, 0),
            Msg::Order(order) => self.desk.order(order),
        }
    }

    fn style() -> &'static str {
        STYLE
    }
}

impl Past {
    fn line(&self, at: usize, kept: &KeptClip) -> Node<Msg> {
        let id = kept.id;
        let picture = kept.picture.as_ref();
        let shown = picture.map(|(name, size)| self.desk.art.sized(name, *size, "image"));
        let shown = shown.unwrap_or_else(|| {
            let glyph = (!kept.clip.files().is_empty()).then(|| icon("insert_drive_file"));
            let words: String = said(kept).trim().chars().take(WORDS).collect();
            Node::new("x-hbox").child_if(glyph).child(Node::new("p").text(words))
        });
        let pin = if kept.pinned { "unpin-copied" } else { "pin-copied" };
        let pin = round("push_pin", t(pin), Msg::Order(Order::PinClip(id, !kept.pinned)))
            .class_if("on", kept.pinned);
        Node::new("x-clip")
            .key(id.to_string())
            .class_if("chosen", at == self.chosen)
            .attr("role", "button")
            .child(Node::new("x-text").child(shown))
            .child(pin)
            .child(round("delete", t("put-away"), Msg::Order(Order::DropClip(id))))
            .on_tap(Msg::Order(Order::Paste(id)))
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use bek_surface::Clip;

    use super::*;
    use crate::state::State;

    #[test]
    fn what_is_found_is_pasted_by_enter_and_dropped_by_delete() {
        let kept = |(id, words): (u64, &str)| KeptClip {
            id,
            clip: Arc::new(Clip::of(vec![("text/plain".to_owned(), words.into())])),
            pinned: false,
            picture: None,
        };
        let clips = [(3, "Salom"), (2, "https://bek.uz"), (1, "salomat")].map(kept).to_vec();
        let mut past = Past::default();
        past.desk.state = Rc::new(State { clips, ..State::default() });
        let press = |symbol: Keysym| Key {
            symbol,
            text: None,
            letter: None,
            held: bek_surface::Modifiers::default(),
            repeated: false,
        };
        past.key(&press(Keysym::Down));
        past.key(&press(Keysym::Delete));
        past.update(Msg::Typed("SALOM".to_owned()));
        past.key(&press(Keysym::Down));
        past.key(&press(Keysym::Return));
        assert_eq!(past.desk.orders, [Order::DropClip(2), Order::Paste(1)]);
        assert!(!past.key(&press(Keysym::Delete)), "the field's, in words");
    }
}
