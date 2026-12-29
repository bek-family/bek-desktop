//! The monitors as they are set: each's modes, its scale, its place, and all
//! of them set anew at once, as the settings do.

use std::sync::Arc;

use cosmic_protocols::output_management::v1::client::{
    zcosmic_output_configuration_head_v1::{self, ZcosmicOutputConfigurationHeadV1},
    zcosmic_output_head_v1::{self, ZcosmicOutputHeadV1},
    zcosmic_output_manager_v1::{self, ZcosmicOutputManagerV1},
};
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::reexports::client::backend::ObjectData;
use smithay_client_toolkit::reexports::client::protocol::wl_output::Transform;
use smithay_client_toolkit::reexports::client::{Connection, Proxy as _, QueueHandle, WEnum};
use wayland_protocols_wlr::output_management::v1::client::{
    zwlr_output_configuration_head_v1::{self, ZwlrOutputConfigurationHeadV1},
    zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
};

use crate::wayland::Ours;
use crate::{Error, Wayland, What};

/// A way a monitor shows its picture: its size, and how many times a second,
/// in thousandths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh: u32,
}

/// How a monitor stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Turned {
    #[default]
    Upright,
    Right,
    Over,
    Left,
}

impl Turned {
    pub const ALL: [Self; 4] = [Self::Upright, Self::Right, Self::Over, Self::Left];

    fn transform(self) -> Transform {
        match self {
            Self::Upright => Transform::Normal,
            Self::Right => Transform::_90,
            Self::Over => Transform::_180,
            Self::Left => Transform::_270,
        }
    }

    fn of(transform: Transform) -> Self {
        match transform {
            Transform::_90 | Transform::Flipped90 => Self::Right,
            Transform::_180 | Transform::Flipped180 => Self::Over,
            Transform::_270 | Transform::Flipped270 => Self::Left,
            _ => Self::Upright,
        }
    }
}

/// A monitor as it is set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head {
    /// The connector it is on: `eDP-1`.
    pub name: String,
    pub maker: String,
    pub model: String,
    pub on: bool,
    pub modes: Vec<Mode>,
    pub mode: Mode,
    /// In percent.
    pub scale: u32,
    pub at: (i32, i32),
    pub turned: Turned,
    /// The one X11's programs have as the first.
    pub primary: bool,
}

impl Head {
    /// Its size among the others, in windows' pixels.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        let side = |side: u32| (side * 100).div_ceil(self.scale.max(1));
        let (width, height) = (side(self.mode.width), side(self.mode.height));
        let lies = matches!(self.turned, Turned::Left | Turned::Right);
        if lies { (height, width) } else { (width, height) }
    }
}

struct Told {
    handle: ZwlrOutputHeadV1,
    more: Option<ZcosmicOutputHeadV1>,
    head: Head,
    modes: Vec<(ZwlrOutputModeV1, Mode)>,
}

/// The monitors, once a program watches how they are set.
#[derive(Default)]
pub struct Heads {
    manager: Option<ZwlrOutputManagerV1>,
    more: Option<ZcosmicOutputManagerV1>,
    told: Vec<Told>,
    serial: u32,
}

impl Heads {
    fn of(&mut self, handle: &ZwlrOutputHeadV1) -> Option<&mut Told> {
        self.told.iter_mut().find(|told| told.handle.id() == handle.id())
    }
}

impl Wayland {
    /// How the monitors are set is told from now on ([`What::Heads`]);
    /// whether the compositor does.
    pub fn watch_heads(&mut self) -> bool {
        self.heads.more = self.registry.bind_one(&self.queue, 1..=3, Ours).ok();
        self.heads.manager = self.registry.bind_one(&self.queue, 1..=4, Ours).ok();
        self.heads.manager.is_some()
    }

    /// The monitors as they are set now, from the left.
    #[must_use]
    pub fn heads(&self) -> Vec<Head> {
        let mut heads: Vec<Head> = self.heads.told.iter().map(Told::read).collect();
        heads.sort_by_key(|head| (!head.on, head.at));
        heads
    }

    /// The monitors set as `heads` say; [`What::HeadsSet`] says whether they
    /// are.
    ///
    /// # Errors
    ///
    /// When the compositor sets none.
    pub fn set_heads(&self, heads: &[Head]) -> Result<(), Error> {
        let manager = self.heads.manager.as_ref().ok_or(Error::Lacks("output-management"))?;
        let config = manager.create_configuration(self.heads.serial, &self.queue, Ours);
        for told in &self.heads.told {
            match heads.iter().find(|head| head.name == told.head.name) {
                Some(head) if head.on => self.set_head(&config, told, head),
                _ => config.disable_head(&told.handle),
            }
        }
        config.apply();
        Ok(())
    }

    fn set_head(&self, config: &ZwlrOutputConfigurationV1, told: &Told, head: &Head) {
        let set = config.enable_head(&told.handle, &self.queue, Ours);
        let more = self.heads.more.as_ref();
        if let Some(more) = more {
            // Its scale is whole hundredths there; the other has it in 256ths.
            let more = more.get_configuration_head(&set, &self.queue, Ours);
            more.set_scale_1000(head.scale as i32 * 10);
            more.release();
        } else {
            set.set_scale(f64::from(head.scale) / 100.0);
        }
        if let Some((mode, _)) = told.modes.iter().find(|(_, mode)| *mode == head.mode) {
            set.set_mode(mode);
        }
        set.set_position(head.at.0, head.at.1);
        set.set_transform(head.turned.transform());
        if let Some(own) = told.more.as_ref().filter(|_| head.primary)
            && let Some(more) = more.filter(|more| more.version() >= 3)
        {
            more.set_xwayland_primary(Some(own));
        }
    }
}

