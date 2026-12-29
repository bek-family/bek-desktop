//! What the app asks of the phone after each update, done by the desktop:
//! notifications by whoever shows them, alarms and wakes by the shell, which
//! keeps them while the app is closed, and the person's contacts.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use apphost::{AlarmRequest, AlarmState, App, Notice, PhoneAsk};
use bek_protocol::bus::{Alarm, Shared, ShellProxy, app_id};
use bek_services::notices::{self, Poster};
use serde::{Deserialize, Serialize};
use zbus::blocking::Connection;

use crate::inbox::{Message, Post};
use crate::instance::Instance;

/// The app's notifications that are shown: its number of each, the server's,
/// and what the app is opened with by it. Kept past the app's end, for it to
/// take one away the next time it runs.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Shown {
    last: u32,
    notices: BTreeMap<u32, (u32, Option<String>)>,
}

impl Shown {
    fn path(name: &str) -> PathBuf {
        let folder =
            std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        folder.join("bek").join(format!("{name}.notices.json"))
    }
}

/// The desktop, as the app reaches it.
pub struct Reach {
    name: String,
    id: String,
    pub connection: Option<Connection>,
    shell: Option<ShellProxy<'static>>,
    poster: Option<Poster>,
    shown: Arc<Mutex<Shown>>,
    place: Option<(f64, f64)>,
}

impl Reach {
    /// The desktop reached for the app `name`; what is pressed on its
    /// notifications is put in its inbox.
    pub fn new(name: &str, instance: Option<&Instance>, post: &Post) -> Self {
        let connection = instance.map(|instance| instance.connection.clone());
        let poster = connection.as_ref().and_then(|connection| Poster::new(connection).ok());
        let shown: Arc<Mutex<Shown>> = Arc::new(Mutex::new(bek_protocol::read(&Shown::path(name))));
        if let Some(poster) = &poster {
            let (shown, post) = (shown.clone(), post.clone());
            poster.on_pressed(move |server, _, token| pressed(&shown, server, token, &post));
        }
        if let Some(instance) = instance {
            instance.listen(post.clone());
        }
        let shell = instance.and_then(Instance::shell);
        Self {
            name: name.to_owned(),
            id: app_id(name),
            connection,
            shell,
            poster,
            shown,
            place: None,
        }
    }

    /// The app told what the desktop keeps for it, before its first update
    /// and as that changes.
    pub fn tell(&self, app: &mut App) {
        if let Ok(shown) = self.shown.lock() {
            app.number_notices_from(shown.last);
        }
        self.tell_alarm(app);
        self.tell_people(app);
    }

    pub fn tell_alarm(&self, app: &mut App) {
        let kept = self.shell.as_ref().and_then(|shell| shell.alarm_of(&self.name).ok());
        let at = |millis: i64| (millis > 0).then_some(millis);
        let (next, snoozed) = kept.unwrap_or_default();
        app.set_alarm_state(AlarmState { next: at(next), snoozed: at(snoozed) });
    }

    pub fn tell_people(&self, app: &mut App) {
        let kept = self.shell.as_ref().and_then(|shell| shell.contacts().ok());
        app.set_phone(crate::phone::view(&kept.unwrap_or_default(), self.place));
    }

    /// The computer's place known, or not.
    pub fn set_place(&mut self, app: &mut App, place: Option<(f64, f64)>) {
        self.place = place;
        self.tell_people(app);
        app.refresh();
    }

    /// What it asked for since it was last asked, done.
    pub fn answer(&mut self, app: &mut App) {
        for line in app.take_logs() {
            log::info!("{}: {line}", self.name);
        }
        for notice in app.take_notices() {
            self.notify(notice);
        }
        let alarms = app.take_alarm_requests();
        if !alarms.is_empty() {
            for alarm in &alarms {
                self.alarm(alarm);
            }
            self.tell_alarm(app);
            app.refresh();
        }
        if let Some(at) = app.take_wake_request() {
            self.ask(|shell, name| shell.wake_at(name, at));
        }
        if let Some(until) = app.take_hush() {
            self.ask(|shell, _| shell.hush(until));
        }
        self.people(app);
        // The phone's own parts a computer has none of are asked in vain.
        _ = (app.take_glance(), app.take_system_asks(), app.take_screen_lock_request());
        _ = app.take_web_asks();
    }

