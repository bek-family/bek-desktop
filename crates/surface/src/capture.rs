//! A picture of a monitor, or of a window, as the compositor has it.

use std::fmt::{Debug, Formatter};

use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::reexports::client::protocol::wl_shm::Format;
use smithay_client_toolkit::reexports::client::{Connection, Proxy, QueueHandle, WEnum};
use smithay_client_toolkit::shm::slot::{Buffer, SlotPool};
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1::{
        self, ExtForeignToplevelImageCaptureSourceManagerV1,
    },
    ext_image_capture_source_v1::{self, ExtImageCaptureSourceV1},
    ext_output_image_capture_source_manager_v1::{self, ExtOutputImageCaptureSourceManagerV1},
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
    ext_image_copy_capture_manager_v1::{self, ExtImageCopyCaptureManagerV1, Options},
    ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
};

use crate::wayland::Ours;
use crate::{Error, Output, ToplevelId, Wayland, What};

/// What a picture is of.
#[derive(Clone, Debug, PartialEq)]
pub enum Shot {
    Monitor(Output),
    Window(ToplevelId),
}

/// A picture taken: its pixels row by row, RGBA, alpha premultiplied.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Debug for Picture {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "a picture of {} by {}", self.width, self.height)
    }
}

/// The picture being taken.
#[derive(Default)]
pub struct Capture {
    session: Option<ExtImageCopyCaptureSessionV1>,
    frame: Option<ExtImageCopyCaptureFrameV1>,
    size: (u32, u32),
    format: Option<Format>,
    kept: Option<(SlotPool, Buffer)>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(frame) = self.frame.take() {
            frame.destroy();
        }
        if let Some(session) = self.session.take() {
            session.destroy();
        }
    }
}

impl Wayland {
    /// A picture taken: it comes as [`What::Captured`].
    ///
    /// # Errors
    ///
    /// When the compositor lets no pictures be taken, or `shot` is of what is
    /// there no more.
    pub fn capture(&mut self, shot: &Shot) -> Result<(), Error> {
        let none = |_| Error::Lacks("image-copy-capture");
        let (registry, queue) = (&self.registry, &self.queue);
        let source = match shot {
            Shot::Monitor(output) => {
                let sources: ExtOutputImageCaptureSourceManagerV1 =
                    registry.bind_one(queue, 1..=1, Ours).map_err(none)?;
                sources.create_source(&output.wl, queue, Ours)
            }
            Shot::Window(id) => {
                let sources: ExtForeignToplevelImageCaptureSourceManagerV1 =
                    registry.bind_one(queue, 1..=1, Ours).map_err(none)?;
                let handle = self.toplevels.handle(id).ok_or(Error::Lacks("that window"))?;
                sources.create_source(handle, queue, Ours)
            }
        };
        let manager: ExtImageCopyCaptureManagerV1 =
            registry.bind_one(queue, 1..=1, Ours).map_err(none)?;
        let session = manager.create_session(&source, Options::empty(), queue, Ours);
        self.capture = Capture::default();
        self.capture.session = Some(session);
        source.destroy();
        manager.destroy();
        Ok(())
    }

    /// The compositor said how large and in what order: a buffer given.
    fn attach_capture(&mut self) -> Option<()> {
        let Capture { session, size: (width, height), format, frame, kept } = &mut self.capture;
        if frame.is_some() {
            return Some(());
        }
        let (width, height, format) = (*width as i32, *height as i32, (*format)?);
        let bytes = usize::try_from(width.checked_mul(height)?.checked_mul(4)?).ok()?;
        let mut pool = SlotPool::new(bytes.max(1), &self.shm).ok()?;
        let (buffer, _) = pool.create_buffer(width, height, width * 4, format).ok()?;
        let asked = session.as_ref()?.create_frame(&self.queue, Ours);
        asked.attach_buffer(buffer.wl_buffer());
        asked.damage_buffer(0, 0, width, height);
        asked.capture();
        (*frame, *kept) = (Some(asked), Some((pool, buffer)));
        Some(())
    }

