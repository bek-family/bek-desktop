//! The shell on the session's bus: what the apps, the settings and the
//! compositor's shortcuts ask it.

use std::sync::{Arc, Mutex};

use bek_protocol::Preferences;
use bek_protocol::bus::{Act, SHELL, SHELL_PATH, Said, Shared};
use zbus::blocking::Connection;
use zbus::fdo::{self, RequestNameFlags};
use zbus::object_server::SignalEmitter;

use crate::alarms::Alarms;
use crate::contacts::Contacts;
use crate::news::{News, Post};

/// What the shell keeps for the apps, asked on the bus and by the shell's
/// own loop.
#[derive(Default)]
pub struct Shelf {
    pub alarms: Mutex<Alarms>,
    pub contacts: Mutex<Contacts>,
}

impl Shelf {
    /// What was kept as the session before ended.
    #[must_use]
    pub fn read() -> Self {
        Self { alarms: Mutex::new(Alarms::read()), contacts: Mutex::new(Contacts::read()) }
    }
}

struct Shell {
    shelf: Arc<Shelf>,
    post: Post,
}

/// What was asked cannot be understood.
fn unlike(what: &str) -> fdo::Error {
    fdo::Error::InvalidArgs(what.to_owned())
}

impl Shell {
    fn change_alarms(&self, change: impl FnOnce(&mut Alarms)) {
        if let Ok(mut alarms) = self.shelf.alarms.lock() {
            change(&mut alarms);
            alarms.keep();
        }
        self.post.put(News::Alarms);
    }
}

#[zbus::interface(name = "dev.bek.Shell1")]
impl Shell {
    fn act(&self, name: &str) -> fdo::Result<()> {
        let act = Act::named(name).ok_or_else(|| unlike("no such act"))?;
        self.post.put(News::Act(act));
        Ok(())
    }

    fn share(&self, app: String, shared: &str) -> fdo::Result<()> {
        let shared: Shared = serde_json::from_str(shared).map_err(|_| unlike("nothing shared"))?;
        self.post.put(News::Share(app, shared));
        Ok(())
    }

    fn set_alarm(&self, app: &str, alarm: &str) -> fdo::Result<()> {
        let alarm = if alarm.is_empty() {
            None
        } else {
            Some(serde_json::from_str(alarm).map_err(|_| unlike("no alarm"))?)
        };
        self.change_alarms(|alarms| alarms.set(app, alarm));
        Ok(())
    }

    fn ring(&self, app: String, alarm: &str) -> fdo::Result<()> {
        let alarm = serde_json::from_str(alarm).map_err(|_| unlike("no alarm"))?;
        self.post.put(News::Ring(app, alarm));
        Ok(())
    }

    fn try_tone(&self, name: String) {
        self.post.put(News::TryTone(name));
    }

    fn dismiss(&self, app: String) {
        self.post.put(News::Dismiss(app));
    }

    fn alarm_of(&self, app: &str) -> (i64, i64) {
        self.shelf.alarms.lock().map(|alarms| alarms.of(app)).unwrap_or_default()
    }

    fn wake_at(&self, app: &str, at_millis: i64) {
        self.change_alarms(|alarms| alarms.wake_at(app, at_millis));
    }

    fn hush(&self, until_millis: i64) {
        self.post.put(News::Hush(until_millis));
    }

    fn contacts(&self) -> String {
        self.shelf.contacts.lock().map(|contacts| contacts.json()).unwrap_or_default()
    }

    async fn keep_contact(
        &self,
        contact: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let kept = self.shelf.contacts.lock().is_ok_and(|mut contacts| {
            let put = contacts.put(contact);
            contacts.keep();
            put
        });
        if !kept {
            return Err(unlike("a contact has a number"));
        }
        Ok(Self::changed(&emitter, Said::Contacts.name()).await?)
    }

    async fn remove_contact(
        &self,
        number: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        if let Ok(mut contacts) = self.shelf.contacts.lock() {
            contacts.remove(number);
            contacts.keep();
        }
        Ok(Self::changed(&emitter, Said::Contacts.name()).await?)
    }

    async fn set_wallpaper(
        &self,
        path: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let path = Some(std::path::PathBuf::from(path)).filter(|path| path.is_absolute());
        Preferences::change(|preferences| preferences.wallpaper = path)
            .map_err(|error| fdo::Error::IOError(error.to_string()))?;
        self.say_changed(Said::Preferences.name(), emitter).await
    }

    async fn say_changed(
        &self,
        what: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let said = Said::named(what).ok_or_else(|| unlike("nothing of that name changes"))?;
        self.post.put(News::Said(said));
        Ok(Self::changed(&emitter, what).await?)
    }

    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>, what: &str) -> zbus::Result<()>;
}

/// The shell put on the bus, by its name.
///
/// # Errors
///
/// When there is one already.
pub fn begin(session: &Connection, shelf: Arc<Shelf>, post: Post) -> zbus::Result<()> {
    session.object_server().at(SHELL_PATH, Shell { shelf, post })?;
    // One that waited for its turn would be a second panel meanwhile.
    session.request_name_with_flags(SHELL, RequestNameFlags::DoNotQueue.into()).map(drop)
}

/// Everyone told that something changed.
pub fn say(session: &Connection, said: Said) {
    let shell = session.object_server().interface::<_, Shell>(SHELL_PATH);
    let told =
        shell.and_then(|shell| zbus::block_on(Shell::changed(shell.signal_emitter(), said.name())));
    if let Err(error) = told {
        log::warn!("nobody was told of a change: {error}");
    }
}
