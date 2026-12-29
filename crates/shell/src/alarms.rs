//! The apps' alarms and wakes, rung and given whether their app is open or
//! not, and kept on the disk between sessions: one alarm an app, as a phone's
//! clock has it, and one moment each asked to be woken at. All by the
//! computer's own clock, in milliseconds since 1970.

use std::collections::BTreeMap;
use std::path::PathBuf;

use bek_protocol::bus::Alarm;
use bek_protocol::folders;
use serde::{Deserialize, Serialize};

const MINUTE: i64 = 60_000;
/// How long an alarm rings before it is missed.
const RINGS_FOR: i64 = 10 * MINUTE;

/// What an app asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Asked {
    alarm: Option<Alarm>,
    /// The alarm that was put off, and when it rings again.
    snoozed: Option<(Alarm, i64)>,
    /// 0 for never.
    wake_at: i64,
}

/// An alarm ringing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ringing {
    pub app: String,
    pub alarm: Alarm,
    since: i64,
}

/// What the time brought.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Came {
    Rings,
    /// It rang its time, and nobody answered.
    Missed(Ringing),
    Wake(String),
}

/// The alarms and wakes there are.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Alarms {
    apps: BTreeMap<String, Asked>,
    #[serde(skip)]
    ringing: Option<Ringing>,
}

impl Alarms {
    fn path() -> PathBuf {
        folders::config().join("alarms.json")
    }

    #[must_use]
    pub fn read() -> Self {
        bek_protocol::read(&Self::path())
    }

    pub fn keep(&self) {
        if let Err(error) = bek_protocol::write(&Self::path(), self) {
            log::error!("the alarms are not kept: {error}");
        }
    }

    /// The app's alarm set in the place of the one before; none takes it
    /// away.
    pub fn set(&mut self, app: &str, alarm: Option<Alarm>) {
        self.apps.entry(app.to_owned()).or_default().alarm = alarm.filter(|it| it.at_millis > 0);
        self.tidy();
    }

    pub fn wake_at(&mut self, app: &str, at_millis: i64) {
        self.apps.entry(app.to_owned()).or_default().wake_at = at_millis.max(0);
        self.tidy();
    }

    fn tidy(&mut self) {
        self.apps.retain(|_, asked| *asked != Asked::default());
    }

    /// The app's alarm rung now, in the place of the one that rings.
    pub fn ring(&mut self, app: &str, alarm: Alarm, now: i64) {
        self.ringing = Some(Ringing { app: app.to_owned(), alarm, since: now });
    }

    #[must_use]
    pub fn ringing(&self) -> Option<&Ringing> {
        self.ringing.as_ref()
    }

    /// The app's alarm over, ringing or put off; whether it had one.
    pub fn dismiss(&mut self, app: &str) -> bool {
        let rang = self.ringing.take_if(|ringing| ringing.app == app).is_some();
        let snoozed = self.apps.get_mut(app).and_then(|asked| asked.snoozed.take());
        self.tidy();
        rang || snoozed.is_some()
    }

    /// An alarm that rang put off for as long as its app asked.
    pub fn put_off(&mut self, rang: &Ringing, now: i64) {
        let at = now + i64::from(rang.alarm.snooze_minutes.clamp(1, 60)) * MINUTE;
        self.ringing.take_if(|ringing| ringing.app == rang.app);
        self.apps.entry(rang.app.clone()).or_default().snoozed = Some((rang.alarm.clone(), at));
    }

