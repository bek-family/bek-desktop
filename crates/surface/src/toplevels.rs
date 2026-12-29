//! The windows open, of every program, for a panel: what each is, where it
//! stands, and what is done to it from outside.

use std::sync::Arc;

use cosmic_protocols::toplevel_info::v1::client::zcosmic_toplevel_handle_v1::{
    Event as StandingEvent, State, ZcosmicToplevelHandleV1,
};
use cosmic_protocols::toplevel_info::v1::client::zcosmic_toplevel_info_v1::{
    Event as InfoEvent, ZcosmicToplevelInfoV1,
};
use cosmic_protocols::toplevel_management::v1::client::zcosmic_toplevel_manager_v1::{
    Event as ManagerEvent, ZcosmicToplevelManagerV1,
};
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::reexports::client::backend::ObjectData;
use smithay_client_toolkit::reexports::client::{Connection, Proxy as _, QueueHandle};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::{
    Event as HandleEvent, ExtForeignToplevelHandleV1,
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::{
    Event as ListEvent, ExtForeignToplevelListV1,
};

use crate::wayland::Ours;
use crate::{Wayland, What, WorkspaceId};

/// A window of any program's, by the compositor's name for it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ToplevelId(String);

/// A window open.
#[derive(Clone, Debug, Default, PartialEq)]
#[allow(clippy::struct_excessive_bools, reason = "each is so or not")]
pub struct Toplevel {
    pub id: String,
    /// The program it is of: its `.desktop` file's name, as it says.
    pub app: String,
    pub title: String,
    pub active: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    /// The monitors it is on, by their connectors, and its workspaces.
    pub outputs: Vec<String>,
    pub workspaces: Vec<WorkspaceId>,
}

impl Toplevel {
    #[must_use]
    pub fn id(&self) -> ToplevelId {
        ToplevelId(self.id.clone())
    }
}

/// A window as the compositor tells of it: what it says is told as a whole.
struct Told {
    handle: ExtForeignToplevelHandleV1,
    standing: Option<ZcosmicToplevelHandleV1>,
    coming: Toplevel,
    shown: Option<Toplevel>,
}

/// The windows open, once a program watches them.
#[derive(Default)]
pub struct Toplevels {
    list: Option<ExtForeignToplevelListV1>,
    info: Option<ZcosmicToplevelInfoV1>,
    manager: Option<ZcosmicToplevelManagerV1>,
    told: Vec<Told>,
}

impl Toplevels {
    pub fn handle(&self, id: &ToplevelId) -> Option<&ExtForeignToplevelHandleV1> {
        let shown = |told: &&Told| told.shown.as_ref().is_some_and(|shown| shown.id == id.0);
        self.told.iter().find(shown).map(|told| &told.handle)
    }

    fn of_handle(&mut self, handle: &ExtForeignToplevelHandleV1) -> Option<&mut Told> {
        self.told.iter_mut().find(|told| told.handle.id() == handle.id())
    }

    fn of_standing(&mut self, standing: &ZcosmicToplevelHandleV1) -> Option<&mut Told> {
        let its = |told: &&mut Told| {
            told.standing.as_ref().map(ZcosmicToplevelHandleV1::id) == Some(standing.id())
        };
        self.told.iter_mut().find(its)
    }
}

impl Wayland {
    /// The windows open watched from now on: `What::Toplevels` says when they
    /// change. Whether the compositor tells of them.
    pub fn watch_toplevels(&mut self) -> bool {
        let (registry, queue) = (&self.registry, &self.queue);
        self.toplevels.info = registry.bind_one(queue, 2..=3, Ours).ok();
        self.toplevels.manager = registry.bind_one(queue, 1..=4, Ours).ok();
        self.toplevels.list = registry.bind_one(queue, 1..=1, Ours).ok();
        self.toplevels.list.is_some()
    }

    /// The windows open, the oldest first.
    #[must_use]
    pub fn toplevels(&self) -> Vec<Toplevel> {
        self.toplevels.told.iter().filter_map(|told| told.shown.clone()).collect()
    }

    /// The window put in front, on whichever workspace it is.
    pub fn raise(&self, id: &ToplevelId) {
        let seat = self.input.seat.as_ref();
        self.manage(id, |manager, window| {
            if let Some(seat) = seat {
                manager.activate(window, seat);
            }
        });
    }

    pub fn minimize(&self, id: &ToplevelId) {
        self.manage(id, ZcosmicToplevelManagerV1::set_minimized);
    }

    /// The window asked to close, as its own button would.
    pub fn ask_to_close(&self, id: &ToplevelId) {
        self.manage(id, ZcosmicToplevelManagerV1::close);
    }

    pub fn maximize(&self, id: &ToplevelId, on: bool) {
        self.manage(id, |manager, window| {
            if on { manager.set_maximized(window) } else { manager.unset_maximized(window) }
        });
    }

    fn manage(
        &self,
        id: &ToplevelId,
        act: impl FnOnce(&ZcosmicToplevelManagerV1, &ZcosmicToplevelHandleV1),
    ) {
        let is_it = |told: &&Told| told.coming.id == id.0;
        let told = self.toplevels.told.iter().find(is_it);
        let window = told.and_then(|told| told.standing.as_ref());
        if let (Some(manager), Some(window)) = (&self.toplevels.manager, window) {
            act(manager, window);
        }
    }

    /// What was told of a window is all there: shown so from now on.
    fn toplevel_done(&mut self, handle: &ExtForeignToplevelHandleV1) {
        let Some(told) = self.toplevels.of_handle(handle) else {
            return;
        };
        if told.shown.as_ref() != Some(&told.coming) {
            told.shown = Some(told.coming.clone());
            self.tell(None, What::Toplevels);
        }
    }

    fn stands(&mut self, standing: &ZcosmicToplevelHandleV1, event: StandingEvent) {
        let name = |output| self.outputs.info(output).and_then(|info| info.name);
        let output = match &event {
            StandingEvent::OutputEnter { output } | StandingEvent::OutputLeave { output } => {
                name(output)
            }
            _ => None,
        };
        let Some(told) = self.toplevels.of_standing(standing) else {
            return;
        };
        let window = &mut told.coming;
        match event {
            StandingEvent::OutputEnter { .. } => window.outputs.extend(output),
            StandingEvent::OutputLeave { .. } => {
                window.outputs.retain(|own| Some(own) != output.as_ref());
            }
            StandingEvent::ExtWorkspaceEnter { workspace } => {
                window.workspaces.push(WorkspaceId(workspace.id()));
            }
            StandingEvent::ExtWorkspaceLeave { workspace } => {
                window.workspaces.retain(|own| own.0 != workspace.id());
            }
            StandingEvent::State { state } => {
                let states: Vec<u32> =
                    state.as_chunks::<4>().0.iter().map(|four| u32::from_ne_bytes(*four)).collect();
                let has = |state: State| states.contains(&u32::from(state));
                window.active = has(State::Activated);
                window.minimized = has(State::Minimized);
                window.maximized = has(State::Maximized);
                window.fullscreen = has(State::Fullscreen);
            }
            _ => {}
        }
    }

    /// What was told of all windows' standing is all there.
    fn standings_done(&mut self) {
        let handles: Vec<_> = self.toplevels.told.iter().map(|told| told.handle.clone()).collect();
        for handle in handles {
            self.toplevel_done(&handle);
        }
    }
}

impl Dispatch2<ExtForeignToplevelListV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        _: &ExtForeignToplevelListV1,
        event: ListEvent,
        _: &Connection,
        queue: &QueueHandle<Wayland>,
    ) {
        if let ListEvent::Toplevel { toplevel: handle } = event {
            let info = wayland.toplevels.info.as_ref();
            let standing = info.map(|info| info.get_cosmic_toplevel(&handle, queue, Ours));
            let coming = Toplevel::default();
            wayland.toplevels.told.push(Told { handle, standing, coming, shown: None });
        }
    }

    fn event_created_child(_: u16, queue: &QueueHandle<Wayland>) -> Arc<dyn ObjectData> {
        queue.make_data::<ExtForeignToplevelHandleV1, _>(Ours)
    }
}

