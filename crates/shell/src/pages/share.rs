//! What an app shares, and with whom: the Bek apps that take it, the file
//! manager, the clipboard.

use bek_protocol::bus::Shared;
use bek_sdk::ui::{App, Node, icon};
use bek_surface::words::{t, t_with};

use super::{STYLE, over};
use crate::order::{Order, ShareTo};
use crate::sheet::{Desk, Face, desk};

pub const SIZE: (u32, u32) = (560, 460);

#[derive(Default)]
pub struct Share {
    pub desk: Desk,
    pub shared: Shared,
    /// The apps that take it: each its name, its title, its icon.
    pub takers: Vec<(String, String, String)>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Nothing,
    Beside,
    To(ShareTo),
}

impl Face for Share {
    desk!();
}

impl App for Share {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        let what = match (&self.shared.words, &self.shared.files[..]) {
            (_, [(_, name)]) => name.clone(),
            (_, files @ [_, ..]) => t_with("files", &[("count", files.len().into())]),
            (words, []) => words.clone().unwrap_or_default(),
        };
        let one = |picture: Node<Msg>, title: String, to: ShareTo| {
            Node::new("x-tilebox")
                .attr("role", "button")
                .child(picture)
                .child(Node::new("span").text(title))
                .on_tap(Msg::To(to))
        };
        let apps = self.takers.iter().map(|(name, title, icon)| {
            let picture = self.desk.art.picture(icon, 48, "widgets");
            one(picture, title.clone(), ShareTo::App(name.clone()))
        });
        let tile = |glyph: &str| Node::new("x-tile").child(icon(glyph));
        let has_files = !self.shared.files.is_empty();
        let folder =
            has_files.then(|| one(tile("folder_open"), t("show-in-folder"), ShareTo::Folder));
        let copy = one(tile("content_copy"), t("copy"), ShareTo::Clipboard);
        let card = Node::new("x-popcard")
            .child(Node::new("h2").text(t("share")))
            .child(Node::new("p").class("what").text(what))
            .child(Node::new("x-wrap").children(apps).child_if(folder).child(copy));
        over("middle", card, (Msg::Beside, Msg::Nothing))
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Nothing => {}
            Msg::Beside => self.desk.order(Order::Close),
            Msg::To(to) => {
                self.desk.order(Order::Close);
                self.desk.order(Order::Share(to));
            }
        }
    }

    fn style() -> &'static str {
        STYLE
    }
}
