//! The tray: programs that stay when their windows are closed put an icon in
//! it (`StatusNotifierItem`), with a menu of theirs (`dbusmenu`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use zbus::blocking::Connection;
use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::object_server::InterfaceRef;
use zbus::message::Header;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Structure, Value};

use crate::icons::{Drawn, premultiplied};
use crate::object::Object;
use crate::{Result, ServiceError, aside};

const NAME: &str = "org.kde.StatusNotifierWatcher";
const PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";

/// A program in the tray.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// The program's name on the bus, and its item's path there, together.
    pub address: String,
    pub title: String,
    pub icon: String,
    /// Its icon's file, when it has a folder of its own for them.
    pub icon_folder: String,
    pub picture: Option<Drawn>,
    /// It asks for the person.
    pub calls: bool,
    /// It has nothing to say now, and is not shown.
    pub rests: bool,
    pub menu: Option<String>,
    /// A click opens its menu: it does nothing else.
    pub only_menu: bool,
}

/// Something in a program's menu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub id: i32,
    pub title: String,
    pub enabled: bool,
    /// On or off, for one that is either.
    pub on: Option<bool>,
    pub line: bool,
    pub inside: Vec<Choice>,
}

/// A menu's part as it comes: its number, what is said of it, what is in it.
type Layout = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);
type Kept = Arc<Mutex<Vec<String>>>;

struct Watcher {
    items: Kept,
    changed: Arc<dyn Fn() + Send + Sync>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    /// A program puts its item in the tray: by its name on the bus, or by the
    /// path of its item.
    async fn register_status_notifier_item(
        &self,
        service: &str,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let sender = header.sender().map(ToString::to_string).unwrap_or_default();
        let address = address_of(service, &sender);
        if let Ok(mut items) = self.items.lock()
            && !items.contains(&address)
        {
            items.push(address.clone());
        }
        (self.changed)();
        Self::status_notifier_item_registered(&emitter, &address).await?;
        Ok(())
    }

    #[allow(clippy::unused_self, unused_variables, reason = "the interface has it so")]
    fn register_status_notifier_host(&self, service: &str) {}

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.items.lock().map(|items| items.clone()).unwrap_or_default()
    }

    #[zbus(property)]
    #[allow(clippy::unused_self, reason = "an object of the bus has all its methods on itself")]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    #[allow(clippy::unused_self, reason = "an object of the bus has all its methods on itself")]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(
        emitter: &zbus::object_server::SignalEmitter<'_>,
    ) -> zbus::Result<()>;
}

/// Where an item is: its program's name and its path, however it said it.
fn address_of(service: &str, sender: &str) -> String {
    if service.starts_with('/') {
        format!("{sender}{service}")
    } else if service.contains('/') {
        service.to_owned()
    } else {
        format!("{service}/StatusNotifierItem")
    }
}

fn parts(address: &str) -> Option<(&str, &str)> {
    address.find('/').map(|at| address.split_at(at))
}

/// The session's tray.
#[derive(Clone)]
pub struct Tray {
    bus: Connection,
    items: Kept,
}

impl Tray {
    /// The session's tray taken; `changed` is called each time what is in it
    /// is otherwise.
    ///
    /// # Errors
    ///
    /// When another program has it.
    pub fn begin(bus: &Connection, changed: impl Fn() + Send + Sync + 'static) -> Result<Self> {
        let (items, changed): (Kept, Arc<dyn Fn() + Send + Sync>) =
            (Arc::default(), Arc::new(changed));
        bus.object_server().at(PATH, Watcher { items: items.clone(), changed: changed.clone() })?;
        bus.request_name(NAME)?;
        let watcher: InterfaceRef<Watcher> = bus.object_server().interface(PATH)?;
        zbus::block_on(Watcher::status_notifier_host_registered(watcher.signal_emitter()))?;
        let tray = Self { bus: bus.clone(), items };
        tray.follow(changed, watcher);
        Ok(tray)
    }

