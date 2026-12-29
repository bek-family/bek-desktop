//! The keys on a page: in a field they write and edit; elsewhere they go
//! through the page, act on it and scroll it; Esc is the phone's Back.

use std::time::Instant;

use page::desktop::Step;
use page::{Action, Erase, Motion};

use super::{Answer, PageView, Parts};
use crate::{Content, Key, Keysym, What};

/// How far an arrow scrolls a page, in its own pixels, and how much of what
/// is seen Page Down does.
const LINE: f32 = 48.0;
const SCREEN: f32 = 0.85;
/// Further than any page is: to its end.
const END: f32 = 1.0e6;

impl PageView {
    pub(super) fn key(&mut self, parts: &mut Parts<'_>, key: &Key, now: Instant) -> Answer {
        self.editor.follow(parts.document, now);
        let writes = self.editor.field().is_some();
        if key.held.control
            && !key.held.alt
            && !key.held.logo
            && let Some(answer) = self.shortcut(parts, key, now)
        {
            return answer;
        }
        if key.held.logo {
            return Answer { unused: true, ..Answer::default() };
        }
        let done = match key.symbol {
            Keysym::Escape => return Answer { back: true, ..Answer::default() },
            Keysym::Tab | Keysym::ISO_Left_Tab => {
                let back = key.held.shift || key.symbol == Keysym::ISO_Left_Tab;
                let step = if back { Step::Before } else { Step::Next };
                self.desktop.step(parts.document, self.viewport, step)
            }
            _ if writes => self.edits(parts, key, now),
            Keysym::Return | Keysym::KP_Enter | Keysym::space => {
                self.desktop.press(parts.document)
                    || key.symbol == Keysym::space && {
                        let page = if key.held.shift { -SCREEN } else { SCREEN };
                        self.scrolls(parts, page * self.viewport.env().height)
                    }
            }
            _ => self.goes(parts, key.symbol),
        };
        self.dirty |= done;
        Answer { unused: !done, ..Answer::default() }
    }

    /// Ctrl with a letter, in a field.
    fn shortcut(&mut self, parts: &mut Parts<'_>, key: &Key, now: Instant) -> Option<Answer> {
        let field = self.editor.field()?;
        let mut answer = Answer::default();
        self.dirty = true;
        match key.letter? {
            'a' => _ = self.edit(parts, Action::SelectAll, now),
            'c' => answer.copy = self.editor.selected_text(parts.document).map(Content::text),
            'x' => {
                self.history.changes(field, parts.document.value(field));
                answer.copy = self.editor.cut(parts.document, now).map(Content::text);
            }
            'v' => answer.paste = true,
            'z' => _ = self.history.go(parts.document, field, key.held.shift),
            'y' => _ = self.history.go(parts.document, field, true),
            _ => return None,
        }
        self.editor.follow(parts.document, now);
        Some(answer)
    }

    /// A key in the field in focus.
    fn edits(&mut self, parts: &mut Parts<'_>, key: &Key, now: Instant) -> bool {
        let word = key.held.control;
        let by_word = |letter, word_too| if word { word_too } else { letter };
        let to = match key.symbol {
            Keysym::Left | Keysym::KP_Left => by_word(Motion::Left, Motion::WordLeft),
            Keysym::Right | Keysym::KP_Right => by_word(Motion::Right, Motion::WordRight),
            Keysym::Home | Keysym::KP_Home => by_word(Motion::LineStart, Motion::Start),
            Keysym::End | Keysym::KP_End => by_word(Motion::LineEnd, Motion::End),
            Keysym::Up | Keysym::KP_Up => Motion::Up,
            Keysym::Down | Keysym::KP_Down => Motion::Down,
            Keysym::BackSpace => {
                let erase = if word { Erase::WordBack } else { Erase::Back };
                return self.edit(parts, Action::Erase(erase), now);
            }
            Keysym::Delete | Keysym::KP_Delete => {
                let erase = if word { Erase::WordForward } else { Erase::Forward };
                return self.edit(parts, Action::Erase(erase), now);
            }
            Keysym::Return | Keysym::KP_Enter => return self.edit(parts, Action::Enter, now),
            _ => {
                let types = !key.held.control && !key.held.alt;
                let text = key.text.as_ref().filter(|_| types);
                return text.is_some_and(|text| self.write(parts, text, now));
            }
        };
        self.edit(parts, Action::Move { to, select: key.held.shift }, now);
        true
    }

