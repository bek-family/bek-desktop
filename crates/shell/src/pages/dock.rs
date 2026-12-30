//! The dock at the screen's foot: the programs kept there and open, the
//! trash, and the launcher.

use bek_sdk::ui::{App, Node, icon};
use bek_surface::words::t;

use super::STYLE;
use crate::order::{Menu, Order, Popup};
use crate::sheet::{Desk, Face, desk};
use crate::state::OnPanel;

/// What is around an icon: its program's box, and the dock's.
const AROUND: u32 = 24;
/// What is between the dock and the screen's foot.
pub const GAP: u32 = 8;
/// The room over it, for the name of the program the pointer is at.
const NAMES: u32 = 38;
/// How round its corners are.
pub const ROUND: i32 = 20;

/// How much of the screen it takes, with icons so large.
pub fn height(icon: u32) -> u32 {
    icon + AROUND + GAP
}

/// Its surface: as wide as the screen.
pub fn size(icon: u32) -> (u32, u32) {
    (0, height(icon) + NAMES)
}

#[derive(Default)]
pub struct Dock {
    pub desk: Desk,
    /// How wide the monitor is.
    pub width: u32,
}

impl Face for Dock {
    desk!();
}

impl App for Dock {
    type Msg = Order;

    fn view(&self) -> Node<Order> {
        let state = &self.desk.state;
        let programs = state.on_panel();
        let side = self.side(programs.len());
        let each = programs.iter().map(|it| program(&self.desk, it, side, |order| order));
        let trash = state.preferences.dock().trash.then(|| {
            let command = "gio open trash:///".to_owned();
            other(t("trash"), side)
                .child(self.desk.art.picture("user-trash", side, "delete"))
                .on_tap(Order::Run { command, terminal: false })
        });
        let launcher = other(t("launcher"), side)
            .class("launch")
            .child(icon("apps"))
            .on_tap(Order::Toggle(Popup::Launcher));
        let dock = Node::new("x-dock")
            .attr("id", "card")
            .children(each)
            .child_if((!programs.is_empty()).then(|| Node::new("x-rule")))
            .child_if(trash)
            .child(launcher);
        // What is under it is its own too: the pointer pushed to the screen's
        // foot is still at it.
        Node::new("x-below").child(Node::new("x-place").attr("id", "dock").child(dock))
    }

    fn update(&mut self, order: Order) {
        self.desk.order(order);
    }

    fn style() -> &'static str {
        STYLE
    }
}

impl Dock {
    /// How large its icons are: as the person has them, or as many as there
    /// are leave room for.
    fn side(&self, programs: usize) -> u32 {
        let wanted = self.desk.state.preferences.dock().icon;
        let boxes = u32::try_from(programs).unwrap_or(0) + 3;
        wanted.min((self.width / boxes).saturating_sub(AROUND / 2)).max(16)
    }
}

/// How large a program's box is, by its icon.
fn boxed(side: u32) -> String {
    format!("width:{0}px;height:{0}px", side + 12)
}

/// Something on the dock besides programs.
fn other(name: String, side: u32) -> Node<Order> {
    Node::new("x-program")
        .attr("role", "button")
        .attr("aria-label", name.clone())
        .attr("style", boxed(side))
        .child(Node::new("x-name").text(name))
}

/// A program at hand, its icon `side` large: how many windows it has, whether
/// it is in front, and how many notifications wait.
pub fn program<M: Clone + 'static>(
    desk: &Desk,
    program: &OnPanel,
    side: u32,
    send: fn(Order) -> M,
) -> Node<M> {
    let id = program.id.clone();
    let menu = Order::Toggle(Popup::Menu(Menu::Program(id.clone())));
    let begins = program.begins.then(|| Node::new("i").class("begins"));
    let marks = (0..program.windows.len().min(4)).map(|_| Node::new("i")).chain(begins);
    let calls = desk.state.notices.iter().filter(|it| it.notice.entry == program.id);
    let count = calls.count();
    Node::new("x-program")
        .key(id.clone())
        .class_if("active", program.is_active())
        .class_if("begins", program.begins)
        .attr("role", "button")
        .attr("aria-label", program.title.clone())
        .attr("aria-busy", program.begins.to_string())
        .attr("style", boxed(side))
        .child(desk.art.picture(&program.icon, side, "widgets"))
        .child(Node::new("x-marks").children(marks))
        .child_if((count > 0).then(|| Node::new("x-badge").text(count.to_string())))
        .child(Node::new("x-name").text(program.title.clone()))
        .on_tap(send(Order::Click(id)))
        .on_hold(send(menu))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_are_smaller_where_there_is_no_room_for_all() {
        let dock = Dock { width: 1280, ..Dock::default() };
        assert_eq!(dock.side(8), 40);
        let small = dock.side(40);
        assert!(small < 40 && (small + AROUND / 2) * 43 <= 1280, "{small}");
        assert_eq!(dock.side(1000), 16, "seen still");
    }
}
