//! The pointer and fingers on a page: the left button is a finger's tap, held
//! and moved it is a finger that moves, on a field it selects; the right one
//! is a finger held long. What is selected is taken elsewhere by the button
//! put down on it and moved, and so is a file, by an element that names it.

use std::time::{Duration, Instant};

use page::desktop::hover;
use page::dom::{Document, Element, Node, NodeId};

use super::{Answer, PageView, Parts};
use crate::{Button, Content, What};

/// How far the button is moved while it is down before it is no click, in the
/// page's pixels.
const STILL: f32 = 5.0;
/// How soon a click follows another to be its second.
const AGAIN: Duration = Duration::from_millis(400);
/// How long a finger is held on a touch screen to be held.
const HELD: Duration = Duration::from_millis(500);

/// What is down on the page.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Does {
    #[default]
    Nothing,
    /// Down where it was put, and not moved: a click if it is lifted now.
    Waits,
    /// Selecting in a field.
    Selects,
    /// Down on what is selected: moved, it is dragged out of the page.
    Carries,
    /// Down on a file: moved, it is dragged out of the page; lifted, it is a
    /// click.
    Takes,
    /// A finger that moves.
    Moves,
    /// Held long, or taken: its lift does nothing.
    Done,
}

/// The button or the finger that is down.
#[derive(Clone, Copy, Debug, Default)]
pub struct Down {
    does: Does,
    from: (f32, f32),
    at: (f32, f32),
    /// The fingers on a touch screen, the first of which is as the button.
    fingers: [Option<(i32, (f32, f32))>; 2],
    /// When it is held long.
    holds_at: Option<Instant>,
    /// The last click: when, where, and the how manieth in a row.
    last: Option<(Instant, (f32, f32), u32)>,
}

impl Down {
    pub fn holds_at(&self) -> Option<Instant> {
        self.holds_at.filter(|_| self.does == Does::Waits)
    }
}

impl PageView {
    pub(super) fn pointed(&mut self, parts: &mut Parts<'_>, what: &What, now: Instant) -> Answer {
        let scale = self.viewport.factor();
        let on = |at: &(f32, f32)| (at.0 * scale, at.1 * scale);
        match what {
            What::Pointer { at } => return self.moved(parts, on(at), now),
            What::PointerLeft => {
                self.dirty |= hover(parts.document, self.viewport, parts.fonts, None).0;
            }
            What::Press { button: Button::Left, at } => self.put(parts, on(at), (now, false)),
            What::Release { button: Button::Left, at } => self.lifted(parts, on(at), now),
            What::Press { button: Button::Right, at } => self.asked(parts, on(at), now),
            What::Press { button: Button::Back, .. } => {
                return Answer { back: true, ..Answer::default() };
            }
            What::Scroll { at, by, steps, ended } => {
                self.scrolled(parts, on(at), (*by, *steps, *ended), now);
            }
            What::TouchDown { finger, at } => self.touched(parts, (*finger, on(at)), now),
            What::TouchMoved { finger, at } => self.touch_moved(parts, (*finger, on(at)), now),
            What::TouchUp { finger } => self.touch_lifted(parts, *finger, now),
            What::TouchTaken => {
                self.dirty |= self.drag.taken(parts.document);
                self.down = Down::default();
            }
            _ => {}
        }
        Answer::default()
    }

    /// The button put down, or a finger (`touch`).
    fn put(&mut self, parts: &mut Parts<'_>, at: (f32, f32), (now, touch): (Instant, bool)) {
        self.stop_scrolling();
        self.desktop.leave(parts.document);
        let near = |was: (f32, f32)| (was.0 - at.0).hypot(was.1 - at.1) <= self.still();
        let again =
            self.down.last.filter(|(when, was, _)| now.duration_since(*when) < AGAIN && near(*was));
        let count = again.map_or(1, |(_, _, count)| count + 1);
        self.down.last = Some((now, at, count));
        (self.down.from, self.down.at) = (at, at);
        self.down.holds_at = touch.then(|| now + HELD);
        self.dirty = true;
        let Parts { document, fonts, .. } = parts;
        let under = page::element_at(document, self.viewport, fonts, at);
        document.pressed = under;
        if self.drag.put(document, self.viewport, fonts, at) {
            self.down.does = Does::Moves;
            return;
        }
        let writes = |element: &Element| element.is_field() && element.input_type() != "range";
        let field = under.and_then(|id| document.node(id)).and_then(Node::element);
        let on_page = (&**document, self.viewport, &mut **fonts);
        let carries = !touch
            && count == 1
            && self.editor.selected_text(document).is_some()
            && self.editor.is_selected_at(on_page, at);
        self.down.does = if carries {
            Does::Carries
        } else if !touch && field.is_some_and(writes) {
            self.editor.press((document, self.viewport, fonts), at, (count, false), now);
            Does::Selects
        } else if !touch && file_of(document, under).is_some() {
            Does::Takes
        } else {
            Does::Waits
        };
    }

    fn still(&self) -> f32 {
        STILL * self.viewport.factor()
    }

    /// The pointer moved, the button down or not.
    fn moved(&mut self, parts: &mut Parts<'_>, at: (f32, f32), now: Instant) -> Answer {
        let Parts { document, fonts, .. } = parts;
        if self.down.does == Does::Nothing {
            let (changed, pointer) = hover(document, self.viewport, fonts, Some(at));
            self.dirty |= changed;
            return Answer { pointer: Some(pointer), ..Answer::default() };
        }
        if matches!(self.down.does, Does::Carries | Does::Takes) {
            return self.carried(parts, at);
        }
        self.dragged(parts, at, now);
        Answer::default()
    }

