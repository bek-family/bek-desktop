//! The quick settings: the networks, Bluetooth, sound, light, battery and
//! theme at hand, and the ways to end.

mod networks;
mod sounds;

use bek_sdk::ui::{App, Node, icon, slider};
use bek_services::bluetooth::Device;
use bek_services::power::Battery;
use bek_services::sound::Side;
use bek_surface::words::{t, t_with};

use self::networks::Joining;
use super::panel::{battery_icon, network_icon, sound_icon};
use super::{STYLE, over, round};
use crate::order::{Order, Popup};
use crate::sheet::{Desk, Face, desk};

pub const SIZE: (u32, u32) = (404, 660);

/// Which of its pages shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    All,
    Networks,
    Devices,
    Sounds,
}

#[derive(Default)]
pub struct Quick {
    pub desk: Desk,
    page: Page,
    joining: Option<Joining>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Nothing,
    Beside,
    Show(Page),
    Order(Order),
    /// A network chosen: joined at once if its word is known.
    Choose(String),
    Name(String),
    Word(String),
    Join,
    Leave,
}

impl Face for Quick {
    desk!();

    fn key(&mut self, key: &bek_surface::Key) -> bool {
        let enters = key.symbol == bek_surface::Keysym::Return && self.joining.is_some();
        if enters {
            self.join();
        }
        enters
    }
}

impl App for Quick {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        let card = Node::new("x-popcard");
        let card = match self.page {
            Page::All => card.children(self.all()),
            Page::Networks => card.children(self.networks()),
            Page::Devices => card.children(self.devices()),
            Page::Sounds => card.children(self.sounds()),
        };
        over(self.desk.state.corner(), card, (Msg::Beside, Msg::Nothing))
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Nothing => {}
            Msg::Beside => self.desk.order(Order::Close),
            Msg::Show(page) => self.show(page),
            Msg::Order(order) => self.desk.order(order),
            Msg::Choose(name) => self.choose(name),
            Msg::Name(name) => {
                if let Some(joining) = &mut self.joining {
                    joining.name = name;
                }
            }
            Msg::Word(word) => {
                if let Some(joining) = &mut self.joining {
                    joining.word = word;
                }
            }
            Msg::Join => self.join(),
            Msg::Leave => self.joining = None,
        }
    }

    fn back(&self) -> Option<Msg> {
        if self.joining.is_some() {
            return Some(Msg::Leave);
        }
        (self.page != Page::All).then_some(Msg::Show(Page::All))
    }

    fn style() -> &'static str {
        STYLE
    }
}

/// A page's title, with the way back to all.
fn titled(words: String) -> Node<Msg> {
    Node::new("x-hbox")
        .class("titled")
        .child(round("chevron_left", t("back"), Msg::Show(Page::All)))
        .child(Node::new("h2").text(words))
}

/// A switch among the others: its icon, its name, how it is; a click turns
/// it, and its end opens its page.
fn toggle(
    (glyph, name, about): (&str, String, String),
    (on, turned): (bool, Order),
    page: Option<Page>,
) -> Node<Msg> {
    let opens = page.map(|page| round("chevron_right", name.clone(), Msg::Show(page)));
    let words = Node::new("x-text")
        .child(Node::new("b").text(name.clone()))
        .child(Node::new("small").text(about));
    Node::new("x-toggle")
        .class_if("on", on)
        .attr("role", "switch")
        .attr("aria-checked", on.to_string())
        .attr("aria-label", name)
        .child(icon(glyph))
        .child(words)
        .child_if(opens)
        .on_tap(Msg::Order(turned))
}

impl Quick {
    fn show(&mut self, page: Page) {
        match (self.page, page) {
            (_, Page::Networks) => self.desk.order(Order::LookForNetworks),
            (_, Page::Devices) => self.desk.order(Order::LookForDevices(true)),
            (Page::Devices, _) => self.desk.order(Order::LookForDevices(false)),
            _ => {}
        }
        (self.page, self.joining) = (page, None);
    }

    fn all(&self) -> Vec<Node<Msg>> {
        let mut parts = vec![self.head(), self.toggles()];
        parts.extend(self.sliders());
        parts.extend(self.playing());
        parts
    }

    fn head(&self) -> Node<Msg> {
        let battery = self.desk.state.battery;
        let said = battery.map(|battery| {
            Node::new("x-hbox")
                .class("battery")
                .child(icon(battery_icon(battery)))
                .child(Node::new("span").text(battery_words(battery)))
        });
        Node::new("x-hbox")
            .class("head")
            .child_if(said)
            .child(Node::new("x-spacer"))
            .child(round("settings", t("settings"), Msg::Order(Order::Settings(""))))
            .child(round("power_settings_new", t("power"), Msg::Order(Order::Toggle(Popup::Power))))
    }