impl Told {
    fn read(&self) -> Head {
        let mut modes: Vec<Mode> = self.modes.iter().map(|(_, mode)| *mode).collect();
        modes.sort_by_key(|mode| std::cmp::Reverse((mode.width, mode.height, mode.refresh)));
        modes.dedup();
        Head { modes, ..self.head.clone() }
    }
}

impl Dispatch2<ZwlrOutputManagerV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        _: &ZwlrOutputManagerV1,
        event: zwlr_output_manager_v1::Event,
        _: &Connection,
        queue: &QueueHandle<Wayland>,
    ) {
        use zwlr_output_manager_v1::Event;
        let heads = &mut wayland.heads;
        match event {
            Event::Head { head: handle } => {
                let more = heads.more.as_ref().map(|more| more.get_head(&handle, queue, Ours));
                let head = Head { scale: 100, ..Head::default() };
                heads.told.push(Told { handle, more, head, modes: Vec::new() });
            }
            Event::Done { serial } => {
                heads.serial = serial;
                wayland.tell(None, What::Heads);
            }
            _ => {}
        }
    }

    fn event_created_child(_: u16, queue: &QueueHandle<Wayland>) -> Arc<dyn ObjectData> {
        queue.make_data::<ZwlrOutputHeadV1, _>(Ours)
    }
}

impl Dispatch2<ZwlrOutputHeadV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        handle: &ZwlrOutputHeadV1,
        event: zwlr_output_head_v1::Event,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        use zwlr_output_head_v1::Event;
        if let Event::Finished = event {
            wayland.heads.told.retain(|told| told.handle.id() != handle.id());
            return;
        }
        let Some(told) = wayland.heads.of(handle) else {
            return;
        };
        match event {
            Event::Name { name } => told.head.name = name,
            Event::Make { make } => told.head.maker = make,
            Event::Model { model } => told.head.model = model,
            Event::Mode { mode } => told.modes.push((mode, Mode::default())),
            Event::Enabled { enabled } => told.head.on = enabled != 0,
            Event::CurrentMode { mode } => {
                let mut modes = told.modes.iter();
                let now = modes.find(|(own, _)| own.id() == mode.id()).map(|(_, mode)| *mode);
                told.head.mode = now.unwrap_or(told.head.mode);
            }
            Event::Position { x, y } => told.head.at = (x, y),
            Event::Transform { transform: WEnum::Value(transform) } => {
                told.head.turned = Turned::of(transform);
            }
            Event::Scale { scale } => told.head.scale = (scale * 100.0).round() as u32,
            _ => {}
        }
    }

    fn event_created_child(_: u16, queue: &QueueHandle<Wayland>) -> Arc<dyn ObjectData> {
        queue.make_data::<ZwlrOutputModeV1, _>(Ours)
    }
}

impl Dispatch2<ZwlrOutputModeV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        handle: &ZwlrOutputModeV1,
        event: zwlr_output_mode_v1::Event,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        use zwlr_output_mode_v1::Event;
        for told in &mut wayland.heads.told {
            let Some(at) = told.modes.iter().position(|(own, _)| own.id() == handle.id()) else {
                continue;
            };
            match event {
                Event::Size { width, height } => {
                    let mode = &mut told.modes[at].1;
                    (mode.width, mode.height) = (width.unsigned_abs(), height.unsigned_abs());
                }
                Event::Refresh { refresh } => told.modes[at].1.refresh = refresh.unsigned_abs(),
                Event::Finished => _ = told.modes.remove(at),
                _ => {}
            }
            return;
        }
    }
}

impl Dispatch2<ZcosmicOutputHeadV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        handle: &ZcosmicOutputHeadV1,
        event: zcosmic_output_head_v1::Event,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        use zcosmic_output_head_v1::Event;
        let mut told = wayland.heads.told.iter_mut();
        let own = |told: &&mut Told| told.more.as_ref().is_some_and(|it| it.id() == handle.id());
        let Some(told) = told.find(own) else {
            return;
        };
        match event {
            Event::Scale1000 { scale_1000 } => told.head.scale = scale_1000.unsigned_abs() / 10,
            Event::XwaylandPrimary { state } => told.head.primary = state != 0,
            _ => {}
        }
    }
}

impl Dispatch2<ZwlrOutputConfigurationV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        config: &ZwlrOutputConfigurationV1,
        event: zwlr_output_configuration_v1::Event,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        let done = matches!(event, zwlr_output_configuration_v1::Event::Succeeded);
        config.destroy();
        wayland.tell(None, What::HeadsSet(done));
    }
}

crate::capture::silent!(
    zwlr_output_configuration_head_v1::ZwlrOutputConfigurationHeadV1,
    zcosmic_output_configuration_head_v1::ZcosmicOutputConfigurationHeadV1,
    zcosmic_output_manager_v1::ZcosmicOutputManagerV1
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_monitor_is_as_large_as_its_scale_and_its_turn_have_it() {
        let mode = Mode { width: 3840, height: 2160, refresh: 60_000 };
        let head = Head { mode, scale: 150, ..Head::default() };
        assert_eq!(head.size(), (2560, 1440));
        assert_eq!(Head { turned: Turned::Left, ..head }.size(), (1440, 2560));
    }
}
