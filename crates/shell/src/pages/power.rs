//! The ways to end: locked, asleep, signed out, begun again, off.

use bek_protocol::bus::Act;
use bek_sdk::ui::{App, Node, icon};
use bek_services::power::End;
use bek_surface::words::t;

use super::{STYLE, over};
use crate::order::Order;
use crate::sheet::{Desk, Face, desk};

pub const SIZE: (u32, u32) = (720, 260);

#[derive(Default)]
pub struct Power {
    pub desk: Desk,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Nothing,
    Order(Order),
}

impl Face for Power {
    desk!();
}

impl App for Power {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        let ways = [
            ("lock", "lock", Order::Act(Act::Lock)),
            ("bedtime", "sleep", Order::End(End::Sleep)),
            ("open_in_new", "log-out", Order::Act(Act::LogOut)),
            ("restart_alt", "restart", Order::End(End::Restart)),
            ("power_settings_new", "turn-off", Order::End(End::Off)),
        ];
        let way = |(glyph, name, order): (&str, &str, Order)| {
            Node::new("x-tilebox")
                .class(name)
                .attr("role", "button")
                .child(Node::new("x-tile").child(icon(glyph)))
                .child(Node::new("span").text(t(name)))
                .on_tap(Msg::Order(order))
        };
        let card = Node::new("x-popcard").child(Node::new("x-ways").children(ways.map(way)));
        over("middle", card, (Msg::Order(Order::Close), Msg::Nothing))
    }

    fn update(&mut self, message: Msg) {
        if let Msg::Order(order) = message {
            self.desk.order(Order::Close);
            self.desk.order(order);
        }
    }

    fn style() -> &'static str {
        STYLE
    }
}
