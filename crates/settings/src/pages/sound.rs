//! Sound: what plays it and hears it, and how loud.

use bek_sdk::ui::{ListTile, Node, icon, slider};
use bek_services::sound::{Device, Side};
use bek_surface::words::t;

use super::{ask, group};
use crate::asked::Asked;
use crate::settings::{Msg, Settings};

impl Settings {
    pub fn sound(&self) -> Vec<Node<Msg>> {
        let sound = &self.state.sound;
        if sound.outputs.is_empty() && sound.inputs.is_empty() {
            return vec![Node::new("p").class("none").text(t("no-sound"))];
        }
        let side = |side: Side, devices: &[Device], name: &str| {
            let loud = sound.of(side).map(|device| {
                let percent = if device.muted { 0 } else { device.percent };
                let glyph = match (side, device.muted) {
                    (Side::Output, false) => "volume_up",
                    (Side::Output, true) => "volume_off",
                    (Side::Input, false) => "mic",
                    (Side::Input, true) => "mic_off",
                };
                let mute = Node::new("x-act")
                    .class("plain")
                    .attr("role", "button")
                    .attr("aria-label", t("mute"))
                    .child(icon(glyph))
                    .on_tap(ask(Asked::Mute(side)));
                Node::new("x-slide").child(mute).child(slider(
                    percent as f32,
                    (0.0, 100.0),
                    move |to| ask(Asked::Volume(side, to.round() as u32)),
                ))
            });
            let one = |device: &Device| {
                let on = device.name == name;
                let mark = on.then(|| icon("check").class("chosen"));
                let tile = ListTile::new(device.title.clone())
                    .trailing(Node::new("x-end").child_if(mark))
                    .on_tap(ask(Asked::ChooseSound(side, device.name.clone())));
                tile.into()
            };
            loud.into_iter().chain(devices.iter().map(one)).collect::<Vec<Node<Msg>>>()
        };
        let mut page = group(t("plays-by"), side(Side::Output, &sound.outputs, &sound.output));
        page.extend(group(t("hears-by"), side(Side::Input, &sound.inputs, &sound.input)));
        page
    }
}
