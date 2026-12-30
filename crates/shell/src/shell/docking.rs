//! The dock on each monitor: at the screen's foot while nothing is where it
//! stands, and out of a window's way else, until the pointer comes for it.

use std::time::{Duration, Instant};

use bek_surface::{Edges, Error, LayerPlace, Output, SurfaceId, What};
use page::Change;
use render::{Canvas, Color};

use super::Shell;
use super::moving::{Glide, Pace};
use crate::order::{Menu, Popup};
use crate::pages::dock::{self, Dock as Page};
use crate::sheet::Sheet;

/// How long the pointer is at the screen's foot before the dock comes, so
/// that one only passing by does not call it; and how long after it left the
/// dock goes.
const DWELLS: Duration = Duration::from_millis(80);
const LINGERS: Duration = Duration::from_millis(350);
/// How long it takes to come, and to go.
const SLIDES: Duration = Duration::from_millis(220);

/// A box of a monitor: left, top, width, height.
type Place = (i32, i32, i32, i32);

/// A monitor's dock.
pub struct Dock {
    pub output: Output,
    pub sheet: Sheet<Page>,
    /// A line at the screen's foot, that tells of the pointer while the dock
    /// is away.
    edge: SurfaceId,
    /// How much of it is out, while it is on its way.
    glide: Glide,
    moves: bool,
    out: bool,
    pace: Pace,
    /// Whether the pointer is at it, and since when it is so.
    held: bool,
    since: Instant,
}

impl Dock {
    fn hold(&mut self, held: bool) {
        if self.held != held {
            (self.held, self.since) = (held, Instant::now());
        }
    }

    /// Whether the pointer has it out.
    fn is_held(&self, now: Instant) -> bool {
        let long = now.saturating_duration_since(self.since);
        if self.held { self.out || long >= DWELLS } else { self.out && long < LINGERS }
    }

    /// When the pointer, as it is, will have it out or let it go.
    fn next(&self) -> Option<Instant> {
        let at = match (self.held, self.out) {
            (true, false) => self.since + DWELLS,
            (false, true) => self.since + LINGERS,
            _ => return None,
        };
        (at > Instant::now()).then_some(at)
    }

    /// Where it is on its monitor when it is out, once it was drawn.
    pub fn place(&self) -> Option<Place> {
        let icon = self.sheet.page.app().desk.state.preferences.dock().icon;
        let (left, top, width, height) = self.sheet.page.place_of("dock")?;
        let above = self.output.size.1 - dock::size(icon).1 as i32;
        Some((left, above + top, width, height))
    }

    pub fn is_out(&self) -> bool {
        self.out
    }
}

/// Whether two boxes have a place in common.
fn meet(one: Place, other: Place) -> bool {
    let along = |from: i32, long: i32, other: i32, other_long: i32| {
        from < other + other_long && other < from + long
    };
    along(one.0, one.2, other.0, other.2) && along(one.1, one.3, other.1, other.3)
}

impl Shell {
    /// # Errors
    ///
    /// When the compositor has no layers.
    pub(super) fn dock(&mut self, output: &Output) -> Result<Dock, Error> {
        let own = self.state.preferences.dock();
        let mut place = LayerPlace {
            name: "bek-dock".to_owned(),
            edges: Edges::BOTTOM,
            size: dock::size(own.icon),
            keeps: if own.hides { 0 } else { dock::height(own.icon) as i32 },
            output: Some(output.clone()),
            ..LayerPlace::default()
        };
        let page = Page { width: output.size.0.unsigned_abs(), ..Page::default() };
        let sheet = self.sheet(page, &place)?.taking("dock").blurring("card", dock::ROUND);
        // Opened after the dock it is over it: the pointer that called the
        // dock is still at the edge as that comes under it, and leaves by a
        // move of its own, of which the compositor tells.
        "bek-edge".clone_into(&mut place.name);
        (place.size, place.keeps) = ((0, 1), -1);
        let edge = self.wayland.open_layer(&place)?;
        Ok(Dock {
            output: output.clone(),
            sheet,
            edge,
            glide: Glide::new(1.0, 1.0, SLIDES),
            moves: false,
            out: true,
            pace: Pace::default(),
            held: false,
            since: Instant::now(),
        })
    }

