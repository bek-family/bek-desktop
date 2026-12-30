//! What the compositor says of the program's surfaces and of its monitors,
//! as the toolkit hands it over.

use smithay_client_toolkit::activation::{ActivationHandler, RequestData};
use smithay_client_toolkit::compositor::CompositorHandler;
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::client::protocol::wl_output::{Transform, WlOutput};
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::reexports::client::{Connection, Proxy as _, QueueHandle};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::SeatState;
use smithay_client_toolkit::session_lock::{
    SessionLock, SessionLockHandler, SessionLockSurface, SessionLockSurfaceConfigure,
};
use smithay_client_toolkit::shell::WaylandSurface as _;
use smithay_client_toolkit::shell::wlr_layer::{
    LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::shell::xdg::window::{Window, WindowConfigure, WindowHandler};
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1, ext_background_effect_surface_v1,
};
use wayland_protocols::wp::alpha_modifier::v1::client::{
    wp_alpha_modifier_surface_v1, wp_alpha_modifier_v1,
};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::{
    Event as ScalesEvent, WpFractionalScaleManagerV1,
};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
    Event as ScaleEvent, WpFractionalScaleV1,
};
use wayland_protocols::wp::viewporter::client::wp_viewport::{Event as ViewEvent, WpViewport};
use wayland_protocols::wp::viewporter::client::wp_viewporter::{Event as ViewsEvent, WpViewporter};

use crate::wayland::Ours;
use crate::{SurfaceId, Wayland, What};

/// A scale is told in hundred-and-twentieths.
const SCALE_PARTS: f64 = 120.0;

delegate_dispatch2!(Wayland);
delegate_registry!(Wayland);

impl ProvidesRegistryState for Wayland {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState, SeatState];
}

impl ShmHandler for Wayland {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

/// What a monitor has besides its windows: the panel, a window's frame, and
/// some of the ground.
const AROUND: u32 = 120;

impl Wayland {
    /// The largest a window may be on every monitor, for a compositor that
    /// does not say.
    fn room(&self) -> Option<(u32, u32)> {
        let sizes = self.outputs().into_iter().map(|output| output.size);
        let sizes = sizes.filter(|(width, height)| *width > 0 && *height > 0);
        let least = sizes.reduce(|one, other| (one.0.min(other.0), one.1.min(other.1)))?;
        Some((least.0.unsigned_abs(), least.1.unsigned_abs().saturating_sub(AROUND)))
    }

    /// The compositor gave `id` a size; 0 leaves a side to it.
    fn sized(&mut self, id: Option<SurfaceId>, (width, height): (u32, u32)) {
        let Some(id) = id else {
            return;
        };
        if let Some(surface) = self.surfaces.get_mut(&id) {
            let or = |side: u32, wanted: u32| if side == 0 { wanted.max(1) } else { side };
            surface.size = Some((or(width, surface.wanted.0), or(height, surface.wanted.1)));
        }
        self.tell(Some(id), What::Changed);
    }

    fn scaled(&mut self, id: Option<SurfaceId>, scale: f64) {
        let surface = id.and_then(|id| self.surfaces.get_mut(&id));
        if let Some(surface) = surface.filter(|it| (it.scale - scale).abs() > f64::EPSILON) {
            surface.scale = scale;
            self.tell(id, What::Changed);
        }
    }
}

impl CompositorHandler for Wayland {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &WlSurface,
        factor: i32,
    ) {
        let id = self.id_of(surface);
        // One told its scale in parts needs no whole one.
        let whole =
            id.and_then(|id| self.surfaces.get(&id)).is_some_and(|it| it.fractional.is_none());
        if whole {
            self.scaled(id, f64::from(factor.max(1)));
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, _: u32) {
        let id = self.id_of(surface);
        if let Some(surface) = id.and_then(|id| self.surfaces.get_mut(&id)) {
            surface.waits = false;
        }
        self.tell(id, What::Frame);
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}

impl OutputHandler for Wayland {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        self.cover(&output);
        self.tell(None, What::Outputs);
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {
        self.tell(None, What::Outputs);
    }

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        self.covered.retain(|own| *own != output);
        self.tell(None, What::Outputs);
    }
}

impl WindowHandler for Wayland {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, window: &Window) {
        self.tell(self.id_of(window.wl_surface()), What::Close);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        window: &Window,
        configure: WindowConfigure,
        _: u32,
    ) {
        let id = self.id_of(window.wl_surface());
        if let Some(surface) = id.and_then(|id| self.surfaces.get_mut(&id)) {
            surface.active = configure.is_activated();
            surface.maximized = configure.is_maximized();
            surface.fullscreen = configure.is_fullscreen();
        }
        let (width, height) = configure.new_size;
        // Left to it, it is as large as it asked to be, where there is room.
        let room =
            configure.suggested_bounds.or_else(|| self.room()).unwrap_or((u32::MAX, u32::MAX));
        let wanted = id.and_then(|id| self.surfaces.get(&id)).map_or(room, |it| it.wanted);
        let width = width.map_or(wanted.0.min(room.0), u32::from);
        let height = height.map_or(wanted.1.min(room.1), u32::from);
        self.sized(id, (width, height));
    }
}

impl LayerShellHandler for Wayland {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        self.tell(self.id_of(layer.wl_surface()), What::Gone);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.sized(self.id_of(layer.wl_surface()), configure.new_size);
    }
}

impl SessionLockHandler for Wayland {
    fn locked(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        self.tell(None, What::Locked);
    }

    fn finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        self.lock = None;
        self.tell(None, What::LockEnded);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: SessionLockSurface,
        configure: SessionLockSurfaceConfigure,
        _: u32,
    ) {
        self.sized(self.id_of(surface.wl_surface()), configure.new_size);
    }
}

impl ActivationHandler for Wayland {
    type RequestUdata = ();

    fn new_token(&mut self, token: String, data: &RequestData<()>) {
        let surface = data.surface.as_ref().and_then(|surface| self.id_of(surface));
        self.tell(surface, What::Token(token));
    }
}

impl Dispatch2<WpFractionalScaleV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        scale: &WpFractionalScaleV1,
        event: ScaleEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        if let ScaleEvent::PreferredScale { scale: parts } = event {
            let its = |own: &Option<WpFractionalScaleV1>| {
                own.as_ref().is_some_and(|own| own.id() == scale.id())
            };
            let found = wayland.surfaces.iter().find(|(_, surface)| its(&surface.fractional));
            let id = found.map(|(id, _)| *id);
            wayland.scaled(id, f64::from(parts) / SCALE_PARTS);
        }
    }
}

/// Protocols that tell nothing.
macro_rules! silent {
    ($($proxy:ty, $event:ty;)*) => {
        $(impl Dispatch2<$proxy, Wayland> for Ours {
            fn event(
                &self,
                _: &mut Wayland,
                _: &$proxy,
                _: $event,
                _: &Connection,
                _: &QueueHandle<Wayland>,
            ) {
            }
        })*
    };
}

silent! {
    WpFractionalScaleManagerV1, ScalesEvent;
    WpViewporter, ViewsEvent;
    WpViewport, ViewEvent;
    wp_alpha_modifier_v1::WpAlphaModifierV1, wp_alpha_modifier_v1::Event;
    wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1, wp_alpha_modifier_surface_v1::Event;
    ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1, ext_background_effect_manager_v1::Event;
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1, ext_background_effect_surface_v1::Event;
}
