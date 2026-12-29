//! What is dragged over the program's surfaces by others, and what others
//! ask of what it copied and drags itself.

use smithay_client_toolkit::data_device_manager::WritePipe;
use smithay_client_toolkit::data_device_manager::data_device::DataDeviceHandler;
use smithay_client_toolkit::data_device_manager::data_offer::{DataOfferHandler, DragOffer};
use smithay_client_toolkit::data_device_manager::data_source::DataSourceHandler;
use smithay_client_toolkit::reexports::client::protocol::wl_data_device::WlDataDevice;
use smithay_client_toolkit::reexports::client::protocol::wl_data_device_manager::DndAction;
use smithay_client_toolkit::reexports::client::protocol::wl_data_source::WlDataSource;
use smithay_client_toolkit::reexports::client::protocol::wl_surface::WlSurface;
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};

use crate::clipboard::give;
use crate::{Content, Wayland, What};

impl Wayland {
    fn offer(&self) -> Option<DragOffer> {
        self.clipboard.device.as_ref()?.data().drag_offer()
    }

    /// What is dragged is over a surface at `at`: taken there, if it is
    /// anything a page can take.
    fn dragged_over(&mut self, at: (f32, f32)) {
        let Some((surface, was)) = &mut self.clipboard.over else {
            return;
        };
        *was = at;
        let surface = *surface;
        if let Some(offer) = self.offer() {
            offer.accept_mime_type(offer.serial, offer.with_mime_types(Content::wanted));
            offer.set_actions(DndAction::Copy, DndAction::Copy);
        }
        self.tell(Some(surface), What::DragOver { at });
    }

    /// The bytes of what is asked for by its `source`.
    fn asked(&self, source: &WlDataSource, kind: &str) -> Option<Vec<u8>> {
        let copied = self.clipboard.copied.as_ref().filter(|(own, _)| own.inner() == source);
        let copied = copied.map(|(_, content)| content);
        let dragged = self.clipboard.dragged.as_ref().filter(|(own, _)| own.inner() == source);
        copied.or(dragged.map(|(_, content)| content)).map(|content| content.bytes(kind))
    }

    fn over(&mut self, source: &WlDataSource) {
        if self.clipboard.copied.as_ref().is_some_and(|(own, _)| own.inner() == source) {
            self.clipboard.copied = None;
        }
        if self.clipboard.dragged.as_ref().is_some_and(|(own, _)| own.inner() == source) {
            self.clipboard.dragged = None;
            self.tell(None, What::DragEnded);
        }
    }
}

impl DataDeviceHandler for Wayland {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataDevice,
        x: f64,
        y: f64,
        surface: &WlSurface,
    ) {
        let at = (x as f32, y as f32);
        self.clipboard.over = self.id_of(surface).map(|id| (id, at));
        self.dragged_over(at);
    }

    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {
        if let Some((surface, _)) = self.clipboard.over.take() {
            self.tell(Some(surface), What::DragLeft);
        }
    }

    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, x: f64, y: f64) {
        self.dragged_over((x as f32, y as f32));
    }

    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}

    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {
        if let Some(offer) = self.offer() {
            self.dropped(offer);
        }
    }
}

impl DataOfferHandler for Wayland {
    fn source_actions(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        offer: &mut DragOffer,
        _: DndAction,
    ) {
        offer.set_actions(DndAction::Copy, DndAction::Copy);
    }

    fn selected_action(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }
}

impl DataSourceHandler for Wayland {
    fn accept_mime(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        _: Option<String>,
    ) {
    }

    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        source: &WlDataSource,
        kind: String,
        pipe: WritePipe,
    ) {
        if let Some(bytes) = self.asked(source, &kind) {
            give(pipe.into(), bytes);
        }
    }

    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource) {
        self.over(source);
    }

    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}

    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, source: &WlDataSource) {
        self.over(source);
    }

    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}