    fn toggles(&self) -> Node<Msg> {
        let state = &self.desk.state;
        let (networks, bluetooth) = (&state.networks, &state.bluetooth);
        let on = |on: bool| if on { t("on") } else { t("off") };
        let joined = networks.joined().map(|station| station.name.clone());
        let wired = networks.wired.then(|| t("wired"));
        let network = joined.or(wired).unwrap_or_else(|| on(networks.wifi_on));
        let device = bluetooth.devices.iter().find(|device| device.joined);
        let device = device.map_or_else(|| on(bluetooth.on), |device| device.name.clone());
        let (dark, quiet) = (state.preferences.is_dark(), state.is_quiet());
        let wifi = networks.has_wifi.then(|| {
            let turned = Order::Wifi(!networks.wifi_on);
            let words = (network_icon(networks), t("wifi"), network);
            toggle(words, (networks.wifi_on, turned), Some(Page::Networks))
        });
        let teeth = bluetooth.there.then(|| {
            let turned = Order::Bluetooth(!bluetooth.on);
            toggle(
                ("bluetooth", t("bluetooth"), device),
                (bluetooth.on, turned),
                Some(Page::Devices),
            )
        });
        let sparing = state.profile.as_deref() == Some("power-saver");
        let saver = state.profile.is_some().then(|| {
            let to = if sparing { "balanced" } else { "power-saver" };
            let words = ("battery_saver", t("power-saver"), on(sparing));
            toggle(words, (sparing, Order::Profile(to.to_owned())), None)
        });
        let theme = toggle(("dark_mode", t("dark"), on(dark)), (dark, Order::Dark(!dark)), None);
        let words = ("do_not_disturb_on", t("quiet"), on(quiet));
        let still = toggle(words, (quiet, Order::Quiet(!quiet)), None);
        let all = [wifi, teeth, Some(theme), Some(still), saver];
        Node::new("x-toggles").children(all.into_iter().flatten())
    }

    fn sliders(&self) -> Vec<Node<Msg>> {
        let state = &self.desk.state;
        let row = |glyph: Node<Msg>, percent: u32, order: fn(u32) -> Order| {
            Node::new("x-hbox").class("sliding").child(glyph).child(slider(
                percent as f32,
                (0.0, 100.0),
                move |to| Msg::Order(order(to.round() as u32)),
            ))
        };
        let output = state.sound.of(Side::Output);
        let sound = output.map(|output| {
            let mute = Msg::Order(Order::Mute(Side::Output));
            let glyph = round(sound_icon(Some(output)), t("mute"), mute);
            let percent = if output.muted { 0 } else { output.percent };
            row(glyph, percent, |to| Order::Volume(Side::Output, to)).child(round(
                "chevron_right",
                t("sound"),
                Msg::Show(Page::Sounds),
            ))
        });
        let light = state.light.map(|light| {
            row(Node::new("x-round").child(icon("brightness_high")), light, Order::Light)
        });
        sound.into_iter().chain(light).collect()
    }

    fn devices(&self) -> Vec<Node<Msg>> {
        let bluetooth = &self.desk.state.bluetooth;
        let mut parts = vec![titled(t("bluetooth"))];
        if !bluetooth.on {
            parts.push(Node::new("p").class("empty").text(t("bluetooth-off")));
            return parts;
        }
        let device = |device: &Device| {
            let about = match (device.joined, device.battery) {
                (true, Some(percent)) => format!("{} · {percent}%", t("joined")),
                (true, None) => t("joined"),
                _ if device.paired => t("known"),
                _ => t("new-device"),
            };
            let order = if device.joined {
                Order::LeaveDevice(device.clone())
            } else {
                Order::JoinDevice(device.clone())
            };
            Node::new("x-lineup")
                .key(device.path.clone())
                .class_if("on", device.joined)
                .attr("role", "button")
                .child(icon(device_icon(&device.kind)))
                .child(two(device.name.clone(), about))
                .on_tap(Msg::Order(order))
        };
        parts.push(Node::new("x-scroll").children(bluetooth.devices.iter().map(device)));
        if bluetooth.looks {
            parts.push(Node::new("p").class("empty").text(t("looking")));
        }
        parts
    }
}

/// A name over what is said of it.
fn two(name: String, about: String) -> Node<Msg> {
    Node::new("x-text").child(Node::new("b").text(name)).child(Node::new("small").text(about))
}

fn device_icon(kind: &str) -> &'static str {
    match kind {
        "audio-headset" | "audio-headphones" => "headphones",
        "phone" => "smartphone",
        "input-gaming" => "sports_esports",
        "audio-card" => "volume_up",
        kind if kind.starts_with("input") => "devices",
        _ => "bluetooth",
    }
}

/// The battery in words: `84 % · 3 h 20 min left`.
fn battery_words(battery: Battery) -> String {
    let Battery { percent, charging, minutes } = battery;
    if minutes == 0 {
        return format!("{percent}%");
    }
    let (hours, rest) = (minutes / 60, minutes % 60);
    let key = if charging { "battery-full-in" } else { "battery-left" };
    let long = t_with("hours-minutes", &[("hours", hours.into()), ("minutes", rest.into())]);
    format!("{percent}% · {}", t_with(key, &[("long", long.into())]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_are_looked_for_only_while_their_page_shows() {
        let mut quick = Quick::default();
        quick.update(Msg::Show(Page::Devices));
        quick.update(quick.back().unwrap());
        let orders = [Order::LookForDevices(true), Order::LookForDevices(false)];
        assert_eq!(quick.desk.orders, orders);
        assert!(quick.back().is_none());
    }
}
