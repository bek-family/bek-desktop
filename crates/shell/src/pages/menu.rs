//! A menu over the panel: of a program there, of one in the tray, of the
//! ground behind the windows; and of a window, by the keyboard.

use bek_sdk::ui::{App, Node, icon};
use bek_services::tray::{Choice, Item};
use bek_surface::words::t;
use bek_surface::{Key, Keysym, Stand, Toplevel, ToplevelId};

use super::{STYLE, over};
use crate::order::{Menu as Of, Order};
use crate::sheet::{Desk, Face, desk};

pub const SIZE: (u32, u32) = (300, 560);

#[derive(Default)]
pub struct Menu {
    pub desk: Desk,
    pub of: Option<Of>,
    /// It goes down from where it opens, not up.
    pub hangs: bool,
    /// The tray program's own menu, once it is here; and how deep in it the
    /// person is.
    pub choices: Vec<Choice>,
    pub inside: Vec<i32>,
    /// The line of a window's the arrows are at.
    pub chosen: usize,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Nothing,
    Beside,
    Order(Order),
    Into(i32),
    Out,
}

impl Face for Menu {
    desk!();

    fn key(&mut self, key: &Key) -> bool {
        let Some(Of::Window(id)) = &self.of else {
            return false;
        };
        let acts = self.acts(id);
        let last = acts.len().max(1) - 1;
        match key.symbol {
            Keysym::Down => self.chosen = if self.chosen < last { self.chosen + 1 } else { 0 },
            Keysym::Up => self.chosen = self.chosen.checked_sub(1).unwrap_or(last),
            Keysym::Return | Keysym::KP_Enter => {
                if let Some((_, _, order)) = acts.into_iter().nth(self.chosen) {
                    self.update(Msg::Order(order));
                }
            }
            _ => return false,
        }
        true
    }
}

/// A line of a menu.
fn line(glyph: Option<&str>, words: impl Into<String>, message: Msg) -> Node<Msg> {
    Node::new("x-lineup")
        .attr("role", "button")
        .child_if(glyph.map(icon))
        .child(Node::new("span").text(words))
        .on_tap(message)
}

impl App for Menu {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        let lines = match &self.of {
            Some(Of::Program(id)) => self.program(id),
            Some(Of::Tray(item)) => self.tray(item),
            Some(Of::Ground) => ground(),
            Some(Of::Window(id)) => self.window(id),
            None => Vec::new(),
        };
        let class = if self.hangs { "menu top" } else { "menu" };
        over(class, Node::new("x-popcard").children(lines), (Msg::Beside, Msg::Nothing))
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Nothing => {}
            Msg::Beside => self.desk.order(Order::Close),
            Msg::Order(order) => {
                self.desk.order(Order::Close);
                self.desk.order(order);
            }
            Msg::Into(id) => self.inside.push(id),
            Msg::Out => _ = self.inside.pop(),
        }
    }

    fn back(&self) -> Option<Msg> {
        (!self.inside.is_empty()).then_some(Msg::Out)
    }

    fn style() -> &'static str {
        STYLE
    }
}

fn ground() -> Vec<Node<Msg>> {
    vec![
        line(Some("wallpaper"), t("change-wallpaper"), Msg::Order(Order::Settings("look"))),
        line(Some("devices"), t("displays"), Msg::Order(Order::Settings("displays"))),
        line(Some("settings"), t("settings"), Msg::Order(Order::Settings(""))),
    ]
}

impl Menu {
    /// What is done to the window: each its icon, its words' key, the order.
    fn acts(&self, id: &ToplevelId) -> Vec<(&'static str, &'static str, Order)> {
        let Some(window) = self.desk.state.windows.iter().find(|it| it.id() == *id) else {
            return Vec::new();
        };
        let stand = |stand: Stand| Order::Stand(id.clone(), stand);
        let large = if window.maximized {
            ("filter_none", "restore", stand(Stand::Maximized(false)))
        } else {
            ("crop_square", "maximize", stand(Stand::Maximized(true)))
        };
        let everywhere = if window.everywhere { "only-here" } else { "everywhere" };
        vec![
            ("remove", "minimize", stand(Stand::Minimized)),
            large,
            ("aspect_ratio", "fill-screen", stand(Stand::Fullscreen(!window.fullscreen))),
            ("push_pin", everywhere, stand(Stand::Everywhere(!window.everywhere))),
            ("close", "close-window", Order::CloseWindow(id.clone())),
        ]
    }

