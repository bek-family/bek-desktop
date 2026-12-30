//! Alt and Tab: the windows, the last used first, or those of one program;
//! the one chosen comes to the front as Alt is let go.

use bek_sdk::ui::{App, Node};
use bek_surface::{Key, Keysym, Modifiers, Toplevel};

use super::STYLE;
use crate::order::Order;
use crate::sheet::{Desk, Face, desk};

/// Its surface: wide enough for a row of windows, more go under it.
pub const SIZE: (u32, u32) = (860, 420);

#[derive(Default)]
pub struct Switcher {
    pub desk: Desk,
    /// The program whose windows alone these are, by its id.
    of: Option<String>,
    chosen: usize,
}

impl Switcher {
    /// Of the windows of the program `of` alone, or of all.
    pub fn among(of: Option<String>) -> Self {
        Self { of, ..Self::default() }
    }

    /// One step on, or back.
    pub fn step(&mut self, back: bool) {
        let count = self.windows().len().max(1);
        self.chosen = (self.chosen + if back { count - 1 } else { 1 }) % count;
    }

    fn windows(&self) -> Vec<&Toplevel> {
        let state = &self.desk.state;
        let is_of = |window: &&Toplevel| {
            self.of.as_ref().is_none_or(|of| state.program_of(&window.app).id == *of)
        };
        state.at_choice().into_iter().filter(is_of).collect()
    }

    fn take(&mut self) {
        let chosen = self.windows().get(self.chosen).map(|window| window.id());
        self.desk.order(Order::Close);
        if let Some(window) = chosen {
            self.desk.order(Order::Raise(window));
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
        let window = |(at, window): (usize, &Toplevel)| {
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
        let windows = self.windows().into_iter().enumerate().map(window);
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

    #[test]
    fn those_of_one_program_are_gone_through_alone() {
        let window = |(id, app): (&str, &str)| Toplevel {
            id: id.to_owned(),
            app: app.to_owned(),
            ..Toplevel::default()
        };
        let windows = [("1", "code"), ("2", "notes"), ("3", "code")].map(window).to_vec();
        let mut switcher = Switcher::among(Some("code".to_owned()));
        switcher.desk.state = Rc::new(State { windows: windows.clone(), ..State::default() });
        switcher.step(false);
        switcher.held(Modifiers::default());
        assert_eq!(switcher.desk.orders, [Order::Close, Order::Raise(windows[2].id())]);
    }
}
