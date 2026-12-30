//! The launcher: every program there is, looked for by a part of its name in
//! any of its languages, and begun by a click or by the keyboard; or a command
//! written and run.

use bek_sdk::ui::{App, Node, icon, search};
use bek_services::programs::{Program, found, is_there};
use bek_surface::words::{t, t_with};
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
    /// It is there for a command, not for a program.
    runs: bool,
    words: String,
    /// What is written is a command of the computer's.
    is_command: bool,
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
    Run,
    Power,
    Settings,
}

impl Launcher {
    /// The launcher as it is there for a command.
    pub fn for_command() -> Self {
        Self { runs: true, ..Self::default() }
    }

    fn found(&self) -> Vec<&Program> {
        if self.runs {
            return Vec::new();
        }
        found(&self.desk.state.programs, self.words.trim())
    }

    fn typed(&mut self, words: String) {
        let first = words.split_whitespace().next();
        self.is_command = first.is_some_and(is_there);
        (self.words, self.chosen, self.actions) = (words, 0, None);
    }

    /// The command written, run: in a terminal, to see what it says.
    fn run(&mut self, terminal: bool) {
        let command = self.words.trim().to_owned();
        if self.is_command {
            self.desk.order(Order::Close);
            self.desk.order(Order::Run { command, terminal });
        }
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
            Keysym::Return | Keysym::KP_Enter => match self.chosen() {
                Some(program) => self.begin(program, None),
                None => self.run(key.held.control),
            },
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
            self.command()
        } else {
            let each = programs.iter().enumerate();
            Node::new("x-grid").children(each.map(|(at, program)| self.program(at, program)))
        };
        let asks = t(if self.runs { "write-command" } else { "find-program" });
        let field = search((&self.words, &asks), Msg::Typed).focus();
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
            Msg::Typed(words) => self.typed(words),
            Msg::Run => self.run(false),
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
    /// What stands where no program is found: the command written, or that
    /// there is nothing.
    fn command(&self) -> Node<Msg> {
        if !self.is_command {
            let words = if self.runs { "command-about" } else { "nothing-found" };
            return Node::new("p").class("empty").text(t(words));
        }
        let named = [("command", self.words.trim().into())];
        let words = Node::new("x-text")
            .child(Node::new("b").text(t_with("run-command", &named)))
            .child(Node::new("small").text(t("command-about")));
        Node::new("x-lineup")
            .class("on")
            .attr("role", "button")
            .child(icon("code"))
            .child(words)
            .on_tap(Msg::Run)
    }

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
    fn a_command_is_run_where_no_program_is_found_and_by_ctrl_in_a_terminal() {
        let mut launcher = launcher();
        launcher.update(Msg::Typed("no-such-command -a".to_owned()));
        launcher.key(&press(Keysym::Return));
        assert_eq!(launcher.desk.orders, []);
        launcher.update(Msg::Typed("sh -c true".to_owned()));
        let mut seen = press(Keysym::Return);
        seen.held.control = true;
        launcher.key(&seen);
        let run = Order::Run { command: "sh -c true".to_owned(), terminal: true };
        assert_eq!(launcher.desk.orders, [Order::Close, run]);
        let mut asked = Launcher::for_command();
        asked.update(Msg::Typed("f".to_owned()));
        assert!(asked.found().is_empty(), "programs are not looked for");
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
