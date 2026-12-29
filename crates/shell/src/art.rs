//! Pictures on the shell's pages: a page names one, and it is drawn on a
//! thread of its own and put in as it is ready, so that a panel never waits
//! for an icon.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{Sender, channel};

use bek_sdk::ui::{Node, icon};
use bek_services::icons::{Drawn, Icons, draw};
use bek_surface::{Fill, Widgets};
use render::Bitmap;

use crate::news::{News, Post};
use crate::sheet::Face;

/// A picture: an icon's name, a file's path, or a number given to one that is
/// here already; and its longer side in the screen's pixels.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Named {
    pub name: String,
    pub side: u32,
}

/// The pictures of one page: those on it, and those it asked for.
#[derive(Default)]
pub struct Art {
    on_page: RefCell<HashMap<Named, Option<u32>>>,
    wanted: RefCell<Vec<Named>>,
    scale: Cell<f32>,
}

impl Art {
    /// The picture `name` as a square of `side` of the page's pixels; while
    /// it is not there, or when there is none, the icon `instead`.
    pub fn picture<M>(&self, name: &str, side: u32, instead: &str) -> Node<M> {
        self.sized(name, (side, side), instead)
    }

    /// The same as a box of its own shape: the whole picture in it.
    pub fn sized<M>(&self, name: &str, size: (u32, u32), instead: &str) -> Node<M> {
        let (width, height) = size;
        let side = width.max(height);
        let style = format!("width:{width}px;height:{height}px");
        let scale = self.scale.get().max(1.0);
        let named = Named { name: name.to_owned(), side: (side as f32 * scale).ceil() as u32 };
        let known = self.on_page.borrow().get(&named).copied();
        if known.is_none() {
            self.wanted.borrow_mut().push(named);
        }
        if let Some(number) = known.flatten() {
            return Node::new("img")
                .attr("src", number.to_string())
                .attr("style", format!("{style};object-fit:contain"));
        }
        Node::new("x-tile").class("none").attr("style", style).child(icon(instead))
    }

    pub fn set_scale(&self, scale: f32) {
        self.scale.set(scale);
    }
}

/// Every picture drawn, for all pages.
pub struct Gallery {
    drawn: HashMap<Named, Option<Drawn>>,
    asked: HashSet<Named>,
    draw: Sender<Named>,
    given: u64,
}

impl Gallery {
    pub fn new(post: Post) -> Self {
        let (draw, asked) = channel::<Named>();
        bek_services::aside("pictures", move || {
            let mut icons: Option<Icons> = None;
            for named in asked {
                let Named { name, side } = &named;
                let path = Path::new(name);
                let drawn = if path.is_absolute() {
                    self::draw(path, *side)
                } else {
                    icons.get_or_insert_with(Icons::new).get(name, *side).cloned()
                };
                post.put(News::Drawn(named, drawn));
            }
        });
        Self { drawn: HashMap::new(), asked: HashSet::new(), draw, given: 0 }
    }

    /// A picture that is here already, for a page to name: its name.
    pub fn give(&mut self, picture: Drawn) -> String {
        self.given += 1;
        let name = format!("given:{}", self.given);
        self.drawn.insert(Named { name: name.clone(), side: 0 }, Some(picture));
        name
    }

    /// A picture given that no page shows any more.
    pub fn forget(&mut self, name: &str) {
        self.drawn.retain(|named, _| named.name != name);
    }

    pub fn came(&mut self, named: Named, drawn: Option<Drawn>) {
        self.drawn.insert(named, drawn);
    }

    /// What the page asked for and is here put on it, the rest asked for.
    pub fn hang<A: Face>(&mut self, page: &mut Widgets<A>) {
        let art = page.app().desk().art.clone();
        let mut came = false;
        let wanted = std::mem::take(&mut *art.wanted.borrow_mut());
        let mut waits = Vec::new();
        for named in wanted {
            if art.on_page.borrow().contains_key(&named) {
                continue;
            }
            let given = Named { name: named.name.clone(), side: 0 };
            let Some(drawn) = self.drawn.get(&named).or_else(|| self.drawn.get(&given)) else {
                if self.asked.insert(named.clone()) {
                    // The thread ends with the program.
                    _ = self.draw.send(named.clone());
                }
                waits.push(named);
                continue;
            };
            let number = drawn.as_ref().and_then(|drawn| put(&mut page.pictures, drawn));
            art.on_page.borrow_mut().insert(named, number);
            came = true;
        }
        art.wanted.borrow_mut().extend(waits);
        if came {
            page.change(|_| ());
        }
    }
}

fn put(pictures: &mut Fill, drawn: &Drawn) -> Option<u32> {
    let bitmap = Bitmap::from_premultiplied(drawn.width, drawn.height, drawn.rgba.clone())?;
    Some(pictures.insert(bitmap))
}
