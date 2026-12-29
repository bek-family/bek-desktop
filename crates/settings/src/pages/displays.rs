//! The monitors: where each is, its size, its rate, its scale, how it
//! stands. What is applied is undone by itself unless the person says that
//! they see it.

use bek_sdk::ui::{ListTile, Node, Weight, button, chip, chips, slider, switch};
use bek_surface::words::{t, t_with};
use bek_surface::{Head, Mode, Turned};

use super::{ask, chosen, group};
use crate::asked::Asked;
use crate::settings::{Msg, Settings, over};

const SCALES: [u32; 6] = [100, 125, 150, 175, 200, 250];
/// The picture of the monitors: how large it may be.
const MAP: (f32, f32) = (560.0, 180.0);

/// Where a monitor is, by the first of the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Above,
    Below,
}

impl Settings {
    /// The monitors as the page shows them: as they would be, or as they are.
    fn heads(&self) -> &[Head] {
        self.draft.as_deref().unwrap_or(&self.state.heads)
    }

    pub fn displays(&self) -> Vec<Node<Msg>> {
        let heads = self.heads();
        let Some(head) = heads.get(self.monitor).or(heads.first()) else {
            return vec![Node::new("p").class("none").text(t("no-displays"))];
        };
        let mut page = Vec::new();
        if heads.len() > 1 {
            page.push(self.map(heads));
        }
        page.push(Node::new("x-card").children(self.modes(head)));
        page.extend(group(t("place"), self.places(head)));
        if let Some(light) = self.state.light {
            let light =
                slider(light as f32, (2.0, 100.0), |to| ask(Asked::Light(to.round() as u32)));
            page.extend(group(t("brightness"), vec![Node::new("x-slide").child(light)]));
        }
        if self.draft.is_some() {
            page.push(
                Node::new("x-hbox")
                    .class("apply")
                    .child(button(t("undo"), Weight::Quiet, Msg::Undo))
                    .child(button(t("apply"), Weight::Filled, ask(Asked::Heads(heads.to_vec())))),
            );
        }
        page
    }

    /// The monitors as they lie beside each other.
    fn map(&self, heads: &[Head]) -> Node<Msg> {
        let on: Vec<&Head> = heads.iter().filter(|head| head.on).collect();
        let ends = |head: &&&Head| {
            let (width, height) = head.size();
            (head.at.0 + width as i32, head.at.1 + height as i32)
        };
        let (left, top) = (
            on.iter().map(|head| head.at.0).min().unwrap_or(0),
            on.iter().map(|head| head.at.1).min().unwrap_or(0),
        );
        let right = on.iter().map(|head| ends(&head).0).max().unwrap_or(1);
        let foot = on.iter().map(|head| ends(&head).1).max().unwrap_or(1);
        let whole = ((right - left).max(1) as f32, (foot - top).max(1) as f32);
        let scale = (MAP.0 / whole.0).min(MAP.1 / whole.1);
        let one = |(at, head): (usize, &Head)| {
            let px = |length: i32| (length as f32 * scale).round();
            let (width, height) = head.size();
            let style = format!(
                "left:{}px;top:{}px;width:{}px;height:{}px",
                px(head.at.0 - left),
                px(head.at.1 - top),
                px(width as i32) - 4.0,
                px(height as i32) - 4.0,
            );
            Node::new("x-monitor")
                .class_if("on", at == self.monitor)
                .attr("style", style)
                .attr("role", "button")
                .child(Node::new("b").text((at + 1).to_string()))
                .child(Node::new("small").text(head.name.clone()))
                .on_tap(Msg::Monitor(at))
        };
        let shown = heads.iter().enumerate().filter(|(_, head)| head.on).map(one);
        let size = format!("width:{}px;height:{}px", whole.0 * scale, whole.1 * scale);
        Node::new("x-map").child(Node::new("x-field").attr("style", size).children(shown))
    }

    /// The page's message that would have the monitor shown changed.
    fn with(&self, change: impl FnOnce(&mut Head)) -> Msg {
        let mut heads = self.heads().to_vec();
        let at = self.monitor.min(heads.len().saturating_sub(1));
        if let Some(head) = heads.get_mut(at) {
            change(head);
        }
        Msg::Draft(laid(heads))
    }

