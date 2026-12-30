//! Keys pressed for the person, in the window in front: those that paste
//! what they chose out of the clipboard's past.

use std::fs::File;
use std::io::Write as _;
use std::os::fd::AsFd as _;

use rustix::fs::{MemfdFlags, memfd_create};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::{self, ZwpVirtualKeyboardManagerV1},
    zwp_virtual_keyboard_v1::{self, ZwpVirtualKeyboardV1},
};

use crate::wayland::Ours;
use crate::{Error, Wayland};

/// The keys by their places, as Linux numbers them.
const CONTROL: u32 = 29;
const SHIFT: u32 = 42;
const V: u32 = 47;
/// The modifiers as a keymap numbers them.
const SHIFTS: u32 = 1;
const CONTROLS: u32 = 4;
/// Letters where a program looks for `Ctrl+V`: whichever layout the person
/// types in, V is V.
const KEYMAP: &str = "xkb_keymap {
xkb_keycodes { include \"evdev+aliases(qwerty)\" };
xkb_types { include \"complete\" };
xkb_compatibility { include \"complete\" };
xkb_symbols { include \"pc+us+inet(evdev)\" };
};\0";
/// A keymap told as a file of such text.
const TEXT: u32 = 1;

impl Wayland {
    /// Ctrl+V pressed in the window that has the keyboard; with Shift too for
    /// a terminal, where Ctrl+V is a letter.
    ///
    /// # Errors
    ///
    /// When the compositor has no keyboard for a program to press.
    pub fn press_paste(&self, terminal: bool) -> Result<(), Error> {
        let manager: Option<ZwpVirtualKeyboardManagerV1> =
            self.registry.bind_one(&self.queue, 1..=1, Ours).ok();
        let (Some(manager), Some(seat)) = (manager, &self.input.seat) else {
            return Err(Error::Lacks("virtual-keyboard"));
        };
        let keyboard = manager.create_virtual_keyboard(seat, &self.queue, Ours);
        let file = keymap()?;
        keyboard.keymap(TEXT, file.as_fd(), KEYMAP.len() as u32);
        press(&keyboard, terminal);
        keyboard.destroy();
        // The file is let go of after this.
        self.connection.flush().map_err(|error| Error::Gone(error.to_string()))
    }
}

fn keymap() -> std::io::Result<File> {
    let mut file = File::from(memfd_create("keymap", MemfdFlags::CLOEXEC)?);
    file.write_all(KEYMAP.as_bytes())?;
    Ok(file)
}

fn press(keyboard: &ZwpVirtualKeyboardV1, terminal: bool) {
    let (keys, held): (&[u32], u32) =
        if terminal { (&[CONTROL, SHIFT], CONTROLS | SHIFTS) } else { (&[CONTROL], CONTROLS) };
    let mut time = 0..;
    let mut key = |key: u32, down: bool| {
        keyboard.key(time.next().unwrap_or(0), key, u32::from(down));
    };
    for own in keys {
        key(*own, true);
    }
    keyboard.modifiers(held, 0, 0, 0);
    key(V, true);
    key(V, false);
    for own in keys {
        key(*own, false);
    }
    keyboard.modifiers(0, 0, 0, 0);
}

crate::capture::silent!(
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1
);
