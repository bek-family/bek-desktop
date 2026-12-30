//! The pointer and fingers, and the seat they are a person's at.

use page::desktop::Pointer;
use smithay_client_toolkit::reexports::client::protocol::wl_pointer::{AxisSource, WlPointer};
use smithay_client_toolkit::reexports::client::protocol::wl_seat::WlSeat;
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::reexports::client::protocol::wl_touch::WlTouch;
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::seat::pointer::{
    AxisScroll, BTN_BACK, BTN_EXTRA, BTN_FORWARD, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, BTN_SIDE,
    CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec, ThemedPointer,
};
use smithay_client_toolkit::seat::touch::TouchHandler;
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};

use crate::{Button, Modifiers, SurfaceId, Wayland, What};

/// A step of the wheel, in the hundred-and-twentieths it is told in.
const STEP: f32 = 120.0;

/// What a person has at hand.
#[derive(Default)]
pub struct Input {
    pub seat: Option<WlSeat>,
    pub keyboard: bool,
    pub pointer: Option<ThemedPointer>,
    touch: Option<WlTouch>,
    pub keyboard_on: Option<SurfaceId>,
    pub held: Modifiers,
    /// The last key or button pressed, by which the compositor lets a
    /// program do what only a person may ask for.
    pub serial: Option<u32>,
    cursor: Option<Pointer>,
    /// The surface each finger was put down on.
    fingers: Vec<(i32, Option<SurfaceId>)>,
}

impl Wayland {
    /// The pointer looks so over the program's surfaces, from now on.
    pub fn set_pointer(&mut self, look: Pointer) {
        if self.input.cursor == Some(look) {
            return;
        }
        let Some(pointer) = &self.input.pointer else {
            return;
        };
        let icon = match look {
            Pointer::Arrow => CursorIcon::Default,
            Pointer::Hand => CursorIcon::Pointer,
            Pointer::Text => CursorIcon::Text,
            Pointer::Grab => CursorIcon::Grab,
            Pointer::Grabbing => CursorIcon::Grabbing,
            Pointer::Forbidden => CursorIcon::NotAllowed,
            Pointer::Cross => CursorIcon::Crosshair,
            Pointer::Move => CursorIcon::Move,
            Pointer::Wait => CursorIcon::Wait,
            Pointer::Hidden => {
                _ = pointer.hide_cursor();
                self.input.cursor = Some(look);
                return;
            }
        };
        if pointer.set_cursor(&self.connection, icon).is_ok() {
            self.input.cursor = Some(look);
        }
    }

    fn pointed(&mut self, event: &PointerEvent) {
        let surface = self.id_of(&event.surface);
        let at = (event.position.0 as f32, event.position.1 as f32);
        let what = match &event.kind {
            PointerEventKind::Enter { .. } => {
                // Another program had it: how it looked there is not known.
                self.input.cursor = None;
                What::Pointer { at }
            }
            PointerEventKind::Leave { .. } => What::PointerLeft,
            PointerEventKind::Motion { .. } => What::Pointer { at },
            PointerEventKind::Press { button, serial, .. } => {
                self.input.serial = Some(*serial);
                let Some(button) = button_of(*button) else { return };
                What::Press { button, at }
            }
            PointerEventKind::Release { button, .. } => {
                let Some(button) = button_of(*button) else { return };
                What::Release { button, at }
            }
            PointerEventKind::Axis { horizontal, vertical, source, .. } => {
                scrolled(at, (horizontal, vertical), *source)
            }
        };
        self.tell(surface, what);
    }

    fn finger(&self, id: i32) -> Option<SurfaceId> {
        self.input.fingers.iter().find(|(finger, _)| *finger == id).and_then(|(_, on)| *on)
    }
}

fn button_of(code: u32) -> Option<Button> {
    Some(match code {
        BTN_LEFT => Button::Left,
        BTN_RIGHT => Button::Right,
        BTN_MIDDLE => Button::Middle,
        BTN_SIDE | BTN_BACK => Button::Back,
        BTN_EXTRA | BTN_FORWARD => Button::Forward,
        _ => return None,
    })
}

