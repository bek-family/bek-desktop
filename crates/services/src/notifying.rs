//! The session's notification server: every program's notices come here, are
//! read into plain ones, and what the person does with them goes back.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use zbus::blocking::Connection;
use zbus::blocking::object_server::InterfaceRef;
use zbus::zvariant::{OwnedValue, Structure};

use crate::Result;
use crate::icons::{Drawn, premultiplied};
use crate::notices::OPENS;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// How long one stays that leaves that to the server; and one of a program
/// that says it hardly matters.
const STAYS: Duration = Duration::from_secs(6);
const STAYS_LOW: Duration = Duration::from_secs(4);

/// How much it matters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    Low,
    #[default]
    Usual,
    /// Stays until the person sees to it, quiet or not.
    Urgent,
}

/// A notification.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    pub id: u32,
    /// The program's name, and its `.desktop` file's, when it says that.
    pub app: String,
    pub entry: String,
    pub icon: String,
    pub title: String,
    pub text: String,
    /// What may be pressed on it, by its name and its words; `default` is a
    /// click anywhere.
    pub actions: Vec<(String, String)>,
    pub picture: Option<Drawn>,
    pub weight: Weight,
    /// How long it shows; none, until it is seen to.
    pub stays: Option<Duration>,
    /// Not kept once it was shown.
    pub passing: bool,
    pub silent: bool,
    /// What a Bek app is opened with by it.
    pub opens: Option<String>,
    /// How far something is, in percent.
    pub progress: Option<u32>,
}

/// Something about notifications, for who shows them.
#[derive(Clone, Debug)]
pub enum News {
    Posted(Box<Notice>),
    TakenAway(u32),
}

/// Why one is gone, in the interface's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gone {
    Late = 1,
    Dismissed = 2,
    TakenAway = 3,
}

struct Server {
    last: u32,
    tell: Box<dyn Fn(News) + Send + Sync>,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    #[allow(clippy::too_many_arguments, reason = "the interface has them")]
    #[allow(clippy::needless_pass_by_value, reason = "the bus gives them so")]
    fn notify(
        &mut self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let id = if replaces_id == 0 {
            self.last = self.last.wrapping_add(1).max(1);
            self.last
        } else {
            replaces_id
        };
        let said = Notice {
            id,
            app: app_name,
            icon: app_icon,
            title: summary,
            text: plain(&body),
            actions: pairs(actions),
            ..Notice::default()
        };
        (self.tell)(News::Posted(Box::new(hinted(said, &hints, expire_timeout))));
        id
    }

    fn close_notification(&self, id: u32) {
        (self.tell)(News::TakenAway(id));
    }

    #[allow(clippy::unused_self, reason = "an object of the bus has all its methods on itself")]
    fn get_capabilities(&self) -> Vec<&str> {
        vec!["actions", "body", "body-hyperlinks", "icon-static", "persistence", "sound"]
    }

    #[allow(clippy::unused_self, reason = "an object of the bus has all its methods on itself")]
    fn get_server_information(&self) -> (&str, &str, &str, &str) {
        ("Bek", "bek-family", env!("CARGO_PKG_VERSION"), "1.2")
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn activation_token(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        id: u32,
        activation_token: &str,
    ) -> zbus::Result<()>;
}

/// The server, as who shows the notifications has it.
#[derive(Clone)]
pub struct Notifying {
    server: Arc<Mutex<InterfaceRef<Server>>>,
}

impl Notifying {
    /// The session's notifications taken; each is given to `tell`.
    ///
    /// # Errors
    ///
    /// When another program has them.
    pub fn begin(bus: &Connection, tell: impl Fn(News) + Send + Sync + 'static) -> Result<Self> {
        bus.object_server().at(PATH, Server { last: 0, tell: Box::new(tell) })?;
        bus.request_name(NAME)?;
        let server = Arc::new(Mutex::new(bus.object_server().interface(PATH)?));
        Ok(Self { server })
    }

    /// The person pressed `action` on it; `token` lets its program come to
    /// the front.
    pub fn pressed(&self, id: u32, action: &str, token: &str) {
        let Ok(server) = self.server.lock() else {
            return;
        };
        let emitter = server.signal_emitter();
        let told = zbus::block_on(async {
            if !token.is_empty() {
                Server::activation_token(emitter, id, token).await?;
            }
            Server::action_invoked(emitter, id, action).await
        });
        if let Err(error) = told {
            log::warn!("nobody was told of a press: {error}");
        }
    }

