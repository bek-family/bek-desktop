//! The computer's Bluetooth, as BlueZ keeps it: on or off, the devices
//! around, and those paired joined and left.

use std::collections::HashMap;
use std::sync::mpsc::{Sender, channel};

use zbus::blocking::Connection;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};

use crate::object::Object;
use crate::{Result, ServiceError, aside};

const SERVICE: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const AGENT_PATH: &str = "/dev/bek/BluetoothAgent";

/// A device near the computer, or paired with it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    /// BlueZ's object of it.
    pub path: String,
    pub name: String,
    /// What it is, in icons' words: `audio-headset`, `input-mouse`.
    pub kind: String,
    pub paired: bool,
    pub joined: bool,
    pub battery: Option<u8>,
}

/// Bluetooth as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bluetooth {
    pub there: bool,
    pub on: bool,
    pub looks: bool,
    /// Those joined first, then those paired, then the others, by name.
    pub devices: Vec<Device>,
}

/// Something a device asks before it is paired.
#[derive(Debug)]
pub enum Question {
    /// Whether both show this number.
    Same(u32, Sender<bool>),
    /// This is to be typed on the device.
    Show(String),
}

type Interfaces = HashMap<String, HashMap<String, OwnedValue>>;

/// Who asks BlueZ.
#[derive(Clone)]
pub struct Bluez {
    bus: Connection,
}

impl Bluez {
    #[must_use]
    pub fn new(system: &Connection) -> Self {
        Self { bus: system.clone() }
    }

    fn objects(&self) -> Result<HashMap<OwnedObjectPath, Interfaces>> {
        let root = Object::new(&self.bus, SERVICE, "/", "org.freedesktop.DBus.ObjectManager")?;
        root.ask("GetManagedObjects", &())
    }

    /// Bluetooth as it is now.
    #[must_use]
    pub fn read(&self) -> Bluetooth {
        let objects = self.objects().unwrap_or_default();
        let adapter = objects.values().find_map(|all| all.get(ADAPTER));
        let is = |name: &str| adapter.and_then(|adapter| flag(adapter, name)).unwrap_or(false);
        let mut devices: Vec<Device> =
            objects.iter().filter_map(|(path, all)| device(path, all)).collect();
        devices.sort_by(|one, other| {
            let order = |it: &Device| (!it.joined, !it.paired, it.name.to_lowercase());
            order(one).cmp(&order(other))
        });
        Bluetooth { there: adapter.is_some(), on: is("Powered"), looks: is("Discovering"), devices }
    }

    fn adapter(&self) -> Result<Object> {
        let objects = self.objects()?;
        let path = objects.iter().find(|(_, all)| all.contains_key(ADAPTER)).map(|(path, _)| path);
        let path = path.ok_or_else(|| ServiceError::Answer("no Bluetooth".to_owned()))?;
        Object::new(&self.bus, SERVICE, path.as_str(), ADAPTER)
    }

    /// # Errors
    ///
    /// When the computer has none.
    pub fn turn(&self, on: bool) -> Result<()> {
        self.adapter()?.set("Powered", on)
    }

    /// The devices around looked for, or no more.
    ///
    /// # Errors
    ///
    /// When the computer has none, or it is off.
    pub fn look(&self, on: bool) -> Result<()> {
        let adapter = self.adapter()?;
        if on {
            return adapter.call("StartDiscovery", &());
        }
        // Refused only when it has stopped by itself.
        if let Err(error) = adapter.call("StopDiscovery", &()) {
            log::info!("nothing is looked for already: {error}");
        }
        Ok(())
    }

    /// A device joined, paired first if it is new. It takes as long as the
    /// person and the device do: for a thread of its own.
    ///
    /// # Errors
    ///
    /// When it does not answer.
    pub fn join(&self, device: &Device) -> Result<()> {
        let object = Object::new(&self.bus, SERVICE, &device.path, DEVICE)?;
        if !device.paired {
            object.call("Pair", &())?;
            // It may join by itself from now on.
            object.set("Trusted", true)?;
        }
        object.call("Connect", &())
    }

    /// # Errors
    ///
    /// When it does not answer.
    pub fn leave(&self, device: &Device) -> Result<()> {
        Object::new(&self.bus, SERVICE, &device.path, DEVICE)?.call("Disconnect", &())
    }

