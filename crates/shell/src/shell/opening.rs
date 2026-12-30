//! What opens over the windows, where, and how it closes.

use std::rc::Rc;
use std::time::{Duration, Instant};

use bek_surface::{
    Button, Edges, Error, Hold, LayerPlace, Level as Above, Output, SurfaceId, What,
};
use page::Change;
use render::{Canvas, Color};

use super::{Opened, Shell};
use crate::ground;
use crate::order::{Menu as Of, Popup};
use crate::pages::centre::{self, Centre};
use crate::pages::launcher::{self, Launcher};
use crate::pages::leave::{self, Ask, Leave};
use crate::pages::level::{self, Level, Shown};
use crate::pages::menu::{self, Menu};
use crate::pages::panel::{self, Panel};
use crate::pages::power::{self, Power};
use crate::pages::quick::{self, Quick};
use crate::pages::ring::{self, Ring};
use crate::pages::share::{self, Share};
use crate::pages::spaces::{self, Spaces};
use crate::pages::switcher::{self, Switcher};
use crate::pages::toasts::{self, Toasts};
use crate::sheet::{Face, Sheet};
use crate::state::Shows;

/// How long a level shows after the last key.
const LEVEL_STAYS: Duration = Duration::from_millis(1500);
/// What is between the panel and what opens over it.
const GAP: i32 = 8;
/// What is behind a question, or in the middle of the screen.
const DIM: Color = Color::rgb(0).with_alpha(110);
const CLEAR: Color = Color::rgb(0).with_alpha(0);

/// The edges what opens over the panel is laid along.
const FOOT: Edges = Edges { top: false, right: false, bottom: true, left: false };
const FOOT_LEFT: Edges = Edges { left: true, ..FOOT };
const FOOT_RIGHT: Edges = Edges { right: true, ..FOOT };
const MIDDLE: Edges = Edges { bottom: false, ..FOOT };

/// Where something stands that has the keyboard while it does.
fn standing(name: &str, size: (u32, u32), edges: Edges) -> LayerPlace {
    LayerPlace {
        name: format!("bek-{name}"),
        level: Above::Over,
        edges,
        size,
        margin: [0, GAP, GAP, GAP],
        keyboard: Hold::Always,
        ..LayerPlace::default()
    }
}

impl Shell {
    pub(super) fn sheet<A: Face>(&mut self, app: A, place: &LayerPlace) -> Result<Sheet<A>, Error> {
        let state = Rc::new(self.state.clone());
        Sheet::open(&mut self.wayland, (app, place), (&state, self.look))
    }

    pub(super) fn panel(&mut self, output: &Output) -> Result<Sheet<Panel>, Error> {
        let place = LayerPlace {
            name: "bek-panel".to_owned(),
            edges: Edges::BOTTOM,
            size: (0, panel::HEIGHT),
            keeps: panel::HEIGHT as i32,
            output: Some(output.clone()),
            ..LayerPlace::default()
        };
        self.sheet(Panel::default(), &place)
    }

    /// What was opened by the same click closed; else it opened, in the place
    /// of what is.
    pub(super) fn toggle(&mut self, popup: Popup) {
        let same =
            self.on.opened.as_ref().is_some_and(|opened| opened.popup == Some(popup.clone()));
        self.close();
        if !same {
            self.open(popup);
        }
    }

    fn open(&mut self, popup: Popup) {
        let (at, wide) = (self.clicked as i32 - 40, i32::MAX);
        let kept = Some(popup.clone());
        match popup {
            Popup::Launcher => {
                crate::news::read_programs(self.state.language, &self.post);
                let place = standing("launcher", launcher::SIZE, FOOT);
                self.put(Launcher::default(), &place, (kept, CLEAR));
            }
            Popup::Quick => {
                let place = standing("quick", quick::SIZE, FOOT_RIGHT);
                self.put(Quick::default(), &place, (kept, CLEAR));
            }
            Popup::Centre => {
                let place = standing("centre", centre::SIZE, FOOT_RIGHT);
                self.put(Centre::default(), &place, (kept, CLEAR));
                self.seen();
            }
            Popup::Power => {
                let place = standing("power", power::SIZE, MIDDLE);
                self.put(Power::default(), &place, (kept, DIM));
            }
            Popup::Workspaces => {
                let place = standing("workspaces", spaces::SIZE, MIDDLE);
                self.put(Spaces::default(), &place, (kept, DIM));
            }
            Popup::Menu(of) => {
                let mut place = standing("menu", menu::SIZE, FOOT_LEFT);
                // Not past the end of the monitor it opens on.
                let last = self.panel_width().map_or(wide, |width| width - menu::SIZE.0 as i32);
                place.margin[3] = at.min(last - GAP).max(GAP);
                if let Of::Tray(item) = &of {
                    self.ask_menu(item.clone());
                }
                let menu = Menu { of: Some(of), ..Menu::default() };
                self.put(menu, &place, (kept, CLEAR));
            }
        }
    }

