//! The settings' page: the parts beside it, and the one chosen.

use std::collections::HashMap;

use bek_protocol::Preferences;
use bek_sdk::ui::{App, Node, icon, search, snackbar};
use bek_services::bluetooth::Bluetooth;
use bek_services::cosmic::{Keyboard, Pointing};
use bek_services::installed::Installed;
use bek_services::network::Networks;
use bek_services::power::Battery;
use bek_services::programs::Program;
use bek_services::shortcuts::Bound;
use bek_services::sound::Sound;
use bek_services::store::Offer;
use bek_surface::Head;
use bek_surface::words::t;

use crate::asked::Asked;
use crate::layouts::Known;
use crate::pages::Page;
use crate::pages::displays::asks_seen;
use crate::pages::installed::Leaving;
use crate::pages::network::Joining;
use crate::pages::shortcuts::{asks_command, asks_keys};

/// The computer and the desktop as they are set.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub preferences: Preferences,
    pub keyboard: Keyboard,
    pub mouse: Pointing,
    pub touchpad: Pointing,
    pub tiling: bool,
    pub heads: Vec<Head>,
    pub sound: Sound,
    pub light: Option<u32>,
    pub networks: Networks,
    /// The network whose password was last not right.
    pub refused: Option<String>,
    pub bluetooth: Bluetooth,
    pub battery: Option<Battery>,
    pub profile: Option<String>,
    pub shortcuts: Bound,
    pub programs: Vec<Program>,
    pub layouts: Vec<Known>,
    /// What the person installed themselves; none until it was looked for.
    /// And their icons, by their keys, as the page has them.
    pub installed: Option<Vec<Installed>>,
    pub pictures: HashMap<String, u32>,
    /// The store's apps; none until it has answered, and why it did not.
    pub offers: Option<Vec<Offer>>,
    pub store_failed: bool,
    /// The apps being installed or taken away.
    pub busy: Vec<String>,
}

/// The settings.
#[derive(Default)]
pub struct Settings {
    pub state: State,
    pub page: Page,
    pub asked: Vec<Asked>,
    /// The monitor whose settings show, and the monitors as the person
    /// would have them, until it is applied.
    pub monitor: usize,
    pub draft: Option<Vec<Head>>,
    /// How many seconds are left to say that the monitors are seen.
    pub trying: Option<u64>,
    pub joining: Option<Joining>,
    /// The layouts looked through, by these words.
    pub finding: Option<String>,
    /// The shortcut whose keys are waited for.
    pub pressing: Option<&'static str>,
    /// A command of the person's being written, for keys of its own.
    pub command: Option<String>,
    /// What was done, or could not be, for a while.
    pub said: Option<String>,
    /// The store's app to be taken away, asked about first.
    pub removing: Option<String>,
    /// And a program that is not the store's.
    pub leaving: Option<Leaving>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Nothing,
    Go(Page),
    Ask(Asked),
    Monitor(usize),
    Draft(Vec<Head>),
    Undo,
    Choose(String),
    Name(String),
    Word(String),
    Join,
    Find(Option<String>),
    Remove(Option<String>),
    Leave(Option<String>),
    Command(Option<String>),
    CommandDone,
}