    pub(super) fn undock(&mut self, dock: &Dock) {
        self.wayland.close(dock.edge);
        self.wayland.close(dock.sheet.id);
    }

    /// Something that happened at a screen's foot; whether it was there.
    pub(super) fn at_edge(&mut self, id: SurfaceId, what: &What) -> bool {
        let Some(dock) = self.on.docks.iter_mut().find(|dock| dock.edge == id) else {
            return false;
        };
        match what {
            What::Changed => {
                let mut pixel = Canvas::new(1, 1);
                pixel.clear(Color::rgb(0).with_alpha(0));
                self.wayland.show(id, &pixel, &Change::whole(&pixel));
            }
            What::Pointer { .. } => dock.hold(true),
            What::PointerLeft => dock.hold(false),
            _ => {}
        }
        true
    }

    /// The pointer came on a dock, or left it.
    pub(super) fn at_dock(&mut self, id: SurfaceId, what: &What) {
        if let Some(dock) = self.on.docks.iter_mut().find(|dock| dock.sheet.id == id) {
            match what {
                What::Pointer { .. } => dock.hold(true),
                What::PointerLeft => dock.hold(false),
                _ => {}
            }
        }
    }

    /// Whether a window is where the dock stands.
    fn is_covered(&self, dock: &Dock) -> bool {
        let Some(place) = dock.place() else {
            return false;
        };
        self.state.seen().into_iter().any(|window| {
            let own = self.wayland.place_on(&window.id(), &dock.output.name);
            own.is_some_and(|own| meet(own, place))
        })
    }

    /// Each dock sent out, or away, as it is to be now.
    pub(super) fn see_docks(&mut self) {
        let now = Instant::now();
        let hides = self.state.preferences.dock().hides;
        // It stays under what was opened from it.
        let popup = self.on.opened.as_ref().and_then(|opened| opened.popup.as_ref());
        let opened =
            matches!(popup, Some(Popup::Launcher | Popup::Run | Popup::Menu(Menu::Program(_))));
        let out = |dock: &Dock| !hides || opened || dock.is_held(now) || !self.is_covered(dock);
        let outs: Vec<bool> = self.on.docks.iter().map(out).collect();
        let lasts = if self.look.pace.is_some() { SLIDES } else { Duration::ZERO };
        for (dock, out) in self.on.docks.iter_mut().zip(outs) {
            if dock.out != out {
                dock.glide.turn(f32::from(u8::from(out)), lasts, now);
                (dock.out, dock.moves, dock.pace) = (out, true, Pace::default());
            }
        }
    }

    /// The docks on their way moved on; those moved, to be settled.
    pub(super) fn slide_docks(&mut self) -> Vec<SurfaceId> {
        let now = Instant::now();
        let icon = self.state.preferences.dock().icon;
        let mut moved = Vec::new();
        for dock in &mut self.on.docks {
            let id = dock.sheet.id;
            if !dock.moves || !dock.pace.is_due((&self.wayland, id), now) {
                continue;
            }
            let away = (1.0 - dock.glide.at(now)) * dock::size(icon).1 as f32;
            self.wayland.shift(id, [0, 0, -(away.round() as i32), 0], 1.0);
            dock.moves = !dock.glide.is_over(now);
            moved.push(id);
        }
        moved
    }

    pub(super) fn next_slide(&self) -> Option<Instant> {
        let docks = self.on.docks.iter();
        docks
            .flat_map(|dock| {
                let own = (&self.wayland, dock.sheet.id);
                [dock.next(), dock.moves.then(|| dock.pace.next(own))]
            })
            .flatten()
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_beside_the_dock_or_over_it_is_not_where_it_stands() {
        let dock = (400, 730, 480, 70);
        assert!(meet((0, 36, 1280, 764), dock), "one that fills the screen");
        assert!(meet((0, 0, 401, 800), dock));
        assert!(!meet((0, 36, 400, 764), dock), "side by side");
        assert!(!meet((300, 36, 600, 694), dock), "it ends where the dock begins");
    }
}