    fn panel_width(&self) -> Option<i32> {
        let (_, panel) = self.on.panels.first()?;
        Some(self.wayland.size(panel.id)?.0 as i32)
    }

    /// `app` over the windows, with what takes the clicks beside it under it.
    pub(super) fn put<A: Face>(
        &mut self,
        app: A,
        place: &LayerPlace,
        (popup, behind): (Option<Popup>, Color),
    ) {
        self.close();
        self.catch(behind);
        match self.sheet(app, place) {
            Ok(sheet) => self.on.opened = Some(Opened { popup, sheet: Box::new(sheet) }),
            Err(error) => {
                log::error!("nothing opens: {error}");
                self.close();
            }
        }
    }

    /// Each monitor covered by one pixel of `colour`, as large as it.
    fn catch(&mut self, colour: Color) {
        for output in self.wayland.outputs() {
            let place = LayerPlace {
                name: "bek-beside".to_owned(),
                level: Above::Over,
                edges: Edges::ALL,
                keeps: if colour == CLEAR { 0 } else { -1 },
                output: Some(output),
                ..LayerPlace::default()
            };
            match self.wayland.open_layer(&place) {
                Ok(id) => self.catchers.push(id),
                Err(error) => log::error!("clicks beside are not caught: {error}"),
            }
        }
        self.behind = colour;
    }

    pub(super) fn caught(&mut self, id: SurfaceId, what: &What) {
        match what {
            What::Changed => {
                let mut pixel = Canvas::new(1, 1);
                pixel.clear(self.behind);
                self.wayland.show(id, &pixel, &Change::whole(&pixel));
            }
            What::Press { .. } | What::TouchDown { .. } if self.on.leave.is_none() => self.close(),
            _ => {}
        }
    }

    pub(super) fn on_ground(&mut self, id: SurfaceId, what: &What) {
        match what {
            What::Changed => {
                let ground = self.grounds.iter_mut().find(|ground| ground.id == id);
                if let (Some(size), Some(ground)) = (self.wayland.pixels(id), ground)
                    && ground.is_unlike(size)
                {
                    ground::paint(self.state.preferences.wallpaper.as_ref(), size, &self.post);
                }
            }
            What::Press { button: Button::Right, at } => {
                self.clicked = at.0;
                self.toggle(Popup::Menu(Of::Ground));
            }
            _ => {}
        }
    }

    pub(super) fn close(&mut self) {
        if let Some(opened) = self.on.opened.take() {
            self.wayland.close(opened.sheet.id());
        }
        self.shot = None;
        for id in std::mem::take(&mut self.catchers) {
            self.wayland.close(id);
        }
        self.wayland.set_typing(None, false);
    }

    /// The windows gone through, the switcher opened for it.
    pub(super) fn switch(&mut self, back: bool) {
        let opened = self.on.opened.as_mut().map(|opened| opened.sheet.as_any());
        if let Some(sheet) = opened.and_then(|it| it.downcast_mut::<Sheet<Switcher>>()) {
            return sheet.page.change(|switcher| switcher.step(back));
        }
        if self.state.windows.is_empty() {
            return;
        }
        let place = standing("switcher", switcher::SIZE, MIDDLE);
        self.put(Switcher::default(), &place, (None, CLEAR));
        let opened = self.on.opened.as_mut().map(|opened| opened.sheet.as_any());
        if let Some(sheet) = opened.and_then(|it| it.downcast_mut::<Sheet<Switcher>>()) {
            sheet.page.change(|switcher| switcher.step(back));
        }
    }

