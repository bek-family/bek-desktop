//! The surfaces of a program: windows, panels laid along a monitor's edges,
//! and the screens of a lock; each at the scale of the monitor it is on.

use page::Change;
use render::Canvas;
use smithay_client_toolkit::compositor::Region;
use smithay_client_toolkit::reexports::client::Proxy as _;
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::session_lock::SessionLockSurface;
use smithay_client_toolkit::shell::WaylandSurface as _;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerSurface,
};
use smithay_client_toolkit::shell::xdg::window::{Window, WindowDecorations};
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
        let data = smithay_client_toolkit::compositor::FrameCallbackData(wl.clone());
        wl.frame(&self.queue, data);
        surface.waits = true;
        wl.commit();
        if std::mem::take(&mut surface.new)
            && let Role::Window(window) = &surface.role
        {
            window.set_max_size(None);
            window.commit();
        }
    }

    /// Only `places` of the surface take clicks, in its own pixels: what is
    /// behind the rest has them.
    pub fn set_taking(&self, id: SurfaceId, places: &[(i32, i32, i32, i32)]) {
        let Some(surface) = self.surfaces.get(&id) else {
            return;
        };
        match Region::new(&self.compositor) {
            Ok(region) => {
                for (x, y, width, height) in places {
                    region.add(*x, *y, *width, *height);
                }
                surface.role.wl().set_input_region(Some(region.wl_region()));
                surface.role.wl().commit();
            }
            Err(error) => log::warn!("clicks go where they went: {error}"),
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
