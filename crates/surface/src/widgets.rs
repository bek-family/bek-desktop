//! A page of Bek UI's widgets that a program draws itself: a panel, the
//! launcher, the settings. The program's state, its view and its messages
//! are bek-sdk's `ui::App`; this keeps its page, and the page in a window.

use std::time::Instant;

use bek_sdk::ui::App;
use bek_sdk::ui::native::{Dom, Happened, Id, Shown};
use page::dom::{Document, ROOT};
use page::{Change, Images};
use render::{Bitmap, Fonts};

use crate::{Act, Answer, PageView, Parts, Shows, What};

/// The program's page as the widgets write on it.
struct Tree<'a>(&'a mut Document);

impl Tree<'_> {
    /// What did not fit the page said once, and gone on without.
    fn put(done: Result<(), page::dom::Limit>) {
        if let Err(limit) = done {
            log::warn!("the page has no more room: {}", limit.sentence());
        }
    }
}

impl Dom for Tree<'_> {
    fn root(&mut self) -> Id {
        ROOT
    }

    fn create(&mut self, tag: &str) -> Id {
        self.0.create_element(tag).unwrap_or_else(|limit| {
            log::warn!("the page has no more room: {}", limit.sentence());
            Id::MAX
        })
    }

    fn set_text(&mut self, node: Id, text: &str) {
        Self::put(self.0.set_text(node, text));
    }

    fn set_attribute(&mut self, node: Id, name: &str, value: &str) {
        Self::put(self.0.set_attribute(node, name, value));
    }

    fn remove_attribute(&mut self, node: Id, name: &str) {
        Self::put(self.0.remove_attribute(node, name));
    }

    fn append(&mut self, parent: Id, child: Id) {
        Self::put(self.0.append_child(parent, child));
    }

    fn insert_before(&mut self, parent: Id, child: Id, before: Id) {
        Self::put(self.0.insert_before(parent, child, Some(before)));
    }

    fn release(&mut self, node: Id) {
        self.0.release(node);
    }

    fn listen(&mut self, node: Id, kind: &str) {
        Self::put(self.0.listen(node, kind));
    }

    fn unlisten(&mut self, node: Id, kind: &str) {
        Self::put(self.0.unlisten(node, kind));
    }

    fn focus(&mut self, node: Id) {
        self.0.focus(node);
    }
}

/// Pictures the program puts on its page: each by the number an `img` names
/// it by (`src="3"`).
#[derive(Default)]
pub struct Fill {
    images: Images,
}

impl Fill {
    /// A picture of its own number from now on.
    pub fn insert(&mut self, picture: Bitmap) -> u32 {
        self.images.insert(picture)
    }

    /// Another picture in the place of that number's.
    pub fn replace(&mut self, number: u32, picture: Bitmap) -> bool {
        self.images.replace(number, picture)
    }
}

/// A page of widgets in a window.
pub struct Widgets<A: App> {
    document: Document,
    pub pictures: Fill,
    shown: Shown<A>,
    view: PageView,
}

impl<A: App> Widgets<A> {
    /// `app` on a page of its own, in its own look (`App::style`).
    pub fn new(app: A, shows: Shows) -> Self {
        let mut document = Document::new();
        match document.add_stylesheet(A::style()) {
            Ok((_, warnings)) => warnings.iter().for_each(|it| log::warn!("its style: {it}")),
            Err(limit) => log::error!("its style is too long: {}", limit.sentence()),
        }
        let page = Shown::new(app, &mut Tree(&mut document));
        let view = PageView::new(&mut document, shows, Instant::now());
        Self { document, pictures: Fill::default(), shown: page, view }
    }

    #[must_use]
    pub fn app(&self) -> &A {
        self.shown.app()
    }

    /// The program's state changed, and its page where it then differs.
    pub fn change<T>(&mut self, change: impl FnOnce(&mut A) -> T) -> T {
        self.shown.change(&mut Tree(&mut self.document), change)
    }

    /// `message` given to the program's state, as a tap gives it.
    pub fn send(&mut self, message: A::Msg) {
        self.change(|app| app.update(message));
    }

    #[must_use]
    pub fn view(&self) -> &PageView {
        &self.view
    }

    #[must_use]
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Where the element of that `id` is in the window, in its own pixels, as
    /// it was last drawn: left, top, width, height.
    #[must_use]
    pub fn place_of(&self, id: &str) -> Option<(i32, i32, i32, i32)> {
        let element = self.document.element_by_id(id)?;
        let viewport = self.view.viewport();
        let place = page::on_screen(&self.document, element, viewport)?;
        let own = |length: f32| (length / viewport.factor()).round() as i32;
        Some((own(place.x), own(place.y), own(place.width), own(place.height)))
    }

    pub fn resize(&mut self, size: (u32, u32), scale: f32) {
        self.view.resize(size, scale);
    }

    pub fn set_shows(&mut self, shows: Shows) {
        self.view.set_shows(shows);
    }

    /// Something that happened to the window done to the page, and what the
    /// page makes of it told to the program's state. Esc is the state's to
    /// answer, when it takes Back.
    pub fn happened(&mut self, fonts: &mut Fonts, what: &What) -> Answer {
        let mut parts =
            Parts { document: &mut self.document, images: &self.pictures.images, fonts };
        let mut answer = self.view.happened(&mut parts, what, Instant::now());
        if answer.back {
            answer.back = !page::back(&mut self.document);
        }
        self.tell();
        answer
    }

    /// What a screen reader did done to the page.
    pub fn act(&mut self, fonts: &mut Fonts, act: Act) {
        let mut parts =
            Parts { document: &mut self.document, images: &self.pictures.images, fonts };
        self.view.act(&mut parts, act);
        self.tell();
    }

    /// What moves by itself moved on to now.
    pub fn go_on(&mut self, fonts: &mut Fonts) {
        let mut parts =
            Parts { document: &mut self.document, images: &self.pictures.images, fonts };
        self.view.go_on(&mut parts, Instant::now());
        self.tell();
    }

    fn tell(&mut self) {
        let events = self.document.take_events();
        let happened = events.iter().map(|event| Happened {
            kind: &event.kind,
            target: event.target,
            current: event.current,
            value: &event.value,
            x: event.x,
            y: event.y,
        });
        self.shown.tell(&mut Tree(&mut self.document), happened);
    }

    #[must_use]
    pub fn wants_drawing(&self) -> bool {
        self.view.wants_drawing(&self.document, Instant::now())
    }

    #[must_use]
    pub fn next_wake(&self) -> Option<Instant> {
        self.view.next_wake()
    }

    /// The page drawn; what of it changed. What it tells its state as it
    /// shows (a row come in sight) is told, for the next frame.
    pub fn draw(&mut self, fonts: &mut Fonts) -> Option<Change> {
        let mut parts =
            Parts { document: &mut self.document, images: &self.pictures.images, fonts };
        let change = self.view.draw(&mut parts, Instant::now());
        self.tell();
        change
    }

    /// Where the caret is, for the input method.
    #[must_use]
    pub fn caret(&mut self, fonts: &mut Fonts) -> Option<(render::Rect, bool)> {
        let mut parts =
            Parts { document: &mut self.document, images: &self.pictures.images, fonts };
        self.view.caret(&mut parts)
    }

    /// Its page as words, for a test to read.
    #[must_use]
    pub fn text(&self) -> String {
        self.document.text_content(ROOT)
    }
}
