//! Power: the battery, how fast the computer goes, when it locks and sleeps.

use bek_sdk::ui::{ListTile, Node, section};
use bek_surface::words::{t, t_with};

use super::{ask, chosen, group, switched};
use crate::asked::{Asked, Preference};
use crate::settings::{Msg, Settings};

const MINUTES: [u32; 6] = [1, 5, 10, 15, 30, 0];
const SLEEPS: [u32; 5] = [15, 30, 60, 120, 0];

fn minutes<const N: usize>(all: [u32; N]) -> [(u32, String); N] {
    all.map(|minutes| match minutes {
        0 => (0, t("never")),
        _ => (minutes, t_with("minutes", &[("count", minutes.into())])),
    })
}

impl Settings {
    pub fn power(&self) -> Vec<Node<Msg>> {
        let State { preferences, battery, profile, .. } = &self.state;
        let mut page = Vec::new();
        if let Some(battery) = battery {
            let about = if battery.charging { t("charging") } else { t("on-battery") };
            let tile = ListTile::new(t("battery")).subtitle(about);
            page.push(section([tile.value(format!("{}%", battery.percent)).into()]));
        }
        let mut cards = Vec::new();
        if let Some(profile) = profile {
            let all = ["power-saver", "balanced", "performance"].map(|name| (name, t(name)));
            let now = all.iter().map(|(name, _)| *name).find(|name| name == profile);
            cards.push(chosen(t("mode"), &all, now.unwrap_or_default(), |name| {
                ask(Asked::Profile(name.to_owned()))
            }));
        }
        let prefer = |preference: Preference| ask(Asked::Prefer(preference));
        cards.push(chosen(
            t("lock-after"),
            &minutes(MINUTES),
            preferences.lock.after_minutes,
            |to| prefer(Preference::LockAfter(to)),
        ));
        cards.push(chosen(
            t("sleep-after"),
            &minutes(SLEEPS),
            preferences.sleep_after_minutes,
            |to| prefer(Preference::SleepAfter(to)),
        ));
        page.push(Node::new("x-card").children(cards));
        let before = switched(
            t("lock-before-sleep"),
            t("lock-before-sleep-about"),
            preferences.lock.before_sleep,
            |on| Asked::Prefer(Preference::LockBeforeSleep(on)),
        );
        page.extend(group(t("lock"), vec![before]));
        page
    }
}

use crate::settings::State;
