//! The centre: the notifications kept, quiet turned on and off, and the
//! month.

use bek_sdk::ui::{App, Node, Weight, button, switch};
use bek_surface::words::t;
use jiff::ToSpan as _;
use jiff::civil::Date;

use super::toasts::{none, notice};
use super::{STYLE, over, round};
use crate::order::Order;
use crate::sheet::{Desk, Face, desk};
use crate::state::{long_day, month_name};

pub const SIZE: (u32, u32) = (404, 780);

#[derive(Default)]
pub struct Centre {
    pub desk: Desk,
    /// How many months from this one the month shown is.
    turned: i32,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Nothing,
    Order(Order),
    Turn(i32),
}

impl Face for Centre {
    desk!();
}

impl App for Centre {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        let state = &self.desk.state;
        let kept = state.notices.iter().map(|kept| notice(kept, state, &self.desk.art, Msg::Order));
        let kept: Vec<Node<Msg>> = kept.collect();
        let empty = kept.is_empty();
        let list = if empty { vec![none()] } else { kept };
        let list = Node::new("x-scroll").children(list);
        let head = Node::new("x-hbox")
            .class("titled")
            .child(Node::new("h2").text(t("notifications")))
            .child_if((!empty).then(|| {
                button(t("clear"), Weight::Text, Msg::Order(Order::PutAllAway)).class("small")
            }));
        let quiet = Node::new("x-hbox")
            .class("quietly")
            .child(Node::new("span").text(t("quiet")))
            .child(switch(state.is_quiet(), |on| Msg::Order(Order::Quiet(on))));
        let card = Node::new("x-popcard")
            .child(head)
            .child(quiet)
            .child(list)
            .child(Node::new("x-divider"))
            .child(self.month());
        over(self.desk.state.corner(), card, (Msg::Order(Order::Close), Msg::Nothing))
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Nothing => {}
            Msg::Order(order) => self.desk.order(order),
            Msg::Turn(by) => self.turned += by,
        }
    }

    fn style() -> &'static str {
        STYLE
    }
}

impl Centre {
    fn month(&self) -> Node<Msg> {
        let today = self.desk.state.now.date();
        let shown = today.first_of_month().saturating_add(self.turned.months());
        let days = days_of(shown).into_iter().map(|day| {
            Node::new("x-day")
                .class_if("beside", day.month() != shown.month())
                .class_if("today", day == today)
                .class_if("weekend", day.weekday().to_monday_zero_offset() >= 5)
                .child(Node::new("b").text(day.day().to_string()))
        });
        let names = (1..=7).map(|day| Node::new("span").text(t(&format!("weekday-short-{day}"))));
        Node::new("x-calendar")
            .child(Node::new("small").text(long_day(today)))
            .child(
                Node::new("x-hbox")
                    .class("titled")
                    .child(Node::new("b").text(month_name(shown)))
                    .child(round("chevron_left", t("month-before"), Msg::Turn(-1)))
                    .child(round("chevron_right", t("month-after"), Msg::Turn(1))),
            )
            .child(Node::new("x-weekdays").children(names))
            .child(Node::new("x-days").children(days))
    }
}

/// The days of the weeks a month is in, from Monday.
fn days_of(first: Date) -> Vec<Date> {
    let back = i64::from(first.weekday().to_monday_zero_offset());
    let from = first.saturating_sub(back.days());
    let days = back + i64::from(first.days_in_month());
    let weeks = days.div_euclid(7) + i64::from(days % 7 != 0);
    (0..weeks * 7).map(|day| from.saturating_add(day.days())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_is_shown_in_whole_weeks_from_monday() {
        let days = days_of(Date::constant(2026, 12, 1));
        assert_eq!((days[0], days.len()), (Date::constant(2026, 11, 30), 35));
        let exact = days_of(Date::constant(2027, 2, 1));
        assert_eq!((exact[0], exact.len()), (Date::constant(2027, 2, 1), 28));
    }
}
