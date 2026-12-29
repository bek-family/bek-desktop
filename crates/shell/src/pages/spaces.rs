//! The workspaces, each with its windows, to go to one or to a window on it.

use bek_sdk::ui::{App, Node};
use bek_surface::Workspace;
use bek_surface::words::{t, t_with};

use super::{STYLE, over};
use crate::order::Order;
use crate::sheet::{Desk, Face, desk};

pub const SIZE: (u32, u32) = (980, 520);

#[derive(Default)]
pub struct Spaces {
    pub desk: Desk,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Nothing,
    Order(Order),
}

impl Face for Spaces {
    desk!();
}

impl App for Spaces {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        let spaces = self.desk.state.workspaces.iter().map(|space| self.space(space));
        let card = Node::new("x-popcard")
            .child(Node::new("h2").text(t("workspaces")))
            .child(Node::new("x-boards").children(spaces));
        over("middle", card, (Msg::Order(Order::Close), Msg::Nothing))
    }

    fn update(&mut self, message: Msg) {
        if let Msg::Order(order) = message {
            self.desk.order(Order::Close);
            self.desk.order(order);
        }
    }

    fn style() -> &'static str {
        STYLE
    }
}

impl Spaces {
    fn space(&self, space: &Workspace) -> Node<Msg> {
        let state = &self.desk.state;
        let on = state.windows.iter().filter(|window| window.workspaces.contains(&space.id));
        let windows = on.map(|window| {
            let program = state.program_of(&window.app);
            Node::new("x-lineup")
                .key(window.id.clone())
                .attr("role", "button")
                .child(self.desk.art.picture(&program.icon, 24, "widgets"))
                .child(Node::new("span").text(window.title.clone()))
                .on_tap(Msg::Order(Order::Raise(window.id())))
        });
        Node::new("x-board")
            .key(format!("{:?}", space.id))
            .class_if("on", space.active)
            .attr("role", "button")
            .child(
                Node::new("b").text(t_with("workspace", &[("name", space.name.as_str().into())])),
            )
            .children(windows)
            .on_tap(Msg::Order(Order::GoTo(space.id.clone())))
    }
}
