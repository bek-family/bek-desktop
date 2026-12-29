//! The loop a program waits in: for the compositor, for the moment it asked
//! to be woken at, and for its own threads.

use std::time::Instant;

use smithay_client_toolkit::reexports::calloop::EventLoop;
use smithay_client_toolkit::reexports::calloop::ping::{Ping, make_ping};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::client::globals::registry_queue_init;
use smithay_client_toolkit::reexports::client::{Connection, EventQueue};

use crate::{Error, Event, Wayland};

/// What waits.
pub struct Loop {
    inner: EventLoop<'static, Wayland>,
    ping: Ping,
}

/// Wakes a [`Loop`] from another thread: something came of the network, of
/// D-Bus, of a sound.
#[derive(Clone, Debug, Default)]
pub struct Waker(Option<Ping>);

impl Waker {
    pub fn wake(&self) {
        if let Some(ping) = &self.0 {
            ping.ping();
        }
    }

    /// One that wakes no loop, for a program that has none: it looks by
    /// itself.
    #[must_use]
    pub fn of_nobody() -> Self {
        Self(None)
    }
}

impl Loop {
    /// The compositor of this session reached.
    ///
    /// # Errors
    ///
    /// When there is none, or it lacks what every window needs.
    pub fn connect() -> Result<(Self, Wayland), Error> {
        let connection = Connection::connect_to_env()?;
        let (globals, queue): (_, EventQueue<Wayland>) = registry_queue_init(&connection)?;
        let inner = EventLoop::try_new()?;
        let wayland = Wayland::bind(&connection, &globals, &queue.handle(), inner.handle())?;
        let source = WaylandSource::new(connection, queue);
        source.insert(inner.handle()).map_err(|error| Error::Loop(error.error))?;
        let (ping, woken) = make_ping()?;
        let handle = inner.handle();
        handle.insert_source(woken, |(), (), _| {}).map_err(|error| Error::Loop(error.error))?;
        Ok((Self { inner, ping }, wayland))
    }

    #[must_use]
    pub fn waker(&self) -> Waker {
        Waker(Some(self.ping.clone()))
    }

    /// What happened since the last call, waited for until `until`, or until
    /// the program is woken; nothing for either of these two.
    ///
    /// # Errors
    ///
    /// When the compositor is gone.
    pub fn wait(
        &mut self,
        wayland: &mut Wayland,
        until: Option<Instant>,
    ) -> Result<Vec<Event>, Error> {
        let mut wait = until.map(|until| until.saturating_duration_since(Instant::now()));
        if wayland.has_events() {
            wait = Some(std::time::Duration::ZERO);
        }
        let turned = self.inner.dispatch(wait, wayland);
        // Why the compositor went says more than that it did.
        wayland.is_there()?;
        turned.map_err(Error::Loop)?;
        Ok(wayland.take_events())
    }
}
