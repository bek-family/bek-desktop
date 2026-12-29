//! Alt and Tab: the windows, the last used first; the one chosen comes to
//! the front as Alt is let go.

use bek_sdk::ui::{App, Node};
use bek_surface::{Key, Keysym, Modifiers};

use super::STYLE;
use crate::order::Order;
use crate::sheet::{Desk, Face, desk};

/// Its surface: wide enough for a row of windows, more go under it.
pub const SIZE: (u32, u32) = (860, 420);

#[derive(Default)]
pub struct Switcher {
    pub desk: Desk,
    chosen: usize,
}

impl Switcher {
    /// One step on, or back.
    pub fn step(&mut self, back: bool) {
        let count = self.desk.state.windows.len().max(1);
        self.chosen = (self.chosen + if back { count - 1 } else { 1 }) % count;
    }

    fn take(&mut self) {
        self.desk.order(Order::Close);
        if let Some(window) = self.desk.state.windows.get(self.chosen) {
            let id = window.id();
            self.desk.order(Order::Raise(id));
        }
    }
}

impl Face for Switcher {
    desk!();

    fn key(&mut self, key: &Key) -> bool {
        match key.symbol {
            Keysym::Tab | Keysym::Right | Keysym::Down => self.step(key.held.shift),
            Keysym::ISO_Left_Tab | Keysym::Left | Keysym::Up => self.step(true),
            Keysym::Return => self.take(),
            Keysym::Escape => self.desk.order(Order::Close),
            _ => return false,
        }
        true
    }

    fn held(&mut self, held: Modifiers) {
        if !held.alt && !held.logo && self.desk.orders.is_empty() {
            self.take();
        }
    }
}

impl App for Switcher {
    type Msg = usize;

    fn view(&self) -> Node<usize> {
        let state = &self.desk.state;
        let window = |(at, window): (usize, &bek_surface::Toplevel)| {
            let program = state.program_of(&window.app);
            Node::new("x-tilebox")
                .key(window.id.clone())
                .class_if("chosen", at == self.chosen)
                .attr("role", "button")
                .attr("aria-label", window.title.clone())
                .child(self.desk.art.picture(&program.icon, 56, "widgets"))
                .child(Node::new("span").text(window.title.clone()))
                .on_tap(at)
        };
        let windows = state.windows.iter().enumerate().map(window);
        let card = Node::new("x-popcard").child(Node::new("x-wrap").children(windows));
        Node::new("x-popup").class("switcher").child(card)
    }

    fn update(&mut self, chosen: usize) {
        self.chosen = chosen;
        self.take();
    }

    fn style() -> &'static str {
        STYLE
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::state::State;
    use bek_surface::Toplevel;

    #[test]
    fn the_window_before_is_taken_as_alt_is_let_go_and_once() {
        let window = |id: &str| Toplevel { id: id.to_owned(), ..Toplevel::default() };
        let windows = ["now", "before", "long-ago"].map(window).to_vec();
        let mut switcher = Switcher::default();
        switcher.desk.state = Rc::new(State { windows: windows.clone(), ..State::default() });
        switcher.step(false);
        switcher.held(Modifiers { alt: true, ..Modifiers::default() });
        assert_eq!(switcher.desk.orders, []);
        switcher.held(Modifiers::default());
        switcher.held(Modifiers::default());
        assert_eq!(switcher.desk.orders, [Order::Close, Order::Raise(windows[1].id())]);
        switcher.step(true);
        switcher.step(true);
        assert_eq!(switcher.chosen, 2, "round");
    }
}
