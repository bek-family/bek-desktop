//! Each monitor at the most frames a second it has, from the first time it
//! is seen: a compositor takes the mode the monitor says first, which of a
//! 240 Hz one is often 60. What the person then sets stays.

use std::path::PathBuf;

use bek_protocol::folders;
use bek_surface::{Head, Mode};

use super::Shell;

/// How much quicker another mode is to be, in thousandths of a hertz: 59.95
/// and 60 are the same.
const QUICKER: u32 = 1000;

fn path() -> PathBuf {
    folders::config().join("monitors.json")
}

/// The monitors as they are together: the compositor keeps their modes by
/// that.
fn named(heads: &[Head]) -> String {
    let name = |head: &Head| format!("{} {} {}", head.name, head.maker, head.model);
    let mut names: Vec<String> = heads.iter().map(name).collect();
    names.sort();
    names.join(" + ")
}

/// The quickest mode as large as the one it has.
fn quickest(head: &Head) -> Option<Mode> {
    let same = |mode: &&Mode| (mode.width, mode.height) == (head.mode.width, head.mode.height);
    let best = head.modes.iter().filter(same).max_by_key(|mode| mode.refresh)?;
    (head.on && best.refresh > head.mode.refresh + QUICKER).then_some(*best)
}

impl Shell {
    pub(super) fn heads_changed(&mut self) {
        let mut heads = self.wayland.heads();
        let (name, mut known) = (named(&heads), bek_protocol::read::<Vec<String>>(&path()));
        if heads.is_empty() || known.contains(&name) {
            return;
        }
        let mut quicker = false;
        for head in &mut heads {
            if let Some(mode) = quickest(head) {
                log::info!("{} shows {} frames a second", head.name, mode.refresh / 1000);
                (head.mode, quicker) = (mode, true);
            }
        }
        if quicker && let Err(error) = self.wayland.set_heads(&heads) {
            return log::warn!("the monitors stay as they are: {error}");
        }
        known.push(name);
        if let Err(error) = bek_protocol::write(&path(), &known) {
            log::warn!("the monitors are not remembered: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_monitor_is_made_quicker_and_never_smaller() {
        let mode = |width, height, refresh| Mode { width, height, refresh };
        let modes =
            vec![mode(2560, 1440, 240_001), mode(2560, 1440, 59_951), mode(1920, 1080, 360_000)];
        let mut head = Head { on: true, mode: modes[1], modes, ..Head::default() };
        assert_eq!(quickest(&head), Some(mode(2560, 1440, 240_001)));
        head.mode.refresh = 240_000;
        assert_eq!(quickest(&head), None, "as quick as it is");
        head.on = false;
        head.mode.refresh = 0;
        assert_eq!(quickest(&head), None);
    }
}