    /// What was selected, or a file, once the button put down on it moved
    /// away: the compositor has the button from here on, and tells nothing of
    /// its release.
    fn carried(&mut self, parts: &mut Parts<'_>, at: (f32, f32)) -> Answer {
        let from = self.down.from;
        if (at.0 - from.0).hypot(at.1 - from.1) <= self.still() {
            return Answer::default();
        }
        let Parts { document, fonts, .. } = parts;
        (document.pressed, self.dirty) = (None, true);
        if std::mem::take(&mut self.down.does) == Does::Takes {
            let under = page::element_at(document, self.viewport, fonts, from);
            return Answer { file: file_of(document, under), ..Answer::default() };
        }
        let drag = self.editor.selected_text(document).map(Content::text);
        Answer { drag, ..Answer::default() }
    }

    /// What is down moved to `at`.
    fn dragged(&mut self, parts: &mut Parts<'_>, at: (f32, f32), now: Instant) {
        let Parts { document, fonts, .. } = parts;
        let mut from = self.down.at;
        match self.down.does {
            Does::Nothing | Does::Done | Does::Carries | Does::Takes => return,
            Does::Selects => {
                self.dirty |= self.editor.drag((document, self.viewport, fonts), at, now);
                return;
            }
            Does::Waits => {
                from = self.down.from;
                if (at.0 - from.0).hypot(at.1 - from.1) <= self.still() {
                    return;
                }
                self.down.does = Does::Moves;
                document.pressed = None;
            }
            Does::Moves => {}
        }
        self.down.at = at;
        let by = (at.0 - from.0, at.1 - from.1);
        self.dirty |= self.drag.moved(document, self.viewport, fonts, at, by);
        if let Some(way) = self.drag.way() {
            self.flick.moved(way.of(by), now);
        }
    }

    /// The button let go, or the finger lifted.
    fn lifted(&mut self, parts: &mut Parts<'_>, at: (f32, f32), now: Instant) {
        let Parts { document, fonts, .. } = parts;
        document.pressed = None;
        self.dirty = true;
        match std::mem::take(&mut self.down.does) {
            Does::Nothing | Does::Done => {}
            Does::Waits | Does::Selects | Does::Takes => {
                page::tap(document, self.viewport, fonts, self.down.from);
                self.editor.follow(document, now);
            }
            Does::Carries => {
                let from = self.down.from;
                self.editor.press((document, self.viewport, fonts), from, (1, false), now);
            }
            Does::Moves => {
                if self.drag.way().is_some() {
                    self.flick.released(self.down.from, now, self.viewport.factor());
                    self.drag.released(document);
                } else {
                    self.drag.let_go(document, now, self.shows.pace);
                }
            }
        }
        hover(document, self.viewport, fonts, Some(at));
    }

    /// The right button: what a finger held there does; in a field, the caret
    /// is put there.
    fn asked(&mut self, parts: &mut Parts<'_>, at: (f32, f32), now: Instant) {
        let Parts { document, fonts, .. } = parts;
        self.desktop.leave(document);
        self.dirty = true;
        if !page::hold(document, self.viewport, fonts, at) {
            self.editor.context((document, self.viewport, fonts), at, now);
        }
    }

    /// A finger held where it was put down.
    pub(super) fn held(&mut self, parts: &mut Parts<'_>) {
        let Parts { document, fonts, .. } = parts;
        self.down.holds_at = None;
        self.dirty = true;
        if page::hold(document, self.viewport, fonts, self.down.from) {
            (self.down.does, document.pressed) = (Does::Done, None);
        }
    }

    fn touched(&mut self, parts: &mut Parts<'_>, finger: (i32, (f32, f32)), now: Instant) {
        match self.down.fingers {
            [None, _] => {
                self.down.fingers[0] = Some(finger);
                self.put(parts, finger.1, (now, true));
            }
            [Some(_), None] => self.down.fingers[1] = Some(finger),
            _ => {}
        }
    }

    fn touch_moved(&mut self, parts: &mut Parts<'_>, (id, at): (i32, (f32, f32)), now: Instant) {
        for finger in self.down.fingers.iter_mut().flatten().filter(|finger| finger.0 == id) {
            finger.1 = at;
        }
        if let [Some((_, one)), Some((_, other))] = self.down.fingers {
            let Parts { document, fonts, .. } = parts;
            if self.drag.pinched(document, self.viewport, fonts, [one, other]) {
                (self.down.does, self.dirty) = (Does::Moves, true);
            }
        } else if self.down.fingers[0].is_some_and(|finger| finger.0 == id) {
            self.dragged(parts, at, now);
        }
    }

    fn touch_lifted(&mut self, parts: &mut Parts<'_>, id: i32, now: Instant) {
        let pinched = self.down.fingers.iter().all(Option::is_some);
        let first = self.down.fingers[0].filter(|finger| finger.0 == id);
        self.down.fingers = self.down.fingers.map(|finger| finger.filter(|finger| finger.0 != id));
        if first.is_some() || pinched {
            let at = first.map_or(self.down.at, |finger| finger.1);
            self.lifted(parts, at, now);
            self.dirty |= hover(parts.document, self.viewport, parts.fonts, None).0;
        }
        if pinched {
            self.down.fingers = [None; 2];
        }
    }
}

/// The file the element at `under` is, or is in, by the name its page has for
/// it.
fn file_of(document: &Document, under: Option<NodeId>) -> Option<String> {
    let above = std::iter::successors(under, |id| document.parent(*id));
    let mut elements = above.filter_map(|id| document.node(id)?.element());
    elements.find_map(|element| element.attr("data-file")).map(str::to_owned)
}
