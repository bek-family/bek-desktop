//! A page scrolled by the wheel, step by step but smoothly, and by two
//! fingers on a touchpad, moving on as they are lifted.

use std::time::{Duration, Instant};

use super::{FRAME, PageView, Parts};

/// How far a step of the wheel scrolls, in the page's pixels.
const STEP: f32 = 56.0;
/// How quickly the page follows the wheel: a third of the way is left after
/// this long.
const FOLLOWS: Duration = Duration::from_millis(55);
/// What is left of the way that is gone at once, in the screen's pixels.
const REST: f32 = 0.5;

/// The way the wheel asked for that the page has not gone yet.
#[derive(Default)]
pub struct Wheel {
    left: (f32, f32),
    at: (f32, f32),
    last: Option<Instant>,
}

impl Wheel {
    pub fn next_frame(&self) -> Option<Instant> {
        self.last.map(|last| last + FRAME)
    }

    /// `steps` more of the wheel, over `at`.
    fn turn(&mut self, at: (f32, f32), steps: (f32, f32), scale: f32, now: Instant) {
        let more = |left: f32, steps: f32| {
            // The wheel turned back: what was left the other way is not gone.
            let left = if left * steps < 0.0 { 0.0 } else { left };
            left + steps * STEP * scale
        };
        self.left = (more(self.left.0, steps.0), more(self.left.1, steps.1));
        self.at = at;
        self.last.get_or_insert(now.checked_sub(FRAME).unwrap_or(now));
    }

    /// How far the page goes until `now`, and where on it the wheel is.
    fn step(&mut self, now: Instant) -> Option<((f32, f32), (f32, f32))> {
        let since = now.saturating_duration_since(self.last?).as_secs_f32();
        let part = 1.0 - (-since / FOLLOWS.as_secs_f32()).exp();
        let go = |left: f32| if left.abs() <= REST { left } else { left * part };
        let by = (go(self.left.0), go(self.left.1));
        self.left = (self.left.0 - by.0, self.left.1 - by.1);
        self.last = (self.left != (0.0, 0.0)).then_some(now);
        Some((by, self.at))
    }

    fn stop(&mut self) {
        *self = Self::default();
    }
}

impl PageView {
    /// The wheel turned by `steps`, or two fingers moved by `by`, at `at` on
    /// the canvas; `ended` as they are lifted.
    pub(super) fn scrolled(
        &mut self,
        parts: &mut Parts<'_>,
        at: (f32, f32),
        (by, steps, ended): ((f32, f32), (f32, f32), bool),
        now: Instant,
    ) {
        let scale = self.viewport.factor();
        if steps != (0.0, 0.0) {
            self.flick.stop();
            self.wheel.turn(at, steps, scale, now);
            return self.scroll_on(parts, now);
        }
        if by != (0.0, 0.0) {
            self.wheel.stop();
            let by = (by.0 * scale, by.1 * scale);
            // A page flicked goes the way a finger on it would.
            self.flick.moved((-by.0, -by.1), now);
            self.dirty |= page::scroll_at(parts.document, self.viewport, at, by);
        }
        if ended {
            self.flick.released(at, now, scale);
        }
    }

    pub(super) fn scroll_on(&mut self, parts: &mut Parts<'_>, now: Instant) {
        let scale = self.viewport.factor();
        if let Some((by, at)) = self.wheel.step(now) {
            self.dirty |= page::scroll_at(parts.document, self.viewport, at, by);
        }
        let due = self.flick.next_frame().is_some_and(|at| at <= now);
        if due && let Some((by, at)) = self.flick.step(now, scale) {
            let moved = page::scroll_at(parts.document, self.viewport, at, (-by.0, -by.1));
            self.dirty |= moved;
            if !moved {
                self.flick.stop();
            }
        }
    }

    pub(super) fn stop_scrolling(&mut self) {
        self.flick.stop();
        self.wheel.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_takes_the_page_all_its_way_and_stops() {
        let (mut wheel, mut now) = (Wheel::default(), Instant::now());
        wheel.turn((5.0, 5.0), (0.0, 2.0), 1.5, now);
        let mut gone = 0.0;
        while wheel.next_frame().is_some() {
            now += Duration::from_millis(16);
            gone += wheel.step(now).unwrap().0.1;
        }
        assert!((gone - 2.0 * STEP * 1.5).abs() < 0.01, "{gone}");
    }

    #[test]
    fn the_wheel_turned_back_leaves_what_was_left() {
        let (mut wheel, now) = (Wheel::default(), Instant::now());
        wheel.turn((0.0, 0.0), (0.0, 3.0), 1.0, now);
        wheel.turn((0.0, 0.0), (0.0, -1.0), 1.0, now);
        assert!((wheel.left.1 + STEP).abs() < f32::EPSILON);
    }
}