    fn window(&self, id: &ToplevelId) -> Vec<Node<Msg>> {
        let each = self.acts(id).into_iter().enumerate();
        let line = |(at, (glyph, words, order)): (usize, (&str, &str, Order))| {
            line(Some(glyph), t(words), Msg::Order(order)).class_if("on", at == self.chosen)
        };
        each.map(line).collect()
    }

    fn program(&self, id: &str) -> Vec<Node<Msg>> {
        let state = &self.desk.state;
        let of = state.on_panel().into_iter().find(|program| program.id == id);
        let windows = of.map(|program| program.windows).unwrap_or_default();
        let program = state.programs.iter().find(|program| program.id == id);
        let mut lines: Vec<Node<Msg>> = windows.iter().map(window).collect();
        if let Some(program) = program {
            let launch =
                |exec: Option<String>| Msg::Order(Order::Launch { program: id.to_owned(), exec });
            lines.push(line(Some("open_in_new"), t("open-new"), launch(None)));
            let actions = program.actions.iter();
            lines.extend(
                actions.map(|action| {
                    line(None, action.title.clone(), launch(Some(action.exec.clone())))
                }),
            );
            let kept = state.preferences.pinned.iter().any(|own| own == id);
            let pin = Order::Pin { program: id.to_owned(), on: !kept };
            let words = if kept { t("unpin") } else { t("pin") };
            lines.push(line(Some("push_pin"), words, Msg::Order(pin)));
        }
        lines
    }

    fn tray(&self, item: &Item) -> Vec<Node<Msg>> {
        let mut choices = &self.choices;
        for id in &self.inside {
            if let Some(choice) = choices.iter().find(|choice| choice.id == *id) {
                choices = &choice.inside;
            }
        }
        let back =
            (!self.inside.is_empty()).then(|| line(Some("chevron_left"), t("back"), Msg::Out));
        let each = choices.iter().map(|choice| {
            if choice.line {
                return Node::new("x-divider");
            }
            let glyph =
                choice.on.map(|on| if on { "check_circle" } else { "radio_button_unchecked" });
            let message = if !choice.inside.is_empty() {
                Msg::Into(choice.id)
            } else if choice.enabled {
                Msg::Order(Order::TrayChoice(item.clone(), choice.id))
            } else {
                Msg::Nothing
            };
            line(glyph, choice.title.clone(), message)
                .class_if("off", !choice.enabled)
                .child_if((!choice.inside.is_empty()).then(|| icon("chevron_right")))
        });
        back.into_iter().chain(each).collect()
    }
}

/// A window of the program's: brought to the front, or closed.
fn window(window: &Toplevel) -> Node<Msg> {
    let close = Node::new("x-round")
        .attr("role", "button")
        .attr("aria-label", t("close-window"))
        .child(icon("close"))
        .on_tap(Msg::Order(Order::CloseWindow(window.id())));
    line(None, window.title.clone(), Msg::Order(Order::Raise(window.id())))
        .key(window.id.clone())
        .class_if("on", window.active)
        .child(close)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::state::State;

    #[test]
    fn a_window_is_restored_by_the_arrows_and_enter() {
        let window = Toplevel { id: "1".into(), maximized: true, ..Toplevel::default() };
        let id = window.id();
        let mut menu = Menu { of: Some(Of::Window(id.clone())), ..Menu::default() };
        menu.desk.state = Rc::new(State { windows: vec![window], ..State::default() });
        let press = |symbol: Keysym| Key {
            symbol,
            text: None,
            letter: None,
            held: bek_surface::Modifiers::default(),
            repeated: false,
        };
        for symbol in [Keysym::Up, Keysym::Down, Keysym::Down, Keysym::Return] {
            assert!(menu.key(&press(symbol)));
        }
        let restored = Order::Stand(id, Stand::Maximized(false));
        assert_eq!(menu.desk.orders, [Order::Close, restored]);
    }

    #[test]
    fn a_trays_menu_is_gone_into_and_back_out_of() {
        let inner = Choice { id: 2, title: "Ichki".into(), enabled: true, ..Choice::default() };
        let outer =
            Choice { id: 1, title: "Tashqi".into(), inside: vec![inner], ..Choice::default() };
        let (of, choices) = (Some(Of::Tray(Item::default())), vec![outer]);
        let mut menu = Menu { of, choices, ..Menu::default() };
        assert_eq!(menu.tray(&Item::default()).len(), 1);
        menu.update(Msg::Into(1));
        assert_eq!(menu.tray(&Item::default()).len(), 2, "the way back, and what is inside");
        menu.update(menu.back().unwrap());
        assert!(menu.back().is_none());
    }
}