    /// The tray program's menu that is open given its lines.
    pub(super) fn fill_menu(&mut self, choices: Vec<bek_services::tray::Choice>) {
        let opened = self.on.opened.as_mut().map(|opened| opened.sheet.as_any());
        if let Some(sheet) = opened.and_then(|it| it.downcast_mut::<Sheet<Menu>>()) {
            sheet.page.change(|menu| menu.choices = choices);
        }
    }

    pub(super) fn show_level(&mut self, shown: Shown) {
        let until = Instant::now() + LEVEL_STAYS;
        if let Some((sheet, stays)) = &mut self.on.level {
            sheet.page.change(|level| level.shown = shown);
            *stays = until;
            return;
        }
        let mut place = standing("level", level::SIZE, FOOT);
        (place.keyboard, place.margin[2]) = (Hold::Never, 64);
        let level = Level { shown, ..Level::default() };
        match self.sheet(level, &place) {
            Ok(sheet) => self.on.level = Some((sheet.taking("nothing"), until)),
            Err(error) => log::error!("no level shows: {error}"),
        }
    }

    /// What has shown for as long as it shows let go.
    pub(super) fn let_go(&mut self) {
        let now = Instant::now();
        if let Some((sheet, _)) = self.on.level.take_if(|(_, until)| *until <= now) {
            self.wayland.close(sheet.id);
        }
        self.untold |= self.state.let_begun_go(now);
        let mut late = Vec::new();
        for kept in &mut self.state.notices {
            if matches!(kept.shows, Shows::Until(until) if until <= now) {
                kept.shows = Shows::No;
                self.untold = true;
                late.extend(kept.notice.passing.then_some(kept.notice.id));
            }
        }
        for id in late {
            self.put_away(id, bek_services::notifying::Gone::Late);
        }
    }

    /// The notifications over the windows shown, or their surface closed.
    pub(super) fn pile(&mut self) {
        let any = self.state.notices.iter().any(|kept| kept.shows != Shows::No);
        if !any {
            if let Some(sheet) = self.on.toasts.take() {
                self.wayland.close(sheet.id);
            }
            return;
        }
        if self.on.toasts.is_some() {
            return;
        }
        let at_foot = self.state.preferences.corner == bek_protocol::Corner::BottomRight;
        let place = LayerPlace {
            name: "bek-notifications".to_owned(),
            level: Above::Over,
            edges: Edges { left: false, ..Edges::ALL },
            size: (toasts::WIDTH, 0),
            ..LayerPlace::default()
        };
        let toasts = Toasts { at_foot, ..Toasts::default() };
        match self.sheet(toasts, &place) {
            Ok(sheet) => self.on.toasts = Some(sheet.taking("pile")),
            Err(error) => log::error!("no notification shows: {error}"),
        }
    }

    pub(super) fn show_ring(&mut self) {
        let ringing = self.shelf.alarms.lock().ok().and_then(|it| it.ringing().cloned());
        if let Some(sheet) = self.on.ring.take() {
            self.wayland.close(sheet.id);
        }
        let Some(ringing) = ringing else {
            return;
        };
        let app = self.state.program_of(&bek_protocol::bus::app_id(&ringing.app)).title;
        let place = standing("alarm", ring::SIZE, MIDDLE);
        let ring = Ring { app, alarm: Some(ringing.alarm), ..Ring::default() };
        match self.sheet(ring, &place) {
            Ok(sheet) => self.on.ring = Some(sheet),
            Err(error) => log::error!("the alarm does not show: {error}"),
        }
    }

    /// Something asked of the person, over all else.
    pub(super) fn ask(&mut self, ask: Ask) {
        self.close_ask();
        self.catch(DIM);
        let place = standing("asks", leave::SIZE, MIDDLE);
        match self.sheet(Leave { ask, ..Leave::default() }, &place) {
            Ok(sheet) => self.on.leave = Some(sheet),
            Err(error) => {
                log::error!("nothing can be asked: {error}");
                self.close_ask();
            }
        }
    }

    pub(super) fn close_ask(&mut self) {
        if let Some(sheet) = self.on.leave.take() {
            self.wayland.close(sheet.id);
        }
        self.close();
    }

    pub(super) fn show_share(&mut self, takers: Vec<(String, String, String)>) {
        let shared = self.shared.1.clone();
        let place = standing("share", share::SIZE, MIDDLE);
        self.put(Share { shared, takers, ..Share::default() }, &place, (None, DIM));
    }
}
