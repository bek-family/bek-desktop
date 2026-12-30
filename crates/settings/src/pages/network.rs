//! The networks, and the Bluetooth devices.

use bek_sdk::ui::{FieldKind, ListTile, Node, Weight, button, field, icon, note, section};
use bek_services::bluetooth::Device;
use bek_services::network::{Guard, Key, Station};
use bek_surface::words::{t, t_with};

use super::{ask, group, switched};
use crate::asked::Asked;
use crate::settings::{Msg, Settings};

/// A network about to be joined.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Joining {
    station: String,
    guard: Guard,
    pub name: String,
    pub word: String,
}

impl Joining {
    fn key(&self) -> Option<Key> {
        match self.guard {
            Guard::Open => Some(Key::None),
            Guard::Word => (self.word.len() >= 8).then(|| Key::Word(self.word.clone())),
            Guard::Names => (!self.name.is_empty() && !self.word.is_empty())
                .then(|| Key::Names { name: self.name.clone(), word: self.word.clone() }),
        }
    }
}

fn small(words: String, asked: Asked) -> Node<Msg> {
    button(words, Weight::Quiet, ask(asked)).class("small")
}

impl Settings {
    pub fn network(&self) -> Vec<Node<Msg>> {
        let networks = &self.state.networks;
        let mut page = Vec::new();
        if networks.wired {
            page.push(note("devices", t("wired-on")));
        }
        if let Some(vpn) = &networks.vpn {
            page.push(note("shield_lock", t_with("vpn-on", &[("name", vpn.as_str().into())])));
        }
        if !networks.has_wifi {
            page.push(Node::new("p").class("none").text(t("no-wifi")));
            return page;
        }
        page.push(section([switched(t("wifi"), String::new(), networks.wifi_on, Asked::Wifi)]));
        if let Some(joining) = &self.joining {
            let refused = self.state.refused.as_ref() == Some(&joining.station);
            page.push(asks_word(joining, refused));
        }
        if networks.wifi_on {
            let rows = networks.stations.iter().map(station).collect();
            page.extend(group(t("networks"), rows));
        }
        page
    }

    pub fn choose(&mut self, name: String) {
        let Some(station) = self.state.networks.stations.iter().find(|it| it.name == name) else {
            return;
        };
        if station.joined || station.joins {
            return;
        }
        let known = station.known && self.state.refused.as_ref() != Some(&name);
        if known || station.guard == Guard::Open {
            return self.asked.push(Asked::Join(name, Key::None));
        }
        self.ask_word(name);
    }

    /// The network's password was not right: it is asked for again.
    pub fn refused(&mut self, name: String) {
        self.state.refused = Some(name.clone());
        if self.joining.is_none() {
            self.ask_word(name);
        }
    }

    fn ask_word(&mut self, name: String) {
        let station = self.state.networks.stations.iter().find(|station| station.name == name);
        if let Some(guard) = station.map(|station| station.guard) {
            self.joining = Some(Joining { station: name, guard, ..Joining::default() });
        }
    }

    pub fn join(&mut self) {
        if let Some(key) = self.joining.as_ref().and_then(Joining::key)
            && let Some(joining) = self.joining.take()
        {
            self.asked.push(Asked::Join(joining.station, key));
        }
    }

    pub fn bluetooth(&self) -> Vec<Node<Msg>> {
        let bluetooth = &self.state.bluetooth;
        if !bluetooth.there {
            return vec![Node::new("p").class("none").text(t("no-bluetooth"))];
        }
        let on = switched(t("bluetooth"), String::new(), bluetooth.on, Asked::Bluetooth);
        let mut page = vec![section([on])];
        if !bluetooth.on {
            return page;
        }
        let row = |device: &Device| {
            let about = match (device.joined, device.battery) {
                (true, Some(percent)) => format!("{} · {percent}%", t("joined")),
                (true, None) => t("joined"),
                _ if device.paired => t("known"),
                _ => t("new-device"),
            };
            let turned = if device.joined {
                small(t("leave"), Asked::LeaveDevice(device.clone()))
            } else {
                small(t("join"), Asked::JoinDevice(device.clone()))
            };
            let forget =
                device.paired.then(|| small(t("forget"), Asked::ForgetDevice(device.clone())));
            ListTile::new(device.name.clone())
                .subtitle(about)
                .trailing(Node::new("x-end").child(turned).child_if(forget))
                .into()
        };
        page.extend(group(t("devices"), bluetooth.devices.iter().map(row).collect()));
        page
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
    let forget = (station.known || station.joined)
        .then(|| small(t("forget"), Asked::Forget(station.name.clone())));
    ListTile::new(station.name.clone())
        .subtitle(about)
        .leading(icon(if station.strength > 60 { "wifi" } else { "network_wifi_2_bar" }))
        .trailing(Node::new("x-end").child_if(forget))
        .on_tap(Msg::Choose(station.name.clone()))
        .into()
}

/// What a network asks for before it is joined; `refused`, when what it was
/// given last was not right.
fn asks_word(joining: &Joining, refused: bool) -> Node<Msg> {
    let names = joining.guard == Guard::Names;
    let name = names
        .then(|| field(t("user-name"), (&joining.name, ""), FieldKind::Text, Msg::Name).focus());
    let word = field(t("password"), (&joining.word, ""), FieldKind::Password, Msg::Word);
    let word = if names { word } else { word.focus() };
    let join = button(t("join"), Weight::Filled, Msg::Join);
    let join = if joining.key().is_none() { join.attr("disabled", "") } else { join };
    Node::new("x-card")
        .child(Node::new("h3").text(joining.station.clone()))
        .child_if(refused.then(|| Node::new("p").class("wrong").text(t("wrong-word"))))
        .child_if(name)
        .child(word)
        .child(join)
}

#[cfg(test)]
mod tests {
    use bek_sdk::ui::App as _;

    use super::*;

    #[test]
    fn a_network_is_joined_by_what_it_asks_for() {
        let station = Station { name: "Ofis".into(), guard: Guard::Names, ..Station::default() };
        let mut settings = Settings::default();
        settings.state.networks.stations = vec![station];
        for message in [Msg::Choose("Ofis".into()), Msg::Word("sir".into()), Msg::Join] {
            settings.update(message);
        }
        assert_eq!(settings.asked, [], "no name yet");
        settings.update(Msg::Name("ali".into()));
        settings.update(Msg::Join);
        let key = Key::Names { name: "ali".into(), word: "sir".into() };
        assert_eq!(settings.asked, [Asked::Join("Ofis".into(), key)]);
    }

    #[test]
    fn a_network_whose_password_was_not_right_asks_for_it_again() {
        let known =
            Station { name: "Uy".into(), guard: Guard::Word, known: true, ..Station::default() };
        let mut settings = Settings::default();
        settings.state.networks.stations = vec![known];
        settings.update(Msg::Choose("Uy".into()));
        assert_eq!(settings.asked, [Asked::Join("Uy".into(), Key::None)]);
        settings.refused("Uy".into());
        assert!(settings.joining.take().is_some(), "at once");
        settings.update(Msg::Choose("Uy".into()));
        assert!(settings.joining.is_some() && settings.asked.len() == 1, "and as it is chosen");
    }
}
