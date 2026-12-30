//! The surfaces of a program: windows, panels laid along a monitor's edges,
//! and the screens of a lock; each at the scale of the monitor it is on.

use std::time::Instant;

use page::Change;
use render::Canvas;
use smithay_client_toolkit::compositor::{CompositorState, Region};
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::reexports::client::{Proxy as _, QueueHandle};
use smithay_client_toolkit::session_lock::SessionLockSurface;
use smithay_client_toolkit::shell::WaylandSurface as _;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerSurface,
};
use smithay_client_toolkit::shell::xdg::window::{Window, WindowDecorations};
use wayland_protocols::ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1;
use wayland_protocols::wp::alpha_modifier::v1::client::wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1;
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;

use crate::buffers::Buffers;
use crate::wayland::{Error, Ours, Wayland};
use crate::{Output, SurfaceId};

/// A window as it is asked for; the compositor may give another size.
#[derive(Clone, Debug, Default)]
pub struct WindowPlace {
    /// What the compositor and the panel know it by: its `.desktop` file's
    /// name.
    pub app: String,
    pub title: String,
    pub size: (u32, u32),
    pub least: (u32, u32),
    pub maximized: bool,
}

/// How near a panel is to who looks: under every window, or over them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    /// Behind all: the wallpaper.
    Back,
    #[default]
    Panel,
    /// Over windows that fill the screen too.
    Over,
}

/// The edges a panel is laid along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "each edge is or is not")]
pub struct Edges {
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
    pub left: bool,
}

impl Edges {
    pub const ALL: Self = Self { top: true, right: true, bottom: true, left: true };
    pub const BOTTOM: Self = Self { top: false, right: true, bottom: true, left: true };
}

/// Who has the keyboard while a panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hold {
    /// Whoever has it.
    #[default]
    Never,
    /// It, once it is clicked.
    Asked,
    /// It alone.
    Always,
}

/// A panel as it is asked for.
#[derive(Clone, Debug, Default)]
pub struct LayerPlace {
    pub name: String,
    pub level: Level,
    pub edges: Edges,
    /// 0 across or down: from edge to edge.
    pub size: (u32, u32),
    /// How much of the screen windows leave to it; -1 to reach under other
    /// panels.
    pub keeps: i32,
    /// Its distance from the edges: top, right, bottom, left.
    pub margin: [i32; 4],
    pub keyboard: Hold,
    /// The monitor it is on; the compositor's choice, when none.
    pub output: Option<Output>,
}

pub(crate) enum Role {
    Window(Window),
    Layer(LayerSurface),
    Lock(SessionLockSurface),
}

impl Role {
    fn wl(&self) -> &WlSurface {
        match self {
            Role::Window(window) => window.wl_surface(),
            Role::Layer(layer) => layer.wl_surface(),
            Role::Lock(lock) => lock.wl_surface(),
        }
    }
}

/// A surface of the program's.
#[allow(clippy::struct_excessive_bools, reason = "each is so or not")]
pub(crate) struct Surface {
    pub role: Role,
    buffers: Buffers,
    viewport: Option<WpViewport>,
    pub fractional: Option<WpFractionalScaleV1>,
    /// How much of it is seen, and what is blurred behind it: each from when
    /// it is first asked for.
    alpha: Option<WpAlphaModifierSurfaceV1>,
    effect: Option<ExtBackgroundEffectSurfaceV1>,
    /// It was moved or made clearer, and the compositor not told that this is
    /// all.
    shifted: bool,
    /// In its own pixels, as the compositor last said; none before it did.
    pub size: Option<(u32, u32)>,
    /// What it asked for, where the compositor leaves it to it.
    pub wanted: (u32, u32),
    /// A window that no frame was shown in yet.
    pub new: bool,
    /// The screen's pixels a pixel of its own is.
    pub scale: f64,
    pub active: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    /// Whether a frame was shown whose turn is not over yet.
    pub waits: bool,
}

