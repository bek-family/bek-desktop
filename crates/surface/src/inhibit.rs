//! The compositor's own shortcuts held back while a window asks for keys: to
//! have a person press the ones a shortcut is to have.

use smithay_client_toolkit::reexports::client::protocol::wl_seat::WlSeat;
use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::client::{
    zwp_keyboard_shortcuts_inhibit_manager_v1::{self, ZwpKeyboardShortcutsInhibitManagerV1},
    zwp_keyboard_shortcuts_inhibitor_v1::{self, ZwpKeyboardShortcutsInhibitorV1},
};

use crate::wayland::Ours;
use crate::{SurfaceId, Wayland};

impl Wayland {
    /// Every key pressed on the window is its own, or the compositor's
    /// shortcuts are again.
    pub fn take_all_keys(&mut self, id: SurfaceId, on: bool) {
        if let Some(held) = self.inhibitor.take() {
            held.destroy();
        }
        let manager: Option<ZwpKeyboardShortcutsInhibitManagerV1> =
            self.registry.bind_one(&self.queue, 1..=1, Ours).ok().filter(|_| on);
        let (Some(manager), Some(seat)) = (manager, self.input.seat.clone()) else {
            return;
        };
        let seat: &WlSeat = &seat;
        if let Some(surface) = self.wl(id) {
            let held = manager.inhibit_shortcuts(surface, seat, &self.queue, Ours);
            self.inhibitor = Some(held);
        }
        manager.destroy();
    }
}

crate::capture::silent!(
    zwp_keyboard_shortcuts_inhibit_manager_v1::ZwpKeyboardShortcutsInhibitManagerV1,
    zwp_keyboard_shortcuts_inhibitor_v1::ZwpKeyboardShortcutsInhibitorV1
);
