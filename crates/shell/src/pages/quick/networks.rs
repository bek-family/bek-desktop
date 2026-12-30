//! The networks in the air, and one joined: at once, by its word, or by a
//! person's own name, as an office's is.

use bek_sdk::ui::{FieldKind, Node, Weight, button, field, icon};
use bek_services::network::{Guard, Key, Station};
use bek_surface::words::t;

use super::{Msg, Quick, titled, two};
use crate::order::Order;
use crate::pages::round;

/// A network about to be joined.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Joining {
    station: String,
    guard: Guard,
    pub name: String,
    pub word: String,
}

impl Joining {
    /// What it is joined by, once that is written.
    fn key(&self) -> Option<Key> {
        // A word is of eight letters or more, as the standard has it.
        match self.guard {
            Guard::Open => Some(Key::None),
            Guard::Word => (self.word.len() >= 8).then(|| Key::Word(self.word.clone())),
            Guard::Names => (!self.name.is_empty() && !self.word.is_empty())
                .then(|| Key::Names { name: self.name.clone(), word: self.word.clone() }),
        }
    }
}

fn strength(station: &Station) -> &'static str {
    match station.strength {
        0..=25 => "network_wifi_1_bar",
        26..=50 => "network_wifi_2_bar",
        51..=75 => "network_wifi_3_bar",
        _ => "signal_wifi_4_bar",
    }
}

impl Quick {
    pub(super) fn networks(&self) -> Vec<Node<Msg>> {
        let networks = &self.desk.state.networks;
        let mut parts = vec![titled(t("wifi"))];
        if let Some(joining) = &self.joining {
            let refused = self.desk.state.refused.as_ref() == Some(&joining.station);
            parts.push(joined_by(joining, refused));
        } else if networks.wifi_on {
            parts.push(Node::new("x-scroll").children(networks.stations.iter().map(station)));
        } else {
            parts.push(Node::new("p").class("empty").text(t("wifi-off")));
        }
        parts
    }

    pub(super) fn choose(&mut self, name: String) {
        let stations = &self.desk.state.networks.stations;
        let Some(station) = stations.iter().find(|station| station.name == name) else {
            return;
        };
        if station.joined || station.joins {
            return;
        }
        let known = station.known && self.desk.state.refused.as_ref() != Some(&name);
        if known || station.guard == Guard::Open {
            return self.desk.order(Order::Join(name, Key::None));
        }
        let guard = station.guard;
        self.joining = Some(Joining { station: name, guard, ..Joining::default() });
    }

    pub(super) fn join(&mut self) {
        let key = self.joining.as_ref().and_then(Joining::key);
        if let (Some(key), Some(joining)) = (key, self.joining.take_if(|it| it.key().is_some())) {
            self.desk.order(Order::Join(joining.station, key));
        }
    }
}

fn station(station: &Station) -> Node<Msg> {
    let about = match (station.joined, station.known, station.guard) {
        _ if station.joins => t("joins"),
        (true, _, _) => t("joined"),
        (_, true, _) => t("known"),
        (_, _, Guard::Open) => t("open-network"),
        (_, _, Guard::Names) => t("office-network"),
        _ => t("kept-network"),
    };
    let forget = || {
        let order = Order::ForgetNetwork(station.name.clone());
        round("delete", t("forget"), Msg::Order(order))
    };
    Node::new("x-lineup")
        .key(station.name.clone())
        .class_if("on", station.joined)
        .attr("role", "button")
        .child(icon(strength(station)))
        .child(two(station.name.clone(), about))
        .child_if((station.known || station.joined).then(forget))
        .on_tap(Msg::Choose(station.name.clone()))
}

/// What a network asks for before it is joined; `refused`, when what it was
/// given last was not right.
fn joined_by(joining: &Joining, refused: bool) -> Node<Msg> {
    let name = (joining.guard == Guard::Names)
        .then(|| field(t("user-name"), (&joining.name, ""), FieldKind::Text, Msg::Name).focus());
    let word = field(t("password"), (&joining.word, ""), FieldKind::Password, Msg::Word);
    let word = if name.is_none() { word.focus() } else { word };
    let join = button(t("join"), Weight::Filled, Msg::Join);
    let join = if joining.key().is_none() { join.attr("disabled", "") } else { join };
    Node::new("x-joining")
        .child(Node::new("b").text(joining.station.clone()))
        .child_if(refused.then(|| Node::new("p").class("wrong").text(t("wrong-word"))))
        .child_if(name)
        .child(word)
        .child(join)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use bek_sdk::ui::App as _;
    use bek_services::network::Networks;

    use super::*;
    use crate::state::State;

    fn quick(guard: Guard, known: bool) -> Quick {
        let station = Station { name: "Uy".into(), guard, known, ..Station::default() };
        let networks = Networks { stations: vec![station], wifi_on: true, ..Networks::default() };
        let mut quick = Quick::default();
        quick.desk.state = Rc::new(State { networks, ..State::default() });
        quick.update(Msg::Choose("Uy".into()));
        quick
    }

    #[test]
    fn a_network_joined_before_is_joined_without_its_word() {
        assert_eq!(quick(Guard::Word, true).desk.orders, [Order::Join("Uy".into(), Key::None)]);
    }

    #[test]
    fn one_whose_password_was_not_right_asks_for_it_again() {
        let mut quick = quick(Guard::Word, true);
        quick.desk.orders.clear();
        let state = State { refused: Some("Uy".into()), ..(*quick.desk.state).clone() };
        quick.desk.state = Rc::new(state);
        quick.update(Msg::Choose("Uy".into()));
        assert!(quick.joining.is_some() && quick.desk.orders.is_empty());
    }

    #[test]
    fn a_new_one_is_joined_once_its_word_is_long_enough() {
        let mut quick = quick(Guard::Word, false);
        quick.update(Msg::Word("qisqa".into()));
        quick.update(Msg::Join);
        assert_eq!(quick.desk.orders, []);
        quick.update(Msg::Word("yetarlicha".into()));
        quick.update(Msg::Join);
        assert_eq!(quick.desk.orders, [Order::Join("Uy".into(), Key::Word("yetarlicha".into()))]);
    }

    #[test]
    fn an_offices_asks_for_a_name_too() {
        let mut quick = quick(Guard::Names, false);
        quick.update(Msg::Word("sir".into()));
        quick.update(Msg::Join);
        assert_eq!(quick.desk.orders, []);
        quick.update(Msg::Name("ali".into()));
        quick.update(Msg::Join);
        let key = Key::Names { name: "ali".into(), word: "sir".into() };
        assert_eq!(quick.desk.orders, [Order::Join("Uy".into(), key)]);
    }
}
