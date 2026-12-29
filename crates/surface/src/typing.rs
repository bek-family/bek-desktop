//! The input method (text-input): a person who writes with one (Chinese, an
//! emoji's picker, a keyboard on the screen) writes in a page's fields as in
//! any window's.

use render::Rect;
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::reexports::client::globals::GlobalList;
use smithay_client_toolkit::reexports::client::protocol::wl_seat::WlSeat;
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_manager_v3::{
    Event as ManagerEvent, ZwpTextInputManagerV3,
};
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::{
    ContentHint, ContentPurpose, Event as Told, ZwpTextInputV3,
};

use crate::wayland::Ours;
use crate::{Wayland, What};

/// The input method, and what it wrote until it says that it is done.
#[derive(Default)]
pub struct Typing {
    manager: Option<ZwpTextInputManagerV3>,
    input: Option<ZwpTextInputV3>,
    on: bool,
    place: Option<Rect>,
    composing: Option<String>,
    typed: Option<String>,
    take_back: Option<(usize, usize)>,
    /// Whether letters in the making show.
    shows: bool,
}

impl Typing {
    pub(crate) fn bind(globals: &GlobalList, queue: &QueueHandle<Wayland>) -> Self {
        Self { manager: globals.bind(queue, 1..=1, Ours).ok(), ..Self::default() }
    }

    pub(crate) fn sit_at(&mut self, queue: &QueueHandle<Wayland>, seat: &WlSeat) {
        self.input = self.manager.as_ref().map(|manager| manager.get_text_input(seat, queue, Ours));
    }
}

impl Wayland {
    /// Whether a field has the keyboard, where its caret is in the surface's
    /// pixels, and whether what is written there is to be kept from sight.
    pub fn set_typing(&mut self, caret: Option<Rect>, secret: bool) {
        let typing = &mut self.typing;
        let Some(input) = &typing.input else {
            return;
        };
        if typing.on == caret.is_some() && typing.place == caret {
            return;
        }
        match caret {
            Some(caret) => {
                if !typing.on {
                    input.enable();
                    let (hint, purpose) = if secret {
                        (ContentHint::SensitiveData, ContentPurpose::Password)
                    } else {
                        (ContentHint::None, ContentPurpose::Normal)
                    };
                    input.set_content_type(hint, purpose);
                }
                let side = |side: f32| side.round() as i32;
                let (width, height) = (side(caret.width).max(1), side(caret.height).max(1));
                input.set_cursor_rectangle(side(caret.x), side(caret.y), width, height);
            }
            None => input.disable(),
        }
        input.commit();
        (typing.on, typing.place) = (caret.is_some(), caret);
    }

    /// What the input method wrote, told: what it takes back, what it is done
    /// with, and what is in the making.
    fn typing_done(&mut self) {
        let on = self.input.keyboard_on;
        let typing = &mut self.typing;
        let (taken, typed) = (typing.take_back.take(), typing.typed.take());
        let composing = typing.composing.take().unwrap_or_default();
        let shown = std::mem::replace(&mut typing.shows, !composing.is_empty());
        if shown || !composing.is_empty() {
            // What was in the making is no more, before anything else.
            self.tell(on, What::Composing(String::new()));
        }
        if let Some((before, after)) = taken {
            self.tell(on, What::TakeBack { before, after });
        }
        if let Some(typed) = typed.filter(|typed| !typed.is_empty()) {
            self.tell(on, What::Typed(typed));
        }
        if !composing.is_empty() {
            self.tell(on, What::Composing(composing));
        }
    }
}

impl Dispatch2<ZwpTextInputManagerV3, Wayland> for Ours {
    fn event(
        &self,
        _: &mut Wayland,
        _: &ZwpTextInputManagerV3,
        _: ManagerEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
    }
}

impl Dispatch2<ZwpTextInputV3, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        _: &ZwpTextInputV3,
        event: Told,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        let typing = &mut wayland.typing;
        match event {
            // Another surface has the keyboard: what was enabled no more is.
            Told::Leave { .. } | Told::Enter { .. } => (typing.on, typing.place) = (false, None),
            Told::PreeditString { text, .. } => typing.composing = text,
            Told::CommitString { text } => typing.typed = text,
            Told::DeleteSurroundingText { before_length, after_length } => {
                typing.take_back = Some((before_length as usize, after_length as usize));
            }
            Told::Done { .. } => wayland.typing_done(),
            _ => {}
        }
    }
}
