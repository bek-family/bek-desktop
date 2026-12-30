//! What a shortcut asks of the shell.

use bek_protocol::Preferences;
use bek_protocol::bus::{Act, Said};
use bek_services::cosmic::{self, Pointing, Standing};
use bek_services::power::{Light, Power};
use bek_services::sound::{self, Side};
use bek_services::{Result, aside, players};
use bek_surface::words::t;
use bek_surface::{Shot, Stand};

use super::{Shell, Shooting};
use crate::bus;
use crate::news::News;
use crate::order::{Menu, Order, Popup};
use crate::pages::level::Shown;
use crate::pages::panel::sound_icon;

/// How much louder or brighter a key makes it, in percent.
const STEP: u32 = 5;

impl Shell {
    pub(super) fn act(&mut self, act: Act) {
        match act {
            Act::Launcher => self.toggle(Popup::Launcher),
            Act::SwitchNext => self.switch(false, false),
            Act::SwitchPrevious => self.switch(true, false),
            Act::SwitchSame => self.switch(false, true),
            Act::SwitchSameBack => self.switch(true, true),
            Act::Workspaces => self.toggle(Popup::Workspaces),
            Act::Run => self.toggle(Popup::Run),
            Act::NextLayout => self.turn_layout(1),
            Act::PreviousLayout => self.turn_layout(self.state.layouts.len().max(1) - 1),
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
            Act::PlayStop => self.turn(players::Turn::Stop),
            Act::Screenshot => self.shoot(Shooting::Whole, false),
            Act::ScreenshotWindow => self.shoot(Shooting::Whole, true),
            Act::ScreenshotArea => self.shoot(Shooting::Part, false),
            Act::Power => self.toggle(Popup::Power),
            Act::Lock => run_aside("bek-lock", &[]),
            Act::LogOut => run_aside("bek-session", &["--log-out"]),
            Act::Sleep => self.end(bek_services::power::End::Sleep),
            Act::Notifications => self.toggle(Popup::Centre),
            Act::Quick => self.toggle(Popup::Quick),
            Act::Clipboard => self.toggle(Popup::Clips),
            act => self.act_on_windows(act),
        }
    }

    fn act_on_windows(&mut self, act: Act) {
        let at_hand = self.state.at_hand().cloned();
        match (act, at_hand) {
            (Act::ShowDesktop, _) => self.show_desktop(),
            (Act::Program(place), _) => self.at_place(place, false),
            (Act::NewWindow(place), _) => self.at_place(place, true),
            (Act::Browser, _) => self.open_for("x-scheme-handler/https"),
            (Act::Mail, _) => self.open_for("x-scheme-handler/mailto"),
            (Act::Maximize, Some(window)) => {
                self.wayland.stand(&window.id(), Stand::Maximized(true));
            }
            (Act::Restore, Some(window)) if window.fullscreen => {
                self.wayland.stand(&window.id(), Stand::Fullscreen(false));
            }
            (Act::Restore, Some(window)) => {
                self.wayland.stand(&window.id(), Stand::Maximized(false));
            }
            (Act::WindowMenu, Some(window)) => {
                self.toggle(Popup::Menu(Menu::Window(window.id())));
            }
            (act, _) => self.act_on_devices(act),
        }
    }

    /// What a keyboard's buttons turn on and off.
    fn act_on_devices(&mut self, act: Act) {
        let (icon, name, on) = match act {
            Act::Wifi => {
                let on = !self.state.networks.wifi_on;
                self.done(Order::Wifi(on));
                (if on { "wifi" } else { "wifi_off" }, "wifi", on)
            }
            Act::Bluetooth => {
                let on = !self.state.bluetooth.on;
                self.done(Order::Bluetooth(on));
                ("bluetooth", "bluetooth", on)
            }
            Act::Touchpad => {
                let mut touchpad = Pointing::read(Pointing::TOUCHPAD);
                let on = touchpad.state == Standing::Disabled;
                touchpad.state = if on { Standing::Enabled } else { Standing::Disabled };
                if let Err(error) = cosmic::write(cosmic::COMP, Pointing::TOUCHPAD, &touchpad) {
                    return log::error!("the touchpad stays as it is: {error}");
                }
                ("near_me", "touchpad", on)
            }
            _ => return,
        };
        let words = format!("{}: {}", t(name), t(if on { "on" } else { "off" }));
        self.show_level(Shown { icon, percent: None, words });
    }

    /// The windows seen put away; those put away so brought back, when none
    /// is seen.
    fn show_desktop(&mut self) {
        let seen: Vec<_> = self.state.seen().into_iter().map(bek_surface::Toplevel::id).collect();
        if seen.is_empty() {
            // The one used last comes last, and so is in front.
            for window in std::mem::take(&mut self.aside).iter().rev() {
                self.wayland.raise(window);
            }
            return;
        }
        for window in &seen {
            self.wayland.stand(window, Stand::Minimized);
        }
        self.aside = seen;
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

    /// The layout `by` places on types.
    fn turn_layout(&mut self, by: usize) {
        let count = self.state.layouts.len().max(1);
        let next = (self.state.layout + by) % count;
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
        self.hurry();
        let of = if let Shot::Monitor(output) = &shot { Some(output.clone()) } else { None };
        self.shooting = Some((shooting, of));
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
