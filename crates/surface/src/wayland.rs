//! The compositor, as a program speaks to it: what of its protocols there
//! is, the program's surfaces, and what happened to them, to be told.

use std::collections::BTreeMap;

use smithay_client_toolkit::activation::{ActivationState, RequestData};
use smithay_client_toolkit::compositor::CompositorState;
use smithay_client_toolkit::output::OutputState;
use smithay_client_toolkit::reexports::calloop::{self, LoopHandle};
use smithay_client_toolkit::reexports::client::globals::{BindError, GlobalError, GlobalList};
use smithay_client_toolkit::reexports::client::protocol::wl_output::WlOutput;
use smithay_client_toolkit::reexports::client::{ConnectError, Connection, QueueHandle};
use smithay_client_toolkit::registry::RegistryState;
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::session_lock::{SessionLock, SessionLockState};
use smithay_client_toolkit::shell::wlr_layer::LayerShell;
use smithay_client_toolkit::shell::xdg::XdgShell;
use smithay_client_toolkit::shm::Shm;
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1;
use wayland_protocols::wp::alpha_modifier::v1::client::wp_alpha_modifier_v1::WpAlphaModifierV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::client::zwp_keyboard_shortcuts_inhibitor_v1::ZwpKeyboardShortcutsInhibitorV1;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;

use crate::capture::Capture;
use crate::clipboard::Clipboard;
use crate::copied::Copied;
use crate::heads::Heads;
use crate::idle::Idle;
use crate::input::Input;
use crate::layouts::Layouts;
use crate::surfaces::{Role, Surface};
use crate::toplevels::Toplevels;
use crate::typing::Typing;
use crate::workspaces::Workspaces;
use crate::{Event, SurfaceId, What};

