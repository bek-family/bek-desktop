//! The panel along the screen's foot: the launcher, the workspaces, the
//! programs kept there and open, the tray, and how the computer is. Where the
//! programs have a dock of their own, it is along the top, without them.

use bek_sdk::ui::{App, Node, icon};
use bek_services::load::Room;
use bek_services::network::Networks;
use bek_services::power::Battery;
use bek_services::sound::{Device, Side};
use bek_surface::words::{t, t_with};

use super::STYLE;
use super::dock::program;
use crate::order::{Menu, Order, Popup};
use crate::sheet::{Desk, Face, desk};
use crate::state::long_day;

/// How high it is, in its own pixels: at the foot, and along the top.
pub const HEIGHT: u32 = 56;
pub const TOP_HEIGHT: u32 = 36;
const ICON: u32 = 32;

#[derive(Default)]
pub struct Panel {
    pub desk: Desk,
    /// Along the top, beside a dock.
    pub top: bool,
    /// The monitor it is on, by its connector.
    pub output: String,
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
        let panel = Node::new("x-panel").attr("id", "panel");
        if self.top {
            return panel.class("top").child(self.start()).child(self.clock()).child(self.end());
        }
        panel
            .child(self.start())
            .child(Node::new("x-programs").children(self.programs()))
            .child(self.end().child(self.clock()))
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

/// Something of the computer, by the name it has in every language, and how
/// much of it is used.
fn meter(name: &str, used: String) -> Node<Msg> {
    Node::new("x-meter").child(Node::new("small").text(name)).child(Node::new("b").text(used))
}

impl Panel {
    fn start(&self) -> Node<Msg> {
        // A monitor's own alone, where each has its own.
        let is_here = |space: &&bek_surface::Workspace| {
            space.outputs.is_empty() || space.outputs.contains(&self.output)
        };
        let spaces: Vec<_> = self.desk.state.workspaces.iter().filter(is_here).collect();
        let space = |space: &&bek_surface::Workspace| {
            Node::new("x-space")
                .key(format!("{:?}", space.id))
                .class_if("on", space.active)
                .attr("role", "button")
                .attr("aria-label", t_with("workspace", &[("name", space.name.as_str().into())]))
                .on_tap(Msg::Order(Order::GoTo(space.id.clone())))
        };
        let launcher = part("launch", t("launcher"), Popup::Launcher).child(icon("apps"));
        let spaces =
            (spaces.len() > 1).then(|| Node::new("x-spaces").children(spaces.iter().map(space)));
        Node::new("x-side")
            .child_if((!self.top).then_some(launcher))
            .child_if(spaces)
            .child_if(self.busy())
    }

    /// How busy the processor and the graphics card are, in the middle of the
    /// room beside the clock.
    fn busy(&self) -> Option<Node<Msg>> {
        let load = self.desk.state.load.filter(|_| self.top)?;
        let percent = |name, percent: u8| meter(name, format!("{percent}%")).class("percent");
        let graphics = load.graphics.map(|busy| percent("GPU", busy));
        Some(Node::new("x-meters").child(percent("CPU", load.processor)).child_if(graphics))
    }

    /// How much of the memory and of the swap is used, on its other side.
    fn rooms(&self) -> Option<Node<Msg>> {
        let load = self.desk.state.load.filter(|_| self.top)?;
        let room = |name, room: Room| {
            let (used, all) = room.gigabytes();
            let words = [("used", used.into()), ("all", all.into())];
            meter(name, t_with("gigabytes", &words))
        };
        let swap = load.swap.map(|swap| room("Swap", swap));
        Some(Node::new("x-meters").child(room("RAM", load.memory)).child_if(swap))
    }

    fn programs(&self) -> Vec<Node<Msg>> {
        let programs = self.desk.state.on_panel();
        programs.iter().map(|it| program(&self.desk, it, ICON, Msg::Order)).collect()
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
        Node::new("x-side")
            .class("end")
            .child_if(self.rooms())
            .children(tray)
            .child_if(layout)
            .child(self.status())
    }

    /// The time, and the day where there is room for it; it opens the
    /// notifications.
    fn clock(&self) -> Node<Msg> {
        let state = &self.desk.state;
        let new = !state.notices.is_empty() && !state.is_quiet();
        let day = self.top.then(|| Node::new("span").text(long_day(state.now.date())));
        part("clock", t("notifications"), Popup::Centre)
            .child_if(day)
            .child(Node::new("b").text(state.clock()))
            .child_if(state.is_quiet().then(|| icon("do_not_disturb_on")))
            .child_if(new.then(|| Node::new("i").class("new")))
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
