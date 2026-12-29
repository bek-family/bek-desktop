//! An alarm that rings, over everything: whose it is, what it is for, and
//! the ways to answer it.

use bek_protocol::bus::Alarm;
use bek_sdk::ui::{App, Node, Weight, button, icon};
use bek_surface::Key;
use bek_surface::Keysym;
use bek_surface::words::{t, t_with};

use super::STYLE;
use crate::order::Order;
use crate::sheet::{Desk, Face, desk};

pub const SIZE: (u32, u32) = (420, 440);

#[derive(Default)]
pub struct Ring {
    pub desk: Desk,
    /// The app's title.
    pub app: String,
    pub alarm: Option<Alarm>,
}

impl Face for Ring {
    desk!();

    fn key(&mut self, key: &Key) -> bool {
        let stops = matches!(key.symbol, Keysym::Return | Keysym::Escape);
        if stops {
            self.desk.order(Order::Rang("stop"));
        }
        stops
    }
}

impl App for Ring {
    type Msg = &'static str;

    fn view(&self) -> Node<&'static str> {
        let Some(alarm) = &self.alarm else {
            return Node::new("x-popup");
        };
        let minutes = [("minutes", alarm.snooze_minutes.max(1).into())];
        let (glyph, more, answer) = if alarm.timer {
            ("timer", t("minute-more"), "minute-more")
        } else {
            ("alarm", t_with("snooze", &minutes), "again")
        };
        let label = if alarm.label.is_empty() { &self.app } else { &alarm.label };
        let detail = (!alarm.detail.is_empty()).then(|| Node::new("p").text(alarm.detail.clone()));
        let card = Node::new("x-popcard")
            .class("asks")
            .child(icon(glyph))
            .child(Node::new("h1").text(self.desk.state.clock()))
            .child(Node::new("h2").text(label.clone()))
            .child_if(detail)
            .child(
                Node::new("x-hbox")
                    .class("answers")
                    .child(button(more, Weight::Quiet, answer))
                    .child(button(t("stop"), Weight::Filled, "stop")),
            );
        Node::new("x-popup").class("middle").child(card)
    }

    fn update(&mut self, answer: &'static str) {
        self.desk.order(Order::Rang(answer));
    }

    fn style() -> &'static str {
        STYLE
    }
}
