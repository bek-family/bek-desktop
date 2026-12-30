use super::*;
use crate::look::Look;
use crate::{Button, Key, Keysym, Modifiers};
use page::dom;

const PAGE: &str = "<input id='name'><button id='go'>Go</button><div id='tall'></div>";
const SHEET: &str = "body { margin: 0; } input, button { height: 40px; width: 200px; } \
    button { display: block; } #tall { height: 2000px; }";

struct Window {
    document: Document,
    images: Images,
    fonts: Fonts,
    view: PageView,
    now: Instant,
}

impl Window {
    fn new(scale: f32) -> Self {
        let mut document = Document::new();
        document.set_markup(dom::ROOT, PAGE).unwrap().unwrap();
        document.add_stylesheet(SHEET).unwrap();
        let go = document.element_by_id("go").unwrap();
        document.listen(go, "click").unwrap();
        let shows = Look::default().window(false);
        let now = Instant::now();
        let mut view = PageView::new(&mut document, shows, now);
        view.resize(((300.0 * scale) as u32, (400.0 * scale) as u32), scale);
        let mut window =
            Self { document, images: Images::default(), fonts: Fonts::new(), view, now };
        window.draw();
        window
    }

    fn draw(&mut self) -> Option<Change> {
        let Self { document, images, fonts, view, now } = self;
        view.draw(&mut Parts { document, images, fonts }, *now)
    }

    fn does(&mut self, what: &What) -> Answer {
        let Self { document, images, fonts, view, now } = self;
        *now += Duration::from_millis(20);
        view.happened(&mut Parts { document, images, fonts }, what, *now)
    }

    fn click(&mut self, at: (f32, f32)) {
        self.does(&What::Press { button: Button::Left, at });
        self.does(&What::Release { button: Button::Left, at });
        self.now += Duration::from_secs(1);
    }

    fn key(&mut self, symbol: Keysym, text: &str, control: bool) -> Answer {
        let letter = symbol.key_char().filter(char::is_ascii_alphabetic);
        let held = Modifiers { control, ..Modifiers::default() };
        let text = Some(text.to_owned()).filter(|text| !text.is_empty() && !control);
        self.does(&What::Key(Key { symbol, text, letter, held, repeated: false }))
    }

    fn name(&self) -> String {
        self.document.value(self.document.element_by_id("name").unwrap())
    }

    fn scrolled(&self) -> f32 {
        self.document.scroll.get(&dom::ROOT).map_or(0.0, |scroll| scroll.1)
    }
}

#[test]
fn a_click_is_a_tap_where_it_is_at_any_scale() {
    for scale in [1.0, 1.25, 2.0] {
        let mut window = Window::new(scale);
        window.click((20.0, 60.0));
        let events = window.document.take_events();
        assert_eq!(events.iter().filter(|event| event.kind == "click").count(), 1, "{scale}");
    }
}

#[test]
fn a_file_is_opened_by_a_click_and_taken_out_by_the_button_moved() {
    let mut window = Window::new(1.0);
    let go = window.document.element_by_id("go").unwrap();
    window.document.set_attribute(go, "data-file", "Pictures/a.jpg").unwrap();
    window.click((20.0, 60.0));
    assert_eq!(window.document.take_events().len(), 1, "a click still");
    window.does(&What::Press { button: Button::Left, at: (20.0, 60.0) });
    assert_eq!(window.does(&What::Pointer { at: (22.0, 60.0) }).file, None, "not far enough");
    let taken = window.does(&What::Pointer { at: (60.0, 60.0) });
    assert_eq!(taken.file.as_deref(), Some("Pictures/a.jpg"));
    assert_eq!(window.does(&What::Pointer { at: (90.0, 60.0) }).file, None, "once");
    assert!(window.document.take_events().is_empty(), "and no click");
}

#[test]
fn what_is_written_in_a_field_is_edited_copied_and_brought_back() {
    let mut window = Window::new(1.0);
    window.click((20.0, 20.0));
    for letter in ["o", "ʻ", "z"] {
        window.key(Keysym::o, letter, false);
    }
    assert_eq!(window.name(), "oʻz");
    window.key(Keysym::a, "a", true);
    let copied = window.key(Keysym::c, "c", true).copy.unwrap();
    assert_eq!(copied.text.as_deref(), Some("oʻz"));
    assert!(window.key(Keysym::v, "v", true).paste);
    window.does(&What::Pasted(Content::text("gʻoz")));
    assert_eq!(window.name(), "gʻoz", "in place of what was selected");
    window.key(Keysym::z, "z", true);
    assert_eq!(window.name(), "oʻz");
}

#[test]
fn letters_in_the_making_give_way_to_what_becomes_of_them() {
    let mut window = Window::new(1.0);
    window.click((20.0, 20.0));
    window.does(&What::Composing("ni".to_owned()));
    assert_eq!(window.name(), "ni");
    window.does(&What::Composing(String::new()));
    window.does(&What::Typed("你".to_owned()));
    assert_eq!(window.name(), "你");
    window.does(&What::TakeBack { before: "你".len(), after: 0 });
    assert_eq!(window.name(), "");
}

#[test]
fn the_wheel_scrolls_and_esc_is_back() {
    let mut window = Window::new(1.0);
    let steps = (0.0, 1.0);
    window.does(&What::Scroll { at: (50.0, 200.0), by: (0.0, 15.0), steps, ended: false });
    while let Some(at) = window.view.wheel.next_frame() {
        window.now = at.max(window.now);
        let Window { document, images, fonts, view, now } = &mut window;
        view.go_on(&mut Parts { document, images, fonts }, *now);
    }
    assert!(window.scrolled() > 40.0, "{}", window.scrolled());
    assert!(window.key(Keysym::Escape, "", false).back);
}

#[test]
fn a_page_that_does_not_change_is_not_drawn_again() {
    let mut window = Window::new(1.0);
    assert!(!window.view.wants_drawing(&window.document, window.now));
    assert_eq!(window.view.next_wake(), None, "nothing to wake for");
    window.does(&What::Pointer { at: (20.0, 60.0) });
    assert!(window.view.wants_drawing(&window.document, window.now), "the button is hovered");
    let change = window.draw().unwrap();
    let area: u32 = change.places.iter().map(|cells| cells.width * cells.height).sum();
    assert!(area < 300 * 400 / 4, "only where it is: {change:?}");
}
