//! A page as a window has it: drawn on a canvas as large as the window, and
//! only where it changed; and what a person does with a pointer, fingers and
//! the keys done to it, as a computer's windows have it. Whose page it is —
//! an app's, a panel's — this does not know: the page is handed to it
//! ([`Parts`]) each time.

mod history;
mod keyboard;
mod pointer;
mod scroll;

use std::time::{Duration, Instant};

use bek_protocol::Accent;
use page::desktop::{Desktop, Pointer, column};
use page::dom::Document;
use page::{Change, Drag, Drawn, Editor, Flick, Images, Moves, Viewport};
use render::{Canvas, Color, Fonts, Rect};

use crate::{Act, Content, What};
use history::History;
use pointer::Down;
use scroll::Wheel;

/// How long a frame of what moves by itself stays at least. The compositor
/// says when the next is due ([`Wayland::paced`](crate::Wayland::paced)): this
/// is under the four milliseconds of the quickest screens, 240 times a second.
const FRAME: Duration = Duration::from_millis(2);

/// The page, its pictures, and the fonts it is drawn in.
pub struct Parts<'a> {
    pub document: &'a mut Document,
    pub images: &'a Images,
    pub fonts: &'a mut Fonts,
}

/// How a page is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shows {
    pub dark: bool,
    /// Whether its CSS has a look for wide windows; else it stays in the
    /// middle of one.
    pub made_wide: bool,
    /// What is under it, and beside it.
    pub ground: Color,
    /// How long what moves takes, times what its sheet says; none for who
    /// wants no motion.
    pub pace: Option<f32>,
    pub accent: Accent,
}

/// What something done to a page asks of the program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    /// To be put on the clipboard.
    pub copy: Option<Content>,
    /// Taken out of the page by the button that is down.
    pub drag: Option<Content>,
    /// A file taken out of the page so, as its element names it
    /// (`data-file`): which file that is, the program knows.
    pub file: Option<String>,
    /// What is on the clipboard is to be written here ([`What::Pasted`]).
    pub paste: bool,
    /// Back: Esc, or the button of the mouse.
    pub back: bool,
    /// The pointer looks so from now on.
    pub pointer: Option<Pointer>,
    /// A key the page has no use of: the program's own shortcuts.
    pub unused: bool,
}

/// A page in a window.
pub struct PageView {
    shows: Shows,
    /// The accent the page was last told.
    accent: Option<Accent>,
    canvas: Option<Canvas>,
    viewport: Viewport,
    drawn: Drawn,
    editor: Editor,
    drag: Drag,
    flick: Flick,
    wheel: Wheel,
    moves: Moves,
    moves_at: Option<Instant>,
    desktop: Desktop,
    history: History,
    /// The button or the finger that is down, and the clicks before it.
    down: Down,
    /// How many letters in the making are in the field.
    composing: usize,
    /// Whether it is to be drawn, and the page's state as it was drawn last.
    dirty: bool,
    generation: u64,
    blink: Option<Instant>,
}

impl PageView {
    #[must_use]
    pub fn new(document: &mut Document, shows: Shows, now: Instant) -> Self {
        let desktop = Desktop::begin(document).unwrap_or_else(|limit| {
            log::warn!("the page has no room for a computer's look: {}", limit.sentence());
            Desktop::default()
        });
        if let Err(limit) = document.add_stylesheet(&crate::look::accents()) {
            log::warn!("the page has no room for an accent: {}", limit.sentence());
        }
        Self {
            shows,
            accent: None,
            canvas: None,
            viewport: Viewport::new(Rect::new(0.0, 0.0, 1.0, 1.0), shows.dark),
            drawn: Drawn::default(),
            editor: Editor::new(now),
            drag: Drag::default(),
            flick: Flick::default(),
            wheel: Wheel::default(),
            moves: Moves::new(now),
            moves_at: None,
            desktop,
            history: History::default(),
            down: Down::default(),
            composing: 0,
            dirty: true,
            generation: 0,
            blink: None,
        }
    }

    /// The window is `width` by `height` of the screen's pixels, `scale` of
    /// them a pixel of the page.
    pub fn resize(&mut self, (width, height): (u32, u32), scale: f32) {
        let same =
            self.canvas.as_ref().is_some_and(|it| (it.width(), it.height()) == (width, height));
        if !same {
            self.canvas = Some(Canvas::new(width.max(1), height.max(1)));
        }
        let window = Rect::new(0.0, 0.0, width as f32, height as f32);
        let rect = column(window, scale, self.shows.made_wide);
        let viewport = Viewport { scale, hover: true, ..Viewport::new(rect, self.shows.dark) };
        if !same || viewport != self.viewport {
            (self.viewport, self.dirty) = (viewport, true);
        }
    }

    /// The page shown otherwise: in the dark theme, on another ground.
    pub fn set_shows(&mut self, shows: Shows) {
        if self.shows != shows {
            self.shows = shows;
            self.viewport.dark = shows.dark;
            self.dirty = true;
        }
    }

