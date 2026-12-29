//! What the camera sees and the microphone hears put into a film's file, as
//! phones make them: H.264 with AAC in MP4.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::AppSrc;

use super::frames::{Frame, caps_of};
use super::microphone::percent;

/// How long the file is waited for to be whole, once it ends.
const PATIENCE: gst::ClockTime = gst::ClockTime::from_seconds(5);

/// A film being recorded.
pub struct Filming {
    pipeline: gst::Pipeline,
    pictures: AppSrc,
    size: (u32, u32),
    loudness: Arc<AtomicU32>,
    before: Duration,
    since: Option<Instant>,
}

impl Filming {
    /// A film of pictures of `size` begun in `file`, at `kbits` a second,
    /// heard by the microphone when it may be.
    pub fn new(file: &Path, size: (u32, u32), kbits: u32, hears: bool) -> Option<Self> {
        // H.264 has two pixels at once, across and down.
        let size = (size.0 & !1, size.1 & !1);
        let sound = "autoaudiosrc ! audioconvert ! audioresample ! audio/x-raw,rate=48000,channels=1 \
                     ! level interval=100000000 ! queue ! avenc_aac bitrate=64000 ! aacparse ! mux.";
        let line = format!(
            "appsrc name=pictures ! queue ! videoconvert ! x264enc speed-preset=veryfast \
             tune=zerolatency bitrate={kbits} key-int-max=60 ! video/x-h264,profile=main \
             ! h264parse ! mp4mux name=mux faststart=true ! filesink name=file {}",
            if hears { sound } else { "" }
        );
        let made = gst::parse::launch(&line).map_err(|error| log::error!("no films: {error}"));
        let pipeline = made.ok()?.downcast::<gst::Pipeline>().ok()?;
        pipeline.by_name("file")?.set_property("location", file);
        let pictures = pipeline.by_name("pictures")?.downcast::<AppSrc>().ok()?;
        pictures.set_caps(Some(&caps_of(size.0, size.1)?));
        pictures.set_format(gst::Format::Time);
        pictures.set_is_live(true);
        pictures.set_do_timestamp(true);
        let loudness = Arc::new(AtomicU32::new(0));
        hear(&pipeline, &loudness);
        pipeline.set_state(gst::State::Playing).ok()?;
        let (before, since) = (Duration::ZERO, Some(Instant::now()));
        Some(Self { pipeline, pictures, size, loudness, before, since })
    }

    /// `frame` its next picture; one of another size is none of its.
    pub fn see(&self, frame: &Frame) {
        let (width, height) = self.size;
        if self.since.is_none() || frame.width < width || frame.height < height {
            return;
        }
        let row = frame.width as usize * 4;
        let rows = frame.rgba.chunks(row).take(height as usize);
        let rgba: Vec<u8> = rows.flat_map(|line| &line[..width as usize * 4]).copied().collect();
        _ = self.pictures.push_buffer(gst::Buffer::from_slice(rgba));
    }

    pub fn hold(&mut self, held: bool) {
        self.before = self.length();
        self.since = (!held).then(Instant::now);
        let state = if held { gst::State::Paused } else { gst::State::Playing };
        _ = self.pipeline.set_state(state);
    }

    pub fn length(&self) -> Duration {
        self.before + self.since.map_or(Duration::ZERO, |since| since.elapsed())
    }

    pub fn loudness(&self) -> u32 {
        self.loudness.load(Ordering::Relaxed)
    }

    /// Ended, and its file whole; whether it is.
    pub fn end(self) -> bool {
        _ = self.pipeline.set_state(gst::State::Playing);
        self.pipeline.send_event(gst::event::Eos::new());
        _ = self.pictures.end_of_stream();
        let kinds = [gst::MessageType::Eos, gst::MessageType::Error];
        let ended = self.pipeline.bus().and_then(|bus| bus.timed_pop_filtered(PATIENCE, &kinds));
        let whole = ended.is_some_and(|it| matches!(it.view(), gst::MessageView::Eos(_)));
        _ = self.pipeline.set_state(gst::State::Null);
        whole
    }
}

fn hear(pipeline: &gst::Pipeline, loudness: &Arc<AtomicU32>) {
    let loudness = loudness.clone();
    let Some(bus) = pipeline.bus() else {
        return;
    };
    bus.set_sync_handler(move |_, message| {
        if let gst::MessageView::Element(element) = message.view()
            && let Some(level) = element.structure().filter(|it| it.name() == "level")
            && let Ok(loud) = level.get::<gst::glib::ValueArray>("rms")
            && let Some(decibels) = loud.iter().find_map(|loud| loud.get::<f64>().ok())
        {
            loudness.store(percent(decibels), Ordering::Relaxed);
        }
        gst::BusSyncReply::Pass
    });
}