impl Drop for Surface {
    fn drop(&mut self) {
        if let Some(fractional) = self.fractional.take() {
            fractional.destroy();
        }
        if let Some(viewport) = self.viewport.take() {
            viewport.destroy();
        }
        if let Some(alpha) = self.alpha.take() {
            alpha.destroy();
        }
        if let Some(effect) = self.effect.take() {
            effect.destroy();
        }
    }
}

impl Wayland {
    /// A window opened; it shows once it is drawn, after its first
    /// [`What::Changed`](crate::What::Changed).
    pub fn open_window(&mut self, place: &WindowPlace) -> SurfaceId {
        let surface = self.compositor.create_surface(&self.queue);
        let window = self.xdg.create_window(surface, WindowDecorations::RequestServer, &self.queue);
        window.set_app_id(&place.app);
        window.set_title(&place.title);
        window.set_min_size(Some(place.least).filter(|(width, height)| width * height > 0));
        // COSMIC makes a new window two thirds of the monitor at most, unless
        // that window says itself how large it may be. It does until it is
        // there (`show`): then a person makes it as large as they like.
        let (width, height) = place.size;
        let most = (width.max(place.least.0), height.max(place.least.1));
        window.set_max_size((width * height > 0).then_some(most));
        if place.maximized {
            window.set_maximized();
        }
        let id = self.keep(Role::Window(window), place.size, false);
        self.commit(id);
        id
    }

    /// A panel opened.
    ///
    /// # Errors
    ///
    /// When the compositor has none.
    pub fn open_layer(&mut self, place: &LayerPlace) -> Result<SurfaceId, Error> {
        let layers = self.layers.as_ref().ok_or(Error::Lacks("layer-shell"))?;
        let surface = self.compositor.create_surface(&self.queue);
        let output = place.output.as_ref().map(|output| &output.wl);
        let name = Some(place.name.clone());
        let level = match place.level {
            Level::Back => Layer::Background,
            Level::Panel => Layer::Top,
            Level::Over => Layer::Overlay,
        };
        let layer = layers.create_layer_surface(&self.queue, surface, level, name, output);
        set_place(&layer, place);
        let id = self.keep(Role::Layer(layer), place.size, true);
        self.commit(id);
        Ok(id)
    }

    /// A panel laid otherwise: its size, its edges, its hold of the keyboard.
    pub fn move_layer(&mut self, id: SurfaceId, place: &LayerPlace) {
        if let Some(surface) = self.surfaces.get_mut(&id)
            && let Role::Layer(layer) = &surface.role
        {
            set_place(layer, place);
            surface.wanted = place.size;
            layer.commit();
        }
    }

    pub(crate) fn keep(&mut self, role: Role, wanted: (u32, u32), clear: bool) -> SurfaceId {
        self.last_id += 1;
        let id = SurfaceId(self.last_id);
        let wl = role.wl().clone();
        let viewport = self.viewports.as_ref().map(|it| it.get_viewport(&wl, &self.queue, Ours));
        let scales = self.scales.as_ref().filter(|_| viewport.is_some());
        let fractional = scales.map(|it| it.get_fractional_scale(&wl, &self.queue, Ours));
        let surface = Surface {
            role,
            buffers: Buffers::new(clear),
            viewport,
            fractional,
            alpha: None,
            effect: None,
            shifted: false,
            size: None,
            wanted,
            new: true,
            scale: 1.0,
            active: false,
            maximized: false,
            fullscreen: false,
            waits: false,
        };
        self.surfaces.insert(id, surface);
        id
    }

    fn commit(&self, id: SurfaceId) {
        if let Some(surface) = self.surfaces.get(&id) {
            surface.role.wl().commit();
        }
    }

    /// A surface closed.
    pub fn close(&mut self, id: SurfaceId) {
        self.surfaces.remove(&id);
    }

    /// Its size in its own pixels, once the compositor gave it one.
    #[must_use]
    pub fn size(&self, id: SurfaceId) -> Option<(u32, u32)> {
        self.surfaces.get(&id)?.size
    }

    #[must_use]
    pub fn scale(&self, id: SurfaceId) -> f32 {
        self.surfaces.get(&id).map_or(1.0, |surface| surface.scale as f32)
    }

