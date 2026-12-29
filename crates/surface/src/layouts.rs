//! Which of the person's keyboard layouts types: told, and turned from
//! outside, as the panel does.

use cosmic_protocols::keyboard_layout::v1::client::zcosmic_keyboard_layout_manager_v1::{
    Event as ManagerEvent, ZcosmicKeyboardLayoutManagerV1,
};
use cosmic_protocols::keyboard_layout::v1::client::zcosmic_keyboard_layout_v1::{
    Event as LayoutEvent, ZcosmicKeyboardLayoutV1,
};
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::reexports::client::protocol::wl_keyboard::WlKeyboard;
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};

use crate::wayland::Ours;
use crate::{Wayland, What};

/// The layout in force.
#[derive(Default)]
pub struct Layouts {
    layout: Option<ZcosmicKeyboardLayoutV1>,
    group: u32,
}

impl Wayland {
    /// The layout that types, by its place in the person's list.
    #[must_use]
    pub fn layout(&self) -> u32 {
        self.layouts.group
    }

    /// That layout types from now on; whether the compositor can be told so.
    #[allow(clippy::must_use_candidate, reason = "most ask and look no further")]
    pub fn set_layout(&self, group: u32) -> bool {
        self.layouts.layout.as_ref().map(|layout| layout.set_group(group)).is_some()
    }

    pub(crate) fn follow_layout(&mut self, keyboard: &WlKeyboard) {
        let manager: Option<ZcosmicKeyboardLayoutManagerV1> =
            self.registry.bind_one(&self.queue, 1..=1, Ours).ok();
        if let Some(manager) = manager {
            self.layouts.layout = Some(manager.get_keyboard_layout(keyboard, &self.queue, Ours));
            manager.destroy();
        }
    }
}

impl Dispatch2<ZcosmicKeyboardLayoutManagerV1, Wayland> for Ours {
    fn event(
        &self,
        _: &mut Wayland,
        _: &ZcosmicKeyboardLayoutManagerV1,
        _: ManagerEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
    }
}

impl Dispatch2<ZcosmicKeyboardLayoutV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        _: &ZcosmicKeyboardLayoutV1,
        event: LayoutEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        if let LayoutEvent::Group { group } = event {
            wayland.layouts.group = group;
            wayland.tell(None, What::Layout);
        }
    }
}