impl Dispatch2<ExtForeignToplevelHandleV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        handle: &ExtForeignToplevelHandleV1,
        event: HandleEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        if let HandleEvent::Closed = event {
            wayland.toplevels.told.retain(|told| {
                let its = told.handle.id() == handle.id();
                if its && let Some(standing) = &told.standing {
                    standing.destroy();
                }
                !its
            });
            handle.destroy();
            return wayland.tell(None, What::Toplevels);
        }
        let Some(told) = wayland.toplevels.of_handle(handle) else {
            return;
        };
        match event {
            HandleEvent::Title { title } => told.coming.title = title,
            HandleEvent::AppId { app_id } => told.coming.app = app_id,
            HandleEvent::Identifier { identifier } => told.coming.id = identifier,
            HandleEvent::Done => wayland.toplevel_done(handle),
            _ => {}
        }
    }
}

impl Dispatch2<ZcosmicToplevelInfoV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        _: &ZcosmicToplevelInfoV1,
        event: InfoEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        if let InfoEvent::Done = event {
            wayland.standings_done();
        }
    }

    fn event_created_child(_: u16, queue: &QueueHandle<Wayland>) -> Arc<dyn ObjectData> {
        queue.make_data::<ZcosmicToplevelHandleV1, _>(Ours)
    }
}

impl Dispatch2<ZcosmicToplevelHandleV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        standing: &ZcosmicToplevelHandleV1,
        event: StandingEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        wayland.stands(standing, event);
    }
}

impl Dispatch2<ZcosmicToplevelManagerV1, Wayland> for Ours {
    fn event(
        &self,
        _: &mut Wayland,
        _: &ZcosmicToplevelManagerV1,
        _: ManagerEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
    }
}
