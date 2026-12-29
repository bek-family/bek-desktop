//! What a shortcut asks of the shell.

use bek_protocol::Preferences;
use bek_protocol::bus::{Act, Said};
use bek_services::power::{Light, Power};
use bek_services::sound::{self, Side};
use bek_services::{Result, aside, players};
use bek_surface::Shot;
use bek_surface::words::t;

use super::{Shell, Shooting};
use crate::bus;
use crate::news::News;
use crate::order::Popup;
use crate::pages::level::Shown;
use crate::pages::panel::sound_icon;

/// How much louder or brighter a key makes it, in percent.
const STEP: u32 = 5;

impl Shell {
    pub(super) fn act(&mut self, act: Act) {
        match act {
            Act::Launcher => self.toggle(Popup::Launcher),
            Act::SwitchNext => self.switch(false),
            Act::SwitchPrevious => self.switch(true),
            Act::Workspaces => self.toggle(Popup::Workspaces),
            Act::NextLayout => self.next_layout(),
            Act::VolumeUp => self.louder(true),
            Act::VolumeDown => self.louder(false),
            Act::Mute => self.mute(Side::Output, true),
            Act::MuteMicrophone => self.mute(Side::Input, true),
            Act::BrighterScreen => self.brighter(Light::Screen, true),
            Act::DimmerScreen => self.brighter(Light::Screen, false),
            Act::BrighterKeys => self.brighter(Light::Keys, true),
            Act::DimmerKeys => self.brighter(Light::Keys, false),
            Act::PlayPause => self.turn(players::Turn::PlayPause),
            Act::PlayNext => self.turn(players::Turn::Next),
            Act::PlayPrevious => self.turn(players::Turn::Previous),
            Act::Screenshot => self.shoot(Shooting::Whole, false),
            Act::ScreenshotWindow => self.shoot(Shooting::Whole, true),
            Act::ScreenshotArea => self.shoot(Shooting::Part, false),
            Act::Power => self.toggle(Popup::Power),
            Act::Lock => run_aside("bek-lock", &[]),
            Act::LogOut => run_aside("bek-session", &["--log-out"]),
            Act::Sleep => self.end(bek_services::power::End::Sleep),
            Act::Notifications => self.toggle(Popup::Centre),
            Act::Quick => self.toggle(Popup::Quick),
        }
    }

    /// `ask` done on a thread of its own; `failed` said to the person, when
    /// it is not.
    pub(super) fn aside(
        &self,
        failed: &'static str,
        ask: impl FnOnce() -> Result<()> + Send + 'static,
    ) {
        let post = self.post.clone();
        aside(failed, move || {
            if let Err(error) = ask() {
                log::warn!("{failed}: {error}");
                post.put(News::Failed(failed));
            }
        });
    }

    fn next_layout(&mut self) {
        let count = self.state.layouts.len().max(1);
        let next = (self.state.layout + 1) % count;
        if self.wayland.set_layout(u32::try_from(next).unwrap_or(0)) {
            self.state.layout = next;
            self.untold = true;
        }
    }

    fn louder(&mut self, up: bool) {
        let now = self.state.sound.of(Side::Output);
        let now = now.map_or(0, |output| if output.muted { 0 } else { output.percent });
        let to = if up { now + STEP } else { now.saturating_sub(STEP) };
        self.set_volume(Side::Output, to.min(sound::LOUDEST));
        self.show_sound();
    }

    fn show_sound(&mut self) {
        let output = self.state.sound.of(Side::Output);
        let percent = output.map(|output| if output.muted { 0 } else { output.percent });
        let words = if output.is_none() { t("no-sound") } else { String::new() };
        self.show_level(Shown { icon: sound_icon(output), percent, words });
    }

    /// The device of `side` in use, as the pages are told of it: what is
    /// asked of it shows at once, not only as the sound server says so.
    fn device(&mut self, side: Side) -> Option<&mut sound::Device> {
        let sound = &mut self.state.sound;
        let (all, name) = match side {
            Side::Output => (&mut sound.outputs, &sound.output),
            Side::Input => (&mut sound.inputs, &sound.input),
        };
        self.untold = true;
        all.iter_mut().find(|device| device.name == *name)
    }

    pub(super) fn set_volume(&mut self, side: Side, percent: u32) {
        if let Some(device) = self.device(side) {
            (device.percent, device.muted) = (percent, false);
        }
        self.aside("sound-failed", move || sound::set_volume(side, percent));
    }

    pub(super) fn mute(&mut self, side: Side, shows: bool) {
        let mut muted = false;
        if let Some(device) = self.device(side) {
            device.muted = !device.muted;
            muted = device.muted;
        }
        self.aside("sound-failed", move || sound::toggle_mute(side));
        if !shows {
            return;
        }
        if side == Side::Output {
            return self.show_sound();
        }
        let (icon, words) =
            if muted { ("mic_off", t("microphone-off")) } else { ("mic", t("microphone-on")) };
        self.show_level(Shown { icon, percent: None, words });
    }

    fn brighter(&mut self, light: Light, up: bool) {
        let Some(now) = Power::light(light) else {
            return;
        };
        let to = if up { (now + STEP).min(100) } else { now.saturating_sub(STEP) };
        self.set_light(light, to);
        let icon = if light == Light::Screen { "brightness_high" } else { "lightbulb" };
        self.show_level(Shown { icon, percent: Some(to), words: String::new() });
    }

    pub(super) fn set_light(&mut self, light: Light, percent: u32) {
        if light == Light::Screen {
            (self.state.light, self.untold) = (Some(percent), true);
        }
        if let Some(power) = self.services.power.clone() {
            self.aside("light-failed", move || power.set_light(light, percent));
        }
    }

    pub(super) fn turn(&self, turn: players::Turn) {
        if let Some(session) = self.services.session.clone() {
            self.aside("play-failed", move || players::turn(&session, turn));
        }
    }

    pub(super) fn end(&self, end: bek_services::power::End) {
        if let Some(power) = self.services.power.clone() {
            self.aside("end-failed", move || power.end(end));
        }
    }

    /// A picture taken: of the monitor the person is at, or of the window
    /// they use.
    fn shoot(&mut self, shooting: Shooting, window: bool) {
        let active = self.state.windows.iter().find(|window| window.active);
        let outputs = self.wayland.outputs();
        let monitor = active.and_then(|window| {
            outputs.iter().find(|output| window.outputs.contains(&output.name)).cloned()
        });
        let shot = match active.filter(|_| window) {
            Some(window) => Some(Shot::Window(window.id())),
            None => monitor.or(outputs.first().cloned()).map(Shot::Monitor),
        };
        let Some(shot) = shot else {
            return;
        };
        self.close();
        self.shooting = Some(shooting);
        if let Err(error) = self.wayland.capture(&shot) {
            log::error!("no picture: {error}");
            self.failed("shot-failed");
        }
    }

    /// The person's preferences changed, here and for everyone.
    pub(super) fn prefer(&mut self, change: impl FnOnce(&mut Preferences)) {
        match Preferences::change(change) {
            Ok(_) => {
                self.look_again();
                if let Some(session) = &self.services.session {
                    bus::say(session, Said::Preferences);
                }
            }
            Err(error) => log::error!("the preferences are not kept: {error}"),
        }
    }
}

/// One of the desktop's programs run, not waited for.
pub(super) fn run_aside(program: &str, arguments: &[&str]) {
    match std::process::Command::new(program).args(arguments).spawn() {
        Ok(mut child) => aside("a program", move || _ = child.wait()),
        Err(error) => log::error!("{program}: {error}"),
    }
}
