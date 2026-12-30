//! The desktop as it is: what every page of the shell is made from.

use std::rc::Rc;
use std::time::Instant;

use bek_protocol::{Panel, Preferences};
use bek_services::bluetooth::Bluetooth;
use bek_services::load::Load;
use bek_services::network::Networks;
use bek_services::notifying::Notice;
use bek_services::players::Playing;
use bek_services::power::Battery;
use bek_services::programs::{Program, of_window};
use bek_services::sound::Sound;
use bek_services::tray::Item;
use bek_surface::words::{t, t_with};
use bek_surface::{Toplevel, Workspace, WorkspaceId};
use jiff::civil::{Date, DateTime};

use crate::clips::KeptClip;

/// A notification kept until the person sees to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub notice: Notice,
    /// Its picture's name among the shell's, when it has one.
    pub picture: Option<String>,
    pub came: DateTime,
    /// Shown over the windows until then; none, while it is only kept. One
    /// that stays until it is seen to has no end.
    pub shows: Shows,
}

/// Whether a notification is over the windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    No,
    Until(Instant),
    Always,
}

/// Something in the tray, and its picture's name among the shell's.
#[derive(Clone, Debug, PartialEq)]
pub struct InTray {
    pub item: Item,
    pub icon: String,
}

/// A program begun, whose window is not there yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beginning {
    pub id: String,
    /// Until when it is waited for: it may have no window at all.
    pub until: Instant,
}

/// The state of the desktop.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub now: DateTime,
    pub preferences: Preferences,
    pub language: &'static str,
    pub programs: Rc<Vec<Program>>,
    /// The windows open, the one used last first.
    pub windows: Vec<Toplevel>,
    pub beginning: Vec<Beginning>,
    pub workspaces: Vec<Workspace>,
    /// The keyboard's layouts as they are called, and which of them types.
    pub layouts: Vec<String>,
    pub layout: usize,
    pub battery: Option<Battery>,
    pub profile: Option<String>,
    /// How busy the computer is; none where the panel does not say it.
    pub load: Option<Load>,
    /// The screen's brightness, in percent.
    pub light: Option<u32>,
    pub sound: Sound,
    pub networks: Networks,
    /// The network whose password was last not right.
    pub refused: Option<String>,
    pub bluetooth: Bluetooth,
    pub playing: Option<Playing>,
    pub tray: Vec<InTray>,
    /// The newest first.
    pub notices: Vec<Kept>,
    /// What was copied, the last first.
    pub clips: Vec<KeptClip>,
    /// Quiet until then, as an app asked; 0 for no.
    pub hushed_until: i64,
}

/// A program on the panel: kept there, or open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnPanel {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub windows: Vec<Toplevel>,
    /// Begun, its window not there yet.
    pub begins: bool,
}

impl OnPanel {
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.windows.iter().any(|window| window.active)
    }
}

impl State {
    /// The program's title and its icon, of a window that says it is `app`'s.
    #[must_use]
    pub fn program_of(&self, app: &str) -> OnPanel {
        let id = app.to_owned();
        match of_window(&self.programs, app) {
            Some(program) => OnPanel {
                id: program.id.clone(),
                title: program.title.clone(),
                icon: program.icon.clone(),
                ..OnPanel::default()
            },
            None => OnPanel { title: id.clone(), icon: id.clone(), id, ..OnPanel::default() },
        }
    }

    #[must_use]
    pub fn begins(&self, id: &str) -> bool {
        self.beginning.iter().any(|it| it.id == id)
    }

    /// The program `id` is begun, and its window waited for `until` then. One
    /// that has a window shows by that.
    pub fn begin(&mut self, id: &str, until: Instant) {
        let known = self.programs.iter().any(|program| program.id == id);
        if known && !self.begins(id) && !self.has_window(id) {
            self.beginning.push(Beginning { id: id.to_owned(), until });
        }
    }

