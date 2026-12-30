//! The panel along the screen's foot: the launcher, the workspaces, the
//! programs kept there and open, the tray, and how the computer is.

use bek_sdk::ui::{App, Node, icon};
use bek_services::network::Networks;
use bek_services::power::Battery;
use bek_services::sound::{Device, Side};
use bek_surface::words::{t, t_with};

use super::STYLE;
use crate::order::{Menu, Order, Popup};
use crate::sheet::{Desk, Face, desk};
use crate::state::OnPanel;

/// How high it is, in its own pixels.
pub const HEIGHT: u32 = 56;
const ICON: u32 = 32;

#[derive(Default)]
pub struct Panel {
    pub desk: Desk,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Order(Order),
    /// One of the tray's clicked, or held.
    Tray(usize, bool),
}

impl Face for Panel {
    desk!();
}

impl App for Panel {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        Node::new("x-panel")
            .child(self.start())
            .child(Node::new("x-programs").children(self.programs()))
            .child(self.end())
    }

    fn update(&mut self, message: Msg) {
        let order = match message {
            Msg::Order(order) => order,
            Msg::Tray(index, held) => {
                let Some(there) = self.desk.state.tray.get(index) else {
                    return;
                };
                let item = there.item.clone();
                if (held || item.only_menu) && item.menu.is_some() {
                    Order::Toggle(Popup::Menu(Menu::Tray(item)))
                } else {
                    Order::Tray(item)
                }
            }
        };
        self.desk.order(order);
    }

    fn style() -> &'static str {
        STYLE
    }
}

/// A part of the panel that is pressed: what it opens, and its name.
fn part(class: &str, name: String, popup: Popup) -> Node<Msg> {
    Node::new("x-part")
        .class(class)
        .attr("role", "button")
        .attr("aria-label", name)
        .on_tap(Msg::Order(Order::Toggle(popup)))
}

impl Panel {
    fn start(&self) -> Node<Msg> {
        let spaces = &self.desk.state.workspaces;
        let space = |space: &bek_surface::Workspace| {
            Node::new("x-space")
                .key(format!("{:?}", space.id))
                .class_if("on", space.active)
                .attr("role", "button")
                .attr("aria-label", t_with("workspace", &[("name", space.name.as_str().into())]))
                .on_tap(Msg::Order(Order::GoTo(space.id.clone())))
        };
        Node::new("x-side")
            .child(part("launch", t("launcher"), Popup::Launcher).child(icon("apps")))
            .child_if(
                (spaces.len() > 1)
                    .then(|| Node::new("x-spaces").children(spaces.iter().map(space))),
            )
    }

    fn programs(&self) -> Vec<Node<Msg>> {
        self.desk.state.on_panel().iter().map(|program| self.program(program)).collect()
    }

    fn program(&self, program: &OnPanel) -> Node<Msg> {
        let id = program.id.clone();
        let menu = Order::Toggle(Popup::Menu(Menu::Program(id.clone())));
        let begins = program.begins.then(|| Node::new("i").class("begins"));
        let marks = (0..program.windows.len().min(3)).map(|_| Node::new("i")).chain(begins);
        let calls = self.desk.state.notices.iter().filter(|it| it.notice.entry == program.id);
        let count = calls.count();
        Node::new("x-program")
            .key(id.clone())
            .class_if("active", program.is_active())
            .class_if("begins", program.begins)
            .attr("role", "button")
            .attr("aria-label", program.title.clone())
            .attr("aria-busy", program.begins.to_string())
            .child(self.desk.art.picture(&program.icon, ICON, "widgets"))
            .child(Node::new("x-marks").children(marks))
            .child_if((count > 0).then(|| Node::new("x-badge").text(count.to_string())))
            .on_tap(Msg::Order(Order::Click(id)))
            .on_hold(Msg::Order(menu))
    }

    fn end(&self) -> Node<Msg> {
        let state = &self.desk.state;
        let tray = state.tray.iter().enumerate().filter(|(_, it)| !it.item.rests);
        let tray = tray.map(|(index, there)| {
            Node::new("x-part")
                .key(there.item.address.clone())
                .class_if("calls", there.item.calls)
                .attr("role", "button")
                .attr("aria-label", there.item.title.clone())
                .child(self.desk.art.picture(&there.icon, 20, "widgets"))
                .on_tap(Msg::Tray(index, false))
                .on_hold(Msg::Tray(index, true))
        });
        let layout = state.layouts.get(state.layout).filter(|_| state.layouts.len() > 1);
        let layout = layout.map(|layout| {
            Node::new("x-part")
                .class("layout")
                .attr("role", "button")
                .attr("aria-label", t("layout"))
                .text(layout.to_uppercase())
                .on_tap(Msg::Order(Order::Act(bek_protocol::bus::Act::NextLayout)))
        });
        let new = !state.notices.is_empty();
        let clock = part("clock", t("notifications"), Popup::Centre)
            .child(Node::new("b").text(state.clock()))
            .child_if(state.is_quiet().then(|| icon("do_not_disturb_on")))
            .child_if((new && !state.is_quiet()).then(|| Node::new("i").class("new")));
        Node::new("x-side")
            .class("end")
            .children(tray)
            .child_if(layout)
            .child(self.status())
            .child(clock)
    }

    /// The network, the sound and the battery, which open the quick settings.
    fn status(&self) -> Node<Msg> {
        let state = &self.desk.state;
        let battery = state.battery.map(|battery| {
            Node::new("x-hbox")
                .child(icon(battery_icon(battery)))
                .child(Node::new("small").text(format!("{}%", battery.percent)))
        });
        let joined = state.bluetooth.devices.iter().any(|device| device.joined);
        part("status", t("quick"), Popup::Quick)
            .child(icon(network_icon(&state.networks)))
            .child_if(joined.then(|| icon("bluetooth_connected")))
            .child(icon(sound_icon(state.sound.of(Side::Output))))
            .child_if(battery)
    }
}

/// The networks as an icon.
#[must_use]
pub fn network_icon(networks: &Networks) -> &'static str {
    match networks.joined() {
        _ if networks.vpn.is_some() => "shield_lock",
        _ if networks.wired => "devices",
        Some(station) => match station.strength {
            0..=25 => "network_wifi_1_bar",
            26..=50 => "network_wifi_2_bar",
            51..=75 => "network_wifi_3_bar",
            _ => "signal_wifi_4_bar",
        },
        None => "wifi_off",
    }
}

/// How loud it is, as an icon.
#[must_use]
pub fn sound_icon(device: Option<&Device>) -> &'static str {
    match device {
        Some(device) if !device.muted && device.percent > 50 => "volume_up",
        Some(device) if !device.muted && device.percent > 0 => "volume_down",
        _ => "volume_off",
    }
}

/// The battery as an icon.
#[must_use]
pub fn battery_icon(battery: Battery) -> &'static str {
    match battery.percent {
        _ if battery.charging => "battery_charging_full",
        0..=10 => "battery_alert",
        11..=30 => "battery_1_bar",
        31..=60 => "battery_3_bar",
        61..=85 => "battery_5_bar",
        _ => "battery_full",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_silent_or_not_there_looks_so() {
        let device = |percent, muted| Device { percent, muted, ..Device::default() };
        assert_eq!(sound_icon(None), "volume_off");
        assert_eq!(sound_icon(Some(&device(80, true))), "volume_off");
        assert_eq!(sound_icon(Some(&device(80, false))), "volume_up");
        assert_eq!(network_icon(&Networks::default()), "wifi_off");
    }
}
