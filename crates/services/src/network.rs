//! The computer's networks, as NetworkManager keeps them: what it is on,
//! what is in the air, and one joined, with a word or as an office has it.

use std::collections::HashMap;

use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, Value};

use crate::object::Object;
use crate::{Result, ServiceError, aside};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const PATH: &str = "/org/freedesktop/NetworkManager";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
/// NetworkManager's words for a device of the air, and for a network that
/// asks for a person's own name (802.1X).
const WIFI: u32 = 2;
const BY_NAME: u32 = 0x200;
/// Its word for being on the network.
const ON: u32 = 2;

/// How a network is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Guard {
    #[default]
    Open,
    Word,
    /// Each person by a name and a word of their own: an office's.
    Names,
}

/// A network in the air.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Station {
    pub name: String,
    /// In percent.
    pub strength: u8,
    pub guard: Guard,
    /// Joined before: its word is known.
    pub known: bool,
    pub joined: bool,
}

/// The networks as they are.
#[allow(clippy::struct_excessive_bools, reason = "each is so or not")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Networks {
    pub has_wifi: bool,
    pub wifi_on: bool,
    pub stations: Vec<Station>,
    /// On one by a cable.
    pub wired: bool,
    /// On a private one (VPN), by its name.
    pub vpn: Option<String>,
    /// Whether the internet answers.
    pub online: bool,
}

impl Networks {
    #[must_use]
    pub fn joined(&self) -> Option<&Station> {
        self.stations.iter().find(|station| station.joined)
    }
}

/// How a person joins a network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    None,
    Word(String),
    Names { name: String, word: String },
}

/// Who asks NetworkManager.
#[derive(Clone)]
pub struct Network {
    bus: Connection,
    manager: Object,
}

type Setting<'a> = HashMap<&'a str, Value<'a>>;

impl Network {
    /// # Errors
    ///
    /// When there is no system bus.
    pub fn new(system: &Connection) -> Result<Self> {
        Ok(Self { bus: system.clone(), manager: Object::new(system, SERVICE, PATH, SERVICE)? })
    }

    fn object(&self, path: &OwnedObjectPath, interface: &str) -> Result<Object> {
        Object::new(&self.bus, SERVICE, path.as_str(), &format!("{SERVICE}.{interface}"))
    }

    /// The device of the air, if the computer has one.
    fn wifi(&self) -> Option<Object> {
        let devices: Vec<OwnedObjectPath> = self.manager.ask("GetDevices", &()).ok()?;
        let devices = devices.iter().filter_map(|path| self.object(path, "Device").ok());
        let mut devices = devices.filter(|device| device.get("DeviceType") == Some(WIFI));
        devices.next()
    }

    /// The networks as they are now.
    #[must_use]
    pub fn read(&self) -> Networks {
        let wifi = self.wifi();
        let mut networks = Networks {
            has_wifi: wifi.is_some(),
            wifi_on: self.manager.get("WirelessEnabled").unwrap_or(false),
            online: self.manager.get::<u32>("Connectivity") == Some(4),
            ..Networks::default()
        };
        let active: Vec<OwnedObjectPath> =
            self.manager.get("ActiveConnections").unwrap_or_default();
        for connection in
            active.iter().filter_map(|path| self.object(path, "Connection.Active").ok())
        {
            if connection.get("State") != Some(ON) {
                continue;
            }
            match connection.get::<String>("Type").as_deref() {
                Some("802-3-ethernet") => networks.wired = true,
                Some("vpn" | "wireguard") => networks.vpn = connection.get("Id"),
                _ => {}
            }
        }
        if let Some(wifi) = wifi.and_then(|device| device.by(WIRELESS).ok()) {
            networks.stations = self.stations(&wifi);
        }
        networks
    }

    /// The networks in the air, the one joined first, then the strongest.
    fn stations(&self, wifi: &Object) -> Vec<Station> {
        let points: Vec<OwnedObjectPath> = wifi.ask("GetAllAccessPoints", &()).unwrap_or_default();
        let joined: Option<OwnedObjectPath> = wifi.get("ActiveAccessPoint");
        let known = self.known();
        let read = |path: &OwnedObjectPath| {
            let point = self.object(path, "AccessPoint").ok()?;
            let name =
                String::from_utf8(point.get("Ssid")?).ok().filter(|name| !name.is_empty())?;
            let flags = [point.get("Flags"), point.get("WpaFlags"), point.get("RsnFlags")];
            Some(Station {
                strength: point.get("Strength")?,
                guard: guard_of(flags.map(Option::unwrap_or_default)),
                known: known.contains(&name),
                joined: joined.as_ref() == Some(path),
                name,
            })
        };
        merged(points.iter().filter_map(read).collect())
    }

    /// The names of the networks joined before.
    fn known(&self) -> Vec<String> {
        self.saved().into_iter().map(|(name, _)| name).collect()
    }

    fn saved(&self) -> Vec<(String, Object)> {
        let settings = format!("{PATH}/Settings");
        let Ok(settings) =
            Object::new(&self.bus, SERVICE, &settings, &format!("{SERVICE}.Settings"))
        else {
            return Vec::new();
        };
        let all: Vec<OwnedObjectPath> = settings.ask("ListConnections", &()).unwrap_or_default();
        let read = |path: &OwnedObjectPath| {
            let kept = self.object(path, "Settings.Connection").ok()?;
            let settings: HashMap<String, HashMap<String, zbus::zvariant::OwnedValue>> =
                kept.ask("GetSettings", &()).ok()?;
            let ssid = settings.get("802-11-wireless")?.get("ssid")?.clone();
            Some((String::from_utf8(Vec::<u8>::try_from(ssid).ok()?).ok()?, kept))
        };
        all.iter().filter_map(read).collect()
    }

