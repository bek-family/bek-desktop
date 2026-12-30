//! The keys that do something wherever one is, and others in their place;
//! and the person's own commands, each by its keys.

use bek_sdk::ui::{FieldKind, ListTile, Node, Weight, button, field, icon};
use bek_services::shortcuts::{Bound, Group, Keys, Modifier, all, back, commands, keys_of};
use bek_surface::words::t;
use bek_surface::{Key, Keysym};

use super::{ask, group};
use crate::asked::Asked;
use crate::settings::{Msg, Settings, over};

/// The shortcut whose keys are waited for, when it is the command just
/// written: no name of the desktop's own.
pub const COMMAND: &str = "command";

impl Settings {
    pub fn shortcuts(&self) -> Vec<Node<Msg>> {
        let own = &self.state.shortcuts;
        let row = |shortcut: bek_services::shortcuts::Shortcut| {
            let keys = keys_of(&shortcut, own).map_or_else(|| t("no-keys"), |keys| keys.said());
            ListTile::new(t(&format!("does-{}", shortcut.name)))
                .trailing(Node::new("kbd").text(keys))
                .on_tap(ask(Asked::Press(Some(shortcut.name))))
                .into()
        };
        let changed = back(own) != *own;
        let back = changed.then(|| {
            button(t("shortcuts-back"), Weight::Quiet, ask(Asked::ShortcutsBack)).class("small")
        });
        let about = Node::new("p").class("about").text(t("shortcuts-about"));
        let shortcuts = all();
        let of = |of: Group| {
            let rows = shortcuts.iter().filter(|it| it.group == of).cloned().map(row);
            group(t(of.name()), rows.collect())
        };
        let mut page = vec![about];
        page.extend(own_commands(own));
        page.extend(Group::ALL.into_iter().flat_map(of));
        page.extend(back);
        page
    }

    /// The command written goes on to its keys, once there is one.
    pub fn command_done(&mut self) {
        if self.command.as_ref().is_some_and(|command| !command.trim().is_empty()) {
            self.pressing = Some(COMMAND);
            self.asked.push(Asked::Press(Some(COMMAND)));
        }
    }
}

/// The person's commands, and the way to one more.
fn own_commands(own: &Bound) -> Vec<Node<Msg>> {
    let row = |(keys, command): (Keys, String)| {
        let said = Node::new("kbd").text(keys.said());
        let gone = Node::new("x-act")
            .class("plain")
            .attr("role", "button")
            .attr("aria-label", t("remove"))
            .child(icon("delete"))
            .on_tap(ask(Asked::DropCommand(keys)));
        ListTile::new(command).trailing(Node::new("x-end").child(said).child(gone)).into()
    };
    let mut rows: Vec<Node<Msg>> = commands(own).into_iter().map(row).collect();
    let add = button(t("add-command"), Weight::Tonal, Msg::Command(Some(String::new())));
    rows.push(Node::new("x-choice").child(add.class("small")));
    group(t("own-commands"), rows)
}

/// A command asked for, before its keys.
pub fn asks_command(command: &str) -> Node<Msg> {
    let typed = |command| Msg::Command(Some(command));
    let field = field(t("command"), (command, "firefox --private-window"), FieldKind::Text, typed);
    let next = button(t("choose-keys"), Weight::Filled, Msg::CommandDone);
    let next = if command.trim().is_empty() { next.attr("disabled", "") } else { next };
    let acts = Node::new("x-hbox")
        .class("apply")
        .child(button(t("cancel"), Weight::Quiet, Msg::Command(None)))
        .child(next);
    let card = Node::new("x-card")
        .child(Node::new("h3").text(t("add-command")))
        .child(field.focus())
        .child(acts);
    over(card, Msg::Command(None))
}

/// The keys of the shortcut waited for.
pub fn asks_keys(name: &'static str) -> Node<Msg> {
    let card = Node::new("x-card")
        .class("keys")
        .child(icon("dialpad"))
        .child(Node::new("h2").text(t(&format!("does-{name}"))))
        .child(Node::new("p").text(t("press-keys")))
        .child(button(t("cancel"), Weight::Quiet, ask(Asked::Press(None))));
    over(card, ask(Asked::Press(None)))
}
/// The keys pressed as a shortcut has them; none for one that would take a
/// letter from who writes, and for a modifier not let go yet.
#[must_use]
pub fn pressed(key: &Key) -> Option<Keys> {
    let held = [
        (key.held.logo, Modifier::Super),
        (key.held.control, Modifier::Ctrl),
        (key.held.alt, Modifier::Alt),
        (key.held.shift, Modifier::Shift),
    ];
    let modifiers: Vec<Modifier> =
        held.into_iter().filter_map(|(on, modifier)| on.then_some(modifier)).collect();
    let name = match key.letter {
        Some(letter) => letter.to_lowercase().to_string(),
        None => key.symbol.name()?.trim_start_matches("XK_").to_owned(),
    };
    let modifies = matches!(
        key.symbol,
        Keysym::Shift_L
            | Keysym::Shift_R
            | Keysym::Control_L
            | Keysym::Control_R
            | Keysym::Alt_L
            | Keysym::Alt_R
            | Keysym::Super_L
            | Keysym::Super_R
            | Keysym::ISO_Level3_Shift
            | Keysym::Caps_Lock
    );
    let writes = key.text.as_ref().is_some_and(|text| !text.trim().is_empty());
    let alone = modifiers.iter().all(|modifier| *modifier == Modifier::Shift);
    let takes = modifies || (alone && writes);
    (!takes).then_some(Keys { modifiers, key: Some(name) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bek_services::shortcuts::keys;
    use bek_surface::Modifiers;

    fn press(symbol: Keysym, letter: Option<char>, held: Modifiers) -> Option<Keys> {
        let text = letter.map(String::from);
        pressed(&Key { symbol, text, letter, held, repeated: false })
    }

    #[test]
    fn a_command_is_written_before_its_keys_are_waited_for() {
        use bek_sdk::ui::App as _;
        let mut settings = Settings::default();
        settings.update(Msg::Command(Some("  ".into())));
        settings.update(Msg::CommandDone);
        assert_eq!((settings.pressing, settings.asked.len()), (None, 0), "nothing to run");
        settings.update(Msg::Command(Some("kooha".into())));
        settings.update(Msg::CommandDone);
        assert_eq!(settings.pressing, Some(COMMAND));
        settings.update(Msg::Ask(Asked::Press(None)));
        assert_eq!((settings.pressing, settings.command), (None, None), "given up");
    }

    #[test]
    fn keys_pressed_are_a_shortcut_unless_they_write() {
        let logo = Modifiers { logo: true, ..Modifiers::default() };
        assert_eq!(press(Keysym::q, Some('q'), logo), Some(keys("Super+q")));
        assert_eq!(press(Keysym::Left, None, logo), Some(keys("Super+Left")));
        assert_eq!(press(Keysym::F5, None, Modifiers::default()), Some(keys("F5")));
        assert_eq!(press(Keysym::q, Some('q'), Modifiers::default()), None);
        assert_eq!(press(Keysym::Super_L, None, logo), None);
    }
}
