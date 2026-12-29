//! Which program opens what.

use bek_sdk::ui::{Node, chip, chips};
use bek_services::openers::{KINDS, can_open, opener};
use bek_surface::words::t;

use super::ask;
use crate::asked::Asked;
use crate::settings::{Msg, Settings};

impl Settings {
    pub fn programs(&self) -> Vec<Node<Msg>> {
        let programs = &self.state.programs;
        let kind = |(name, kinds): (&'static str, &'static [&'static str])| {
            let first = kinds.first()?;
            let now = opener(programs, first).map(|program| program.id.as_str());
            let each = can_open(programs, first).map(|program| {
                let on = now == Some(program.id.as_str());
                chip(program.title.clone(), on, ask(Asked::Opener(name, program.id.clone())))
            });
            let each: Vec<Node<Msg>> = each.collect();
            let none = each.is_empty().then(|| Node::new("small").text(t("no-program")));
            let named = Node::new("b").text(t(&format!("opens-{name}")));
            Some(Node::new("x-choice").child(named).child(chips(each)).child_if(none))
        };
        let about = Node::new("p").class("about").text(t("programs-about"));
        vec![about, Node::new("x-card").children(KINDS.into_iter().filter_map(kind))]
    }
}