    /// What the time brought by `now`.
    pub fn step(&mut self, now: i64) -> Vec<Came> {
        let mut came = Vec::new();
        if let Some(missed) = self.ringing.take_if(|ringing| now - ringing.since >= RINGS_FOR) {
            came.push(Came::Missed(missed));
        }
        let mut rings = Vec::new();
        for (app, asked) in &mut self.apps {
            if let Some((alarm, at)) = asked.snoozed.take_if(|(_, at)| *at <= now) {
                rings.push((at, app.clone(), alarm));
            }
            if let Some(alarm) = asked.alarm.take_if(|alarm| alarm.at_millis <= now) {
                rings.push((alarm.at_millis, app.clone(), alarm));
            }
            if asked.wake_at != 0 && asked.wake_at <= now {
                asked.wake_at = 0;
                came.push(Came::Wake(app.clone()));
            }
        }
        self.tidy();
        rings.sort_by_key(|(at, _, _)| *at);
        for (at, app, alarm) in rings {
            // One that came while the computer was off or asleep is missed,
            // once it is longer ago than it would have rung.
            let ringing = Ringing { app, alarm, since: now };
            if now - at >= RINGS_FOR {
                came.push(Came::Missed(ringing));
            } else {
                self.ringing = Some(ringing);
                came.push(Came::Rings);
            }
        }
        came
    }

    /// When the time next brings something.
    #[must_use]
    pub fn next(&self) -> Option<i64> {
        let of = |asked: &Asked| {
            let alarm = asked.alarm.as_ref().map(|alarm| alarm.at_millis);
            let wake = Some(asked.wake_at).filter(|at| *at > 0);
            [alarm, asked.snoozed.as_ref().map(|(_, at)| *at), wake]
        };
        let ends = self.ringing.as_ref().map(|ringing| ringing.since + RINGS_FOR);
        self.apps.values().flat_map(of).flatten().chain(ends).min()
    }

    /// When the app's alarm rings, and when its snoozed one does; 0 for
    /// never.
    #[must_use]
    pub fn of(&self, app: &str) -> (i64, i64) {
        let Some(asked) = self.apps.get(app) else {
            return (0, 0);
        };
        let next = asked.alarm.as_ref().map_or(0, |alarm| alarm.at_millis);
        (next, asked.snoozed.as_ref().map_or(0, |(_, at)| *at))
    }
}

/// Now, in milliseconds since 1970.
#[must_use]
pub fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alarm(at_millis: i64) -> Alarm {
        let (label, detail, tone) = ("Tur".to_owned(), String::new(), String::new());
        Alarm { at_millis, label, detail, tone, timer: false, snooze_minutes: 5 }
    }

    #[test]
    fn an_alarm_rings_at_its_time_and_again_after_its_snooze() {
        let mut alarms = Alarms::default();
        alarms.set("clock", Some(alarm(1000)));
        assert_eq!((alarms.step(999), alarms.next()), (vec![], Some(1000)));
        assert_eq!(alarms.step(1000), [Came::Rings]);
        let rang = alarms.ringing().cloned().unwrap();
        alarms.put_off(&rang, 2000);
        assert_eq!(alarms.of("clock"), (0, 2000 + 5 * MINUTE));
        assert_eq!(alarms.step(2000 + 5 * MINUTE), [Came::Rings]);
        assert!(alarms.dismiss("clock"));
        assert_eq!((alarms.ringing(), alarms.next()), (None, None));
    }

    #[test]
    fn an_alarm_nobody_answers_or_that_came_while_the_computer_slept_is_missed() {
        let mut alarms = Alarms::default();
        alarms.set("clock", Some(alarm(1000)));
        alarms.step(1000);
        assert!(matches!(alarms.step(1000 + RINGS_FOR)[..], [Came::Missed(_)]));
        alarms.set("clock", Some(alarm(1000)));
        assert!(matches!(alarms.step(1000 + 2 * RINGS_FOR)[..], [Came::Missed(_)]));
        assert_eq!(alarms.ringing(), None);
    }

    #[test]
    fn an_app_is_woken_once_at_the_moment_it_asked_for() {
        let mut alarms = Alarms::default();
        alarms.wake_at("calendar", 500);
        let kept: Alarms = serde_json::from_str(&serde_json::to_string(&alarms).unwrap()).unwrap();
        alarms = kept;
        assert_eq!(alarms.step(600), [Came::Wake("calendar".to_owned())]);
        assert_eq!(alarms.step(601), []);
    }
}