    /// The shell asked, if it is there; why it did not do it is said.
    pub fn ask(&self, ask: impl FnOnce(&ShellProxy<'static>, &str) -> zbus::Result<()>) -> bool {
        let Some(shell) = &self.shell else {
            return false;
        };
        ask(shell, &self.name).map_err(|error| log::warn!("the shell: {error}")).is_ok()
    }

    pub fn has_shell(&self) -> bool {
        self.shell.is_some()
    }

    /// Something the app shares, for the shell to ask the person with whom.
    pub fn share(&self, shared: &Shared) -> bool {
        let json = serde_json::to_string(shared).unwrap_or_default();
        self.ask(|shell, name| shell.share(name, &json))
    }

    fn notify(&self, notice: Notice) {
        let (Some(poster), Ok(mut shown)) = (&self.poster, self.shown.lock()) else {
            return;
        };
        match notice {
            Notice::Post { id, title, text, opens } => {
                let (app, title, text) = (&*self.id, &*title, &*text);
                let replaces = shown.notices.get(&id).map_or(0, |(server, _)| *server);
                let opens_with = opens.as_deref();
                let wanted = notices::Notice {
                    app,
                    title,
                    text,
                    replaces,
                    urgent: false,
                    opens: opens_with,
                };
                match poster.post(wanted) {
                    Ok(server) => _ = shown.notices.insert(id, (server, opens)),
                    Err(error) => log::warn!("no notification: {error}"),
                }
                shown.last = shown.last.max(id);
            }
            Notice::Cancel { id } => {
                if let Some((server, _)) = shown.notices.remove(&id)
                    && let Err(error) = poster.take_away(server)
                {
                    log::info!("a notification is gone already: {error}");
                }
            }
        }
        if let Err(error) = bek_protocol::write(&Shown::path(&self.name), &*shown) {
            log::warn!("{error}");
        }
    }

    fn alarm(&self, request: &AlarmRequest) {
        self.ask(|shell, name| match request {
            AlarmRequest::Set { at_millis: 0, .. } => shell.set_alarm(name, ""),
            AlarmRequest::Set { at_millis, label, manner } => {
                shell.set_alarm(name, &alarm(*at_millis, label, manner))
            }
            AlarmRequest::Ring { label, manner } => shell.ring(name, &alarm(0, label, manner)),
            AlarmRequest::Dismiss => shell.dismiss(name),
            AlarmRequest::Try(tone) => shell.try_tone(tone),
        });
    }

    fn people(&self, app: &mut App) {
        let asks = app.take_phone_asks();
        if asks.is_empty() {
            return;
        }
        for ask in asks {
            match ask {
                PhoneAsk::SaveContact(contact) => {
                    let kept = crate::people::written(&contact);
                    self.ask(|shell, _| shell.keep_contact(&kept));
                }
                PhoneAsk::RemoveContact(number) => {
                    self.ask(|shell, _| shell.remove_contact(&number));
                }
                PhoneAsk::SetPicture { number, picture } => self.picture(&number, picture),
                // A computer calls nobody and has no messages.
                _ => {}
            }
        }
        self.tell_people(app);
        app.refresh();
    }

    fn picture(&self, number: &str, picture: Option<apphost::Picture>) {
        let kept = self.shell.as_ref().and_then(|shell| shell.contacts().ok()).unwrap_or_default();
        let contact = crate::people::read(&kept).into_iter().find(|it| it.number == number);
        if let Some(mut contact) = contact {
            contact.picture = picture;
            let kept = crate::people::written(&contact);
            self.ask(|shell, _| shell.keep_contact(&kept));
        }
    }
}

/// A notification pressed: the app opened by it, with what it says.
fn pressed(shown: &Mutex<Shown>, server: u32, token: String, post: &Post) {
    let Ok(shown) = shown.lock() else {
        return;
    };
    // Another program's is none of this one's.
    if let Some((_, opens)) = shown.notices.values().find(|(own, _)| *own == server) {
        if let Some(opens) = opens {
            post.put(Message::Argument(opens.clone()));
        }
        post.put(Message::Forward(token));
    }
}

fn alarm(at_millis: i64, label: &str, manner: &apphost::AlarmManner) -> String {
    let alarm = Alarm {
        at_millis,
        label: label.to_owned(),
        detail: manner.detail.clone(),
        tone: manner.tone.clone(),
        timer: manner.timer,
        snooze_minutes: manner.snooze_minutes,
    };
    serde_json::to_string(&alarm).unwrap_or_default()
}
