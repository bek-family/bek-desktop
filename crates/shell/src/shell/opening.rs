//! What opens over the windows, where, and how it closes.

use std::rc::Rc;
use std::time::{Duration, Instant};

use bek_surface::{
    Button, Edges, Error, Hold, LayerPlace, Level as Above, Output, SurfaceId, What,
};
use page::Change;
use render::{Canvas, Color};

use super::{Clicked, Opened, Shell};
use crate::ground;
use crate::order::{Menu as Of, Popup};
use crate::pages::centre::{self, Centre};
use crate::pages::clips::{self, Past};
use crate::pages::dock;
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
/// Those what opens under a panel along the top is laid along.
const TOP: Edges = Edges { top: true, ..MIDDLE };
const TOP_LEFT: Edges = Edges { left: true, ..TOP };
const TOP_RIGHT: Edges = Edges { right: true, ..TOP };
/// What is left around a card on its own surface (`x-popup` in the CSS).
const AROUND: i32 = 8;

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
        let top = self.state.has_dock();
        let (edges, height) = if top {
            (Edges { left: true, right: true, ..TOP }, panel::TOP_HEIGHT)
        } else {
            (Edges::BOTTOM, panel::HEIGHT)
        };
        let place = LayerPlace {
            name: "bek-panel".to_owned(),
            edges,
            size: (0, height),
            keeps: height as i32,
            output: Some(output.clone()),
            ..LayerPlace::default()
        };
        let panel = Panel { top, output: output.name.clone(), ..Panel::default() };
        let sheet = self.sheet(panel, &place)?;
        Ok(if top { sheet.blurring("panel", 0) } else { sheet })
    }

    /// How far from the screen's foot what opens over the dock is: a dock
    /// that hides leaves no room for itself.
    fn over_dock(&self) -> i32 {
        let own = self.state.preferences.dock();
        match (self.state.has_dock(), own.hides) {
            (false, _) => GAP,
            (true, true) => dock::height(own.icon) as i32,
            (true, false) => 0,
        }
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
        let kept = Some(popup.clone());
        match popup {
            Popup::Launcher | Popup::Run => {
                crate::news::read_programs(self.state.language, &self.post);
                let mut place = standing("launcher", launcher::SIZE, FOOT);
                place.margin[2] = self.over_dock();
                let runs = popup == Popup::Run;
                let launcher = if runs { Launcher::for_command() } else { Launcher::default() };
                self.put(launcher, &place, (kept, CLEAR));
            }
            Popup::Quick => {
                let edges = if self.state.has_dock() { TOP_RIGHT } else { FOOT_RIGHT };
                let place = standing("quick", quick::SIZE, edges);
                self.put(Quick::default(), &place, (kept, CLEAR));
            }
            Popup::Centre => {
                let edges = if self.state.has_dock() { TOP } else { FOOT_RIGHT };
                let place = standing("centre", centre::SIZE, edges);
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
            Popup::Clips => {
                let place = standing("clipboard", clips::SIZE, MIDDLE);
                self.put(Past::default(), &place, (kept, CLEAR));
            }
            Popup::Menu(of) => self.open_menu(of, kept),
        }
    }

    /// A window's menu in the middle of the screen, any other where the
    /// person clicked.
    fn open_menu(&mut self, of: Of, kept: Option<Popup>) {
        let mut place = standing("menu", menu::SIZE, FOOT_LEFT);
        place.output.clone_from(&self.clicked.output);
        // Not past the end of the monitor it opens on.
        let size = self.clicked.output.as_ref().map_or((i32::MAX, i32::MAX), |output| output.size);
        let (x, last) = (self.clicked.at.0 as i32, size.0 - menu::SIZE.0 as i32 - GAP);
        place.margin[3] = (x - 40).min(last).max(GAP);
        let hangs = match &of {
            Of::Window(_) => {
                place = standing("menu", menu::SIZE, MIDDLE);
                false
            }
            Of::Program(_) => {
                place.margin[2] = self.over_dock();
                false
            }
            Of::Tray(item) => {
                self.ask_menu(item.clone());
                self.state.has_dock()
            }
            Of::Ground => {
                place.margin[3] = (x - AROUND).min(last).max(0);
                self.at_pointer(&mut place, size.1)
            }
        };
        if hangs {
            place.edges = TOP_LEFT;
        }
        self.put(Menu { of: Some(of), hangs, ..Menu::default() }, &place, (kept, CLEAR));
    }

    /// `place` made to begin where the ground was clicked, down from there,
    /// or up in the lower half of a monitor so high; whether it is down.
    fn at_pointer(&self, place: &mut LayerPlace, height: i32) -> bool {
        let y = self.clicked.at.1 as i32;
        // The panels' own room is not counted.
        let own = self.state.preferences.dock();
        let docked = if own.hides { 0 } else { dock::height(own.icon) as i32 };
        let (above, under) = if self.state.has_dock() {
            (panel::TOP_HEIGHT as i32, docked)
        } else {
            (0, panel::HEIGHT as i32)
        };
        place.margin[0] = y - above - AROUND;
        place.margin[2] = height - y - under - AROUND;
        y < height / 2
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
            Ok(sheet) => {
                self.comes(sheet.id, place);
                let place = place.clone();
                self.on.opened = Some(Opened { popup, sheet: Box::new(sheet), place });
            }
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
                output: Some(output.clone()),
                ..LayerPlace::default()
            };
            match self.wayland.open_layer(&place) {
                Ok(id) => {
                    if colour != CLEAR {
                        self.comes(id, &place);
                    }
                    self.catchers.push((id, output));
                }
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
                if let Some(places) = self.beside_dock(id) {
                    self.wayland.set_taking(id, &places);
                }
            }
            What::Press { .. } | What::TouchDown { .. } if self.on.leave.is_none() => self.close(),
            _ => {}
        }
    }

    /// Where a surface that catches the clicks beside what is open does: not
    /// over a dock that is out, whose programs are clicked still.
    fn beside_dock(&self, id: SurfaceId) -> Option<[(i32, i32, i32, i32); 3]> {
        let (_, output) = self.catchers.iter().find(|(own, _)| *own == id)?;
        let docks = self.on.docks.iter().filter(|dock| dock.is_out());
        let dock = docks.into_iter().find(|dock| dock.output.name == output.name)?;
        let hides = self.state.preferences.dock().hides;
        let (left, top, width, _) = dock.place().filter(|_| self.behind == CLEAR && hides)?;
        let (across, down) = self.wayland.size(id)?;
        let (across, down) = (across as i32, down as i32);
        // It begins under the panel.
        let top = top - (output.size.1 - down);
        let right = left + width;
        Some([
            (0, 0, across, top),
            (0, top, left, down - top),
            (right, top, across - right, down - top),
        ])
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
                self.clicked = Clicked { at: *at, output: self.output_of(id) };
                self.toggle(Popup::Menu(Of::Ground));
            }
            _ => {}
        }
    }

    pub(super) fn close(&mut self) {
        if let Some(opened) = self.on.opened.take() {
            self.goes(opened.sheet.id(), &opened.place);
        }
        self.shot = None;
        for (id, _) in std::mem::take(&mut self.catchers) {
            if self.behind == CLEAR {
                self.wayland.close(id);
            } else {
                self.goes(id, &LayerPlace::default());
            }
        }
        self.wayland.set_typing(None, false);
    }

    /// The windows gone through, or those of the program in front (`same`),
    /// the switcher opened for it.
    pub(super) fn switch(&mut self, back: bool, same: bool) {
        let opened = self.on.opened.as_mut().map(|opened| opened.sheet.as_any());
        if let Some(sheet) = opened.and_then(|it| it.downcast_mut::<Sheet<Switcher>>()) {
            return sheet.page.change(|switcher| switcher.step(back));
        }
        let Some(first) = self.state.windows.first() else {
            return;
        };
        let of = same.then(|| self.state.program_of(&first.app).id);
        let place = standing("switcher", switcher::SIZE, MIDDLE);
        self.put(Switcher::among(of), &place, (None, CLEAR));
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
        let place = self.level_place();
        let level = Level { shown, ..Level::default() };
        match self.sheet(level, &place) {
            Ok(sheet) => {
                self.comes(sheet.id, &place);
                self.on.level = Some((sheet.taking("nothing"), until));
            }
            Err(error) => log::error!("no level shows: {error}"),
        }
    }

    fn level_place(&self) -> LayerPlace {
        let mut place = standing("level", level::SIZE, FOOT);
        let over = if self.state.has_dock() { self.over_dock() + GAP } else { 64 };
        (place.keyboard, place.margin[2]) = (Hold::Never, over);
        place
    }

    /// What has shown for as long as it shows let go.
    pub(super) fn let_go(&mut self) {
        let now = Instant::now();
        if let Some((sheet, _)) = self.on.level.take_if(|(_, until)| *until <= now) {
            self.goes(sheet.id, &self.level_place());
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
                self.goes(sheet.id, &LayerPlace::default());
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
            self.goes(sheet.id, &standing("alarm", ring::SIZE, MIDDLE));
        }
        let Some(ringing) = ringing else {
            return;
        };
        let app = self.state.program_of(&bek_protocol::bus::app_id(&ringing.app)).title;
        let place = standing("alarm", ring::SIZE, MIDDLE);
        let ring = Ring { app, alarm: Some(ringing.alarm), ..Ring::default() };
        match self.sheet(ring, &place) {
            Ok(sheet) => {
                self.comes(sheet.id, &place);
                self.on.ring = Some(sheet);
            }
            Err(error) => log::error!("the alarm does not show: {error}"),
        }
    }

    /// Something asked of the person, over all else.
    pub(super) fn ask(&mut self, ask: Ask) {
        self.close_ask();
        self.catch(DIM);
        let place = standing("asks", leave::SIZE, MIDDLE);
        match self.sheet(Leave { ask, ..Leave::default() }, &place) {
            Ok(sheet) => {
                self.comes(sheet.id, &place);
                self.on.leave = Some(sheet);
            }
            Err(error) => {
                log::error!("nothing can be asked: {error}");
                self.close_ask();
            }
        }
    }

    pub(super) fn close_ask(&mut self) {
        if let Some(sheet) = self.on.leave.take() {
            self.goes(sheet.id, &standing("asks", leave::SIZE, MIDDLE));
        }
        self.close();
    }

    pub(super) fn show_share(&mut self, takers: Vec<(String, String, String)>) {
        let shared = self.shared.1.clone();
        let place = standing("share", share::SIZE, MIDDLE);
        self.put(Share { shared, takers, ..Share::default() }, &place, (None, DIM));
    }
}