    /// The device paired no more.
    ///
    /// # Errors
    ///
    /// When it is not there.
    pub fn forget(&self, device: &Device) -> Result<()> {
        let path = ObjectPath::try_from(device.path.as_str()).map_err(zbus::Error::from)?;
        self.adapter()?.call("RemoveDevice", &(path,))
    }

    /// `changed` called each time Bluetooth is otherwise.
    pub fn watch(&self, mut changed: impl FnMut() + Send + 'static) {
        let bus = self.bus.clone();
        aside("bluetooth", move || {
            let rule =
                zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).sender(SERVICE);
            let Ok(rule) = rule.map(zbus::match_rule::Builder::build) else {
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

    /// What a device asks before it is paired put to the person by `ask`.
    ///
    /// # Errors
    ///
    /// When there is no BlueZ.
    pub fn answer_with(&self, ask: impl Fn(Question) + Send + Sync + 'static) -> Result<()> {
        self.bus.object_server().at(AGENT_PATH, Agent(Box::new(ask)))?;
        let interface = "org.bluez.AgentManager1";
        let manager = Object::new(&self.bus, SERVICE, "/org/bluez", interface)?;
        let path = ObjectPath::from_static_str_unchecked(AGENT_PATH);
        manager.call("RegisterAgent", &(&path, "KeyboardDisplay"))?;
        manager.call("RequestDefaultAgent", &(&path,))
    }
}

struct Agent(Box<dyn Fn(Question) + Send + Sync>);

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    #[allow(clippy::needless_pass_by_value, unused_variables, reason = "the bus gives it so")]
    fn request_confirmation(&self, device: OwnedObjectPath, passkey: u32) -> zbus::fdo::Result<()> {
        let (say, said) = channel();
        (self.0)(Question::Same(passkey, say));
        if said.recv().unwrap_or(false) {
            Ok(())
        } else {
            Err(zbus::fdo::Error::AuthFailed("the person said no".to_owned()))
        }
    }

    #[allow(clippy::needless_pass_by_value, unused_variables, reason = "the bus gives it so")]
    fn display_passkey(&self, device: OwnedObjectPath, passkey: u32, entered: u16) {
        (self.0)(Question::Show(format!("{passkey:06}")));
    }

    #[allow(clippy::needless_pass_by_value, unused_variables, reason = "the bus gives it so")]
    fn display_pin_code(&self, device: OwnedObjectPath, pincode: String) {
        (self.0)(Question::Show(pincode));
    }
}

fn flag(all: &HashMap<String, OwnedValue>, name: &str) -> Option<bool> {
    all.get(name)?.downcast_ref::<bool>().ok()
}

fn word(all: &HashMap<String, OwnedValue>, name: &str) -> Option<String> {
    all.get(name)?.downcast_ref::<String>().ok()
}

/// A device of BlueZ's; one without a name is none a person looks for.
fn device(path: &OwnedObjectPath, all: &Interfaces) -> Option<Device> {
    let own = all.get(DEVICE)?;
    let battery = all.get("org.bluez.Battery1").and_then(|it| it.get("Percentage"));
    Some(Device {
        path: path.as_str().to_owned(),
        name: word(own, "Name")?,
        kind: word(own, "Icon").unwrap_or_default(),
        paired: flag(own, "Paired").unwrap_or(false),
        joined: flag(own, "Connected").unwrap_or(false),
        battery: battery.and_then(|percent| percent.downcast_ref::<u8>().ok()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    #[test]
    fn a_device_is_read_and_one_without_a_name_is_left_out() {
        let path = OwnedObjectPath::try_from("/org/bluez/hci0/dev_1").unwrap();
        let own = |value: Value<'_>| OwnedValue::try_from(value).unwrap();
        let mut said = HashMap::from([
            ("Name".to_owned(), own("Quloqchin".into())),
            ("Icon".to_owned(), own("audio-headset".into())),
            ("Paired".to_owned(), own(true.into())),
        ]);
        let of = |said: &HashMap<String, OwnedValue>| {
            let copied =
                said.iter().map(|(name, value)| (name.clone(), value.try_clone().unwrap()));
            device(&path, &HashMap::from([(DEVICE.to_owned(), copied.collect())]))
        };
        let found = of(&said).unwrap();
        assert_eq!((found.name.as_str(), found.paired, found.joined), ("Quloqchin", true, false));
        said.remove("Name");
        assert_eq!(of(&said), None);
    }
}
