//! The keyboard: its layouts, the keys that turn them, how a key repeats.

use bek_sdk::ui::{ListTile, Node, Weight, button, slider};
use bek_services::cosmic::Keyboard;
use bek_surface::words::t;

use super::{ask, chosen, group};
use crate::asked::Asked;
use crate::layouts::Known;
use crate::settings::{Msg, Settings, finder, over};

/// The keys layouts are turned by, beside the desktop's own shortcut: X11's
/// name of each, and its words' key.
const TURNS: [(&str, &str); 5] = [
    ("", "turn-shortcut"),
    ("grp:alt_shift_toggle", "turn-alt-shift"),
    ("grp:ctrl_shift_toggle", "turn-ctrl-shift"),
    ("grp:caps_toggle", "turn-caps"),
    ("grp:toggle", "turn-right-alt"),
];
/// The most a list of layouts shows at once.
const MOST: usize = 40;

/// Milliseconds before a key repeats, and times a second it does.
const DELAYS: (f32, f32) = (150.0, 1000.0);
const RATES: (f32, f32) = (5.0, 60.0);

/// What turns the layouts, of a keyboard's options.
fn turn_of(keyboard: &Keyboard) -> &str {
    let options = keyboard.options.as_deref().unwrap_or_default();
    options.split(',').find(|option| option.starts_with("grp:")).unwrap_or_default()
}

/// The keyboard with its layouts turned by `turn`; its other options stay.
fn turned(keyboard: &Keyboard, turn: &str) -> Keyboard {
    let options = keyboard.options.as_deref().unwrap_or_default().split(',');
    let others = options.filter(|option| !option.is_empty() && !option.starts_with("grp:"));
    let all: Vec<&str> = others.chain([turn].into_iter().filter(|turn| !turn.is_empty())).collect();
    let options = (!all.is_empty()).then(|| all.join(","));
    Keyboard { options, ..keyboard.clone() }
}

impl Settings {
    pub fn keyboard(&self) -> Vec<Node<Msg>> {
        let keyboard = &self.state.keyboard;
        let layouts = keyboard.layouts();
        let with = |layouts: &[(String, String)]| {
            let mut keyboard = keyboard.clone();
            keyboard.set_layouts(layouts);
            ask(Asked::Keyboard(keyboard))
        };
        let row = |(at, layout): (usize, &(String, String))| {
            let mut fewer = layouts.clone();
            fewer.remove(at);
            let mut first = layouts.clone();
            first.swap(at, at.saturating_sub(1));
            let small = |glyph: &str, name: String, message: Msg| {
                Node::new("x-act")
                    .class("plain")
                    .attr("role", "button")
                    .attr("aria-label", name)
                    .child(bek_sdk::ui::icon(glyph))
                    .on_tap(message)
            };
            let up = (at > 0).then(|| small("arrow_upward", t("up"), with(&first)));
            let gone = (layouts.len() > 1).then(|| small("delete", t("remove"), with(&fewer)));
            ListTile::new(self.title_of(layout))
                .trailing(Node::new("x-end").child_if(up).child_if(gone))
                .into()
        };
        let mut rows: Vec<Node<Msg>> = layouts.iter().enumerate().map(row).collect();
        let add = button(t("add-layout"), Weight::Tonal, Msg::Find(Some(String::new())));
        rows.push(Node::new("x-choice").child(add.class("small")));
        let mut page = group(t("layouts"), rows);
        let turns = TURNS.map(|(turn, name)| (turn, t(name)));
        let now = turn_of(keyboard);
        page.push(Node::new("x-card").child(chosen(t("turned-by"), &turns, now, |turn| {
            ask(Asked::Keyboard(turned(keyboard, turn)))
        })));
        page.extend(group(t("repeat"), self.repeats()));
        page
    }

    fn repeats(&self) -> Vec<Node<Msg>> {
        let keyboard = &self.state.keyboard;
        let row = |name: String, slider: Node<Msg>| {
            Node::new("x-slide").child(Node::new("span").text(name)).child(slider)
        };
        let own = keyboard.clone();
        let delay = slider(keyboard.repeat_delay as f32, DELAYS, move |to| {
            ask(Asked::Keyboard(Keyboard { repeat_delay: to.round() as u32, ..own.clone() }))
        });
        let own = keyboard.clone();
        let rate = slider(keyboard.repeat_rate as f32, RATES, move |to| {
            ask(Asked::Keyboard(Keyboard { repeat_rate: to.round() as u32, ..own.clone() }))
        });
        vec![row(t("repeat-delay"), delay), row(t("repeat-rate"), rate)]
    }

    fn title_of(&self, (code, variant): &(String, String)) -> String {
        let is = |known: &&Known| known.code == *code && known.variant == *variant;
        let title = self.state.layouts.iter().find(is).map(|known| known.title.clone());
        title.unwrap_or_else(|| format!("{code} {variant}").trim().to_owned())
    }

    /// Every layout, looked through by a part of its name.
    pub fn finds_layout(&self, words: &str) -> Node<Msg> {
        let small = words.to_lowercase();
        let own = self.state.keyboard.layouts();
        let fits = |known: &&Known| {
            let here =
                own.iter().any(|(code, variant)| *code == known.code && *variant == known.variant);
            !here && (known.title.to_lowercase().contains(&small) || known.code == small)
        };
        let row = |known: &Known| {
            let mut keyboard = self.state.keyboard.clone();
            let mut layouts = own.clone();
            layouts.push((known.code.clone(), known.variant.clone()));
            keyboard.set_layouts(&layouts);
            Node::new("x-lineup")
                .key(format!("{} {}", known.code, known.variant))
                .attr("role", "button")
                .child(Node::new("span").text(known.title.clone()))
                .on_tap(ask(Asked::Keyboard(keyboard)))
        };
        let found = self.state.layouts.iter().filter(fits).take(MOST).map(row);
        let card = Node::new("x-card")
            .class("finds")
            .child(Node::new("h2").text(t("add-layout")))
            .child(finder(words, &t("find-layout"), |words| Msg::Find(Some(words))))
            .child(Node::new("x-scroll").children(found));
        over(card, Msg::Find(None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_turns_the_layouts_leaves_the_other_options() {
        let keyboard =
            Keyboard { options: Some("caps:escape,grp:caps_toggle".into()), ..Keyboard::default() };
        assert_eq!(turn_of(&keyboard), "grp:caps_toggle");
        let other = turned(&keyboard, "grp:alt_shift_toggle");
        assert_eq!(other.options.as_deref(), Some("caps:escape,grp:alt_shift_toggle"));
        assert_eq!(turned(&other, "").options.as_deref(), Some("caps:escape"));
        assert_eq!(turned(&Keyboard::default(), "").options, None);
    }
}
