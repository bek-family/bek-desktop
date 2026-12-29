//! The monitors' power: turned off while nobody is there, and on again.

use smithay_client_toolkit::reexports::client::protocol::wl_output::WlOutput;
use wayland_protocols_wlr::output_power_management::v1::client::{
    zwlr_output_power_manager_v1::{self, ZwlrOutputPowerManagerV1},
    zwlr_output_power_v1::{self, Mode, ZwlrOutputPowerV1},
};

use crate::wayland::Ours;
use crate::{Error, Wayland};

impl Wayland {
    /// Every monitor turned on, or off.
    ///
    /// # Errors
    ///
    /// When the compositor does not let it.
    pub fn light_screens(&self, on: bool) -> Result<(), Error> {
        let manager: ZwlrOutputPowerManagerV1 = self
            .registry
            .bind_one(&self.queue, 1..=1, Ours)
            .map_err(|_| Error::Lacks("output-power-management"))?;
        for output in self.outputs.outputs() {
            let output: &WlOutput = &output;
            let power = manager.get_output_power(output, &self.queue, Ours);
            power.set_mode(if on { Mode::On } else { Mode::Off });
            power.destroy();
        }
        manager.destroy();
        Ok(())
    }
}

crate::capture::silent!(
    zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1,
    zwlr_output_power_v1::ZwlrOutputPowerV1
);