    fn has_window(&self, id: &str) -> bool {
        self.windows.iter().any(|window| self.program_of(&window.app).id == id)
    }

    /// The programs whose window came, or was waited for long enough, are no
    /// more on their way: whether there were any.
    pub fn let_begun_go(&mut self, now: Instant) -> bool {
        let waited = std::mem::take(&mut self.beginning);
        let count = waited.len();
        let still = |it: &Beginning| it.until > now && !self.has_window(&it.id);
        self.beginning = waited.into_iter().filter(still).collect();
        self.beginning.len() != count
    }

    /// Whether the programs have a dock of their own, and the panel is along
    /// the top.
    #[must_use]
    pub fn has_dock(&self) -> bool {
        self.preferences.dock().panel == Panel::Dock
    }

    /// Whether the panel says how busy the computer is: only the one along the
    /// top has room for it.
    #[must_use]
    pub fn has_meters(&self) -> bool {
        self.has_dock() && self.preferences.meters
    }

    /// The class of a page that opens in a corner of the screen: which.
    #[must_use]
    pub fn corner(&self) -> &'static str {
        if self.has_dock() { "corner top" } else { "corner" }
    }

    /// Whether the window is on a workspace that shows, minimized or not.
    fn is_here(&self, window: &Toplevel) -> bool {
        let on =
            |id: &WorkspaceId| self.workspaces.iter().any(|space| space.active && space.id == *id);
        window.workspaces.is_empty() || window.everywhere || window.workspaces.iter().any(on)
    }

    /// The windows at hand, the one used last first: all, or those of the
    /// workspace that shows, as the person has it.
    #[must_use]
    pub fn at_choice(&self) -> Vec<&Toplevel> {
        let here = self.preferences.dock().here;
        self.windows.iter().filter(|window| !here || self.is_here(window)).collect()
    }

    /// The programs on the panel: those kept there in the person's order,
    /// then those open, in the order they were opened, and those on their
    /// way.
    #[must_use]
    pub fn on_panel(&self) -> Vec<OnPanel> {
        let kept = self.preferences.pinned.iter();
        let kept = kept.filter(|id| self.programs.iter().any(|program| program.id == **id));
        let mut all: Vec<OnPanel> = kept.map(|id| self.program_of(id)).collect();
        let mut windows = self.at_choice();
        windows.sort_by(|one, other| one.id.cmp(&other.id));
        for window in windows {
            let of = self.program_of(&window.app);
            let at = all.iter().position(|it| it.id == of.id).unwrap_or_else(|| {
                all.push(of);
                all.len() - 1
            });
            all[at].windows.push(window.clone());
        }
        for begun in &self.beginning {
            let at = all.iter().position(|it| it.id == begun.id).unwrap_or_else(|| {
                all.push(self.program_of(&begun.id));
                all.len() - 1
            });
            all[at].begins = true;
        }
        all
    }

    /// The window the person is at: the one in front, or was last.
    #[must_use]
    pub fn at_hand(&self) -> Option<&Toplevel> {
        self.windows.iter().find(|window| !window.minimized)
    }

    /// The windows seen now: not put away, and on a workspace that shows.
    #[must_use]
    pub fn seen(&self) -> Vec<&Toplevel> {
        let seen = |window: &&Toplevel| !window.minimized && self.is_here(window);
        self.windows.iter().filter(seen).collect()
    }

    #[must_use]
    pub fn is_quiet(&self) -> bool {
        self.preferences.quiet || self.hushed_until > 0
    }

    /// The time as the panel says it.
    #[must_use]
    pub fn clock(&self) -> String {
        let (hour, minute, second) = (self.now.hour(), self.now.minute(), self.now.second());
        if self.preferences.clock_seconds {
            format!("{hour:02}:{minute:02}:{second:02}")
        } else {
            format!("{hour:02}:{minute:02}")
        }
    }
}