    /// Its size in the screen's pixels: a canvas of it is so large.
    #[must_use]
    pub fn pixels(&self, id: SurfaceId) -> Option<(u32, u32)> {
        let surface = self.surfaces.get(&id)?;
        let (width, height) = surface.size?;
        let side = |side: u32| ((f64::from(side) * surface.scale).round() as u32).max(1);
        Some((side(width), side(height)))
    }

    /// When a surface that wants to be seen to at `wake` is: not while its
    /// last frame is still on its way to the screen. The compositor says when
    /// it is there ([`What::Frame`](crate::What)), and so how many frames a
    /// second there are.
    #[must_use]
    pub fn paced(&self, id: SurfaceId, wake: Option<Instant>) -> Option<Instant> {
        wake.filter(|_| self.surfaces.get(&id).is_none_or(|surface| !surface.waits))
    }

    /// Whether a frame of it was ever shown.
    #[must_use]
    pub fn is_shown(&self, id: SurfaceId) -> bool {
        self.surfaces.get(&id).is_some_and(|surface| !surface.new)
    }

    /// Whether it can be drawn now: it has a size, and its last frame was
    /// shown.
    #[must_use]
    pub fn is_ready(&self, id: SurfaceId) -> bool {
        self.surfaces.get(&id).is_some_and(|surface| surface.size.is_some() && !surface.waits)
    }

    #[must_use]
    pub fn is_maximized(&self, id: SurfaceId) -> bool {
        self.surfaces.get(&id).is_some_and(|surface| surface.maximized)
    }

    /// Whether it fills its monitor.
    #[must_use]
    pub fn is_fullscreen(&self, id: SurfaceId) -> bool {
        self.surfaces.get(&id).is_some_and(|surface| surface.fullscreen)
    }

    /// `canvas` shown on the surface, `change` of it new. The compositor
    /// says when it is ready for the next one ([`What::Frame`](crate::What)).
    pub fn show(&mut self, id: SurfaceId, canvas: &Canvas, change: &Change) {
        let Some(surface) = self.surfaces.get_mut(&id) else {
            return;
        };
        let wl = surface.role.wl().clone();
        if !surface.buffers.show((&self.shm, &wl), canvas, change) {
            return;
        }
        let (width, height) = surface.size.unwrap_or(surface.wanted);
        if let Some(viewport) = &surface.viewport {
            viewport.set_destination(width.max(1) as i32, height.max(1) as i32);
        } else {
            wl.set_buffer_scale((surface.scale.round() as i32).max(1));
        }
        surface.show_so(&self.queue);
        if std::mem::take(&mut surface.new)
            && let Role::Window(window) = &surface.role
        {
            window.set_max_size(None);
            window.commit();
        }
    }

    /// A panel moved to `margin` from its edges, and `seen` of it (1 for all),
    /// with its next frame: the one shown next, or [`Wayland::settle`]'s. The
    /// compositor does it, and nothing is drawn anew.
    pub fn shift(&mut self, id: SurfaceId, margin: [i32; 4], seen: f32) {
        let Some(surface) = self.surfaces.get_mut(&id) else {
            return;
        };
        if let Role::Layer(layer) = &surface.role {
            let [top, right, bottom, left] = margin;
            layer.set_margin(top, right, bottom, left);
        }
        if surface.alpha.is_none()
            && let Some(alphas) = &self.alphas
        {
            surface.alpha = Some(alphas.get_surface(surface.role.wl(), &self.queue, Ours));
        }
        if let Some(alpha) = &surface.alpha {
            alpha.set_multiplier((f64::from(seen.clamp(0.0, 1.0)) * f64::from(u32::MAX)) as u32);
        }
        surface.shifted = true;
    }

    /// A panel that was only shifted shown so; one not drawn yet is as it is
    /// drawn, for no frame of it is seen before.
    pub fn settle(&mut self, id: SurfaceId) {
        let surface = self.surfaces.get_mut(&id);
        if let Some(surface) = surface.filter(|surface| surface.shifted && !surface.new) {
            surface.show_so(&self.queue);
        }
    }