    /// What the items say of themselves followed, and those whose programs
    /// ended taken out.
    fn follow(&self, changed: Arc<dyn Fn() + Send + Sync>, watcher: InterfaceRef<Watcher>) {
        let (bus, items, tell) = (self.bus.clone(), self.items.clone(), changed.clone());
        aside("tray programs", move || {
            let names = DBusProxy::new(&bus).and_then(|bus| bus.receive_name_owner_changed());
            for name in names.into_iter().flatten() {
                let Ok(args) = name.args() else {
                    continue;
                };
                if args.new_owner.is_none() && take_out(&items, args.name.as_str(), &watcher) {
                    tell();
                }
            }
        });
        let bus = self.bus.clone();
        aside("tray items", move || {
            let signals = zbus::message::Type::Signal;
            let rule = zbus::MatchRule::builder().msg_type(signals).interface(ITEM);
            let Ok(rule) = rule.map(zbus::match_rule::Builder::build) else {
                return;
            };
            let signals = zbus::blocking::MessageIterator::for_match_rule(rule, &bus, None);
            for _ in signals.into_iter().flatten().flatten() {
                changed();
            }
        });
    }

    /// What is in the tray now.
    #[must_use]
    pub fn read(&self) -> Vec<Item> {
        let addresses = self.items.lock().map(|items| items.clone()).unwrap_or_default();
        addresses.iter().filter_map(|address| self.item(address)).collect()
    }

    fn object(&self, address: &str) -> Option<Object> {
        let (service, path) = parts(address)?;
        Object::new(&self.bus, service, path, ITEM).ok()
    }

    fn item(&self, address: &str) -> Option<Item> {
        let object = self.object(address)?;
        let word = |name: &str| object.get::<String>(name).unwrap_or_default();
        let status = word("Status");
        let calls = status == "NeedsAttention";
        let (icon, picture) = if calls && !word("AttentionIconName").is_empty() {
            (word("AttentionIconName"), "AttentionIconPixmap")
        } else {
            (word("IconName"), "IconPixmap")
        };
        let title = [word("Title"), word("Id")].into_iter().find(|title| !title.is_empty());
        let menu = object.get::<OwnedObjectPath>("Menu").map(|path| path.as_str().to_owned());
        Some(Item {
            address: address.to_owned(),
            title: title?,
            picture: object
                .proxy
                .get_property::<OwnedValue>(picture)
                .ok()
                .and_then(|it| largest(&it)),
            icon,
            icon_folder: word("IconThemePath"),
            calls,
            rests: status == "Passive",
            menu: menu.filter(|path| path != "/" && path != "/NO_DBUSMENU"),
            only_menu: object.get("ItemIsMenu").unwrap_or(false),
        })
    }

    /// The person clicked it, at a place of the screen.
    ///
    /// # Errors
    ///
    /// When its program does not answer.
    pub fn press(&self, item: &Item, at: (i32, i32)) -> Result<()> {
        self.object(&item.address).map_or(Ok(()), |object| object.call("Activate", &at))
    }

    /// Its menu as it is now.
    ///
    /// # Errors
    ///
    /// When it has none, or its program does not answer.
    pub fn menu(&self, item: &Item) -> Result<Vec<Choice>> {
        let menu = self.menu_of(item)?;
        // Many make their menu only as it is about to show.
        _ = menu.ask::<bool>("AboutToShow", &(0_i32,));
        let nothing: [&str; 0] = [];
        let (_, root): (u32, Layout) = menu.ask("GetLayout", &(0_i32, -1_i32, &nothing[..]))?;
        let (_, _, inside) = root;
        Ok(inside.iter().filter_map(|part| choice_of(part)).collect())
    }

    fn menu_of(&self, item: &Item) -> Result<Object> {
        let none = || ServiceError::Answer("it has no menu".to_owned());
        let path = item.menu.as_ref().ok_or_else(none)?;
        let (service, _) = parts(&item.address).ok_or_else(none)?;
        Object::new(&self.bus, service, path, MENU)
    }

    /// The person chose something in its menu.
    ///
    /// # Errors
    ///
    /// When its program does not answer.
    pub fn choose(&self, item: &Item, id: i32) -> Result<()> {
        let menu = self.menu_of(item)?;
        menu.call("Event", &(id, "clicked", Value::from(0_i32), 0_u32))
    }
}

/// The items of the program `name`, which ended, out of the tray: whether it
/// had any.
fn take_out(items: &Kept, name: &str, watcher: &InterfaceRef<Watcher>) -> bool {
    let of = format!("{name}/");
    let gone: Vec<String> = match items.lock() {
        Ok(mut kept) => kept.extract_if(.., |item| item.starts_with(&of)).collect(),
        Err(_) => return false,
    };
    for item in &gone {
        let told = Watcher::status_notifier_item_unregistered(watcher.signal_emitter(), item);
        if let Err(error) = zbus::block_on(told) {
            log::warn!("nobody was told of an item gone: {error}");
        }
    }
    !gone.is_empty()
}

