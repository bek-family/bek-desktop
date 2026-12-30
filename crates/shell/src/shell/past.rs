//! The clipboard: what any program copies kept, what the person chooses of
//! it pasted, and what a program that ended had copied not lost with it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bek_services::aside;
use bek_services::icons::Drawn;
use bek_surface::{Clip, SurfaceId};

use super::Shell;
use crate::clips::{self, Clips, KeptClip};
use crate::news::News;
use crate::order::Order;

/// How long the window in front is waited for, before what was chosen is
/// pasted in it: until it is said to have the keyboard, and a little more for
/// it to know that itself.
const FOR_WINDOW: Duration = Duration::from_millis(150);
const SETTLES: Duration = Duration::from_millis(25);

/// How long the layout a paste's keys type by would be told for the person's.
const PASTES: Duration = Duration::from_millis(400);

/// The clipboard, and what was on it.
#[derive(Default)]
pub struct Past {
    clips: Clips,
    /// What was copied last, kept or not: given back when who had it ends.
    last: Option<Arc<Clip>>,
    pasting: Option<Pasting>,
    pasted: Option<Instant>,
}

impl Past {
    /// Whether the keys of a paste type now, by a layout of their own.
    pub fn types(&self) -> bool {
        self.pasted.is_some_and(|at| at.elapsed() < PASTES)
    }
}

/// What was chosen, on the clipboard already, on its way into the window.
struct Pasting {
    /// The list it was chosen from: the keyboard leaves it.
    from: SurfaceId,
    at: Instant,
    terminal: bool,
}

impl Shell {
    pub(super) fn begin_clips(&mut self) {
        if !self.wayland.watch_copied() {
            return log::warn!("the compositor does not tell of what is copied");
        }
        self.past.clips = Clips::read();
        self.clips_changed();
        let ids: Vec<u64> = self.state.clips.iter().map(|kept| kept.id).collect();
        for id in ids {
            self.picture_of(id);
        }
    }

    /// Something copied; or what was copied gone, with the program that had
    /// it.
    pub(super) fn copied(&mut self, clip: Option<Clip>) {
        let Some(clip) = clip else {
            if let Some(last) = &self.past.last {
                self.wayland.give(Clip::clone(last));
            }
            return;
        };
        self.past.last = Some(Arc::new(clip.clone()));
        if self.state.preferences.clips {
            if let Some(id) = self.past.clips.came(clip) {
                self.picture_of(id);
            }
            let old = self.past.clips.take_old();
            self.dropped(&old);
        }
    }

    /// A copied picture made small for the list, on a thread.
    pub(super) fn picture_of(&mut self, id: u64) {
        let clip = self.past.clips.of(id).map(|kept| kept.clip.clone());
        let Some(clip) = clip.filter(|clip| clip.picture().is_some() && clip.text().is_none())
        else {
            return;
        };
        let panel = self.on.panels.first().map(|(_, panel)| panel.id);
        let scale = panel.map_or(1.0, |id| self.wayland.scale(id));
        let post = self.post.clone();
        aside("a copied picture", move || {
            if let Some((drawn, size)) = clips::shown(&clip, scale) {
                post.put(News::ClipDrawn(id, drawn, size));
            }
        });
    }

    pub(super) fn clip_drawn(&mut self, id: u64, drawn: Drawn, size: (u32, u32)) {
        if let Some(kept) = self.past.clips.of(id) {
            kept.picture = Some((self.gallery.give(drawn), size));
            self.clips_changed();
        }
    }

    fn clips_changed(&mut self) {
        (self.state.clips, self.untold) = (self.past.clips.kept.clone(), true);
    }

    fn dropped(&mut self, gone: &[KeptClip]) {
        for (name, _) in gone.iter().filter_map(|kept| kept.picture.as_ref()) {
            self.gallery.forget(name);
        }
        self.clips_changed();
    }

    pub(super) fn done_to_clips(&mut self, order: &Order) {
        match *order {
            Order::Paste(id) => self.paste_kept(id),
            Order::PinClip(id, on) => {
                if let Some(kept) = self.past.clips.of(id) {
                    kept.pinned = on;
                    let clip = kept.clip.clone();
                    aside("a pinned clip", move || clips::keep(id, &clip, on));
                }
                self.clips_changed();
            }
            Order::DropClip(id) => {
                self.done_to_clips(&Order::PinClip(id, false));
                let gone = self.past.clips.take(|kept| kept.id == id);
                self.dropped(&gone);
            }
            Order::ClearClips => {
                let gone = self.past.clips.take(|_| true);
                self.dropped(&gone);
            }
            _ => {}
        }
    }

    /// What was copied once copied again, and pasted where the person is.
    fn paste_kept(&mut self, id: u64) {
        let Some(clip) = self.past.clips.of(id).map(|kept| kept.clip.clone()) else {
            return;
        };
        self.past.clips.came(Clip::clone(&clip));
        self.clips_changed();
        self.wayland.give(Clip::clone(&clip));
        self.past.last = Some(clip);
        let from = self.on.opened.as_ref().map(|opened| opened.sheet.id());
        self.close();
        let window = self.state.at_hand().filter(|window| window.active);
        let programs = &self.state.programs;
        let program =
            window.and_then(|window| bek_services::programs::of_window(programs, &window.app));
        let terminal = program.is_some_and(|program| program.emulator);
        let at = Instant::now() + FOR_WINDOW;
        self.past.pasting = from.map(|from| Pasting { from, at, terminal });
    }

    /// The keyboard left a surface of the shell's.
    pub(super) fn keyboard_left(&mut self, id: SurfaceId) {
        if let Some(pasting) = self.past.pasting.as_mut().filter(|pasting| pasting.from == id) {
            pasting.at = pasting.at.min(Instant::now() + SETTLES);
        }
    }

    pub(super) fn paste_due(&mut self) {
        if let Some(pasting) = self.past.pasting.take_if(|pasting| pasting.at <= Instant::now()) {
            // The keys have a keymap of their own, which has one layout.
            self.past.pasted = Some(Instant::now());
            if let Err(error) = self.wayland.press_paste(pasting.terminal) {
                log::warn!("nothing is pasted: {error}");
            }
        }
    }

    pub(super) fn next_paste(&self) -> Option<Instant> {
        self.past.pasting.as_ref().map(|pasting| pasting.at)
    }
}