    /// What is behind `places` of the surface blurred from its next frame on,
    /// where the compositor does that.
    pub fn blur(&mut self, id: SurfaceId, places: &[(i32, i32, i32, i32)]) {
        let (Some(surface), Some(blurs)) = (self.surfaces.get_mut(&id), &self.blurs) else {
            return;
        };
        let wl = surface.role.wl();
        let effect = surface
            .effect
            .get_or_insert_with(|| blurs.get_background_effect(wl, &self.queue, Ours));
        if let Some(region) = region_of(&self.compositor, places) {
            effect.set_blur_region(Some(region.wl_region()));
            surface.shifted = true;
        }
    }

    /// Nobody writes on the panel any more, and nothing on it is clicked: it
    /// is on its way out.
    pub fn let_go(&mut self, id: SurfaceId) {
        if let Some(surface) = self.surfaces.get(&id)
            && let Role::Layer(layer) = &surface.role
        {
            layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        }
        self.set_taking(id, &[]);
    }

    /// Only `places` of the surface take clicks, in its own pixels: what is
    /// behind the rest has them.
    pub fn set_taking(&self, id: SurfaceId, places: &[(i32, i32, i32, i32)]) {
        let Some(surface) = self.surfaces.get(&id) else {
            return;
        };
        if let Some(region) = region_of(&self.compositor, places) {
            surface.role.wl().set_input_region(Some(region.wl_region()));
            surface.role.wl().commit();
        }
    }

    pub fn set_title(&self, id: SurfaceId, title: &str) {
        self.with_window(id, |window| window.set_title(title));
    }

    pub fn set_fullscreen(&self, id: SurfaceId, on: bool) {
        self.with_window(id, |window| {
            if on { window.set_fullscreen(None) } else { window.unset_fullscreen() }
        });
    }

    fn with_window(&self, id: SurfaceId, act: impl FnOnce(&Window)) {
        if let Some(Surface { role: Role::Window(window), .. }) = self.surfaces.get(&id) {
            act(window);
        }
    }

    pub(crate) fn wl(&self, id: SurfaceId) -> Option<&WlSurface> {
        self.surfaces.get(&id).map(|surface| surface.role.wl())
    }

    pub(crate) fn id_of(&self, wl: &WlSurface) -> Option<SurfaceId> {
        let found = self.surfaces.iter().find(|(_, surface)| surface.role.wl().id() == wl.id());
        found.map(|(id, _)| *id)
    }
}

impl Surface {
    /// All that was asked of it done at once, and the compositor asked to say
    /// when it is seen.
    fn show_so(&mut self, queue: &QueueHandle<Wayland>) {
        let wl = self.role.wl();
        wl.frame(queue, smithay_client_toolkit::compositor::FrameCallbackData(wl.clone()));
        wl.commit();
        (self.waits, self.shifted) = (true, false);
    }
}

fn region_of(compositor: &CompositorState, places: &[(i32, i32, i32, i32)]) -> Option<Region> {
    let region = Region::new(compositor)
        .map_err(|error| log::warn!("a part of a surface is not told: {error}"))
        .ok()?;
    for (x, y, width, height) in places {
        region.add(*x, *y, *width, *height);
    }
    Some(region)
}

fn set_place(layer: &LayerSurface, place: &LayerPlace) {
    let Edges { top, right, bottom, left } = place.edges;
    let mut anchor = Anchor::empty();
    anchor.set(Anchor::TOP, top);
    anchor.set(Anchor::RIGHT, right);
    anchor.set(Anchor::BOTTOM, bottom);
    anchor.set(Anchor::LEFT, left);
    layer.set_anchor(anchor);
    layer.set_size(place.size.0, place.size.1);
    layer.set_exclusive_zone(place.keeps);
    let [top, right, bottom, left] = place.margin;
    layer.set_margin(top, right, bottom, left);
    layer.set_keyboard_interactivity(match place.keyboard {
        Hold::Never => KeyboardInteractivity::None,
        Hold::Asked => KeyboardInteractivity::OnDemand,
        Hold::Always => KeyboardInteractivity::Exclusive,
    });
}
