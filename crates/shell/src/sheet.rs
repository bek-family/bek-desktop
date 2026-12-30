//! The shell's surfaces: each a page of widgets on a layer of its own, told
//! of the desktop's state as it changes, and asked for what the person did
//! on it.

use std::any::Any;
use std::rc::Rc;
use std::time::Instant;

use bek_sdk::ui::App;
use bek_surface::look::Look;
use bek_surface::{Answer, Error, Key, LayerPlace, Modifiers, SurfaceId, Wayland, What, Widgets};
use render::Fonts;

use crate::art::{Art, Gallery};
use crate::order::Order;
use crate::state::State;

/// What every page of the shell has.
#[derive(Default)]
pub struct Desk {
    pub state: Rc<State>,
    pub art: Rc<Art>,
    /// What the person asked for on it, not done yet.
    pub orders: Vec<Order>,
}

impl Desk {
    pub fn order(&mut self, order: Order) {
        self.orders.push(order);
    }
}

/// A page of the shell.
pub trait Face: App {
    fn desk(&self) -> &Desk;
    fn desk_mut(&mut self) -> &mut Desk;

    /// The state is another.
    fn told(&mut self) {}

    /// A key the page itself does not get, when it takes it.
    fn key(&mut self, _key: &Key) -> bool {
        false
    }

    /// The modifiers held are others.
    fn held(&mut self, _held: Modifiers) {}
}

/// A page's plumbing, the same for each: its `desk` field.
macro_rules! desk {
    () => {
        fn desk(&self) -> &$crate::sheet::Desk {
            &self.desk
        }

        fn desk_mut(&mut self) -> &mut $crate::sheet::Desk {
            &mut self.desk
        }
    };
}
pub(crate) use desk;

/// A page on its surface.
pub struct Sheet<A: Face> {
    pub id: SurfaceId,
    pub page: Widgets<A>,
    /// The element whose box alone takes clicks, by its id; all, for none.
    takes: Option<&'static str>,
    taken: Option<Vec<Place>>,
    /// The element whose box has what is behind it blurred, and how round
    /// that box is.
    blurs: Option<(&'static str, i32)>,
    blurred: Option<Place>,
}

/// Left, top, width, height, in the page's pixels.
type Place = (i32, i32, i32, i32);

/// A box whose corners are `round`, as boxes: its middle, and a line for
/// each step of its corners.
fn rounded((left, top, width, height): Place, round: i32) -> Vec<Place> {
    let round = round.min(width / 2).min(height / 2);
    let middle = (left, top + round, width, height - 2 * round);
    let lines = (0..round).flat_map(|line| {
        let down = (round - line) as f32 - 0.5;
        let across = ((round * round) as f32 - down * down).sqrt();
        let inside = round - across.round() as i32;
        let line_of = |at: i32| (left + inside, at, width - 2 * inside, 1);
        [line_of(top + line), line_of(top + height - 1 - line)]
    });
    [middle].into_iter().chain(lines).collect()
}

/// A sheet, whatever page it has.
pub trait AnySheet {
    fn id(&self) -> SurfaceId;
    fn tell(&mut self, state: &Rc<State>);
    fn set_look(&mut self, look: Look);
    fn happened(&mut self, wayland: &Wayland, fonts: &mut Fonts, what: &What) -> Answer;
    fn go_on(&mut self, fonts: &mut Fonts);
    fn next_wake(&self, wayland: &Wayland) -> Option<Instant>;
    fn draw(&mut self, wayland: &mut Wayland, fonts: &mut Fonts, gallery: &mut Gallery);
    fn take_orders(&mut self) -> Vec<Order>;
    /// The sheet itself, for who knows which page it has.
    fn as_any(&mut self) -> &mut dyn Any;
}

impl<A: Face> Sheet<A> {
    /// `app` laid at `place`, the state told to it.
    ///
    /// # Errors
    ///
    /// When the compositor has no layers.
    pub fn open(
        wayland: &mut Wayland,
        (mut app, place): (A, &LayerPlace),
        (state, look): (&Rc<State>, Look),
    ) -> Result<Self, Error> {
        let id = wayland.open_layer(place)?;
        let desk = app.desk_mut();
        desk.state = state.clone();
        app.told();
        let page = Widgets::new(app, look.panel());
        Ok(Self { id, page, takes: None, taken: None, blurs: None, blurred: None })
    }