impl App for Settings {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        let part = |page: Page| {
            Node::new("x-part")
                .class_if("on", page == self.page)
                .attr("role", "tab")
                .child(icon(page.icon()))
                .child(Node::new("span").text(t(page.name())))
                .on_tap(Msg::Go(page))
        };
        let beside = Node::new("x-beside")
            .child(Node::new("h1").text(t("settings")))
            .children(Page::ALL.map(part));
        let page = Node::new("x-main")
            .key(self.page.name())
            .child(Node::new("h2").text(t(self.page.name())))
            .children(self.shown());
        Node::new("x-settings")
            .child(beside)
            .child(page)
            .child_if(self.over())
            .child_if(self.said.as_ref().map(|said| snackbar(said.clone(), None::<(&str, Msg)>)))
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Nothing => {}
            Msg::Go(page) => self.go(page),
            Msg::Ask(Asked::Press(name)) => {
                self.pressing = name;
                if name.is_none() {
                    self.command = None;
                }
                self.asked.push(Asked::Press(name));
            }
            Msg::Ask(asked) => {
                (self.removing, self.finding, self.leaving) = (None, None, None);
                self.asked.push(asked);
            }
            Msg::Monitor(monitor) => self.monitor = monitor,
            Msg::Draft(heads) => self.draft = Some(heads),
            Msg::Undo => self.draft = None,
            Msg::Choose(name) => self.choose(name),
            Msg::Name(name) => {
                if let Some(joining) = &mut self.joining {
                    joining.name = name;
                }
            }
            Msg::Word(word) => {
                if let Some(joining) = &mut self.joining {
                    joining.word = word;
                }
            }
            Msg::Join => self.join(),
            Msg::Find(words) => self.finding = words,
            Msg::Remove(name) => self.removing = name,
            Msg::Leave(key) => self.leave(key),
            Msg::Command(command) => self.command = command,
            Msg::CommandDone => self.command_done(),
        }
    }

    fn back(&self) -> Option<Msg> {
        if self.pressing.is_some() {
            Some(Msg::Ask(Asked::Press(None)))
        } else if self.command.is_some() {
            Some(Msg::Command(None))
        } else if self.finding.is_some() {
            Some(Msg::Find(None))
        } else if self.removing.is_some() {
            Some(Msg::Remove(None))
        } else if self.leaving.is_some() {
            Some(Msg::Leave(None))
        } else {
            None
        }
    }

    fn style() -> &'static str {
        include_str!("../ui/settings.css")
    }
}

impl Settings {
    pub fn go(&mut self, page: Page) {
        self.page = page;
        (self.joining, self.finding, self.removing, self.draft) = (None, None, None, None);
        (self.command, self.leaving) = (None, None);
        match page {
            Page::Network => self.asked.push(Asked::Look),
            Page::Installed => self.asked.push(Asked::Installed),
            Page::Store if self.state.offers.is_none() => self.asked.push(Asked::Store),
            _ => {}
        }
    }

    /// The program of that key asked about, and what would go with it looked
    /// for.
    fn leave(&mut self, key: Option<String>) {
        self.asked.extend(key.clone().map(Asked::Weigh));
        self.leaving = key.map(|key| Leaving { key, with: None });
    }

    fn shown(&self) -> Vec<Node<Msg>> {
        match self.page {
            Page::Displays => self.displays(),
            Page::Look => self.look(),
            Page::Keyboard => self.keyboard(),
            Page::Pointer => self.pointer(),
            Page::Shortcuts => self.shortcuts(),
            Page::Sound => self.sound(),
            Page::Network => self.network(),
            Page::Bluetooth => self.bluetooth(),
            Page::Power => self.power(),
            Page::Notifications => self.notifications(),
            Page::Programs => self.programs(),
            Page::Language => self.language(),
            Page::Installed => self.installed(),
            Page::Store => self.store(),
        }
    }

    /// What is asked of the person over the page.
    fn over(&self) -> Option<Node<Msg>> {
        if let Some(seconds) = self.trying {
            return Some(asks_seen(seconds));
        }
        if let Some(name) = self.pressing {
            return Some(asks_keys(name));
        }
        if let Some(command) = &self.command {
            return Some(asks_command(command));
        }
        if let Some(name) = &self.removing {
            return Some(self.asks_removal(name));
        }
        if let Some(leaving) = &self.leaving {
            return self.asks_leaving(leaving);
        }
        self.finding.as_ref().map(|words| self.finds_layout(words))
    }
}

/// A card over the page, dimmed; a click beside it is `beside`.
pub fn over(card: Node<Msg>, beside: Msg) -> Node<Msg> {
    Node::new("x-dialog").child(card.on_tap(Msg::Nothing)).on_tap(beside)
}

/// A field that looks for something as it is written in.
pub fn finder(words: &str, placeholder: &str, typed: fn(String) -> Msg) -> Node<Msg> {
    search((words, placeholder), typed).focus()
}