/// The largest of an item's pictures: each its sides, and its pixels, alpha
/// first.
fn largest(value: &OwnedValue) -> Option<Drawn> {
    let pictures = Vec::<(i32, i32, Vec<u8>)>::try_from(value.try_clone().ok()?).ok()?;
    let (width, height, bytes) = pictures.into_iter().max_by_key(|(width, _, _)| *width)?;
    let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    if width == 0 || bytes.len() != width as usize * height as usize * 4 {
        return None;
    }
    let rgba = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[alpha, red, green, blue]| [*red, *green, *blue, *alpha]);
    Some(Drawn { width, height, rgba: premultiplied(rgba.collect()) })
}

/// A menu's part as it is told: its number, what is said of it, what is in
/// it.
fn choice_of(value: &Value<'_>) -> Option<Choice> {
    let value = if let Value::Value(inner) = value { inner } else { value };
    let parts = value.downcast_ref::<&Structure<'_>>().ok()?;
    let [id, said, inside] = parts.fields() else {
        return None;
    };
    let said = HashMap::<String, Value<'_>>::try_from(said.try_clone().ok()?).ok()?;
    let word = |name: &str| said.get(name).and_then(|it| it.downcast_ref::<String>().ok());
    let flag = |name: &str| said.get(name).and_then(|it| it.downcast_ref::<bool>().ok());
    if flag("visible") == Some(false) {
        return None;
    }
    let state = said.get("toggle-state").and_then(|it| it.downcast_ref::<i32>().ok());
    let toggles = word("toggle-type").is_some_and(|kind| !kind.is_empty());
    let inside = inside.downcast_ref::<&zbus::zvariant::Array<'_>>().ok()?;
    Some(Choice {
        id: id.downcast_ref::<i32>().ok()?,
        title: unmarked(&word("label").unwrap_or_default()),
        enabled: flag("enabled").unwrap_or(true),
        on: toggles.then(|| state == Some(1)),
        line: word("type").as_deref() == Some("separator"),
        inside: inside.iter().filter_map(choice_of).collect(),
    })
}

/// A label without the mark of its key: `_Open` is Open, `a__b` is `a_b`.
fn unmarked(label: &str) -> String {
    label.replace("__", "\u{0}").replace('_', "").replace('\u{0}', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_is_where_it_says_or_where_it_was_said_from() {
        assert_eq!(address_of("/org/ayatana/a", ":1.5"), ":1.5/org/ayatana/a");
        assert_eq!(address_of("org.kde.a-1", ":1.5"), "org.kde.a-1/StatusNotifierItem");
        assert_eq!(parts(":1.5/org/ayatana/a"), Some((":1.5", "/org/ayatana/a")));
    }

    #[test]
    fn a_menu_is_read_with_what_is_in_it_and_without_what_is_hidden() {
        let said = |all: &[(&str, Value<'static>)]| {
            all.iter()
                .map(|(name, value)| ((*name).to_owned(), value.try_clone().unwrap()))
                .collect()
        };
        let part = |id: i32, own: HashMap<String, Value<'static>>, inside: Vec<Value<'static>>| {
            Value::from(Structure::from((id, own, inside)))
        };
        let quit = part(2, said(&[("label", "_Quit".into())]), Vec::new());
        let hidden = part(3, said(&[("visible", false.into())]), Vec::new());
        let on = said(&[
            ("label", "Mute".into()),
            ("toggle-type", "checkmark".into()),
            ("toggle-state", 1_i32.into()),
        ]);
        let root = part(0, HashMap::new(), vec![quit, hidden, part(4, on, Vec::new())]);
        let read = choice_of(&root).unwrap();
        let titles: Vec<_> = read.inside.iter().map(|it| (it.title.as_str(), it.on)).collect();
        assert_eq!(titles, [("Quit", None), ("Mute", Some(true))]);
    }

    #[test]
    fn a_picture_has_its_alpha_last_and_multiplied_in() {
        let pictures = vec![(1_i32, 1_i32, vec![128_u8, 200, 100, 0])];
        let drawn = largest(&OwnedValue::try_from(Value::from(pictures)).unwrap()).unwrap();
        assert_eq!(drawn.rgba, [100, 50, 0, 128]);
    }
}