    fn modes(&self, head: &Head) -> Vec<Node<Msg>> {
        let mut sizes: Vec<(u32, u32)> =
            head.modes.iter().map(|mode| (mode.width, mode.height)).collect();
        sizes.dedup();
        let size = |size: &(u32, u32)| {
            let best = head.modes.iter().find(|mode| (mode.width, mode.height) == *size).copied();
            let message = self.with(|head| head.mode = best.unwrap_or(head.mode));
            let on = (head.mode.width, head.mode.height) == *size;
            chip(format!("{} × {}", size.0, size.1), on, message)
        };
        let same = |mode: &&Mode| {
            // A monitor without a screen has no rate.
            (mode.width, mode.height) == (head.mode.width, head.mode.height) && mode.refresh > 0
        };
        let rate = |mode: &Mode| {
            let message = self.with(|head| head.mode = *mode);
            let hertz = f64::from(mode.refresh) / 1000.0;
            chip(format!("{hertz:.0} Hz"), *mode == head.mode, message)
        };
        let named = |name: String, chosen: Vec<Node<Msg>>| {
            Node::new("x-choice").child(Node::new("b").text(name)).child(chips(chosen))
        };
        let scales = SCALES.map(|scale| (scale, format!("{scale}%")));
        let title = [head.maker.as_str(), head.model.as_str(), head.name.as_str()].join(" ");
        let mut page = vec![
            Node::new("h3").text(title.trim().to_owned()),
            named(t("resolution"), sizes.iter().map(size).collect()),
        ];
        let rates: Vec<Node<Msg>> = head.modes.iter().filter(same).map(rate).collect();
        if !rates.is_empty() {
            page.push(named(t("rate"), rates));
        }
        page.extend([
            chosen(t("scale"), &scales, head.scale, |scale| self.with(|head| head.scale = scale)),
            chosen(t("turned"), &turns(), head.turned, |way| self.with(|head| head.turned = way)),
        ]);
        page
    }

    fn places(&self, head: &Head) -> Vec<Node<Msg>> {
        let heads = self.heads();
        let mut rows = Vec::new();
        let others = heads.iter().filter(|other| other.name != head.name && other.on).count();
        if others > 0 {
            let on = self.with(|head| head.on = !head.on);
            rows.push(
                ListTile::new(t("in-use")).trailing(switch(head.on, move |_| on.clone())).into(),
            );
            let sides = [
                (Side::Left, "place-left"),
                (Side::Right, "place-right"),
                (Side::Above, "place-above"),
                (Side::Below, "place-below"),
            ];
            let side = |(side, name): (Side, &str)| chip(t(name), false, self.beside(side));
            rows.push(
                Node::new("x-choice")
                    .child(Node::new("b").text(t("beside-other")))
                    .child(chips(sides.map(side))),
            );
        }
        let mut all = heads.to_vec();
        for other in &mut all {
            other.primary = other.name == head.name;
        }
        rows.push(
            ListTile::new(t("main-display"))
                .subtitle(t("main-display-about"))
                .trailing(switch(head.primary, move |_| Msg::Draft(all.clone())))
                .into(),
        );
        rows
    }

    /// The monitor shown laid at a side of the first other one.
    fn beside(&self, side: Side) -> Msg {
        let heads = self.heads();
        let own = heads.get(self.monitor).map_or((0, 0), Head::size);
        let other = heads.iter().enumerate().find(|(at, head)| *at != self.monitor && head.on);
        let Some((_, other)) = other else {
            return Msg::Nothing;
        };
        let ((x, y), size) = (other.at, other.size());
        let at = match side {
            Side::Left => (x - own.0 as i32, y),
            Side::Right => (x + size.0 as i32, y),
            Side::Above => (x, y - own.1 as i32),
            Side::Below => (x, y + size.1 as i32),
        };
        self.with(|head| head.at = at)
    }
}

pub fn asks_seen(seconds: u64) -> Node<Msg> {
    let left = t_with("seen-about", &[("seconds", (seconds as f64).into())]);
    let card = Node::new("x-card")
        .child(Node::new("h2").text(t("seen")))
        .child(Node::new("p").text(left))
        .child(
            Node::new("x-actions")
                .child(button(t("undo"), Weight::Quiet, ask(Asked::KeepHeads(false))))
                .child(button(t("keep"), Weight::Filled, ask(Asked::KeepHeads(true)))),
        );
    over(card, Msg::Nothing)
}
fn turns() -> [(Turned, String); 4] {
    let names = ["turned-not", "turned-right", "turned-over", "turned-left"];
    let mut names = names.into_iter();
    Turned::ALL.map(|turned| (turned, t(names.next().unwrap_or_default())))
}

/// The monitors moved so that the first is at the corner, as the compositor
/// wants them.
fn laid(mut heads: Vec<Head>) -> Vec<Head> {
    let on = || heads.iter().filter(|head| head.on);
    let left = on().map(|head| head.at.0).min().unwrap_or(0);
    let top = on().map(|head| head.at.1).min().unwrap_or(0);
    for head in &mut heads {
        head.at = (head.at.0 - left, head.at.1 - top);
    }
    heads
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(name: &str, width: u32, at: (i32, i32)) -> Head {
        let mode = Mode { width, height: 1000, refresh: 60_000 };
        Head {
            name: name.into(),
            on: true,
            mode,
            modes: vec![mode],
            at,
            scale: 100,
            ..Head::default()
        }
    }

    #[test]
    fn a_monitor_laid_to_the_left_moves_the_others_right() {
        let heads = vec![head("eDP-1", 1920, (0, 0)), head("DP-1", 2560, (1920, 0))];
        let settings = Settings { draft: Some(heads), monitor: 1, ..Settings::default() };
        let Msg::Draft(laid) = settings.beside(Side::Left) else { panic!("no draft") };
        assert_eq!((laid[1].at, laid[0].at), ((0, 0), (2560, 0)));
        let Msg::Draft(laid) = settings.beside(Side::Above) else { panic!("no draft") };
        assert_eq!((laid[1].at, laid[0].at), ((0, 0), (0, 1000)));
    }
}