    /// # Errors
    ///
    /// When the person may not.
    pub fn turn_wifi(&self, on: bool) -> Result<()> {
        self.manager.set("WirelessEnabled", on)
    }

    /// The air listened to anew: what is found is told by [`Network::watch`].
    pub fn look(&self) {
        if let Some(wifi) = self.wifi().and_then(|device| device.by(WIRELESS).ok()) {
            // Refused when it was only just done.
            _ = wifi.call("RequestScan", &(Setting::new(),));
        }
    }

    /// The network `name` joined: as it was before, or by `key`.
    ///
    /// # Errors
    ///
    /// When there is no such network, or the person may not. A wrong word is
    /// told of later: the network is then not joined.
    pub fn join(&self, name: &str, key: &Key) -> Result<()> {
        let device = self.wifi().ok_or_else(|| ServiceError::Answer("no Wi-Fi".to_owned()))?;
        let path = device.proxy.path().clone();
        let any = zbus::zvariant::ObjectPath::from_static_str_unchecked("/");
        let kept = self.saved().into_iter().find(|(kept, _)| kept == name).map(|(_, kept)| kept);
        if let (Some(kept), Key::None) = (&kept, key) {
            return self.manager.call("ActivateConnection", &(kept.proxy.path(), &path, &any));
        }
        if let Some(kept) = kept {
            // Another word for it takes the place of the one before.
            kept.call("Delete", &())?;
        }
        self.manager.call("AddAndActivateConnection", &(settings(name, key), &path, &any))
    }

    /// The network `name` left, and its word forgotten.
    ///
    /// # Errors
    ///
    /// When it was not known.
    pub fn forget(&self, name: &str) -> Result<()> {
        for (_, kept) in self.saved().into_iter().filter(|(kept, _)| kept == name) {
            kept.call("Delete", &())?;
        }
        Ok(())
    }

    /// `changed` called each time the networks are otherwise.
    pub fn watch(&self, mut changed: impl FnMut() + Send + 'static) {
        let bus = self.bus.clone();
        aside("network", move || {
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .sender(SERVICE)
                .and_then(|rule| rule.path_namespace(PATH))
                .map(zbus::match_rule::Builder::build);
            let Ok(rule) = rule else {
                return;
            };
            let Ok(signals) = zbus::blocking::MessageIterator::for_match_rule(rule, &bus, None)
            else {
                return;
            };
            for _ in signals.flatten() {
                changed();
            }
        });
    }
}

/// How a station is kept, by what it says: its flags, WPA's and RSN's.
fn guard_of([flags, wpa, rsn]: [u32; 3]) -> Guard {
    if (wpa | rsn) & BY_NAME != 0 {
        Guard::Names
    } else if flags & 1 != 0 || wpa | rsn != 0 {
        Guard::Word
    } else {
        Guard::Open
    }
}

/// One of each name: several stations have one network, and the strongest of
/// them is it.
fn merged(mut stations: Vec<Station>) -> Vec<Station> {
    stations.sort_by_key(|station| std::cmp::Reverse((station.joined, station.strength)));
    let mut kept: Vec<Station> = Vec::new();
    for station in stations {
        if kept.iter().all(|other| other.name != station.name) {
            kept.push(station);
        }
    }
    kept
}

/// A network's settings, as NetworkManager keeps them.
fn settings<'a>(name: &'a str, key: &'a Key) -> HashMap<&'a str, Setting<'a>> {
    let connection =
        Setting::from([("id", Value::from(name)), ("type", Value::from("802-11-wireless"))]);
    let wireless = Setting::from([("ssid", Value::from(name.as_bytes().to_vec()))]);
    let mut all = HashMap::from([("connection", connection), ("802-11-wireless", wireless)]);
    let guard = "802-11-wireless-security";
    match key {
        Key::None => {}
        Key::Word(word) => {
            let own = [("key-mgmt", Value::from("wpa-psk")), ("psk", Value::from(word.as_str()))];
            all.insert(guard, Setting::from(own));
        }
        Key::Names { name, word } => {
            all.insert(guard, Setting::from([("key-mgmt", Value::from("wpa-eap"))]));
            let own = [
                ("eap", Value::from(vec!["peap"])),
                ("identity", Value::from(name.as_str())),
                ("password", Value::from(word.as_str())),
                ("phase2-auth", Value::from("mschapv2")),
            ];
            all.insert("802-1x", Setting::from(own));
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn station(name: &str, strength: u8, joined: bool) -> Station {
        Station { name: name.to_owned(), strength, joined, ..Station::default() }
    }

    #[test]
    fn a_network_of_several_stations_is_one_and_the_one_joined_is_first() {
        let all =
            vec![station("Uy", 40, false), station("Ofis", 90, false), station("Uy", 30, true)];
        let names: Vec<_> = merged(all).into_iter().map(|it| (it.name, it.strength)).collect();
        assert_eq!(names, [("Uy".to_owned(), 30), ("Ofis".to_owned(), 90)]);
    }

    #[test]
    fn an_offices_network_asks_for_a_name() {
        assert_eq!(guard_of([1, 0, 0x288]), Guard::Names);
        assert_eq!(guard_of([1, 0, 0x188]), Guard::Word);
        assert_eq!(guard_of([0, 0, 0]), Guard::Open);
        let key = Key::Names { name: "ali".to_owned(), word: "sir".to_owned() };
        let settings = settings("Ofis", &key);
        assert_eq!(settings["802-1x"]["identity"], Value::from("ali"));
        assert_eq!(settings["802-11-wireless-security"]["key-mgmt"], Value::from("wpa-eap"));
    }
}
