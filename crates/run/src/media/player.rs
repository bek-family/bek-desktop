//! The app's song on the bus, as every player is (MPRIS): the keyboard's
//! buttons, the headphones and the shell's own controls find it there.

#![allow(clippy::unused_self, reason = "an object of the bus has all its methods on itself")]

use std::collections::HashMap;

use apphost::Skip;
use zbus::blocking::Connection;
use zbus::blocking::object_server::InterfaceRef;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

use crate::inbox::{Message, Post};

const PATH: &str = "/org/mpris/MediaPlayer2";

/// What plays, as others see it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub title: String,
    pub plays: bool,
    pub length_ms: u32,
}

/// The program.
struct Root {
    title: String,
    entry: String,
    post: Post,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        self.post.put(Message::Forward(String::new()));
    }

    fn quit(&self) {}

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> &str {
        &self.title
    }

    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        &self.entry
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Its song.
struct Player {
    now: Option<Now>,
    post: Post,
}

impl Player {
    fn plays(&self) -> bool {
        self.now.as_ref().is_some_and(|now| now.plays)
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        self.post.put(Message::Skip(Skip::Next));
    }

    fn previous(&self) {
        self.post.put(Message::Skip(Skip::Previous));
    }

    fn play_pause(&self) {
        self.post.put(Message::PlayPause);
    }

    fn play(&self) {
        if !self.plays() {
            self.post.put(Message::PlayPause);
        }
    }

    fn pause(&self) {
        if self.plays() {
            self.post.put(Message::PlayPause);
        }
    }

    fn stop(&self) {
        self.pause();
    }

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        match &self.now {
            Some(now) if now.plays => "Playing",
            Some(_) => "Paused",
            None => "Stopped",
        }
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        let Some(now) = &self.now else {
            return HashMap::new();
        };
        let track = ObjectPath::from_static_str_unchecked("/dev/bek/song");
        let length = i64::from(now.length_ms) * 1000;
        let said = [
            ("mpris:trackid", Value::from(track)),
            ("xesam:title", Value::from(now.title.clone())),
            ("mpris:length", Value::from(length)),
        ];
        let owned = said
            .into_iter()
            .filter_map(|(key, value)| Some((key.to_owned(), OwnedValue::try_from(value).ok()?)));
        owned.collect()
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.now.is_some()
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.now.is_some()
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.now.is_some()
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.now.is_some()
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

/// The app's player on the bus, there from its first song on.
#[derive(Default)]
pub struct OnBus {
    player: Option<InterfaceRef<Player>>,
    told: Option<Now>,
}

impl OnBus {
    /// `now` told to who looks; `app` is the app's name on the bus, and its
    /// title.
    pub fn tell(
        &mut self,
        now: Option<Now>,
        bus: Option<&Connection>,
        app: (&str, &str),
        post: &Post,
    ) {
        if self.told == now {
            return;
        }
        if self.player.is_none() {
            self.player = bus.and_then(|bus| {
                let made = begin(bus, app, post);
                made.map_err(|error| log::warn!("no player on the bus: {error}")).ok()
            });
        }
        self.told.clone_from(&now);
        let Some(player) = &self.player else {
            return;
        };
        player.get_mut().now = now;
        let (said, emitter) = (player.get(), player.signal_emitter());
        let told = zbus::block_on(async {
            said.playback_status_changed(emitter).await?;
            said.metadata_changed(emitter).await
        });
        if let Err(error) = told {
            log::info!("the player's news were not told: {error}");
        }
    }
}

fn begin(
    bus: &Connection,
    (id, title): (&str, &str),
    post: &Post,
) -> zbus::Result<InterfaceRef<Player>> {
    let root = Root { title: title.to_owned(), entry: id.to_owned(), post: post.clone() };
    bus.object_server().at(PATH, root)?;
    bus.object_server().at(PATH, Player { now: None, post: post.clone() })?;
    bus.request_name(format!("org.mpris.MediaPlayer2.{id}"))?;
    bus.object_server().interface(PATH)
}
