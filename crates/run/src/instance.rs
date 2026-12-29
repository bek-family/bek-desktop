//! One window an app: the first is on the bus by the app's name, and one
//! opened after it gives it what it was opened with, and ends. So D-Bus and
//! `.desktop` files have it (`org.freedesktop.Application`), and the shell
//! (`dev.bek.App1`).

use std::collections::HashMap;

use apphost::{AlarmAnswer, Skip};
use bek_protocol::bus::{self, AppProxy, ApplicationProxy, Said, Shared, ShellProxy};
use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;
use zbus::fdo::RequestNameFlags;
use zbus::zvariant::{OwnedValue, Value};

use crate::inbox::{Message, Post};
use crate::options::Options;

/// The app on the bus.
pub struct Instance {
    pub connection: Connection,
}

/// What came of asking to be the app's one window.
pub enum Claimed {
    First(Instance),
    /// Another is; it was given what this one was opened with.
    Another,
}

/// Any program that opens once, as the bus sees it.
struct Application(Post);

#[zbus::interface(name = "org.freedesktop.Application")]
impl Application {
    #[allow(clippy::needless_pass_by_value, reason = "the bus gives it so")]
    fn activate(&self, platform: HashMap<String, OwnedValue>) {
        self.0.put(Message::Forward(token_in(&platform)));
    }

    #[allow(clippy::needless_pass_by_value, reason = "the bus gives it so")]
    fn open(&self, uris: Vec<String>, platform: HashMap<String, OwnedValue>) {
        let files = uris.iter().filter_map(|uri| bek_surface::file_of(uri));
        self.0.put(Message::Shared(Shared::files(files)));
        self.0.put(Message::Forward(token_in(&platform)));
    }

    /// The app opened with something for it, as its notification or another
    /// app says: the action `open`, and its argument.
    #[allow(clippy::needless_pass_by_value, reason = "the bus gives it so")]
    fn activate_action(
        &self,
        #[allow(unused_variables, reason = "an app has one action: open")] name: String,
        parameter: Vec<OwnedValue>,
        platform: HashMap<String, OwnedValue>,
    ) {
        for argument in parameter.iter().filter_map(|value| value.downcast_ref::<String>().ok()) {
            self.0.put(Message::Argument(argument));
        }
        self.0.put(Message::Forward(token_in(&platform)));
    }
}

/// A Bek app, as the shell sees it.
struct App(Post);

#[zbus::interface(name = "dev.bek.App1")]
impl App {
    fn give(&self, shared: &str, token: &str) {
        match serde_json::from_str(shared) {
            Ok(shared) => self.0.put(Message::Shared(shared)),
            Err(error) => log::warn!("what was shared is not understood: {error}"),
        }
        self.0.put(Message::Forward(token.to_owned()));
    }

    fn wake(&self) {
        self.0.put(Message::Wake);
    }

    fn alarm_answered(&self, answer: &str) {
        let answer = match answer {
            "stop" => AlarmAnswer::Stop,
            "again" => AlarmAnswer::Again,
            "minute-more" => AlarmAnswer::MinuteMore,
            "rest" => AlarmAnswer::Rest,
            _ => return,
        };
        self.0.put(Message::AlarmAnswered(answer));
    }

    /// Next or Previous, from the shell's media keys.
    fn skip(&self, next: bool) {
        self.0.put(Message::Skip(if next { Skip::Next } else { Skip::Previous }));
    }
}

/// Leave to come to the front, as the platform's data carries it.
fn token_in(platform: &HashMap<String, OwnedValue>) -> String {
    let token =
        ["activation-token", "desktop-startup-id"].iter().find_map(|key| platform.get(*key));
    token.and_then(|token| token.downcast_ref::<String>().ok()).unwrap_or_default()
}

/// The app `name`, opened as `options` say, is its one window, or gives them
/// to the one there is.
///
/// # Errors
///
/// When there is no session bus: the app then runs without one.
pub fn claim(name: &str, options: &Options, post: &Post) -> zbus::Result<Claimed> {
    let id = bus::app_id(name);
    let path = bus::application_path(&id);
    let connection = Builder::session()?
        .serve_at(path.as_str(), Application(post.clone()))?
        .serve_at(bus::APP_PATH, App(post.clone()))?
        .build()?;
    match connection.request_name_with_flags(id.as_str(), RequestNameFlags::DoNotQueue.into()) {
        Ok(_) => Ok(Claimed::First(Instance { connection })),
        Err(zbus::Error::NameTaken) => {
            hand_over(&connection, (&id, &path), options)?;
            Ok(Claimed::Another)
        }
        Err(error) => Err(error),
    }
}

/// What this one was opened with given to the one there is.
fn hand_over(
    connection: &Connection,
    (id, path): (&str, &str),
    options: &Options,
) -> zbus::Result<()> {
    let app = AppProxy::builder(connection).destination(id)?.build()?;
    if options.wake {
        return app.wake();
    }
    let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
    if options.shared != Shared::default() {
        let shared = serde_json::to_string(&options.shared).unwrap_or_default();
        return app.give(&shared, &token);
    }
    let application = ApplicationProxy::builder(connection).destination(id)?.path(path)?.build()?;
    let platform = || HashMap::from([("activation-token", Value::from(token.as_str()))]);
    match &options.argument {
        Some(argument) => application.activate_action("open", &[Value::from(argument)], platform()),
        None => application.activate(platform()),
    }
}

impl Instance {
    /// The shell; none where another desktop runs.
    pub fn shell(&self) -> Option<ShellProxy<'static>> {
        let there = zbus::blocking::fdo::DBusProxy::new(&self.connection).ok()?;
        let name = bus::SHELL.try_into().ok()?;
        there.name_has_owner(name).ok().filter(|there| *there)?;
        ShellProxy::new(&self.connection).ok()
    }

    /// What everyone is told of put in the app's inbox too.
    pub fn listen(&self, post: Post) {
        let Ok(shell) = ShellProxy::new(&self.connection) else {
            return;
        };
        bek_services::aside("changes", move || {
            let Ok(changes) = shell.receive_changed() else {
                return;
            };
            for change in changes {
                if let Some(said) = change.args().ok().and_then(|args| Said::named(args.what)) {
                    post.put(Message::Said(said));
                }
            }
        });
    }
}
