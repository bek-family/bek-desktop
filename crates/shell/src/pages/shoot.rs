//! A part of the screen picked for a picture: the screen as it was, dimmed,
//! and a box drawn over it by the pointer.

use bek_sdk::ui::{App, Node};
use bek_surface::words::t;

use super::STYLE;
use crate::order::Order;
use crate::sheet::{Desk, Face, desk};

/// A box smaller than this is a click that was not meant as one.
const LEAST: f32 = 4.0;

#[derive(Default)]
pub struct Shoot {
    pub desk: Desk,
    /// The screen's picture, by its name among the shell's, and the screen's
    /// size.
    pub screen: String,
    pub size: (u32, u32),
    pub from: Option<(f32, f32)>,
    pub to: (f32, f32),
}

impl Shoot {
    /// The box as it is drawn: left, top, width, height.
    fn drawn(&self) -> Option<((f32, f32), (f32, f32))> {
        let (from, to) = (self.from?, self.to);
        let at = (from.0.min(to.0), from.1.min(to.1));
        Some((at, ((from.0 - to.0).abs(), (from.1 - to.1).abs())))
    }
}

impl Face for Shoot {
    desk!();
}

impl App for Shoot {
    type Msg = Option<(f32, f32)>;

    fn view(&self) -> Node<Self::Msg> {
        let (width, height) = self.size;
        let picture = self.desk.art.picture(&self.screen, width.max(height), "crop");
        let picture = picture.attr("width", width.to_string()).attr("height", height.to_string());
        let page = Node::new("x-shoot").child(picture);
        let page = match self.drawn() {
            None => page
                .child(Node::new("x-dim").attr("style", "left:0;top:0;right:0;bottom:0"))
                .child(Node::new("p").text(t("draw-a-box"))),
            Some(((x, y), (across, down))) => {
                let dim = |style: String| Node::new("x-dim").attr("style", style);
                let (end, foot) = (x + across, y + down);
                page.child(dim(format!("left:0;top:0;right:0;height:{y}px")))
                    .child(dim(format!("left:0;top:{foot}px;right:0;bottom:0")))
                    .child(dim(format!("left:0;top:{y}px;width:{x}px;height:{down}px")))
                    .child(dim(format!("left:{end}px;top:{y}px;right:0;height:{down}px")))
                    .child(Node::new("x-box").attr(
                        "style",
                        format!("left:{x}px;top:{y}px;width:{across}px;height:{down}px"),
                    ))
            }
        };
        page.on_finger(|at| at)
    }

    fn update(&mut self, at: Self::Msg) {
        match (at, self.from) {
            (Some(at), None) => (self.from, self.to) = (Some(at), at),
            (Some(at), Some(_)) => self.to = at,
            (None, _) => {
                let drawn =
                    self.drawn().filter(|(_, (across, down))| *across >= LEAST && *down >= LEAST);
                self.from = None;
                if let Some((at, size)) = drawn {
                    self.desk.order(Order::Shoot(at, size));
                }
            }
        }
    }

    fn style() -> &'static str {
        STYLE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_the_same_whichever_corner_it_is_drawn_from() {
        for (from, to) in [((10.0, 20.0), (110.0, 70.0)), ((110.0, 70.0), (10.0, 20.0))] {
            let mut shoot = Shoot::default();
            for at in [Some(from), Some(to), None] {
                shoot.update(at);
            }
            assert_eq!(shoot.desk.orders, [Order::Shoot((10.0, 20.0), (100.0, 50.0))]);
        }
        let mut shoot = Shoot::default();
        for at in [Some((5.0, 5.0)), None] {
            shoot.update(at);
        }
        assert_eq!(shoot.desk.orders, [], "a click is no box");
    }
}
