//! Pictures and sound out of a pipeline and into one: the last picture
//! decoded, for the app's page; each buffer of sound, for a call.

use std::sync::{Arc, Mutex};

use bek_surface::Waker;
use gstreamer as gst;
use gstreamer_app::{AppSink, AppSinkCallbacks};
use gstreamer_video::{VideoFormat, VideoFrameRef, VideoInfo};

/// A picture: its size, and its pixels, RGBA.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The last picture out of a pipeline, taken by the app's thread as it comes
/// to it: one it was too late for is not shown.
#[derive(Clone, Default)]
pub struct Last(Arc<Mutex<Option<Frame>>>);

impl Last {
    pub fn take(&self) -> Option<Frame> {
        self.0.lock().ok()?.take()
    }

    fn put(&self, frame: Frame) {
        if let Ok(mut last) = self.0.lock() {
            *last = Some(frame);
        }
    }
}

/// A sink that keeps the last picture in `last`, and wakes the app's thread
/// for it.
pub fn sink(last: &Last, waker: Waker) -> AppSink {
    let caps = gst::Caps::builder("video/x-raw").field("format", "RGBA").build();
    let sink = AppSink::builder().caps(&caps).max_buffers(2).drop(true).build();
    let last = last.clone();
    let callbacks = AppSinkCallbacks::builder()
        .new_preroll({
            let (last, waker) = (last.clone(), waker.clone());
            move |sink| {
                keep(&sink.pull_preroll().map_err(|_| gst::FlowError::Eos)?, &last);
                waker.wake();
                Ok(gst::FlowSuccess::Ok)
            }
        })
        .new_sample(move |sink| {
            keep(&sink.pull_sample().map_err(|_| gst::FlowError::Eos)?, &last);
            waker.wake();
            Ok(gst::FlowSuccess::Ok)
        })
        .build();
    sink.set_callbacks(callbacks);
    sink
}

fn keep(sample: &gst::Sample, last: &Last) {
    if let Some(frame) = frame_of(sample) {
        last.put(frame);
    }
}

/// The picture of a sample, its rows one after another.
pub fn frame_of(sample: &gst::Sample) -> Option<Frame> {
    let info = VideoInfo::from_caps(sample.caps()?).ok()?;
    let frame = VideoFrameRef::from_buffer_ref_readable(sample.buffer()?, &info).ok()?;
    let (width, height) = (info.width(), info.height());
    let (row, stride) = (width as usize * 4, usize::try_from(*info.stride().first()?).ok()?);
    let rows = frame.plane_data(0).ok()?.chunks(stride).take(height as usize);
    let rgba = rows.flat_map(|line| &line[..row.min(line.len())]).copied().collect();
    Some(Frame { width, height, rgba })
}

/// The caps of a picture as large as that.
pub fn caps_of(width: u32, height: u32) -> Option<gst::Caps> {
    let info = VideoInfo::builder(VideoFormat::Rgba, width, height).fps(gst::Fraction::new(30, 1));
    info.build().ok()?.to_caps().ok()
}

/// How large the middle of a picture of `size` is in the shape `across` by
/// `down`, `zoom` tenths near.
pub fn middle(size: (u32, u32), (across, down): (u32, u32), zoom: u32) -> (u32, u32) {
    let (across, down) = (u64::from(across.max(1)), u64::from(down.max(1)));
    let (width, height) = (u64::from(size.0), u64::from(size.1));
    let (wide, high) = if width * down > height * across {
        (height * across / down, height)
    } else {
        (width, width * down / across)
    };
    let near = |side: u64| u32::try_from((side * 10 / u64::from(zoom.max(10))).max(1)).unwrap_or(1);
    (near(wide), near(high))
}

/// The middle of `frame` in the shape `across` by `down`, `zoom` tenths near,
/// no side over `most`.
pub fn cut(frame: &Frame, shape: (u32, u32), zoom: u32, most: u32) -> Option<Frame> {
    let (wide, high) = middle((frame.width, frame.height), shape, zoom);
    let (left, top) = ((frame.width - wide) / 2, (frame.height - high) / 2);
    let row = |y: u32| {
        let from = (y as usize * frame.width as usize + left as usize) * 4;
        frame.rgba.get(from..from + wide as usize * 4)
    };
    let rows: Option<Vec<&[u8]>> = (top..top + high).map(row).collect();
    let part = image::RgbaImage::from_raw(wide, high, rows?.concat())?;
    let part = if wide.max(high) > most {
        let fitted = |side: u32| (side * most / wide.max(high)).max(1);
        image::imageops::thumbnail(&part, fitted(wide), fitted(high))
    } else {
        part
    };
    let (width, height) = part.dimensions();
    Some(Frame { width, height, rgba: part.into_raw() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_of_a_wide_picture_is_cut_upright_and_near() {
        let rgba = (0..64_u32 * 48).flat_map(|at| [(at % 64) as u8, 0, 0, 255]).collect();
        let frame = Frame { width: 64, height: 48, rgba };
        let upright = cut(&frame, (3, 4), 10, 4096).unwrap();
        assert_eq!((upright.width, upright.height, upright.rgba[0]), (36, 48, 14));
        let near = cut(&frame, (4, 3), 20, 4096).unwrap();
        assert_eq!((near.width, near.height), (32, 24));
        let small = cut(&frame, (4, 3), 10, 16).unwrap();
        assert_eq!((small.width, small.height), (16, 12));
    }
}
