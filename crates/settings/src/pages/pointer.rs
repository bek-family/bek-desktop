//! The mouse and the touchpad.

use bek_sdk::ui::{ListTile, Node, slider, switch};
use bek_services::cosmic::{Pointing, Standing};
use bek_surface::words::t;

use super::{ask, group};
use crate::asked::Asked;
use crate::settings::{Msg, Settings};

/// A device's setting turned: the device as it then is asked for.
fn turned(
    name: &str,
    (key, device): (&'static str, &Pointing),
    on: bool,
    change: fn(&mut Pointing, bool),
) -> Node<Msg> {
    let device = device.clone();
    let switch = switch(on, move |on| {
        let mut device = device.clone();
        change(&mut device, on);
        ask(Asked::Pointing(key, device))
    });
    ListTile::new(t(name)).trailing(switch).into()
}

fn speed((key, device): (&'static str, &Pointing)) -> Node<Msg> {
    let own = device.clone();
    // The compositor's are from -1 to 1; a person's from 0 to 100.
    let now = ((device.speed() + 1.0) * 50.0) as f32;
    let slider = slider(now, (0.0, 100.0), move |to| {
        let mut device = own.clone();
        device.set_speed(f64::from(to) / 50.0 - 1.0);
        ask(Asked::Pointing(key, device))
    });
    Node::new("x-slide").child(Node::new("span").text(t("pointer-speed"))).child(slider)
}

impl Settings {
    pub fn pointer(&self) -> Vec<Node<Msg>> {
        let mouse = (Pointing::MOUSE, &self.state.mouse);
        let pad = (Pointing::TOUCHPAD, &self.state.touchpad);
        let left = |device: &mut Pointing, on: bool| device.left_handed = Some(on);
        let mut page = group(
            t("mouse"),
            vec![
                speed(mouse),
                turned("natural", mouse, mouse.1.is_natural(), Pointing::set_natural),
                turned("left-handed", mouse, mouse.1.left_handed == Some(true), left),
            ],
        );
        let on = pad.1.state != Standing::Disabled;
        let mut rows = vec![turned("touchpad-on", pad, on, |device, on| {
            device.state = if on { Standing::Enabled } else { Standing::Disabled };
        })];
        if on {
            let typing = pad.1.disable_while_typing == Some(true);
            rows.extend([
                speed(pad),
                turned("taps", pad, pad.1.taps(), Pointing::set_taps),
                turned("natural", pad, pad.1.is_natural(), Pointing::set_natural),
                turned("still-typing", pad, typing, |device, on| {
                    device.disable_while_typing = Some(on);
                }),
            ]);
        }
        page.extend(group(t("touchpad"), rows));
        page
    }
}
