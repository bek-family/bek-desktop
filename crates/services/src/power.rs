//! The computer's battery, its screen's light, its sleep and its end: UPower
//! says of the one, logind does the others, for whoever sits before it.

use std::fs;
use std::path::{Path, PathBuf};

use zbus::blocking::Connection;
use zbus::zvariant::OwnedFd;

use crate::object::Object;
use crate::{Result, aside};

const UPOWER: &str = "org.freedesktop.UPower";
const LOGIN: &str = "org.freedesktop.login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const PROFILES: &str = "org.freedesktop.UPower.PowerProfiles";
/// The least light a screen is left with, in percent: none is a dark one.
const DIMMEST: u32 = 2;

/// The battery as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Battery {
    pub percent: u32,
    pub charging: bool,
    /// Minutes until it is empty, or full; 0 when that is not known.
    pub minutes: u32,
}

/// How the computer may end, or rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Sleep,
    Restart,
    Off,
}

/// What of the light there is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Screen,
    Keys,
}

/// Who asks logind and UPower.
#[derive(Clone)]
pub struct Power {
    battery: Object,
    manager: Object,
    session: Option<Object>,
    profiles: Object,
}

impl Power {
    /// # Errors
    ///
    /// When there is no system bus.
    pub fn new(system: &Connection) -> Result<Self> {
        let manager = Object::new(system, LOGIN, "/org/freedesktop/login1", MANAGER)?;
        let path = "/org/freedesktop/UPower/devices/DisplayDevice";
        // The session this program is of, wherever it was begun from.
        let session = "/org/freedesktop/login1/session/auto";
        Ok(Self {
            battery: Object::new(system, UPOWER, path, "org.freedesktop.UPower.Device")?,
            session: Object::new(system, LOGIN, session, "org.freedesktop.login1.Session").ok(),
            profiles: Object::new(
                system,
                PROFILES,
                "/org/freedesktop/UPower/PowerProfiles",
                PROFILES,
            )?,
            manager,
        })
    }

    /// The battery; none on a computer without one.
    #[must_use]
    pub fn battery(&self) -> Option<Battery> {
        let there: bool = self.battery.get("IsPresent")?;
        let percent: f64 = self.battery.get("Percentage")?;
        let state: u32 = self.battery.get("State")?;
        let until = if is_charging(state) { "TimeToFull" } else { "TimeToEmpty" };
        let seconds: i64 = self.battery.get(until).unwrap_or(0);
        there.then(|| Battery {
            percent: percent.round() as u32,
            charging: is_charging(state),
            minutes: u32::try_from(seconds / 60).unwrap_or(0),
        })
    }

    /// `changed` called each time the battery says otherwise.
    pub fn watch(&self, mut changed: impl FnMut() + Send + 'static) {
        let Ok(properties) = self.battery.by("org.freedesktop.DBus.Properties") else {
            return;
        };
        aside("battery", move || {
            for _ in properties.proxy.receive_signal("PropertiesChanged").into_iter().flatten() {
                changed();
            }
        });
    }

    /// Whether the person may end it so.
    #[must_use]
    pub fn can(&self, end: End) -> bool {
        let method = format!("Can{}", method_of(end));
        self.manager
            .ask::<String>(&method, &())
            .is_ok_and(|said| said == "yes" || said == "challenge")
    }

    /// The computer ended so, or put to sleep, once those who asked to be
    /// told are.
    ///
    /// # Errors
    ///
    /// When the person may not.
    pub fn end(&self, end: End) -> Result<()> {
        self.manager.call(method_of(end), &(true,))
    }

    /// Something kept from happening for as long as what is returned is: a
    /// sleep put off (`delay`) until the screen is locked, say.
    ///
    /// # Errors
    ///
    /// When the person may not.
    pub fn hold(&self, what: &str, why: &str, mode: &str) -> Result<OwnedFd> {
        self.manager.ask("Inhibit", &(what, "Bek", why, mode))
    }

    /// `told` called with true as the computer is about to sleep, and with
    /// false as it wakes.
    pub fn on_sleep(&self, mut told: impl FnMut(bool) + Send + 'static) {
        let manager = self.manager.clone();
        aside("sleep", move || {
            for signal in manager.proxy.receive_signal("PrepareForSleep").into_iter().flatten() {
                if let Ok(sleeps) = signal.body().deserialize::<bool>() {
                    told(sleeps);
                }
            }
        });
    }

