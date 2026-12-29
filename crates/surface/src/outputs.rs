//! The monitors.

use smithay_client_toolkit::reexports::client::protocol::wl_output::WlOutput;

use crate::Wayland;

/// A monitor.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub(crate) wl: WlOutput,
    /// The connector it is on: `eDP-1`.
    pub name: String,
    /// Where it is among the others, and its size, in windows' pixels.
    pub at: (i32, i32),
    pub size: (i32, i32),
}

impl Wayland {
    /// The monitors there are, from the left.
    #[must_use]
    pub fn outputs(&self) -> Vec<Output> {
        let mut outputs: Vec<Output> = self
            .outputs
            .outputs()
            .filter_map(|wl| {
                let info = self.outputs.info(&wl)?;
                let name = info.name.unwrap_or_else(|| info.id.to_string());
                let at = info.logical_position.unwrap_or(info.location);
                Some(Output { wl, name, at, size: info.logical_size.unwrap_or((0, 0)) })
            })
            .collect();
        outputs.sort_by_key(|output| output.at);
        outputs
    }
}
