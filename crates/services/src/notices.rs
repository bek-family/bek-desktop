//! Notifications posted, by an app or by the desktop itself, to whichever
//! server the session has; and what the person pressed on them.

use std::collections::HashMap;

use zbus::blocking::Connection;
use zbus::zvariant::Value;

use crate::{Result, aside};

#[zbus::proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications",
    gen_async = false,
    blocking_name = "NotificationsProxy"
)]
trait Notifications {
    #[allow(clippy::too_many_arguments, reason = "the interface has them")]
    fn notify(
        &self,
        app: &str,
        replaces: u32,
        icon: &str,
        summary: &str,
        body: &str,
        actions: &[&str],
        hints: HashMap<&str, Value<'_>>,
        expires: i32,
    ) -> zbus::Result<u32>;
    fn close_notification(&self, id: u32) -> zbus::Result<()>;

    #[zbus(signal)]
    fn action_invoked(&self, id: u32, action: &str) -> zbus::Result<()>;
    #[zbus(signal)]
    fn activation_token(&self, id: u32, token: &str) -> zbus::Result<()>;
}

/// The hint that says what an app is opened with.
pub const OPENS: &str = "x-bek-opens";

/// A notification as it is posted.
#[derive(Clone, Copy, Debug, Default)]
pub struct Notice<'a> {
    /// The program it is of, by its `.desktop` file, and its icon's name.
    pub app: &'a str,
    pub title: &'a str,
    pub text: &'a str,
    /// The server's number of the one it takes the place of; 0 for none.
    pub replaces: u32,
    /// Stays until the person sees to it.
    pub urgent: bool,
    /// What the app is opened with as it is pressed, for a server that opens
    /// it when it does not run any more: Bek's shell does.
    pub opens: Option<&'a str>,
}

/// Who posts.
pub struct Poster {
    proxy: NotificationsProxy<'static>,
}

impl Poster {
    /// # Errors
    ///
    /// When there is no session bus.
    pub fn new(connection: &Connection) -> Result<Self> {
        Ok(Self { proxy: NotificationsProxy::new(connection)? })
    }

    /// The notification posted: the server's number of it.
    ///
    /// # Errors
    ///
    /// When no server takes it.
    pub fn post(&self, notice: Notice<'_>) -> Result<u32> {
        let mut hints = HashMap::from([("desktop-entry", Value::from(notice.app))]);
        hints.insert("urgency", Value::from(if notice.urgent { 2_u8 } else { 1 }));
        if let Some(opens) = notice.opens {
            hints.insert(OPENS, Value::from(opens));
        }
        let Notice { app, title, text, replaces, .. } = notice;
        // A click anywhere on it is its `default` action.
        let actions = ["default", ""];
        Ok(self.proxy.notify(app, replaces, app, title, &escaped(text), &actions, hints, -1)?)
    }

    /// The notification of that number taken away.
    ///
    /// # Errors
    ///
    /// When there is no such server.
    pub fn take_away(&self, id: u32) -> Result<()> {
        Ok(self.proxy.close_notification(id)?)
    }

    /// Each time the person presses a notification from now on, `pressed` is
    /// told its number, the action, and the leave to come to the front that
    /// came with it.
    pub fn on_pressed(&self, mut pressed: impl FnMut(u32, String, String) + Send + 'static) {
        let proxy = self.proxy.clone();
        aside("notices", move || {
            let (Ok(tokens), Ok(actions)) =
                (proxy.receive_activation_token(), proxy.receive_action_invoked())
            else {
                return;
            };
            let kept = std::sync::Arc::new(std::sync::Mutex::new((0, String::new())));
            let keeps = kept.clone();
            aside("notice tokens", move || {
                for token in tokens {
                    if let (Ok(args), Ok(mut kept)) = (token.args(), keeps.lock()) {
                        *kept = (args.id, args.token.to_owned());
                    }
                }
            });
            for action in actions {
                let Ok(args) = action.args() else {
                    continue;
                };
                let token = kept.lock().ok().filter(|kept| kept.0 == args.id);
                let token = token.map(|kept| kept.1.clone()).unwrap_or_default();
                pressed(args.id, args.action.to_owned(), token);
            }
        });
    }
}

/// Words as the server takes them, who reads some marks in them as HTML's.
#[must_use]
pub fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_that_look_like_marks_are_words() {
        assert_eq!(escaped("2 < 3 & <b>"), "2 &lt; 3 &amp; &lt;b&gt;");
    }
}
