//! The memory a surface shares with the compositor: two buffers or three,
//! each brought up to date only where the page changed since it was shown
//! last.

use page::Change;
use render::{Canvas, Cells, Memory, Order};
use smithay_client_toolkit::reexports::client::protocol::wl_shm::Format;
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::shm::Shm;
use smithay_client_toolkit::shm::slot::{Buffer, SlotPool};

/// The most buffers of one surface: one shown, one waiting to be, one drawn.
const MOST: usize = 3;

/// A buffer, and where it is behind the page.
struct Kept {
    buffer: Buffer,
    behind: Vec<Cells>,
}

/// A surface's buffers.
#[derive(Default)]
pub struct Buffers {
    pool: Option<SlotPool>,
    kept: Vec<Kept>,
    /// What changed since the compositor was last told.
    untold: Vec<Cells>,
    size: (u32, u32),
    clear: bool,
}

impl Buffers {
    /// Buffers of a surface that what is behind shows through, or not.
    pub fn new(clear: bool) -> Self {
        Self { clear, ..Self::default() }
    }

    /// `canvas`, of which `change` is new, attached to `surface`, with what
    /// changed said to the compositor. Whether it was: not while every
    /// buffer is in use, `change` then kept for the next time.
    pub fn show(
        &mut self,
        (shm, surface): (&Shm, &WlSurface),
        canvas: &Canvas,
        change: &Change,
    ) -> bool {
        let size = (canvas.width(), canvas.height());
        if self.size != size {
            (self.kept, self.pool, self.size) = (Vec::new(), None, size);
            self.untold.clear();
        }
        let changed = cells_of(change);
        for kept in &mut self.kept {
            kept.behind.extend(&changed);
        }
        self.untold.extend(changed);
        let Some(index) = self.free(shm) else {
            return false;
        };
        let (Some(pool), Some(kept)) = (&mut self.pool, self.kept.get_mut(index)) else {
            return false;
        };
        let order = if self.clear { Order::BgraClear } else { Order::Bgra };
        let Some(pixels) = kept.buffer.canvas(pool) else {
            return false;
        };
        let mut memory = Memory { pixels, pitch: size.0 as usize * 4, order };
        for cells in merged(std::mem::take(&mut kept.behind)) {
            canvas.put_cells(cells, &mut memory);
        }
        for cells in merged(std::mem::take(&mut self.untold)) {
            let [x, y, width, height] = [cells.x, cells.y, cells.width, cells.height];
            surface.damage_buffer(x as i32, y as i32, width as i32, height as i32);
        }
        kept.buffer.attach_to(surface).is_ok()
    }

    /// A buffer the compositor does not read, or a new one, all of it behind.
    fn free(&mut self, shm: &Shm) -> Option<usize> {
        let (width, height) = self.size;
        let bytes = width as usize * height as usize * 4;
        if self.pool.is_none() {
            let pool = SlotPool::new(bytes * 2, shm);
            self.pool = pool.map_err(|error| log::error!("no memory to draw in: {error}")).ok();
        }
        let pool = self.pool.as_mut()?;
        let free = (0..self.kept.len()).find(|at| self.kept[*at].buffer.canvas(pool).is_some());
        if free.is_some() || self.kept.len() == MOST {
            return free;
        }
        let format = if self.clear { Format::Argb8888 } else { Format::Xrgb8888 };
        let (across, down) = (width as i32, height as i32);
        let (buffer, _) = pool.create_buffer(across, down, across * 4, format).ok()?;
        self.kept.push(Kept { buffer, behind: vec![Cells { x: 0, y: 0, width, height }] });
        Some(self.kept.len() - 1)
    }
}

/// All that is otherwise on the canvas after `change`: where it moved, too.
fn cells_of(change: &Change) -> Vec<Cells> {
    let moved = change.moved.map(|(area, _)| area);
    let all = moved.into_iter().chain(change.places.iter().copied());
    all.filter(|cells| cells.width > 0 && cells.height > 0).collect()
}

/// `places` without those that lie in another of them.
fn merged(mut places: Vec<Cells>) -> Vec<Cells> {
    let area = |cells: &Cells| u64::from(cells.width) * u64::from(cells.height);
    places.sort_by_key(|cells| std::cmp::Reverse(area(cells)));
    let mut kept: Vec<Cells> = Vec::new();
    for place in places {
        if !kept.iter().any(|other| holds(*other, place)) {
            kept.push(place);
        }
    }
    kept
}

fn holds(outer: Cells, inner: Cells) -> bool {
    let along = |from: u32, long: u32, inner_from: u32, inner_long: u32| {
        from <= inner_from && inner_from + inner_long <= from + long
    };
    along(outer.x, outer.width, inner.x, inner.width)
        && along(outer.y, outer.height, inner.y, inner.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(x: u32, y: u32, width: u32, height: u32) -> Cells {
        Cells { x, y, width, height }
    }

    #[test]
    fn what_scrolled_is_behind_as_what_was_drawn_is() {
        let moved = Some((cells(0, 0, 10, 90), (0, -5)));
        let change = Change { moved, places: vec![cells(0, 85, 10, 5), cells(3, 3, 0, 4)] };
        assert_eq!(cells_of(&change), [cells(0, 0, 10, 90), cells(0, 85, 10, 5)]);
    }

    #[test]
    fn a_place_within_another_is_copied_once() {
        let places = vec![cells(5, 5, 2, 2), cells(0, 0, 10, 10), cells(9, 9, 4, 4)];
        assert_eq!(merged(places), [cells(0, 0, 10, 10), cells(9, 9, 4, 4)]);
    }
}
