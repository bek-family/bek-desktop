//! What sound is played by and heard by, chosen; and what plays now.

use bek_sdk::ui::{Node, icon, slider};
use bek_services::players::Turn;
use bek_services::sound::{Device, Side};
use bek_surface::words::t;

use super::{Msg, Quick, titled};
use crate::order::Order;
use crate::pages::round;

impl Quick {
    pub(super) fn sounds(&self) -> Vec<Node<Msg>> {
        let sound = &self.desk.state.sound;
        let input = sound.of(Side::Input).map(|input| {
            let percent = if input.muted { 0 } else { input.percent };
            let glyph = if input.muted { "mic_off" } else { "mic" };
            let to = |to: f32| Msg::Order(Order::Volume(Side::Input, to.round() as u32));
            Node::new("x-hbox")
                .class("sliding")
                .child(round(glyph, t("mute"), Msg::Order(Order::Mute(Side::Input))))
                .child(slider(percent as f32, (0.0, 100.0), to))
        });
        let all = |side: Side, devices: &[Device], now: &str| {
            let one = |device: &Device| {
                let on = device.name == now;
                Node::new("x-lineup")
                    .key(device.name.clone())
                    .class_if("on", on)
                    .attr("role", "radio")
                    .attr("aria-checked", on.to_string())
                    .child(icon(if side == Side::Input { "mic" } else { "volume_up" }))
                    .child(Node::new("span").text(device.title.clone()))
                    .on_tap(Msg::Order(Order::ChooseSound(side, device.name.clone())))
            };
            Node::new("x-group").children(devices.iter().map(one))
        };
        let outputs = all(Side::Output, &sound.outputs, &sound.output);
        let inputs = all(Side::Input, &sound.inputs, &sound.input);
        let list = Node::new("x-scroll")
            .child(Node::new("h3").text(t("plays-by")))
            .child(outputs)
            .child(Node::new("h3").text(t("hears-by")))
            .child_if(input)
            .child(inputs);
        vec![titled(t("sound")), list]
    }

    /// What plays, with the buttons to pause it and go on.
    pub(super) fn playing(&self) -> Option<Node<Msg>> {
        let playing = self.desk.state.playing.as_ref()?;
        let turn = |glyph: &str, name: &str, turn: Turn| {
            round(glyph, t(name), Msg::Order(Order::Turn(turn)))
        };
        let glyph = if playing.plays { "pause" } else { "play_arrow" };
        let words = Node::new("x-text")
            .child(Node::new("b").text(playing.title.clone()))
            .child(Node::new("small").text(playing.artist.clone()));
        Some(
            Node::new("x-playing")
                .child(words)
                .child(turn("skip_previous", "play-previous", Turn::Previous))
                .child(turn(glyph, "play-pause", Turn::PlayPause))
                .child(turn("skip_next", "play-next", Turn::Next)),
        )
    }
}
