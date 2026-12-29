//! The keyboard: the keys pressed, in the layout in force, those held
//! pressed again.

use smithay_client_toolkit::reexports::client::protocol::wl_keyboard::WlKeyboard;
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::seat::keyboard::{
    KeyEvent, KeyboardHandler, Keysym, Modifiers as Held, RawModifiers,
};

use crate::latin::letter_of;
use crate::{Key, Modifiers, Wayland, What};

impl Wayland {
    /// A key as the program is told of it.
    pub(crate) fn key(&self, event: &KeyEvent, repeated: bool) -> Key {
        let typed = event.keysym.key_char().filter(char::is_ascii_alphanumeric);
        Key {
            symbol: event.keysym,
            text: event.utf8.clone().filter(|text| !text.chars().any(char::is_control)),
            letter: typed
                .map(|letter| letter.to_ascii_lowercase())
                .or_else(|| letter_of(event.raw_code)),
            held: self.input.held,
            repeated,
        }
    }

    pub(crate) fn pressed(&mut self, event: &KeyEvent, repeated: bool) {
        let key = self.key(event, repeated);
        self.tell(self.input.keyboard_on, What::Key(key));
    }
}

impl KeyboardHandler for Wayland {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        surface: &WlSurface,
        serial: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        self.input.serial = Some(serial);
        self.input.keyboard_on = self.id_of(surface);
        self.tell(self.input.keyboard_on, What::Keyboard(true));
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        surface: &WlSurface,
        _: u32,
    ) {
        self.input.keyboard_on = None;
        self.tell(self.id_of(surface), What::Keyboard(false));
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        serial: u32,
        event: KeyEvent,
    ) {
        self.input.serial = Some(serial);
        self.pressed(&event, false);
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.pressed(&event, true);
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        let key = self.key(&event, false);
        self.tell(self.input.keyboard_on, What::KeyUp(key));
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        held: Held,
        _: RawModifiers,
        _: u32,
    ) {
        let Held { ctrl, alt, shift, logo, .. } = held;
        self.input.held = Modifiers { control: ctrl, alt, shift, logo };
        self.tell(self.input.keyboard_on, What::Held(self.input.held));
    }
}
