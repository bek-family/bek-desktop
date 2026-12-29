//! A window's page for who cannot see it: its things, as `page::reading`
//! has them, told to the session's screen reader by AccessKit, and what the
//! person does by that done to the page. Until a screen reader asks, nothing
//! of it is made.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use accesskit::{
    Action, ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, Node, NodeId,
    Rect as Box2, Role as Kind, Toggled, TreeId, TreeInfo, TreeUpdate,
};
use accesskit_unix::Adapter;
use page::Viewport;
use page::dom::Document;
use page::reading::{self, Role, Thing};

use crate::Waker;

/// The window itself; no node of a page has this number.
const WINDOW: NodeId = NodeId(u64::MAX);

/// Something done by a screen reader, to the page's node of that number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Press(u32),
    Focus(u32),
    /// A slider, or a choice, one step on or back.
    Step(u32, bool),
    Show(u32),
}

#[derive(Default)]
struct Asked {
    wanted: AtomicBool,
    acts: Mutex<Vec<Act>>,
}

struct Handler(Arc<Asked>, Waker);

impl ActivationHandler for Handler {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        self.0.wanted.store(true, Ordering::Relaxed);
        self.1.wake();
        None
    }
}

impl DeactivationHandler for Handler {
    fn deactivate_accessibility(&mut self) {
        self.0.wanted.store(false, Ordering::Relaxed);
    }
}

impl ActionHandler for Handler {
    fn do_action(&mut self, request: ActionRequest) {
        let Ok(node) = u32::try_from(request.target_node.0) else {
            return;
        };
        let act = match request.action {
            Action::Click => Act::Press(node),
            Action::Focus => Act::Focus(node),
            Action::Increment => Act::Step(node, true),
            Action::Decrement => Act::Step(node, false),
            Action::ScrollIntoView => Act::Show(node),
            _ => return,
        };
        if let Ok(mut acts) = self.0.acts.lock() {
            acts.push(act);
        }
        self.1.wake();
    }
}

/// What tells a screen reader of the window.
pub struct Reader {
    adapter: Adapter,
    asked: Arc<Asked>,
    title: String,
}

impl Reader {
    #[must_use]
    pub fn new(title: &str, waker: &Waker) -> Self {
        let asked = Arc::new(Asked::default());
        let handler = || Handler(asked.clone(), waker.clone());
        let adapter = Adapter::new(handler(), handler(), handler());
        Self { adapter, asked, title: title.to_owned() }
    }

    /// Whether a screen reader asked for the page and has none of it yet.
    #[must_use]
    pub fn wants(&self) -> bool {
        self.asked.wanted.swap(false, Ordering::Relaxed)
    }

    /// The page told, as it was just drawn.
    pub fn read(&mut self, document: &Document, viewport: Viewport) {
        let title = &self.title;
        self.adapter.update_if_active(|| tree(title, document, viewport));
    }

    /// The window has the keyboard, or not any more.
    pub fn set_focused(&mut self, focused: bool) {
        self.adapter.update_window_focus_state(focused);
    }

    /// What was done by the screen reader since it was last asked.
    #[must_use]
    pub fn take_acts(&self) -> Vec<Act> {
        self.asked.acts.lock().map(|mut acts| std::mem::take(&mut *acts)).unwrap_or_default()
    }
}

/// The whole page, a thing after another as they are read.
fn tree(title: &str, document: &Document, viewport: Viewport) -> TreeUpdate {
    let things = reading::things(document);
    let mut nodes = Vec::with_capacity(things.len() + 1);
    let mut window = Node::new(Kind::Window);
    window.set_label(title);
    window.set_children(things.iter().map(|thing| NodeId(thing.node.into())).collect::<Vec<_>>());
    nodes.push((WINDOW, window));
    nodes.extend(things.iter().map(|thing| node(document, viewport, thing)));
    let focus = document.focused.map(|id| NodeId(id.into()));
    let focus = focus.filter(|focus| nodes.iter().any(|(id, _)| id == focus)).unwrap_or(WINDOW);
    TreeUpdate { nodes, tree: Some(TreeInfo::new(WINDOW)), tree_id: TreeId::ROOT, focus }
}

fn node(document: &Document, viewport: Viewport, thing: &Thing) -> (NodeId, Node) {
    let mut node = Node::new(kind_of(thing));
    node.set_label(thing.name.clone());
    if thing.name.is_empty()
        && let Some(icon) = &thing.icon
    {
        node.set_label(icon.replace('_', " "));
    }
    if let Some(value) = thing.value.as_ref().filter(|_| !thing.secret) {
        node.set_value(value.clone());
    }
    if let Some(on) = thing.on {
        node.set_toggled(Toggled::from(on));
    }
    if thing.chosen {
        node.set_selected(true);
    }
    if thing.disabled {
        node.set_disabled();
    }
    if let Some(place) = page::on_screen(document, thing.place, viewport) {
        let [x, y] = [place.x, place.y].map(f64::from);
        let [right, bottom] = [place.right(), place.bottom()].map(f64::from);
        node.set_bounds(Box2 { x0: x, y0: y, x1: right, y1: bottom });
    }
    if thing.role.takes_tap() && !thing.disabled {
        node.add_action(Action::Click);
        node.add_action(Action::Focus);
        node.add_action(Action::ScrollIntoView);
    }
    if thing.role == Role::Slider {
        node.add_action(Action::Increment);
        node.add_action(Action::Decrement);
    }
    (NodeId(thing.node.into()), node)
}

fn kind_of(thing: &Thing) -> Kind {
    match thing.role {
        Role::Button => Kind::Button,
        Role::Switch => Kind::Switch,
        Role::Choice => Kind::RadioButton,
        Role::Tab => Kind::Tab,
        Role::Slider => Kind::Slider,
        Role::Field if thing.secret => Kind::PasswordInput,
        Role::Field => Kind::TextInput,
        Role::Menu => Kind::ComboBox,
        Role::Heading => Kind::Heading,
        Role::Link => Kind::Link,
        Role::Picture => Kind::Image,
        Role::Progress => Kind::ProgressIndicator,
        Role::Text => Kind::Label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use page::{Images, dom};
    use render::{Canvas, Fonts, Rect};

    #[test]
    fn a_page_is_told_thing_by_thing_and_a_password_never() {
        let mut document = Document::new();
        let markup = "<h1>Parol</h1><button id='go'>Kirish</button>\
                      <input id='word' type='password' value='sirli'>";
        document.set_markup(dom::ROOT, markup).unwrap().unwrap();
        let viewport = Viewport::new(Rect::new(0.0, 0.0, 300.0, 300.0), false);
        let (mut canvas, mut fonts) = (Canvas::new(300, 300), Fonts::new());
        page::draw(&mut document, viewport, &mut canvas, &mut fonts, &Images::default());
        let update = tree("Bek", &document, viewport);
        let of = |id: &str| {
            let id = NodeId(document.element_by_id(id).unwrap().into());
            update.nodes.iter().find(|(node, _)| *node == id).map(|(_, node)| node.clone()).unwrap()
        };
        assert_eq!((of("go").role(), of("go").label()), (Kind::Button, Some("Kirish")));
        assert!(of("go").bounds().is_some());
        assert_eq!((of("word").role(), of("word").value()), (Kind::PasswordInput, None));
    }
}
