//! What comes on the screen and goes off it moves there: the compositor
//! moves the surface and makes it clearer, frame by frame, as many times a
//! second as the monitor has, while its page is drawn once.

use std::time::{Duration, Instant};

use bek_surface::{LayerPlace, SurfaceId, Wayland};

use super::Shell;

/// How long what opens takes to come, and what closes to go: that is not
/// waited for.
const COMES: Duration = Duration::from_millis(180);
const GOES: Duration = Duration::from_millis(120);
/// How far from its place it comes, in the page's pixels.
const WAY: f32 = 24.0;
/// After how long a frame is not waited for any more: the compositor says
/// nothing of a surface that is off the screen.
const LATE: Duration = Duration::from_millis(40);

/// A number on its way to another: quick at first, and slower as it is near.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    from: f32,
    to: f32,
    /// None, while it waits to begin.
    began: Option<Instant>,
    lasts: Duration,
}

impl Glide {
    pub fn new(from: f32, to: f32, lasts: Duration) -> Self {
        Self { from, to, began: None, lasts }
    }

    /// Where it is `now`.
    pub fn at(&self, now: Instant) -> f32 {
        let since = self.began.map_or(Duration::ZERO, |began| now.saturating_duration_since(began));
        if since >= self.lasts {
            return self.to;
        }
        let left = 1.0 - since.as_secs_f32() / self.lasts.as_secs_f32();
        self.to + (self.from - self.to) * left.powi(3)
    }

    pub fn is_over(&self, now: Instant) -> bool {
        self.began.is_some_and(|began| now.saturating_duration_since(began) >= self.lasts)
    }

    pub fn begin(&mut self, now: Instant) {
        self.began.get_or_insert(now);
    }

    /// It goes to `to` from where it is `now`.
    pub fn turn(&mut self, to: f32, lasts: Duration, now: Instant) {
        *self = Self { from: self.at(now), to, began: Some(now), lasts };
    }
}

/// When a surface was last moved, so that it is again as that frame is seen.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pace(Option<Instant>);

impl Pace {
    /// Whether the next frame of it is due; it is then counted as made.
    pub fn is_due(&mut self, (wayland, id): (&Wayland, SurfaceId), now: Instant) -> bool {
        let late = self.0.is_none_or(|told| now.saturating_duration_since(told) >= LATE);
        let due = wayland.is_ready(id) || late;
        if due {
            self.0 = Some(now);
        }
        due
    }

    /// When it is to be looked at, if no frame of it is said to be seen.
    pub fn next(&self, (wayland, id): (&Wayland, SurfaceId)) -> Instant {
        let now = Instant::now();
        if wayland.is_ready(id) { now } else { self.0.map_or(now, |told| told + LATE) }
    }
}

/// A surface on its way in, or out.
pub struct Moving {
    id: SurfaceId,
    margin: [i32; 4],
    /// The edge it comes from, by its place among the margins; none for what
    /// is in the middle, and only becomes clearer.
    edge: Option<usize>,
    glide: Glide,
    goes: bool,
    pace: Pace,
}

impl Moving {
    fn new(id: SurfaceId, place: &LayerPlace, goes: bool) -> Self {
        let edges = place.edges;
        let edge = match (edges.top, edges.bottom) {
            (true, false) => Some(0),
            (false, true) => Some(2),
            _ => None,
        };
        let glide = if goes { Glide::new(1.0, 0.0, GOES) } else { Glide::new(0.0, 1.0, COMES) };
        Self { id, margin: place.margin, edge, glide, goes, pace: Pace::default() }
    }

    fn shift(&self, wayland: &mut Wayland, now: Instant) {
        let (seen, mut margin) = (self.glide.at(now), self.margin);
        if let Some(edge) = self.edge {
            margin[edge] -= ((1.0 - seen) * WAY).round() as i32;
        }
        wayland.shift(self.id, margin, seen);
    }

    /// A frame of it, if one is due; whether there are more.
    fn go_on(&mut self, wayland: &mut Wayland, now: Instant) -> bool {
        // Its page is drawn first, however long that takes.
        if !wayland.is_shown(self.id) || !self.pace.is_due((wayland, self.id), now) {
            return true;
        }
        self.glide.begin(now);
        self.shift(wayland, now);
        let over = self.glide.is_over(now);
        if over && self.goes {
            wayland.close(self.id);
        }
        !over
    }
}

impl Shell {
    fn moves(&self) -> bool {
        self.look.pace.is_some()
    }

    /// A surface just opened comes to its place.
    pub(super) fn comes(&mut self, id: SurfaceId, place: &LayerPlace) {
        if self.moves() {
            let moving = Moving::new(id, place, false);
            moving.shift(&mut self.wayland, Instant::now());
            self.moving.push(moving);
        }
    }

    /// A surface closed, once it is gone from the person's sight. Nothing on
    /// it can be clicked or written meanwhile.
    pub(super) fn goes(&mut self, id: SurfaceId, place: &LayerPlace) {
        let was = self.moving.iter().position(|moving| moving.id == id);
        let was = was.map(|at| self.moving.swap_remove(at));
        if !self.moves() || !self.wayland.is_shown(id) {
            return self.wayland.close(id);
        }
        self.wayland.let_go(id);
        let (mut moving, now) = (Moving::new(id, place, true), Instant::now());
        if let Some(was) = was {
            moving.glide = was.glide;
            moving.glide.turn(0.0, GOES, now);
        }
        self.moving.push(moving);
    }

    /// What is on its way out gone now: a picture of the screen is taken.
    pub(super) fn hurry(&mut self) {
        for gone in self.moving.extract_if(.., |moving| moving.goes) {
            self.wayland.close(gone.id);
        }
    }

    /// What is on its way moved on; those moved, to be settled.
    pub(super) fn move_on(&mut self) -> Vec<SurfaceId> {
        let now = Instant::now();
        let moved = self.moving.iter().map(|moving| moving.id).collect();
        self.moving.retain_mut(|moving| moving.go_on(&mut self.wayland, now));
        moved
    }

    pub(super) fn next_move(&self) -> Option<Instant> {
        let shown = self.moving.iter().filter(|moving| self.wayland.is_shown(moving.id));
        shown.map(|moving| moving.pace.next((&self.wayland, moving.id))).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_begins_as_it_is_let_and_turns_back_from_where_it_is() {
        let (now, long) = (Instant::now(), Duration::from_millis(100));
        let mut glide = Glide::new(0.0, 1.0, long);
        assert!(glide.at(now + long) < f32::EPSILON && !glide.is_over(now + long), "it waits");
        glide.begin(now);
        let half = glide.at(now + long / 2);
        assert!(half > 0.5 && half < 1.0, "quick at first: {half}");
        glide.turn(0.0, long, now + long / 2);
        assert!((glide.at(now + long / 2) - half).abs() < 0.001, "no leap");
        assert!(glide.at(now + long * 2) < f32::EPSILON);
        assert!(glide.is_over(now + long * 2));
    }
}
