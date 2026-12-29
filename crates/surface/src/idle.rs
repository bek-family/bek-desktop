//! Whether anybody is there: told once nothing was pressed or moved for a
//! while, and as someone is back. A film that asks the screen to stay on
//! counts as someone.

use std::time::Duration;

use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::reexports::client::{Connection, Proxy as _, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
    Event as IdleEvent, ExtIdleNotificationV1,
};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::{
    Event as NotifierEvent, ExtIdleNotifierV1,
};

use crate::wayland::Ours;
use crate::{Error, Wayland, What};

/// The whiles watched, by their places in the order they were asked for.
#[derive(Default)]
pub struct Idle {
    watched: Vec<ExtIdleNotificationV1>,
}

impl Wayland {
    /// Told of each of `whiles` as nobody was there so long
    /// ([`What::Idle`], by its place), instead of those before.
    ///
    /// # Errors
    ///
    /// When the compositor does not say, or nobody sits before it.
    pub fn watch_idle(&mut self, whiles: &[Duration]) -> Result<(), Error> {
        for watched in self.idle.watched.drain(..) {
            watched.destroy();
        }
        let notifier: Result<ExtIdleNotifierV1, _> =
            self.registry.bind_one(&self.queue, 1..=2, Ours);
        let notifier = notifier.map_err(|_| Error::Lacks("idle-notify"))?;
        // One with nothing to press on it yet is a seat all the same.
        let seat = self.input.seat.clone().or_else(|| self.seats.seats().next());
        let seat = seat.ok_or(Error::Lacks("seat"))?;
        let watch = |long: &Duration| {
            let millis = u32::try_from(long.as_millis()).unwrap_or(u32::MAX);
            notifier.get_idle_notification(millis, &seat, &self.queue, Ours)
        };
        self.idle.watched = whiles.iter().map(watch).collect();
        notifier.destroy();
        Ok(())
    }
}

impl Dispatch2<ExtIdleNotifierV1, Wayland> for Ours {
    fn event(
        &self,
        _: &mut Wayland,
        _: &ExtIdleNotifierV1,
        _: NotifierEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
    }
}

impl Dispatch2<ExtIdleNotificationV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        notification: &ExtIdleNotificationV1,
        event: IdleEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        let mut watched = wayland.idle.watched.iter();
        let Some(which) = watched.position(|own| own.id() == notification.id()) else {
            return;
        };
        wayland.tell(None, What::Idle { which, on: matches!(event, IdleEvent::Idled) });
    }
}