/// The wheel or two fingers moved.
fn scrolled(at: (f32, f32), axes: (&AxisScroll, &AxisScroll), source: Option<AxisSource>) -> What {
    let steps = |axis: &AxisScroll| {
        if axis.value120 == 0 { axis.discrete as f32 } else { axis.value120 as f32 / STEP }
    };
    let (across, down) = axes;
    let by = (across.absolute as f32, down.absolute as f32);
    let wheel = !matches!(source, Some(AxisSource::Finger | AxisSource::Continuous));
    let steps = if wheel { (steps(across), steps(down)) } else { (0.0, 0.0) };
    What::Scroll { at, by, steps, ended: across.stop || down.stop }
}

impl PointerHandler for Wayland {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            self.pointed(event);
        }
    }
}

impl TouchHandler for Wayland {
    fn down(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlTouch,
        serial: u32,
        _: u32,
        surface: WlSurface,
        id: i32,
        position: (f64, f64),
    ) {
        self.input.serial = Some(serial);
        let on = self.id_of(&surface);
        self.input.fingers.push((id, on));
        self.tell(on, What::TouchDown { finger: id, at: (position.0 as f32, position.1 as f32) });
    }

    fn up(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlTouch, _: u32, _: u32, id: i32) {
        let on = self.finger(id);
        self.input.fingers.retain(|(finger, _)| *finger != id);
        self.tell(on, What::TouchUp { finger: id });
    }

    fn motion(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlTouch,
        _: u32,
        id: i32,
        position: (f64, f64),
    ) {
        let at = (position.0 as f32, position.1 as f32);
        self.tell(self.finger(id), What::TouchMoved { finger: id, at });
    }

    fn shape(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlTouch,
        _: i32,
        _: f64,
        _: f64,
    ) {
    }

    fn orientation(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlTouch, _: i32, _: f64) {}

    fn cancel(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlTouch) {
        for (_, on) in std::mem::take(&mut self.input.fingers) {
            self.tell(on, What::TouchTaken);
        }
    }
}

impl SeatHandler for Wayland {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: WlSeat) {
        self.sit_at(&seat);
    }

    fn new_capability(
        &mut self,
        _: &Connection,
        queue: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        self.sit_at(&seat);
        match capability {
            Capability::Keyboard if !self.input.keyboard => {
                let handle = self.handle.clone();
                let again = Box::new(|it: &mut Self, _: &_, event| it.pressed(&event, true));
                let keyboard =
                    self.seats.get_keyboard_with_repeat(queue, &seat, None, handle, again);
                if let Ok(keyboard) = &keyboard {
                    self.follow_layout(keyboard);
                }
                self.input.keyboard = keyboard.is_ok();
            }
            Capability::Pointer if self.input.pointer.is_none() => {
                let surface = self.compositor.create_surface(queue);
                let (shm, theme) = (self.shm.wl_shm(), ThemeSpec::System);
                let seats = &mut self.seats;
                let pointer =
                    seats.get_pointer_with_theme::<_, ()>(queue, &seat, shm, surface, theme);
                self.input.pointer = pointer.ok();
            }
            Capability::Touch if self.input.touch.is_none() => {
                self.input.touch = self.seats.get_touch(queue, &seat).ok();
            }
            _ => {}
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard => self.input.keyboard = false,
            Capability::Pointer => self.input.pointer = None,
            Capability::Touch => self.input.touch = None,
            _ => {}
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: WlSeat) {
        if self.input.seat.as_ref() == Some(&seat) {
            self.input = Input::default();
        }
    }
}

impl Wayland {
    /// The first seat is the person's; its clipboard and its input method are
    /// asked for as it comes.
    fn sit_at(&mut self, seat: &WlSeat) {
        if self.input.seat.is_some() {
            return;
        }
        self.input.seat = Some(seat.clone());
        self.clipboard.sit_at(&self.queue, seat);
        self.typing.sit_at(&self.queue, seat);
        self.sit_at_copied();
    }
}
