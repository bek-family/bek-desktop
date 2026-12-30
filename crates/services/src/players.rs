//! What plays, in any program, by MPRIS: for the keyboard's buttons and the
//! panel to pause it and go on to the next.

use std::collections::HashMap;

use zbus::blocking::Connection;
use zbus::blocking::fdo::DBusProxy;
use zbus::zvariant::OwnedValue;

use crate::object::Object;
use crate::{Result, aside};

const NAMES: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

/// Something that plays, or is paused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Playing {
    pub title: String,
    pub artist: String,
    pub plays: bool,
}

/// What is asked of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    PlayPause,
    Next,
    Previous,
    Stop,
}

/// The player of the session a button is for: one that plays, else the first
/// that has something.
fn player(bus: &Connection) -> Option<Object> {
    let names = DBusProxy::new(bus).ok()?.list_names().ok()?;
    let players = names.iter().filter(|name| name.as_str().starts_with(NAMES));
    let players = players.filter_map(|name| Object::new(bus, name.as_str(), PATH, PLAYER).ok());
    let mut players: Vec<(Object, String)> = players
        .filter_map(|player| {
            let status = player.get::<String>("PlaybackStatus")?;
            Some((player, status))
        })
        .filter(|(_, status)| status != "Stopped")
        .collect();
    players.sort_by_key(|(_, status)| status != "Playing");
    players.into_iter().next().map(|(player, _)| player)
}

/// What plays now.
#[must_use]
pub fn playing(bus: &Connection) -> Option<Playing> {
    let player = player(bus)?;
    let said: HashMap<String, OwnedValue> = player.get("Metadata")?;
    let title = said.get("xesam:title").and_then(|it| it.downcast_ref::<String>().ok());
    let artists = said.get("xesam:artist").and_then(|it| Vec::<String>::try_from(it.clone()).ok());
    Some(Playing {
        title: title.unwrap_or_default(),
        artist: artists.unwrap_or_default().join(", "),
        plays: player.get::<String>("PlaybackStatus").as_deref() == Some("Playing"),
    })
}

/// What plays paused, or gone on from.
///
/// # Errors
///
/// When it does not do it. Nothing that plays is no error.
pub fn turn(bus: &Connection, turn: Turn) -> Result<()> {
    let method = match turn {
        Turn::PlayPause => "PlayPause",
        Turn::Next => "Next",
        Turn::Previous => "Previous",
        Turn::Stop => "Stop",
    };
    player(bus).map_or(Ok(()), |player| player.call(method, &()))
}

/// `changed` called each time a player says something else.
pub fn watch(bus: &Connection, mut changed: impl FnMut() + Send + 'static) {
    let bus = bus.clone();
    aside("players", move || {
        let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal).path(PATH);
        let Ok(rule) = rule.map(zbus::match_rule::Builder::build) else {
            return;
        };
        let signals = zbus::blocking::MessageIterator::for_match_rule(rule, &bus, None);
        for _ in signals.into_iter().flatten().flatten() {
            changed();
        }
    });
}