/// A day as the language says it: `Seshanba, 29-dekabr`.
#[must_use]
pub fn long_day(date: Date) -> String {
    let weekday = t(&format!("weekday-{}", date.weekday().to_monday_one_offset()));
    let month = t(&format!("month-of-{}", date.month()));
    let day = [("day", date.day().into()), ("month", month.into()), ("weekday", weekday.into())];
    t_with("long-day", &day)
}

/// A month's name and its year.
#[must_use]
pub fn month_name(date: Date) -> String {
    format!("{} {}", t(&format!("month-{}", date.month())), date.year())
}

/// When something came, as short as it can be said.
#[must_use]
pub fn when(came: DateTime, now: DateTime) -> String {
    let clock = format!("{:02}:{:02}", came.hour(), came.minute());
    if came.date() == now.date() {
        clock
    } else {
        format!("{:02}.{:02} {clock}", came.day(), came.month())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: &str, app: &str, active: bool) -> Toplevel {
        Toplevel { id: id.into(), app: app.into(), active, ..Toplevel::default() }
    }

    fn program(id: &str) -> Program {
        Program { id: id.into(), title: id.to_uppercase(), ..Program::default() }
    }

    #[test]
    fn the_panel_has_the_kept_programs_first_and_a_program_once() {
        let preferences = Preferences {
            pinned: vec!["files".into(), "gone".into(), "notes".into()],
            ..Preferences::default()
        };
        let state = State {
            programs: Rc::new(["files", "notes", "code"].map(program).to_vec()),
            preferences,
            windows: vec![
                window("3", "code", true),
                window("1", "code", false),
                window("2", "notes", false),
            ],
            ..State::default()
        };
        let panel = state.on_panel();
        let told: Vec<_> = panel.iter().map(|it| (&*it.id, it.windows.len())).collect();
        assert_eq!(told, [("files", 0), ("notes", 1), ("code", 2)]);
        assert!(panel[2].is_active() && !panel[1].is_active());
    }

    #[test]
    fn a_program_begun_is_on_the_panel_until_its_window_is_and_begun_once() {
        let now = Instant::now();
        let later = now + std::time::Duration::from_secs(9);
        let programs = Rc::new(["firefox_firefox", "notes"].map(program).to_vec());
        let mut state = State { programs, ..State::default() };
        for id in ["firefox_firefox", "firefox_firefox", "no-program"] {
            state.begin(id, later);
        }
        assert!(state.begins("firefox_firefox") && state.beginning.len() == 1);
        let panel = state.on_panel();
        assert!(panel.len() == 1 && panel[0].begins && panel[0].windows.is_empty());
        state.windows = vec![window("1", "firefox", true)];
        assert!(state.let_begun_go(now) && !state.on_panel()[0].begins);
        state.begin("firefox_firefox", later);
        assert!(!state.begins("firefox_firefox"), "it has a window");
        state.begin("notes", later);
        assert!(!state.let_begun_go(now) && state.let_begun_go(later), "waited for long enough");
    }

    #[test]
    fn a_window_put_away_is_neither_seen_nor_at_hand() {
        let away = Toplevel { minimized: true, ..window("1", "code", false) };
        let state = State { windows: vec![away, window("2", "notes", false)], ..State::default() };
        assert_eq!(state.at_hand().map(|it| &*it.id), Some("2"));
        assert_eq!(state.seen().len(), 1);
    }

    #[test]
    fn a_window_of_no_known_program_is_called_as_it_says() {
        let state = State { windows: vec![window("1", "xterm", true)], ..State::default() };
        assert_eq!(state.on_panel()[0].title, "xterm");
    }

    #[test]
    fn a_time_of_another_day_says_the_day() {
        let at = |day: i8, hour: i8| Date::constant(2026, 12, day).at(hour, 5, 0, 0);
        assert_eq!(when(at(29, 9), at(29, 20)), "09:05");
        assert_eq!(when(at(28, 9), at(29, 20)), "28.12 09:05");
    }
}