    /// The page is to be drawn, whatever it looks like: a picture on it is
    /// another.
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    #[must_use]
    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    #[must_use]
    pub fn canvas(&self) -> Option<&Canvas> {
        self.canvas.as_ref()
    }

    /// The pictures seen as it was drawn last.
    #[must_use]
    pub fn pictures(&self) -> Vec<u32> {
        self.drawn.pictures()
    }

    /// Whether the page is to be drawn now.
    #[must_use]
    pub fn wants_drawing(&self, document: &Document, now: Instant) -> bool {
        self.dirty
            || document.generation() != self.generation
            || [self.moves_at, self.blink].into_iter().flatten().any(|at| at <= now)
    }

    /// When the page next moves by itself, if nothing happens before.
    #[must_use]
    pub fn next_wake(&self) -> Option<Instant> {
        let waits = [self.moves_at, self.blink, self.flick.next_frame(), self.wheel.next_frame()];
        let holds = self.down.holds_at();
        waits.into_iter().flatten().chain(holds).chain(self.gliding()).min()
    }

    fn gliding(&self) -> Option<Instant> {
        self.drag.is_gliding().then(|| Instant::now() + FRAME)
    }

    /// What moves by itself moved on to `now`: a page flicked, the wheel's
    /// way, a row let go, a finger held long enough.
    pub fn go_on(&mut self, parts: &mut Parts<'_>, now: Instant) {
        self.scroll_on(parts, now);
        if self.drag.is_gliding() {
            self.dirty |= self.drag.glide(parts.document, now);
        }
        if self.down.holds_at().is_some_and(|at| at <= now) {
            self.held(parts);
        }
    }

    /// The page drawn on its canvas; what of it changed.
    pub fn draw(&mut self, parts: &mut Parts<'_>, now: Instant) -> Option<Change> {
        let canvas = self.canvas.as_mut()?;
        let Parts { document, images, fonts } = parts;
        if self.accent.replace(self.shows.accent) != Some(self.shows.accent) {
            let name = crate::look::name_of(self.shows.accent);
            if let Err(limit) = document.set_attribute(page::dom::ROOT, "data-accent", name) {
                log::warn!("the page has no room for an accent: {}", limit.sentence());
            }
        }
        self.moves.tell(document, now, self.shows.pace);
        let editor = Some((&mut self.editor, now));
        let on = (canvas, &mut **fonts, *images);
        let change = self.drawn.draw(document, self.viewport, on, editor, self.shows.ground);
        self.moves_at = self.moves.next(document).map(|at| at.max(now + FRAME));
        self.blink = self.editor.next_blink(now);
        (self.dirty, self.generation) = (false, document.generation());
        Some(change)
    }

    /// Where the caret of the field in focus is in the window, in the
    /// window's own pixels, and whether what is written there is a secret;
    /// for the input method.
    #[must_use]
    pub fn caret(&self, parts: &mut Parts<'_>) -> Option<(Rect, bool)> {
        let on = (&*parts.document, self.viewport, &mut *parts.fonts);
        let ends = self.editor.ends(on)?;
        let scale = self.viewport.factor();
        let Rect { x, y, width, height } = ends.end;
        let element = parts.document.node(self.editor.field()?).and_then(page::dom::Node::element);
        let secret = element.is_some_and(|element| element.input_type() == "password");
        Some((Rect::new(x / scale, y / scale, width / scale, height / scale), secret))
    }

    /// Something that happened to the window done to the page.
    pub fn happened(&mut self, parts: &mut Parts<'_>, what: &What, now: Instant) -> Answer {
        match what {
            What::Keyboard(on) => {
                self.editor.set_active(*on, now);
                self.dirty = true;
                Answer::default()
            }
            What::Key(key) => self.key(parts, key, now),
            What::Composing(_) | What::Typed(_) | What::TakeBack { .. } => {
                self.written(parts, what, now);
                Answer::default()
            }
            What::Pasted(content) => {
                if let Some(text) = &content.text {
                    self.write(parts, text, now);
                }
                Answer::default()
            }
            _ => self.pointed(parts, what, now),
        }
    }
}

impl PageView {
    /// What a screen reader does done to the page.
    pub fn act(&mut self, parts: &mut Parts<'_>, act: Act) {
        let (Act::Press(node) | Act::Focus(node) | Act::Step(node, _) | Act::Show(node)) = act;
        let things = page::reading::things(parts.document);
        let Some(thing) = things.iter().find(|thing| thing.node == node) else {
            return;
        };
        self.desktop.go_to(parts.document, self.viewport, thing);
        match act {
            Act::Press(_) => _ = self.desktop.press(parts.document),
            Act::Step(_, up) => _ = self.desktop.arrow(parts.document, up),
            Act::Focus(_) | Act::Show(_) => {}
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests;
