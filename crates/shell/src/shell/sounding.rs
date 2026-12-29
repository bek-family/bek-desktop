//! What the shell rings: the apps' alarms at their time, and the tones they
//! and the notifications come with.

use std::ffi::OsString;
use std::time::{Duration, Instant};

use bek_protocol::bus::{APP_PATH, Alarm, AppProxy, Said, app_id};
use bek_services::notifying::{Notice, Weight};
use bek_services::programs;
use bek_services::tones::{self, Kind};

use super::Shell;
use crate::alarms::{Came, now};
use crate::bus;

/// How many times over a tone is played: longer than an alarm rings.
const OVER: u32 = 1000;
const MINUTE: i64 = 60_000;

impl Shell {
    /// What the time brought to the apps done.
    pub(super) fn ring_due(&mut self) {
        if self.state.hushed_until > 0 && self.state.hushed_until <= now() {
            (self.state.hushed_until, self.untold) = (0, true);
        }
        let Ok(came) = self.shelf.alarms.lock().map(|mut alarms| {
            let came = if alarms.next().is_some_and(|at| at <= now()) {
                alarms.step(now())
            } else {
                Vec::new()
            };
            if !came.is_empty() {
                alarms.keep();
            }
            came
        }) else {
            return;
        };
        if came.is_empty() {
            return;
        }
        for came in came {
            match came {
                Came::Rings => self.sound_alarm(),
                Came::Missed(missed) => self.missed(&missed.app, &missed.alarm),
                Came::Wake(app) => run_app(&app, vec!["--wake".into()], None),
            }
        }
        if self.shelf.alarms.lock().is_ok_and(|alarms| alarms.ringing().is_none()) {
            self.tone = None;
        }
        self.show_ring();
        self.say_alarms();
    }

    pub(super) fn say_alarms(&self) {
        if let Some(session) = &self.services.session {
            bus::say(session, Said::Alarms);
        }
    }

    pub(super) fn next_ring(&self) -> Option<Instant> {
        let next = self.shelf.alarms.lock().ok().and_then(|alarms| alarms.next());
        let hush = Some(self.state.hushed_until).filter(|at| *at > 0);
        let at = next.into_iter().chain(hush).min()?;
        let left = u64::try_from(at - now()).unwrap_or(0);
        Some(Instant::now() + Duration::from_millis(left))
    }

    fn sound_alarm(&mut self) {
        let ringing = self.shelf.alarms.lock().ok().and_then(|it| it.ringing().cloned());
        let tone = ringing.and_then(|ringing| tones::named(Kind::Alarm, &ringing.alarm.tone));
        self.tone = tone.and_then(|tone| play(&tone.samples(), OVER));
    }

    /// A tone played once, for the person to hear it.
    pub(super) fn try_tone(&mut self, name: &str) {
        let tone = tones::named(Kind::Alarm, name);
        self.tone = tone.and_then(|tone| play(&tone.samples(), 1));
    }

    /// The tone a notification comes with, but over an alarm.
    pub(super) fn chime(&mut self, notice: &Notice) {
        let rings = self.shelf.alarms.lock().is_ok_and(|alarms| alarms.ringing().is_some());
        if notice.silent || notice.weight == Weight::Low || self.state.is_quiet() || rings {
            return;
        }
        let tone = tones::named(Kind::Notification, "");
        self.tone = tone.and_then(|tone| play(&tone.samples(), 1));
    }

    pub(super) fn shutter(&mut self) {
        self.tone = play(&tones::shutter(), 1);
    }

    pub(super) fn ring_now(&mut self, app: &str, alarm: Alarm) {
        if let Ok(mut alarms) = self.shelf.alarms.lock() {
            alarms.ring(app, alarm, now());
        }
        self.sound_alarm();
        self.show_ring();
    }

    pub(super) fn dismiss(&mut self, app: &str) {
        let had = self.shelf.alarms.lock().is_ok_and(|mut alarms| {
            let had = alarms.dismiss(app);
            alarms.keep();
            had
        });
        if had {
            self.tone = None;
            self.show_ring();
            self.say_alarms();
        }
    }

    /// What rings answered: its app is told, if it runs; for one that does
    /// not, the shell does what it can by itself.
    pub(super) fn answer_ring(&mut self, answer: &str) {
        let Ok(mut alarms) = self.shelf.alarms.lock() else {
            return;
        };
        let Some(ringing) = alarms.ringing().cloned() else {
            return;
        };
        alarms.dismiss(&ringing.app);
        let told = self.tell_app(&ringing.app, answer);
        match answer {
            "again" => alarms.put_off(&ringing, now()),
            "minute-more" if !told => {
                let alarm = Alarm { at_millis: now() + MINUTE, ..ringing.alarm };
                alarms.set(&ringing.app, Some(alarm));
            }
            _ => {}
        }
        alarms.keep();
        drop(alarms);
        self.tone = None;
        self.show_ring();
        self.say_alarms();
    }

    fn tell_app(&self, app: &str, answer: &str) -> bool {
        let Some(session) = &self.services.session else {
            return false;
        };
        let runs = is_running(session, &app_id(app));
        let proxy = || AppProxy::builder(session).destination(app_id(app))?.path(APP_PATH)?.build();
        runs && proxy().and_then(|app| app.alarm_answered(answer)).is_ok()
    }

    /// An alarm nobody answered, told of as a notification.
    fn missed(&mut self, app: &str, alarm: &Alarm) {
        let label = if alarm.label.is_empty() { &alarm.detail } else { &alarm.label };
        let title = bek_surface::words::t("missed-alarm");
        self.say(&app_id(app), title, label.clone(), None);
    }
}

fn play(samples: &[i16], times: u32) -> Option<tones::Sounding> {
    tones::play(samples, times).map_err(|error| log::warn!("nothing sounds: {error}")).ok()
}

/// Whether a program has the name `id` on the bus.
pub(super) fn is_running(session: &zbus::blocking::Connection, id: &str) -> bool {
    let Ok(name) = zbus::names::BusName::try_from(id) else {
        return false;
    };
    let bus = zbus::blocking::fdo::DBusProxy::new(session);
    bus.is_ok_and(|bus| bus.name_has_owner(name).unwrap_or(false))
}

/// The Bek app `name` run, with `rest` after its name.
pub(super) fn run_app(name: &str, rest: Vec<OsString>, token: Option<&str>) {
    let words: Vec<OsString> = ["bek-run".into(), name.into()].into_iter().chain(rest).collect();
    if let Err(error) = programs::run(&app_id(name), &words, token) {
        log::error!("{name} does not open: {error}");
    }
}
