//! What is asked of the person before something goes on: their password, for
//! what only an administrator may; and what a Bluetooth device asks.

use bek_sdk::ui::{App, FieldKind, Node, Weight, button, field, icon};
use bek_surface::words::{t, t_with};
use bek_surface::{Key, Keysym};

use super::STYLE;
use crate::order::Order;
use crate::sheet::{Desk, Face, desk};

pub const SIZE: (u32, u32) = (440, 460);

/// What is asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Ask {
    #[default]
    Nothing,
    /// The password of `user`, for what the system says in `message`.
    Password { message: String, user: String },
    /// Whether a device shows this number too.
    Same(u32),
    /// This is typed on the device.
    Type(String),
}

#[derive(Default)]
pub struct Leave {
    pub desk: Desk,
    pub ask: Ask,
    pub word: String,
    /// The password is being checked; or was wrong.
    pub checks: bool,
    pub wrong: bool,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Word(String),
    Yes,
    No,
}

impl Leave {
    /// The password was not right: another is asked for.
    pub fn was_wrong(&mut self) {
        (self.checks, self.wrong) = (false, true);
        self.word.clear();
    }
}

impl Face for Leave {
    desk!();

    fn key(&mut self, key: &Key) -> bool {
        match key.symbol {
            Keysym::Return | Keysym::KP_Enter => self.update(Msg::Yes),
            Keysym::Escape => self.update(Msg::No),
            _ => return false,
        }
        true
    }
}

impl App for Leave {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        let card = Node::new("x-popcard").class("asks");
        let card = match &self.ask {
            Ask::Nothing => card,
            Ask::Password { message, user } => card
                .child(icon("shield_lock"))
                .child(Node::new("h2").text(t("asks-leave")))
                .child(Node::new("p").text(message.clone()))
                .child(self.password(user)),
            Ask::Same(number) => card
                .child(icon("bluetooth"))
                .child(Node::new("h2").text(t("same-number")))
                .child(Node::new("code").text(format!("{number:06}"))),
            Ask::Type(words) => card
                .child(icon("bluetooth"))
                .child(Node::new("h2").text(t("type-number")))
                .child(Node::new("code").text(words.clone())),
        };
        let yes = match self.ask {
            Ask::Password { .. } if self.checks => t("checking"),
            Ask::Password { .. } => t("allow"),
            _ => t("yes"),
        };
        let buttons = Node::new("x-hbox")
            .class("answers")
            .child(button(t("cancel"), Weight::Quiet, Msg::No))
            .child(button(yes, Weight::Filled, Msg::Yes));
        Node::new("x-popup").class("middle").child(card.child(buttons))
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Word(word) => (self.word, self.wrong) = (word, false),
            Msg::Yes => match self.ask {
                Ask::Password { .. } if self.checks || self.word.is_empty() => {}
                Ask::Password { .. } => {
                    self.checks = true;
                    let word = std::mem::take(&mut self.word);
                    self.desk.order(Order::Password(word));
                }
                _ => self.desk.order(Order::Same(true)),
            },
            Msg::No => self.desk.order(match self.ask {
                Ask::Password { .. } => Order::Refuse,
                _ => Order::Same(false),
            }),
        }
    }

    fn style() -> &'static str {
        STYLE
    }
}

impl Leave {
    fn password(&self, user: &str) -> Node<Msg> {
        let label = t_with("password-of", &[("user", user.into())]);
        let wrong = self.wrong.then(|| Node::new("small").class("wrong").text(t("wrong-password")));
        field(label, (&self.word, ""), FieldKind::Password, Msg::Word).focus().child_if(wrong)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_is_given_once_and_not_kept() {
        let ask = Ask::Password { message: String::new(), user: "ali".into() };
        let mut leave = Leave { ask, ..Leave::default() };
        leave.update(Msg::Yes);
        assert_eq!(leave.desk.orders, [], "nothing written yet");
        leave.update(Msg::Word("sir".into()));
        leave.update(Msg::Yes);
        leave.update(Msg::Yes);
        assert_eq!(leave.desk.orders, [Order::Password("sir".into())]);
        assert!(leave.word.is_empty() && leave.checks);
        leave.was_wrong();
        assert!(leave.wrong && !leave.checks);
    }
}
