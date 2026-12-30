//! What any program copies, told as it is copied, and what was copied before
//! given back: for the shell, whose window need not be the one in front as an
//! app's must to have the clipboard.

use std::io::Read as _;
use std::os::fd::AsFd as _;
use std::sync::Arc;

use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::reexports::calloop::channel::{Event as Sent, Sender, channel};
use smithay_client_toolkit::reexports::client::backend::ObjectData;
use smithay_client_toolkit::reexports::client::{Connection, Proxy as _, QueueHandle};
use wayland_protocols::ext::data_control::v1::client::ext_data_control_device_v1::{
    EVT_DATA_OFFER_OPCODE, Event as DeviceEvent, ExtDataControlDeviceV1,
};
use wayland_protocols::ext::data_control::v1::client::ext_data_control_manager_v1::{
    self, ExtDataControlManagerV1,
};
use wayland_protocols::ext::data_control::v1::client::ext_data_control_offer_v1::{
    Event as OfferEvent, ExtDataControlOfferV1,
};
use wayland_protocols::ext::data_control::v1::client::ext_data_control_source_v1::{
    Event as SourceEvent, ExtDataControlSourceV1,
};

use crate::clip::MOST;
use crate::clipboard::give;
use crate::wayland::Ours;
use crate::{Clip, Wayland, What};

/// What was copied, and which of all that was it is.
type Arrived = (u64, Clip);

/// The clipboard, once a program watches it.
#[derive(Default)]
pub struct Copied {
    manager: Option<ExtDataControlManagerV1>,
    device: Option<ExtDataControlDeviceV1>,
    /// What is offered, and the types it is offered as.
    offers: Vec<(ExtDataControlOfferV1, Vec<String>)>,
    given: Option<(ExtDataControlSourceV1, Clip)>,
    count: u64,
    arrived: Option<Sender<Arrived>>,
}

impl Wayland {
    /// The clipboard watched from now on ([`What::Copied`]); whether the
    /// compositor lets it be.
    pub fn watch_copied(&mut self) -> bool {
        self.copied.manager = self.registry.bind_one(&self.queue, 1..=1, Ours).ok();
        let (arrived, coming) = channel::<Arrived>();
        let put = self.handle.insert_source(coming, |event, (), wayland| {
            if let Sent::Msg((count, clip)) = event
                && count == wayland.copied.count
                && !clip.is_empty()
            {
                wayland.tell(None, What::Copied(Some(clip)));
            }
        });
        self.copied.arrived = put.is_ok().then_some(arrived);
        self.sit_at_copied();
        self.copied.manager.is_some()
    }

    /// The clipboard is the first seat's, once there is one.
    pub(crate) fn sit_at_copied(&mut self) {
        if let (Some(manager), Some(seat), None) =
            (&self.copied.manager, &self.input.seat, &self.copied.device)
        {
            self.copied.device = Some(manager.get_data_device(seat, &self.queue, Ours));
        }
    }

    /// `clip` on the clipboard, as if it was copied now.
    pub fn give(&mut self, clip: Clip) {
        let (Some(manager), Some(device)) = (&self.copied.manager, &self.copied.device) else {
            return;
        };
        let source = manager.create_data_source(&self.queue, Ours);
        for kind in clip.types() {
            source.offer(kind);
        }
        device.set_selection(Some(&source));
        self.copied.given = Some((source, clip));
    }

    /// The clipboard is what `offer` has, or nothing any more.
    fn selected(&mut self, offer: Option<&ExtDataControlOfferV1>) {
        self.copied.count += 1;
        let Some(offer) = offer else {
            return self.tell(None, What::Copied(None));
        };
        let own = self.copied.offers.iter().position(|(own, _)| own.id() == offer.id());
        let Some((offer, kinds)) = own.map(|at| self.copied.offers.swap_remove(at)) else {
            return;
        };
        if !Clip::is_own(&kinds) && !Clip::is_secret(&kinds) {
            self.take(&offer, Clip::wanted(&kinds));
        }
        offer.destroy();
    }

    /// `kinds` of what is offered read, on a thread: who copied it may be
    /// slow.
    fn take(&self, offer: &ExtDataControlOfferV1, kinds: Vec<String>) {
        let Some(arrived) = self.copied.arrived.clone() else {
            return;
        };
        let count = self.copied.count;
        let mut pipes = Vec::new();
        for kind in kinds {
            match std::io::pipe() {
                Ok((from, to)) => {
                    offer.receive(kind.clone(), to.as_fd());
                    // The other end is let go once it is sent.
                    _ = self.connection.flush();
                    pipes.push((kind, from));
                }
                Err(error) => log::warn!("what was copied is not kept: {error}"),
            }
        }
        let reading = std::thread::Builder::new().name("copied".to_owned()).spawn(move || {
            if let Some(clip) = read(pipes) {
                // The program ended meanwhile, if nobody takes it.
                _ = arrived.send((count, clip));
            }
        });
        if let Err(error) = reading {
            log::error!("what was copied is not kept: {error}");
        }
    }
}

/// What the pipes bring; none when it is more than is kept.
fn read(pipes: Vec<(String, std::io::PipeReader)>) -> Option<Clip> {
    let (mut kinds, mut room) = (Vec::new(), MOST);
    for (kind, pipe) in pipes {
        let mut bytes = Vec::new();
        if let Err(error) = pipe.take(room + 1).read_to_end(&mut bytes) {
            log::warn!("what was copied did not come: {error}");
            continue;
        }
        room = room.checked_sub(bytes.len() as u64)?;
        kinds.push((kind, bytes));
    }
    Some(Clip::of(kinds))
}

impl Dispatch2<ExtDataControlDeviceV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        device: &ExtDataControlDeviceV1,
        event: DeviceEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        match event {
            DeviceEvent::DataOffer { id } => wayland.copied.offers.push((id, Vec::new())),
            DeviceEvent::Selection { id } => wayland.selected(id.as_ref()),
            DeviceEvent::PrimarySelection { id: Some(offer) } => {
                wayland.copied.offers.retain(|(own, _)| own.id() != offer.id());
                offer.destroy();
            }
            DeviceEvent::Finished => {
                device.destroy();
                wayland.copied.device = None;
            }
            _ => {}
        }
    }

    fn event_created_child(opcode: u16, queue: &QueueHandle<Wayland>) -> Arc<dyn ObjectData> {
        debug_assert_eq!(opcode, EVT_DATA_OFFER_OPCODE);
        queue.make_data::<ExtDataControlOfferV1, _>(Ours)
    }
}

impl Dispatch2<ExtDataControlOfferV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        offer: &ExtDataControlOfferV1,
        event: OfferEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        let own = wayland.copied.offers.iter_mut().find(|(own, _)| own.id() == offer.id());
        if let (OfferEvent::Offer { mime_type }, Some((_, kinds))) = (event, own) {
            kinds.push(mime_type);
        }
    }
}

impl Dispatch2<ExtDataControlSourceV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        source: &ExtDataControlSourceV1,
        event: SourceEvent,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        let given = wayland.copied.given.as_ref().filter(|(own, _)| own.id() == source.id());
        match event {
            SourceEvent::Send { mime_type, fd } => {
                if let Some((_, clip)) = given {
                    give(fd, clip.bytes(&mime_type));
                }
            }
            SourceEvent::Cancelled => {
                if given.is_some() {
                    wayland.copied.given = None;
                }
                source.destroy();
            }
            _ => {}
        }
    }
}

crate::capture::silent!(ext_data_control_manager_v1::ExtDataControlManagerV1);
