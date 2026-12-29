//! The launcher: every program there is, looked for by a part of its name in
//! any of its languages, and begun by a click or by the keyboard.

use bek_sdk::ui::{App, Node, search};
use bek_services::programs::{Program, found};
use bek_surface::words::t;
use bek_surface::{Key, Keysym};

use super::{STYLE, over, round};
use crate::order::{Order, Popup};
use crate::sheet::{Desk, Face, desk};

/// Its surface, and how many programs stand side by side on it.
pub const SIZE: (u32, u32) = (720, 660);
const ACROSS: usize = 6;
const ICON: u32 = 48;

#[derive(Default)]
pub struct Launcher {
    pub desk: Desk,
    words: String,
    chosen: usize,
    /// The program whose actions are shown.
    actions: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Nothing,
    Beside,
    Typed(String),
    Begin(String),
    /// One of the program's actions, by its command.
    Act(String, String),
    Actions(String),
    Pin(String, bool),
    Power,
    Settings,
}

impl Launcher {
    fn found(&self) -> Vec<&Program> {
        found(&self.desk.state.programs, self.words.trim())
    }

    fn begin(&mut self, program: String, exec: Option<String>) {
        self.desk.order(Order::Close);
        self.desk.order(Order::Launch { program, exec });
    }

    fn step(&mut self, by: isize) {
        let last = self.found().len().saturating_sub(1);
        self.chosen = self.chosen.saturating_add_signed(by).min(last);
        self.actions = None;
    }

    fn chosen(&self) -> Option<String> {
        self.found().get(self.chosen).map(|program| program.id.clone())
    }
}

impl Face for Launcher {
    desk!();

    fn key(&mut self, key: &Key) -> bool {
        let across = ACROSS as isize;
        match key.symbol {
            Keysym::Down => self.step(across),
            Keysym::Up => self.step(-across),
            // In the words these move the caret, until there are none.
            Keysym::Right if self.words.is_empty() => self.step(1),
            Keysym::Left if self.words.is_empty() => self.step(-1),
            Keysym::Return | Keysym::KP_Enter => {
                if let Some(program) = self.chosen() {
                    self.begin(program, None);
                }
            }
            Keysym::Menu => self.actions = self.chosen(),
            _ => return false,
        }
        true
    }
}

impl App for Launcher {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        let programs = self.found();
        let grid = if programs.is_empty() {
            Node::new("p").class("empty").text(t("nothing-found"))
        } else {
            let each = programs.iter().enumerate();
            Node::new("x-grid").children(each.map(|(at, program)| self.program(at, program)))
        };
        let field = search((&self.words, &t("find-program")), Msg::Typed).focus();
        let head = Node::new("x-hbox")
            .class("head")
            .child(field)
            .child(round("settings", t("settings"), Msg::Settings))
            .child(round("power_settings_new", t("power"), Msg::Power));
        let card = Node::new("x-popcard")
            .child(head)
            .child(Node::new("x-scroll").child(grid))
            .child_if(self.acted(&programs));
        over("launcher", card, (Msg::Beside, Msg::Nothing))
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Nothing => self.actions = None,
            Msg::Beside => self.desk.order(Order::Close),
            Msg::Typed(words) => (self.words, self.chosen, self.actions) = (words, 0, None),
            Msg::Begin(program) => self.begin(program, None),
            Msg::Act(program, exec) => self.begin(program, Some(exec)),
            Msg::Actions(program) => self.actions = Some(program),
            Msg::Pin(program, on) => {
                self.actions = None;
                self.desk.order(Order::Pin { program, on });
            }
            Msg::Power => self.desk.order(Order::Toggle(Popup::Power)),
            Msg::Settings => self.desk.order(Order::Settings("")),
        }
    }

    fn style() -> &'static str {
        STYLE
    }
}

impl Launcher {
    fn program(&self, at: usize, program: &Program) -> Node<Msg> {
        let id = program.id.clone();
        Node::new("x-tilebox")
            .key(id.clone())
            .class_if("chosen", at == self.chosen)
            .attr("role", "button")
            .attr("aria-label", program.title.clone())
            .child(self.desk.art.picture(&program.icon, ICON, "widgets"))
            .child(Node::new("span").text(program.title.clone()))
            .on_tap(Msg::Begin(id.clone()))
            .on_hold(Msg::Actions(id))
    }

    /// What else the program whose actions are shown does, at the foot.
    fn acted(&self, programs: &[&Program]) -> Option<Node<Msg>> {
        let id = self.actions.as_ref()?;
        let program = programs.iter().find(|program| program.id == *id)?;
        let kept = self.desk.state.preferences.pinned.contains(id);
        let button = |words: String, message: Msg| {
            Node::new("button").class("quiet small").text(words).on_tap(message)
        };
        let own = program
            .actions
            .iter()
            .map(|action| button(action.title.clone(), Msg::Act(id.clone(), action.exec.clone())));
        let pin = if kept { t("unpin") } else { t("pin") };
        Some(
            Node::new("x-foot-acts")
                .child(Node::new("b").text(program.title.clone()))
                .children(own)
                .child(button(pin, Msg::Pin(id.clone(), !kept))),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::state::State;

    fn launcher() -> Launcher {
        let program = |title: &str| Program {
            id: title.to_lowercase(),
            title: title.to_owned(),
            ..Program::default()
        };
        let programs = Rc::new(["Fayllar", "Firefox", "Kalkulyator"].map(program).to_vec());
        let desk =
            Desk { state: Rc::new(State { programs, ..State::default() }), ..Desk::default() };
        Launcher { desk, ..Launcher::default() }
    }

    fn press(symbol: Keysym) -> Key {
        let (text, letter, held) = (None, None, bek_surface::Modifiers::default());
        Key { symbol, text, letter, held, repeated: false }
    }

    #[test]
    fn what_is_found_first_is_begun_by_enter() {
        let mut launcher = launcher();
        launcher.update(Msg::Typed("f".to_owned()));
        assert!(launcher.key(&press(Keysym::Return)));
        let begun = Order::Launch { program: "fayllar".to_owned(), exec: None };
        assert_eq!(launcher.desk.orders, [Order::Close, begun]);
    }

    #[test]
    fn arrows_choose_and_stay_among_what_is_found() {
        let mut launcher = launcher();
        launcher.key(&press(Keysym::Right));
        launcher.key(&press(Keysym::Down));
        assert_eq!(launcher.chosen(), Some("kalkulyator".to_owned()));
        launcher.key(&press(Keysym::Up));
        assert_eq!(launcher.chosen(), Some("fayllar".to_owned()));
        launcher.update(Msg::Typed("kal".to_owned()));
        assert!(!launcher.key(&press(Keysym::Left)), "the caret's, in words");
    }
}
