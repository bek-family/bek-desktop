//! The keys that do something wherever one is, and others in their place.

use bek_sdk::ui::{ListTile, Node, Weight, button, icon, section};
use bek_services::shortcuts::{Keys, Modifier, all, keys_of};
use bek_surface::words::t;
use bek_surface::{Key, Keysym};

use super::ask;
use crate::asked::Asked;
use crate::settings::{Msg, Settings, over};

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
        let back = (!own.is_empty()).then(|| {
            button(t("shortcuts-back"), Weight::Quiet, ask(Asked::ShortcutsBack)).class("small")
        });
        let about = Node::new("p").class("about").text(t("shortcuts-about"));
        let rows: Vec<Node<Msg>> = all().into_iter().map(row).collect();
        [about, section(rows)].into_iter().chain(back).collect()
    }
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
    fn keys_pressed_are_a_shortcut_unless_they_write() {
        let logo = Modifiers { logo: true, ..Modifiers::default() };
        assert_eq!(press(Keysym::q, Some('q'), logo), Some(keys("Super+q")));
        assert_eq!(press(Keysym::Left, None, logo), Some(keys("Super+Left")));
        assert_eq!(press(Keysym::F5, None, Modifiers::default()), Some(keys("F5")));
        assert_eq!(press(Keysym::q, Some('q'), Modifiers::default()), None);
        assert_eq!(press(Keysym::Super_L, None, logo), None);
    }
}