    /// `action` done in the field in focus, what it changes kept to be
    /// brought back. Whether there is one.
    fn edit(&mut self, parts: &mut Parts<'_>, action: Action, now: Instant) -> bool {
        self.editor.follow(parts.document, now);
        let Some(field) = self.editor.field() else {
            return false;
        };
        if matches!(action, Action::Insert(_) | Action::Erase(_) | Action::Enter) {
            self.history.changes(field, parts.document.value(field));
        }
        self.dirty = true;
        self.editor.act(parts.document, parts.fonts, action, now);
        true
    }

    /// `text` written where the caret is.
    pub(super) fn write(&mut self, parts: &mut Parts<'_>, text: &str, now: Instant) -> bool {
        self.edit(parts, Action::Insert(text.to_owned()), now)
    }

    /// What an input method writes. Letters in the making are in the field
    /// until the next word of them, which takes their place.
    pub(super) fn written(&mut self, parts: &mut Parts<'_>, what: &What, now: Instant) {
        let erase = |view: &mut Self, parts: &mut Parts<'_>, count: usize, erase: Erase| {
            for _ in 0..count {
                view.edit(parts, Action::Erase(erase), now);
            }
        };
        match what {
            What::Composing(text) => {
                let letters = std::mem::take(&mut self.composing);
                erase(self, parts, letters, Erase::Back);
                if !text.is_empty() && self.write(parts, text, now) {
                    self.composing = text.chars().count();
                }
            }
            What::Typed(text) => {
                self.composing = 0;
                self.write(parts, text, now);
            }
            What::TakeBack { before, after } => {
                let Some(field) = self.editor.field() else {
                    return;
                };
                let (value, caret) = (parts.document.value(field), self.editor.caret());
                let at = value.char_indices().nth(caret).map_or(value.len(), |(at, _)| at);
                let count = |text: &str| text.chars().count();
                let (left, right) = value.split_at(at);
                let back = count(left.get(left.len().saturating_sub(*before)..).unwrap_or(""));
                let on = count(right.get(..(*after).min(right.len())).unwrap_or(""));
                erase(self, parts, back, Erase::Back);
                erase(self, parts, on, Erase::Forward);
            }
            _ => {}
        }
    }

    /// An arrow, Page Down and their like where nothing is written.
    fn goes(&mut self, parts: &mut Parts<'_>, symbol: Keysym) -> bool {
        let page = SCREEN * self.viewport.env().height;
        match symbol {
            Keysym::Left | Keysym::Down if self.desktop.arrow(parts.document, false) => true,
            Keysym::Right | Keysym::Up if self.desktop.arrow(parts.document, true) => true,
            Keysym::Down => self.scrolls(parts, LINE),
            Keysym::Up => self.scrolls(parts, -LINE),
            Keysym::Page_Down => self.scrolls(parts, page),
            Keysym::Page_Up => self.scrolls(parts, -page),
            Keysym::End => self.scrolls(parts, END),
            Keysym::Home => self.scrolls(parts, -END),
            _ => false,
        }
    }

    /// The page scrolled by its middle, `down` of its pixels.
    fn scrolls(&mut self, parts: &mut Parts<'_>, down: f32) -> bool {
        let (rect, scale) = (self.viewport.rect, self.viewport.factor());
        let middle = (rect.center_x(), rect.center_y());
        page::scroll_at(parts.document, self.viewport, middle, (0.0, down * scale))
    }
}
