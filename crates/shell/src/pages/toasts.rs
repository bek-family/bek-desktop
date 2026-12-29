//! Notifications as they come, over the windows, in a corner of the screen.

use bek_sdk::ui::{App, Node, icon, progress};
use bek_services::notifying::Weight;
use bek_surface::words::t;

use super::{STYLE, round};
use crate::art::Art;
use crate::order::Order;
use crate::sheet::{Desk, Face, desk};
use crate::state::{Kept, Shows, State, when};

pub const WIDTH: u32 = 396;
/// The most of them at once: the rest are kept for the centre.
const MOST: usize = 4;
/// Whose the desktop's own are.
pub const OWN: &str = "bek-shell";

#[derive(Default)]
pub struct Toasts {
    pub desk: Desk,
    /// At the screen's foot, not at its top.
    pub at_foot: bool,
}

impl Face for Toasts {
    desk!();
}

impl App for Toasts {
    type Msg = Order;

    fn view(&self) -> Node<Order> {
        let state = &self.desk.state;
        let shown = state.notices.iter().filter(|kept| kept.shows != Shows::No).take(MOST);
        let each = shown.map(|kept| notice(kept, state, &self.desk.art, |order| order));
        let pile = Node::new("x-toasts").class_if("foot", self.at_foot);
        pile.child(Node::new("x-pile").attr("id", "pile").children(each))
    }

    fn update(&mut self, order: Order) {
        self.desk.order(order);
    }

    fn style() -> &'static str {
        STYLE
    }
}

/// A notification: whose, what it says, and its buttons. A click on it is
/// its `default` action, and one on its cross puts it away; `send` makes the
/// page's message of either.
pub fn notice<M: Clone + 'static>(
    kept: &Kept,
    state: &State,
    art: &Art,
    send: fn(Order) -> M,
) -> Node<M> {
    let notice = &kept.notice;
    let id = notice.id;
    let program = state.program_of(&notice.entry);
    let icon_name = [&notice.icon, &program.icon].into_iter().find(|name| !name.is_empty());
    let whose = match notice.entry.as_str() {
        OWN => "Bek",
        "" => &notice.app,
        _ => &program.title,
    };
    let head = Node::new("x-hbox")
        .class("whose")
        .child(art.picture(icon_name.map_or("", |name| name), 18, "notifications"))
        .child(Node::new("span").text(whose))
        .child(Node::new("small").text(when(kept.came, state.now)))
        .child(round("close", t("put-away"), send(Order::PutAway(id))));
    let words = Node::new("x-text")
        .child(Node::new("b").text(notice.title.clone()))
        .child_if((!notice.text.is_empty()).then(|| Node::new("p").text(notice.text.clone())))
        .child_if(notice.progress.map(|percent| progress(percent as f32 / 100.0)));
    let picture = kept.picture.as_ref().map(|name| art.picture(name, 52, "photo"));
    let actions = notice.actions.iter().filter(|(name, _)| name != "default");
    let buttons = actions.map(|(name, title)| {
        Node::new("button")
            .class("quiet small")
            .text(title.clone())
            .on_tap(send(Order::Press(id, name.clone())))
    });
    let buttons: Vec<Node<M>> = buttons.collect();
    Node::new("x-notice")
        .key(id.to_string())
        .class_if("urgent", notice.weight == Weight::Urgent)
        .attr("role", "button")
        .child(head)
        .child(Node::new("x-hbox").class("said").child(words).child_if(picture))
        .child_if((!buttons.is_empty()).then(|| Node::new("x-buttons").children(buttons)))
        .on_tap(send(Order::Press(id, "default".to_owned())))
}

/// No notifications.
pub fn none<M>() -> Node<M> {
    Node::new("x-hbox")
        .class("nothing")
        .child(icon("notifications_none"))
        .child(Node::new("span").text(t("no-notifications")))
}