    /// It is shown no more.
    pub fn gone(&self, id: u32, why: Gone) {
        let Ok(server) = self.server.lock() else {
            return;
        };
        let told = Server::notification_closed(server.signal_emitter(), id, why as u32);
        if let Err(error) = zbus::block_on(told) {
            log::warn!("nobody was told of a notice gone: {error}");
        }
    }
}

fn pairs(actions: Vec<String>) -> Vec<(String, String)> {
    let mut actions = actions.into_iter();
    std::iter::from_fn(|| Some((actions.next()?, actions.next()?))).collect()
}

/// What its hints say besides.
fn hinted(notice: Notice, hints: &HashMap<String, OwnedValue>, expires: i32) -> Notice {
    let word = |name: &str| hints.get(name).and_then(|it| it.downcast_ref::<String>().ok());
    let flag = |name: &str| hints.get(name).and_then(|it| it.downcast_ref::<bool>().ok());
    let weight = match hints.get("urgency").and_then(|it| it.downcast_ref::<u8>().ok()) {
        Some(0) => Weight::Low,
        Some(2) => Weight::Urgent,
        _ => Weight::Usual,
    };
    let picture =
        ["image-data", "image_data", "icon_data"].iter().find_map(|name| hints.get(*name));
    let path = word("image-path").or_else(|| word("image_path"));
    let progress = hints.get("value").and_then(|it| it.downcast_ref::<i32>().ok());
    Notice {
        entry: word("desktop-entry").unwrap_or_default(),
        icon: if notice.icon.is_empty() { path.unwrap_or_default() } else { notice.icon },
        picture: picture.and_then(picture_of),
        weight,
        stays: stays(weight, expires),
        passing: flag("transient").unwrap_or(false),
        silent: flag("suppress-sound").unwrap_or(false),
        opens: word(OPENS),
        progress: progress.and_then(|percent| u32::try_from(percent).ok()),
        ..notice
    }
}

/// How long one shows: as its program says, or as it matters.
fn stays(weight: Weight, expires: i32) -> Option<Duration> {
    match (expires, weight) {
        (0, _) | (_, Weight::Urgent) => None,
        (1.., _) => Some(Duration::from_millis(u64::from(expires.unsigned_abs()))),
        (_, Weight::Low) => Some(STAYS_LOW),
        (_, Weight::Usual) => Some(STAYS),
    }
}

/// A picture as the interface has one: its sides, its rows' length, whether
/// it has alpha, its bits, its channels, its bytes.
fn picture_of(value: &OwnedValue) -> Option<Drawn> {
    let parts = value.downcast_ref::<&Structure<'_>>().ok()?;
    let fields = parts.fields();
    let number = |at: usize| fields.get(at).and_then(|it| it.downcast_ref::<i32>().ok());
    let [width, height, stride] =
        [number(0)?, number(1)?, number(2)?].map(|side| usize::try_from(side).ok());
    let (width, height, stride) = (width?, height?, stride?);
    let channels = usize::try_from(number(5)?).ok().filter(|channels| [3, 4].contains(channels))?;
    let bytes = Vec::<u8>::try_from(fields.get(6)?.try_clone().ok()?).ok()?;
    if width == 0 || height == 0 || stride < width * channels {
        return None;
    }
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in 0..height {
        for pixel in bytes.get(row * stride..row * stride + width * channels)?.chunks(channels) {
            rgba.extend([pixel[0], pixel[1], pixel[2], pixel.get(3).copied().unwrap_or(255)]);
        }
    }
    let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    Some(Drawn { width, height, rgba: premultiplied(rgba) })
}

/// A notice's words without its marks (`<b>`, `<a href>`), which are drawn
/// nowhere here.
#[must_use]
pub fn plain(body: &str) -> String {
    let (mut text, mut rest) = (String::with_capacity(body.len()), body);
    while let Some(at) = rest.find('<') {
        text.push_str(&rest[..at]);
        let mark = &rest[at..];
        let is_mark = mark[1..].starts_with(|next: char| next.is_ascii_alphabetic() || next == '/');
        if let Some(end) = mark.find('>').filter(|_| is_mark) {
            if mark[1..end].starts_with("br") {
                text.push('\n');
            }
            rest = &mark[end + 1..];
        } else {
            text.push('<');
            rest = &mark[1..];
        }
    }
    text.push_str(rest);
    let named = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&amp;", "&")];
    named.iter().fold(text, |text, (name, sign)| text.replace(name, sign))
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    fn own(value: Value<'_>) -> OwnedValue {
        OwnedValue::try_from(value).unwrap()
    }

    #[test]
    fn marks_are_taken_out_of_a_notice_and_words_are_not() {
        assert_eq!(
            plain("<b>Ali</b>: 2 < 3 &amp; <a href=\"x\">bu</a><br/>yer"),
            "Ali: 2 < 3 & bu\nyer"
        );
        assert_eq!(plain("a &lt;b&gt; c"), "a <b> c");
    }

    #[test]
    fn an_urgent_one_stays_and_the_others_as_they_say() {
        assert_eq!(stays(Weight::Urgent, 5000), None);
        assert_eq!(stays(Weight::Usual, 0), None);
        assert_eq!(stays(Weight::Usual, 1500), Some(Duration::from_millis(1500)));
        assert_eq!(stays(Weight::Usual, -1), Some(STAYS));
    }

    #[test]
    fn hints_say_how_much_it_matters_and_what_it_shows() {
        let data =
            Structure::from((1_i32, 1_i32, 4_i32, true, 8_i32, 4_i32, vec![200_u8, 100, 0, 128]));
        let hints = HashMap::from([
            ("urgency".to_owned(), own(2_u8.into())),
            ("desktop-entry".to_owned(), own("dev.bek.notes".into())),
            ("image-data".to_owned(), own(data.into())),
            ("value".to_owned(), own(40_i32.into())),
        ]);
        let notice = hinted(Notice::default(), &hints, -1);
        assert_eq!((notice.weight, notice.entry.as_str()), (Weight::Urgent, "dev.bek.notes"));
        assert_eq!(notice.progress, Some(40));
        let picture = notice.picture.unwrap();
        assert_eq!((picture.width, picture.rgba), (1, vec![100, 50, 0, 128]));
    }
}