    fn captured(&mut self, came: bool) {
        let mut capture = std::mem::take(&mut self.capture);
        let (size, format) = (capture.size, capture.format);
        let kept = capture.kept.take().filter(|_| came);
        let picture = kept.and_then(|(mut pool, buffer)| {
            let pixels = pool.raw_data_mut(&buffer.slot()).to_vec();
            picture_of(size, format?, pixels)
        });
        self.tell(None, What::Captured(picture.map(std::sync::Arc::new)));
    }
}

/// The picture in a buffer: red and blue the other way round, except where
/// the format has them so.
fn picture_of((width, height): (u32, u32), format: Format, mut pixels: Vec<u8>) -> Option<Picture> {
    pixels.truncate(width as usize * height as usize * 4);
    let swapped = matches!(format, Format::Xrgb8888 | Format::Argb8888);
    let clear = matches!(format, Format::Argb8888 | Format::Abgr8888);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        if swapped {
            pixel.swap(0, 2);
        }
        if !clear {
            pixel[3] = 255;
        }
    }
    let whole = pixels.len() == width as usize * height as usize * 4;
    whole.then_some(Picture { width, height, rgba: pixels })
}

/// The formats read here; the first the compositor offers is taken.
fn is_read(format: Format) -> bool {
    matches!(format, Format::Xrgb8888 | Format::Argb8888 | Format::Xbgr8888 | Format::Abgr8888)
}

impl Dispatch2<ExtImageCopyCaptureSessionV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        session: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        use ext_image_copy_capture_session_v1::Event;
        if wayland.capture.session.as_ref().map(Proxy::id) != Some(session.id()) {
            return;
        }
        match event {
            Event::BufferSize { width, height } => wayland.capture.size = (width, height),
            Event::ShmFormat { format: WEnum::Value(format) } if is_read(format) => {
                wayland.capture.format.get_or_insert(format);
            }
            Event::Done => {
                if wayland.attach_capture().is_none() {
                    log::error!("no picture can be taken in a format read here");
                    wayland.captured(false);
                }
            }
            Event::Stopped => wayland.captured(false),
            _ => {}
        }
    }
}

impl Dispatch2<ExtImageCopyCaptureFrameV1, Wayland> for Ours {
    fn event(
        &self,
        wayland: &mut Wayland,
        frame: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        _: &Connection,
        _: &QueueHandle<Wayland>,
    ) {
        use ext_image_copy_capture_frame_v1::Event;
        if wayland.capture.frame.as_ref().map(Proxy::id) != Some(frame.id()) {
            return;
        }
        match event {
            Event::Ready => wayland.captured(true),
            Event::Failed { reason } => {
                log::warn!("no picture was taken: {reason:?}");
                wayland.captured(false);
            }
            _ => {}
        }
    }
}

/// The objects that say nothing.
macro_rules! silent {
    ($($module:ident::$object:ident),+) => {$(
        impl smithay_client_toolkit::dispatch2::Dispatch2<$object, $crate::Wayland> for Ours {
            fn event(
                &self,
                _: &mut $crate::Wayland,
                _: &$object,
                _: $module::Event,
                _: &smithay_client_toolkit::reexports::client::Connection,
                _: &smithay_client_toolkit::reexports::client::QueueHandle<$crate::Wayland>,
            ) {
            }
        }
    )+};
}

pub(crate) use silent;

silent!(
    ext_image_capture_source_v1::ExtImageCaptureSourceV1,
    ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
    ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
    ext_image_copy_capture_manager_v1::ExtImageCopyCaptureManagerV1
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_has_its_colours_in_their_order() {
        let taken = picture_of((1, 1), Format::Xrgb8888, vec![1, 2, 3, 0, 9, 9, 9, 9]).unwrap();
        assert_eq!(taken, Picture { width: 1, height: 1, rgba: vec![3, 2, 1, 255] });
        assert_eq!(picture_of((2, 1), Format::Xrgb8888, vec![0; 4]), None);
    }
}
