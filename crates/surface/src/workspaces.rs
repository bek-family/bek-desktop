//! The workspaces, each monitor's own or all monitors', for a panel to show
//! and to go to.

use std::sync::Arc;

use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::reexports::client::backend::{ObjectData, ObjectId};
use smithay_client_toolkit::reexports::client::{Connection, Proxy as _, QueueHandle, WEnum};
use wayland_protocols::ext::workspace::v1::client::ext_workspace_group_handle_v1::{
    Event as GroupEvent, ExtWorkspaceGroupHandleV1,
};
use wayland_protocols::ext::workspace::v1::client::ext_workspace_handle_v1::{
    Event as HandleEvent, ExtWorkspaceHandleV1, State,
};
use wayland_protocols::ext::workspace::v1::client::ext_workspace_manager_v1::{
    EVT_WORKSPACE_GROUP_OPCODE, Event as ManagerEvent, ExtWorkspaceManagerV1,
};

use crate::wayland::Ours;
use crate::{Wayland, What};

/// A workspace, by the compositor's object of it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorkspaceId(pub(crate) ObjectId);

/// A workspace.
#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    /// Its place among the others.
    pub place: Vec<u32>,
    pub active: bool,
    /// Whether something on it asks to be seen.
    pub urgent: bool,
    /// The monitors it is shown on, by their connectors.
    pub outputs: Vec<String>,
}

struct Told {
    handle: ExtWorkspaceHandleV1,
    name: String,
    place: Vec<u32>,
    state: State,
}

struct Group {
    handle: ExtWorkspaceGroupHandleV1,
    outputs: Vec<String>,
    members: Vec<ObjectId>,
}

/// The workspaces, once a program watches them.
#[derive(Default)]
pub struct Workspaces {
    manager: Option<ExtWorkspaceManagerV1>,
    told: Vec<Told>,
    groups: Vec<Group>,
}

impl Wayland {
    /// The workspaces watched from now on: `What::Workspaces` says when they
    /// change. Whether the compositor has any.
    pub fn watch_workspaces(&mut self) -> bool {
        self.workspaces.manager = self.registry.bind_one(&self.queue, 1..=1, Ours).ok();
        self.workspaces.manager.is_some()
    }

    /// The workspaces in their order.
    #[must_use]
    pub fn workspaces(&self) -> Vec<Workspace> {
        let Workspaces { told, groups, .. } = &self.workspaces;
        let shown = told.iter().filter(|told| !told.state.contains(State::Hidden));
        let mut all: Vec<Workspace> = shown
            .map(|told| {
                let id = told.handle.id();
                let group = groups.iter().find(|group| group.members.contains(&id));
                Workspace {
                    name: told.name.clone(),
                    place: told.place.clone(),
                    active: told.state.contains(State::Active),
                    urgent: told.state.contains(State::Urgent),
                    outputs: group.map(|group| group.outputs.clone()).unwrap_or_default(),
                    id: WorkspaceId(id),
                }
            })
            .collect();
        all.sort_by(|one, other| one.place.cmp(&other.place));
        all
    }

    /// The workspace gone to.
    pub fn go_to(&self, id: &WorkspaceId) {
        let told = self.workspaces.told.iter().find(|told| told.handle.id() == id.0);
        if let (Some(told), Some(manager)) = (told, &self.workspaces.manager) {
            told.handle.activate();
            manager.commit();
        }
    }
}

impl Dispatch2<ExtWorkspaceManagerV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        _: &ExtWorkspaceManagerV1,
        event: ManagerEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        let Workspaces { told, groups, .. } = &mut wayland.workspaces;
        match event {
            ManagerEvent::WorkspaceGroup { workspace_group: handle } => {
                groups.push(Group { handle, outputs: Vec::new(), members: Vec::new() });
            }
            ManagerEvent::Workspace { workspace: handle } => {
                let (name, place, state) = (String::new(), Vec::new(), State::empty());
                told.push(Told { handle, name, place, state });
            }
            ManagerEvent::Done => wayland.tell(None, What::Workspaces),
            _ => {}
        }
    }

    fn event_created_child(opcode: u16, queue: &QueueHandle<Wayland>) -> Arc<dyn ObjectData> {
        if opcode == EVT_WORKSPACE_GROUP_OPCODE {
            queue.make_data::<ExtWorkspaceGroupHandleV1, _>(Ours)
        } else {
            queue.make_data::<ExtWorkspaceHandleV1, _>(Ours)
        }
    }
}

impl Dispatch2<ExtWorkspaceGroupHandleV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        handle: &ExtWorkspaceGroupHandleV1,
        event: GroupEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        let output = match &event {
            GroupEvent::OutputEnter { output } | GroupEvent::OutputLeave { output } => {
                wayland.outputs.info(output).and_then(|info| info.name)
            }
            _ => None,
        };
        let groups = &mut wayland.workspaces.groups;
        if let GroupEvent::Removed = event {
            groups.retain(|group| group.handle.id() != handle.id());
            return handle.destroy();
        }
        let Some(group) = groups.iter_mut().find(|group| group.handle.id() == handle.id()) else {
            return;
        };
        match event {
            GroupEvent::OutputEnter { .. } => group.outputs.extend(output),
            GroupEvent::OutputLeave { .. } => {
                group.outputs.retain(|own| Some(own) != output.as_ref());
            }
            GroupEvent::WorkspaceEnter { workspace } => group.members.push(workspace.id()),
            GroupEvent::WorkspaceLeave { workspace } => {
                group.members.retain(|own| *own != workspace.id());
            }
            _ => {}
        }
    }
}

impl Dispatch2<ExtWorkspaceHandleV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        handle: &ExtWorkspaceHandleV1,
        event: HandleEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        let all = &mut wayland.workspaces.told;
        if let HandleEvent::Removed = event {
            all.retain(|told| told.handle.id() != handle.id());
            return handle.destroy();
        }
        let Some(told) = all.iter_mut().find(|told| told.handle.id() == handle.id()) else {
            return;
        };
        match event {
            HandleEvent::Name { name } => told.name = name,
            HandleEvent::Coordinates { coordinates } => {
                let numbers = coordinates.as_chunks::<4>().0.iter();
                told.place = numbers.map(|four| u32::from_ne_bytes(*four)).collect();
            }
            HandleEvent::State { state: WEnum::Value(state) } => told.state = state,
            _ => {}
        }
    }
}
