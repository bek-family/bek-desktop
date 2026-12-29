//! A hand for tests in a nested session: a pointer the compositor takes for
//! a mouse, kept for as long as commands come on the standard input, a line
//! each: `at 100 200`, `press`, `release`, `click`, `right`, `wheel 3`,
//! `wait 500`. The screen's size is its argument: `hand 1280x960`.

use std::io::BufRead as _;
use std::time::{Duration, Instant};

use smithay_client_toolkit::reexports::client::globals::{GlobalListContents, registry_queue_init};
use smithay_client_toolkit::reexports::client::protocol::wl_pointer::{Axis, AxisSource, ButtonState};
use smithay_client_toolkit::reexports::client::protocol::wl_registry::{Event, WlRegistry};
use smithay_client_toolkit::reexports::client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
};
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;
const STEP: f64 = 15.0;

struct Hand;

impl Dispatch<WlRegistry, GlobalListContents> for Hand {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Hand: ZwlrVirtualPointerManagerV1);
delegate_noop!(Hand: ZwlrVirtualPointerV1);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let size = std::env::args().nth(1).unwrap_or_else(|| "1280x960".to_owned());
    let (width, height) = size.split_once('x').ok_or("a size is 1280x960")?;
    let size: (u32, u32) = (width.parse()?, height.parse()?);
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Hand>(&connection)?;
    let manager: ZwlrVirtualPointerManagerV1 = globals.bind(&queue.handle(), 1..=2, ())?;
    let pointer = manager.create_virtual_pointer(None, &queue.handle(), ());
    let began = Instant::now();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let words: Vec<&str> = line.split_whitespace().collect();
        let time = u32::try_from(began.elapsed().as_millis())?;
        done(&pointer, &words, (time, size))?;
        pointer.frame();
        queue.roundtrip(&mut Hand)?;
    }
    Ok(())
}

fn done(
    pointer: &ZwlrVirtualPointerV1,
    words: &[&str],
    (time, (width, height)): (u32, (u32, u32)),
) -> Result<(), Box<dyn std::error::Error>> {
    let tap = |button: u32| {
        pointer.button(time, button, ButtonState::Pressed);
        pointer.frame();
        pointer.button(time + 40, button, ButtonState::Released);
    };
    match words {
        ["at", x, y] => pointer.motion_absolute(time, x.parse()?, y.parse()?, width, height),
        ["press"] => pointer.button(time, LEFT, ButtonState::Pressed),
        ["release"] => pointer.button(time, LEFT, ButtonState::Released),
        ["click"] => tap(LEFT),
        ["right"] => tap(RIGHT),
        ["wheel", steps] => {
            let steps: i32 = steps.parse()?;
            pointer.axis_source(AxisSource::Wheel);
            pointer.axis_discrete(time, Axis::VerticalScroll, f64::from(steps) * STEP, steps);
        }
        ["wait", millis] => std::thread::sleep(Duration::from_millis(millis.parse()?)),
        [] => {}
        _ => return Err(format!("{words:?} is nothing a hand does").into()),
    }
    Ok(())
}