    /// `told` called as the session is asked to lock (`loginctl
    /// lock-session`, a lid shut by logind's own rule).
    pub fn on_lock(&self, mut told: impl FnMut() + Send + 'static) {
        let Some(session) = self.real_session() else {
            return;
        };
        aside("lock", move || {
            for _ in session.proxy.receive_signal("Lock").into_iter().flatten() {
                told();
            }
        });
    }

    /// `told` called as the computer's lid is shut.
    pub fn on_lid(&self, mut told: impl FnMut() + Send + 'static) {
        let bus = self.battery.proxy.connection();
        let Ok(upower) = Object::new(bus, UPOWER, "/org/freedesktop/UPower", UPOWER) else {
            return;
        };
        let Ok(properties) = upower.by("org.freedesktop.DBus.Properties") else {
            return;
        };
        aside("lid", move || {
            let mut shut = false;
            for _ in properties.proxy.receive_signal("PropertiesChanged").into_iter().flatten() {
                let now = upower.get("LidIsClosed").unwrap_or(false);
                if now && !std::mem::replace(&mut shut, now) {
                    told();
                }
                shut = now;
            }
        });
    }

    /// The session by its own path: `auto` tells of nothing.
    fn real_session(&self) -> Option<Object> {
        let id: String = self.session.as_ref()?.get("Id")?;
        let path: zbus::zvariant::OwnedObjectPath = self.manager.ask("GetSession", &(id,)).ok()?;
        let bus = self.manager.proxy.connection();
        Object::new(bus, LOGIN, path.as_str(), "org.freedesktop.login1.Session").ok()
    }

    /// Whether the session is locked, said to who asks logind.
    pub fn say_locked(&self, locked: bool) {
        if let Some(session) = self.real_session()
            && let Err(error) = session.call("SetLockedHint", &(locked,))
        {
            log::info!("logind is not told of the lock: {error}");
        }
    }

    /// How bright the screen or the keys are, in percent; none, when that is
    /// not the computer's to say.
    #[must_use]
    pub fn light(light: Light) -> Option<u32> {
        let folder = light_folder(light)?;
        let (now, most) =
            (number(&folder.join("brightness"))?, number(&folder.join("max_brightness"))?);
        (most > 0).then(|| (now * 100).div_ceil(most).min(100))
    }

    /// The screen or the keys as bright as `percent`.
    ///
    /// # Errors
    ///
    /// When there is no such light, or the person may not.
    pub fn set_light(&self, light: Light, percent: u32) -> Result<()> {
        let none = || std::io::Error::from(std::io::ErrorKind::NotFound);
        let folder = light_folder(light).ok_or_else(none)?;
        let most = number(&folder.join("max_brightness")).ok_or_else(none)?;
        let least = if light == Light::Screen { DIMMEST } else { 0 };
        let value = percent.clamp(least, 100) * most / 100;
        let kind = if light == Light::Screen { "backlight" } else { "leds" };
        let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let session = self.session.as_ref().ok_or_else(none)?;
        session.call("SetBrightness", &(kind, name, value))
    }

    /// The power profile in use, and those there are: `power-saver`,
    /// `balanced`, `performance`.
    #[must_use]
    pub fn profile(&self) -> Option<String> {
        self.profiles.get("ActiveProfile")
    }

    /// # Errors
    ///
    /// When there is no such profile.
    pub fn set_profile(&self, name: &str) -> Result<()> {
        self.profiles.set("ActiveProfile", name)
    }
}

/// UPower's states that are of one on the mains: charging, full, about to
/// charge.
fn is_charging(state: u32) -> bool {
    matches!(state, 1 | 4 | 5)
}

fn method_of(end: End) -> &'static str {
    match end {
        End::Sleep => "Suspend",
        End::Restart => "Reboot",
        End::Off => "PowerOff",
    }
}

fn number(path: &Path) -> Option<u32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// The folder of the light in the system's files: the first screen's, or the
/// keyboard's.
fn light_folder(light: Light) -> Option<PathBuf> {
    let (root, ending) = match light {
        Light::Screen => ("/sys/class/backlight", ""),
        Light::Keys => ("/sys/class/leds", "kbd_backlight"),
    };
    let mut folders: Vec<PathBuf> =
        fs::read_dir(root).ok()?.flatten().map(|entry| entry.path()).collect();
    folders.sort();
    folders.into_iter().find(|folder| folder.to_string_lossy().ends_with(ending))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_battery_on_the_mains_charges_and_one_in_use_does_not() {
        assert!([1, 4, 5].into_iter().all(is_charging));
        assert!(![0, 2, 3, 6].into_iter().any(is_charging));
    }
}