    /// Only the boxes inside the element of that id take clicks.
    pub fn taking(mut self, id: &'static str) -> Self {
        self.takes = Some(id);
        self
    }

    /// What is behind the element of that id is blurred, its corners `round`.
    pub fn blurring(mut self, id: &'static str, round: i32) -> Self {
        self.blurs = Some((id, round));
        self
    }

    /// What was drawn told to the compositor: where it takes clicks, and
    /// where what is behind it is blurred.
    fn told_places(&mut self, wayland: &mut Wayland) {
        if let Some((id, round)) = self.blurs
            && let Some(place) = self.page.place_of(id)
            && self.blurred.replace(place) != Some(place)
        {
            wayland.blur(self.id, &rounded(place, round));
            wayland.settle(self.id);
        }
        if let Some(id) = self.takes {
            let place: Vec<_> = self.page.place_of(id).into_iter().collect();
            if self.taken.as_ref() != Some(&place) {
                wayland.set_taking(self.id, &place);
                self.taken = Some(place);
            }
        }
    }
}

impl<A: Face> AnySheet for Sheet<A> {
    fn id(&self) -> SurfaceId {
        self.id
    }

    fn tell(&mut self, state: &Rc<State>) {
        self.page.change(|app| {
            app.desk_mut().state = state.clone();
            app.told();
        });
    }

    fn set_look(&mut self, look: Look) {
        self.page.set_shows(look.panel());
    }

    fn happened(&mut self, wayland: &Wayland, fonts: &mut Fonts, what: &What) -> Answer {
        match what {
            What::Changed => {
                if let Some(size) = wayland.pixels(self.id) {
                    let scale = wayland.scale(self.id);
                    self.page.app().desk().art.set_scale(scale);
                    self.page.resize(size, scale);
                    self.page.change(|_| ());
                }
                return Answer::default();
            }
            What::Key(key) if self.page.change(|app| app.key(key)) => return Answer::default(),
            What::Held(held) => self.page.change(|app| app.held(*held)),
            _ => {}
        }
        self.page.happened(fonts, what)
    }

    fn go_on(&mut self, fonts: &mut Fonts) {
        self.page.go_on(fonts);
    }

    fn next_wake(&self, wayland: &Wayland) -> Option<Instant> {
        wayland.paced(self.id, self.page.next_wake())
    }

    fn draw(&mut self, wayland: &mut Wayland, fonts: &mut Fonts, gallery: &mut Gallery) {
        gallery.hang(&mut self.page);
        if !wayland.is_ready(self.id) || !self.page.wants_drawing() {
            return;
        }
        let change = self.page.draw(fonts);
        if let (Some(change), Some(canvas)) = (change, self.page.view().canvas()) {
            wayland.show(self.id, canvas, &change);
        }
        self.told_places(wayland);
        if let Some((caret, secret)) = self.page.caret(fonts) {
            wayland.set_typing(Some(caret), secret);
        }
    }

    fn take_orders(&mut self) -> Vec<Order> {
        // Nothing of the page changes by this, so that it is not made anew.
        if self.page.app().desk().orders.is_empty() {
            return Vec::new();
        }
        self.page.change(|app| std::mem::take(&mut app.desk_mut().orders))
    }

    fn as_any(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_box_is_narrower_at_its_top_and_its_foot_alone() {
        let places = rounded((10, 0, 100, 60), 20);
        assert_eq!(places[0], (10, 20, 100, 20));
        let at = |line: i32| places.iter().find(|place| place.1 == line && place.3 == 1).unwrap();
        assert!(at(0).2 < at(10).2 && at(19).2 >= 98);
        assert_eq!((at(0).0, at(0).2), (at(59).0, at(59).2), "as at the top, at the foot");
    }
}