/// Why there is no window.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no Wayland session: {0}")]
    Session(#[from] ConnectError),
    #[error("the compositor does not answer: {0}")]
    Globals(#[from] GlobalError),
    #[error("the compositor lacks what a window needs: {0}")]
    Bind(#[from] BindError),
    #[error("the compositor has no {0}")]
    Lacks(&'static str),
    #[error("the compositor is gone: {0}")]
    Gone(String),
    #[error("nothing to wait in: {0}")]
    Wait(#[from] std::io::Error),
    #[error("nothing to wait in: {0}")]
    Loop(#[from] calloop::Error),
}

/// What is dispatched here, and not by the toolkit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ours;

/// The compositor, and the program's surfaces on it.
pub struct Wayland {
    pub(crate) connection: Connection,
    pub(crate) queue: QueueHandle<Self>,
    pub(crate) handle: LoopHandle<'static, Self>,
    pub(crate) registry: RegistryState,
    pub(crate) compositor: CompositorState,
    pub(crate) outputs: OutputState,
    pub(crate) shm: Shm,
    pub(crate) xdg: XdgShell,
    pub(crate) layers: Option<LayerShell>,
    pub(crate) locks: SessionLockState,
    pub(crate) lock: Option<SessionLock>,
    /// The monitors the lock covers.
    pub(crate) covered: Vec<WlOutput>,
    pub(crate) activation: Option<ActivationState>,
    pub(crate) scales: Option<WpFractionalScaleManagerV1>,
    pub(crate) viewports: Option<WpViewporter>,
    pub(crate) alphas: Option<WpAlphaModifierV1>,
    pub(crate) blurs: Option<ExtBackgroundEffectManagerV1>,
    pub(crate) seats: SeatState,
    pub(crate) input: Input,
    pub(crate) clipboard: Clipboard,
    pub(crate) copied: Copied,
    pub(crate) typing: Typing,
    pub(crate) toplevels: Toplevels,
    pub(crate) workspaces: Workspaces,
    pub(crate) layouts: Layouts,
    pub(crate) idle: Idle,
    pub(crate) capture: Capture,
    pub(crate) heads: Heads,
    pub(crate) inhibitor: Option<ZwpKeyboardShortcutsInhibitorV1>,
    pub(crate) surfaces: BTreeMap<SurfaceId, Surface>,
    pub(crate) last_id: u32,
    events: Vec<Event>,
}

impl Wayland {
    pub(crate) fn bind(
        connection: &Connection,
        globals: &GlobalList,
        queue: &QueueHandle<Self>,
        handle: LoopHandle<'static, Self>,
    ) -> Result<Self, Error> {
        let clipboard = Clipboard::bind(globals, queue, &handle)?;
        Ok(Self {
            connection: connection.clone(),
            queue: queue.clone(),
            handle,
            registry: RegistryState::new(globals),
            compositor: CompositorState::bind(globals, queue)?,
            outputs: OutputState::new(globals, queue),
            shm: Shm::bind(globals, queue)?,
            xdg: XdgShell::bind(globals, queue)?,
            layers: LayerShell::bind(globals, queue).ok(),
            locks: SessionLockState::new(globals, queue),
            lock: None,
            covered: Vec::new(),
            activation: ActivationState::bind(globals, queue).ok(),
            scales: globals.bind(queue, 1..=1, Ours).ok(),
            viewports: globals.bind(queue, 1..=1, Ours).ok(),
            alphas: globals.bind(queue, 1..=1, Ours).ok(),
            blurs: globals.bind(queue, 1..=1, Ours).ok(),
            seats: SeatState::new(globals, queue),
            input: Input::default(),
            clipboard,
            copied: Copied::default(),
            typing: Typing::bind(globals, queue),
            toplevels: Toplevels::default(),
            workspaces: Workspaces::default(),
            layouts: Layouts::default(),
            idle: Idle::default(),
            capture: Capture::default(),
            heads: Heads::default(),
            inhibitor: None,
            surfaces: BTreeMap::new(),
            last_id: 0,
            events: Vec::new(),
        })
    }

    pub(crate) fn tell(&mut self, surface: Option<SurfaceId>, what: What) {
        self.events.push(Event { surface, what });
    }

    pub(crate) fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    pub(crate) fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Whether the compositor still listens.
    pub(crate) fn is_there(&self) -> Result<(), Error> {
        if let Some(error) = self.connection.protocol_error() {
            return Err(Error::Gone(error.to_string()));
        }
        self.connection.flush().map_err(|error| Error::Gone(error.to_string()))
    }

    /// The screen locked: `What::Locked` follows, with a surface to draw for
    /// each monitor, or `What::LockEnded`.
    ///
    /// # Errors
    ///
    /// When the compositor has no lock.
    pub fn lock(&mut self) -> Result<(), Error> {
        let lock = self.locks.lock(&self.queue).map_err(|_| Error::Lacks("session-lock"))?;
        (self.lock, self.covered) = (Some(lock), Vec::new());
        let outputs: Vec<_> = self.outputs.outputs().collect();
        for output in outputs {
            self.cover(&output);
        }
        Ok(())
    }

    /// A monitor covered by the lock.
    pub(crate) fn cover(&mut self, output: &WlOutput) {
        // A monitor there as the lock began is told of as a new one, too.
        if self.covered.contains(output) {
            return;
        }
        if let Some(lock) = self.lock.clone() {
            self.covered.push(output.clone());
            let surface = self.compositor.create_surface(&self.queue);
            let surface = lock.create_lock_surface(surface, output, &self.queue);
            self.keep(Role::Lock(surface), (0, 0), false);
        }
    }

    /// The screen unlocked, and the compositor told before the program ends.
    pub fn unlock(&mut self) {
        if let Some(lock) = self.lock.take() {
            lock.unlock();
            if let Err(error) = self.connection.roundtrip() {
                log::error!("the compositor did not say that it unlocked: {error}");
            }
        }
    }

    /// Leave asked for to put a window in front, for the program that is to
    /// have it ([`What::Token`]): the last key or button is what asks.
    /// Whether it was asked for: not of a compositor that gives none.
    #[allow(clippy::must_use_candidate, reason = "most ask and wait")]
    pub fn ask_token(&self, surface: Option<SurfaceId>) -> bool {
        let Some(activation) = &self.activation else {
            return false;
        };
        let data = RequestData {
            app_id: None,
            seat_and_serial: self.input.seat.clone().zip(self.input.serial),
            surface: surface.and_then(|id| self.wl(id)).cloned(),
            udata: (),
        };
        activation.request_token(&self.queue, data);
        true
    }

    /// The window put in front by leave (`token`) another program gave.
    pub fn activate(&self, id: SurfaceId, token: String) {
        if let (Some(activation), Some(surface)) = (&self.activation, self.wl(id)) {
            activation.activate::<Self>(surface, token);
        }
    }
}
