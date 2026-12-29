//! What the program copied and what it drags, given to who asks for it; and
//! what others copied, asked for. Bytes go and come on threads of their own:
//! the other program may be slow, or this one.

use std::io::{Read as _, Write as _};
use std::os::fd::OwnedFd;

use smithay_client_toolkit::data_device_manager::data_device::DataDevice;
use smithay_client_toolkit::data_device_manager::data_offer::DragOffer;
use smithay_client_toolkit::data_device_manager::data_source::{CopyPasteSource, DragSource};
use smithay_client_toolkit::data_device_manager::{DataDeviceManagerState, ReadPipe};
use smithay_client_toolkit::reexports::calloop::LoopHandle;
use smithay_client_toolkit::reexports::calloop::channel::{Event as Sent, Sender, channel};
use smithay_client_toolkit::reexports::client::QueueHandle;
use smithay_client_toolkit::reexports::client::globals::GlobalList;
use smithay_client_toolkit::reexports::client::protocol::wl_data_device_manager::DndAction;
use smithay_client_toolkit::reexports::client::protocol::wl_seat::WlSeat;

use crate::wayland::Error;
use crate::{Content, SurfaceId, Wayland, What};

/// The most taken from another program at once.
const MOST: u64 = 256 << 20;

/// What came of another program, and for what it was asked.
struct Arrived {
    surface: Option<SurfaceId>,
    /// Where it was dropped, and what it was dropped by, to be told that it
    /// came; none for what was pasted.
    dropped: Option<((f32, f32), DragOffer)>,
    kind: String,
    bytes: Vec<u8>,
}

/// What is copied and what is dragged.
pub struct Clipboard {
    manager: DataDeviceManagerState,
    pub device: Option<DataDevice>,
    pub copied: Option<(CopyPasteSource, Content)>,
    pub dragged: Option<(DragSource, Content)>,
    /// The surface something dragged is over, and where.
    pub over: Option<(SurfaceId, (f32, f32))>,
    arrived: Sender<Arrived>,
}

impl Clipboard {
    pub(crate) fn bind(
        globals: &GlobalList,
        queue: &QueueHandle<Wayland>,
        handle: &LoopHandle<'static, Wayland>,
    ) -> Result<Self, Error> {
        let manager = DataDeviceManagerState::bind(globals, queue)?;
        let (arrived, coming) = channel();
        let put = handle.insert_source(coming, |event, (), wayland| {
            if let Sent::Msg(arrived) = event {
                wayland.came(arrived);
            }
        });
        put.map_err(|error| Error::Loop(error.error))?;
        let (device, copied, dragged, over) = (None, None, None, None);
        Ok(Self { manager, device, copied, dragged, over, arrived })
    }

    pub(crate) fn sit_at(&mut self, queue: &QueueHandle<Wayland>, seat: &WlSeat) {
        self.device = Some(self.manager.get_data_device(queue, seat));
    }

    /// What `pipe` brings read, and told when it is all there.
    fn read(&self, pipe: ReadPipe, mut arrived: Arrived) {
        let sender = self.arrived.clone();
        let reading = std::thread::Builder::new().name("pasting".to_owned()).spawn(move || {
            let file = std::fs::File::from(OwnedFd::from(pipe));
            match file.take(MOST).read_to_end(&mut arrived.bytes) {
                Ok(_) => _ = sender.send(arrived),
                Err(error) => log::warn!("what was pasted did not come: {error}"),
            }
        });
        if let Err(error) = reading {
            log::error!("nothing can be pasted: {error}");
        }
    }
}

/// `bytes` given to who asked for them.
pub(crate) fn give(pipe: OwnedFd, bytes: Vec<u8>) {
    let giving = std::thread::Builder::new().name("copying".to_owned()).spawn(move || {
        if let Err(error) = std::fs::File::from(pipe).write_all(&bytes) {
            log::info!("what was copied was not taken whole: {error}");
        }
    });
    if let Err(error) = giving {
        log::error!("nothing can be copied: {error}");
    }
}

impl Wayland {
    /// `content` copied, for any program to paste.
    pub fn copy(&mut self, content: Content) {
        let (Some(device), Some(serial)) = (&self.clipboard.device, self.input.serial) else {
            return;
        };
        let source = self.clipboard.manager.create_copy_paste_source(&self.queue, content.types());
        source.set_selection(device, serial);
        self.clipboard.copied = Some((source, content));
    }

    /// The clipboard emptied, if what is there is this program's: a password
    /// that was there long enough.
    pub fn forget_copied(&mut self) {
        if self.clipboard.copied.take().is_some()
            && let (Some(device), Some(serial)) = (&self.clipboard.device, self.input.serial)
        {
            device.unset_selection(serial);
        }
    }

    /// What was copied last, by any program, asked for: `What::Pasted` brings
    /// it. Whether there is anything a page can take.
    pub fn paste(&mut self) -> bool {
        // What it copied itself need not go round by the compositor.
        if let Some((_, content)) = &self.clipboard.copied {
            let content = content.clone();
            self.tell(self.input.keyboard_on, What::Pasted(content));
            return true;
        }
        let offer =
            self.clipboard.device.as_ref().and_then(|device| device.data().selection_offer());
        let Some(offer) = offer else {
            return false;
        };
        let Some(kind) = offer.with_mime_types(Content::wanted) else {
            return false;
        };
        let Ok(pipe) = offer.receive(kind.clone()) else {
            return false;
        };
        let surface = self.input.keyboard_on;
        self.clipboard.read(pipe, Arrived { surface, dropped: None, kind, bytes: Vec::new() });
        true
    }

    /// `content` dragged from a surface by the button that is down.
    pub fn drag(&mut self, from: SurfaceId, content: Content) {
        let (Some(device), Some(serial)) = (&self.clipboard.device, self.input.serial) else {
            return;
        };
        let Some(origin) = self.wl(from) else {
            return;
        };
        let (types, action) = (content.types(), DndAction::Copy);
        let manager = &self.clipboard.manager;
        let source = manager.create_drag_and_drop_source(&self.queue, types, action);
        source.start_drag(device, origin, None, serial);
        self.clipboard.dragged = Some((source, content));
    }

    /// What is dragged was dropped on a surface: asked for.
    pub(crate) fn dropped(&mut self, offer: DragOffer) {
        let Some((surface, at)) = self.clipboard.over.take() else {
            return;
        };
        let kind = offer.with_mime_types(Content::wanted);
        let pipe = kind.and_then(|kind| Some((offer.receive(kind.clone()).ok()?, kind)));
        let Some((pipe, kind)) = pipe else {
            offer.destroy();
            return self.tell(Some(surface), What::DragLeft);
        };
        let dropped = Some((at, offer));
        let arrived = Arrived { surface: Some(surface), dropped, kind, bytes: Vec::new() };
        self.clipboard.read(pipe, arrived);
    }

    fn came(&mut self, arrived: Arrived) {
        let content = Content::read(&arrived.kind, arrived.bytes);
        let what = match arrived.dropped {
            Some((at, offer)) => {
                offer.finish();
                offer.destroy();
                What::Dropped { at, content }
            }
            None => What::Pasted(content),
        };
        self.tell(arrived.surface, what);
    }
}
