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
    /// How many pictures it has.
    seen: AtomicU32,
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
        let seen = AtomicU32::new(0);
        Some(Self { pipeline, pictures, size, seen, loudness, before, since })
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
        if self.pictures.push_buffer(gst::Buffer::from_slice(rgba)).is_ok() {
            self.seen.fetch_add(1, Ordering::Relaxed);
        }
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

    /// Ended, and its file whole; whether it is: one without a picture is no
    /// film.
    pub fn end(self) -> bool {
        _ = self.pipeline.set_state(gst::State::Playing);
        self.pipeline.send_event(gst::event::Eos::new());
        _ = self.pictures.end_of_stream();
        let kinds = [gst::MessageType::Eos, gst::MessageType::Error];
        let ended = self.pipeline.bus().and_then(|bus| bus.timed_pop_filtered(PATIENCE, &kinds));
        let whole = ended.is_some_and(|it| matches!(it.view(), gst::MessageView::Eos(_)));
        _ = self.pipeline.set_state(gst::State::Null);
        let seen = self.seen.load(Ordering::Relaxed);
        if seen == 0 || !whole {
            log::warn!("a film of {seen} pictures did not end whole");
        }
        whole && seen > 0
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Half a second of pictures, `width` across: the film they make.
    fn film(width: u32) -> Option<Vec<u8>> {
        gst::init().expect("GStreamer");
        // A computer without the encoder makes no films, and has none to try.
        gst::ElementFactory::find("x264enc")?;
        let file = std::env::temp_dir().join(format!("bek-film-{width}-{}", std::process::id()));
        let going = Filming::new(&file, (width, 480), 1000, false).expect("a film");
        for shade in 0..15_u8 {
            let rgba = vec![shade * 16; width as usize * 480 * 4];
            going.see(&Frame { width, height: 480, rgba });
            std::thread::sleep(Duration::from_millis(33));
        }
        assert!(going.end(), "whole");
        let film = std::fs::read(&file).expect("a file");
        _ = std::fs::remove_file(file);
        Some(film)
    }

    #[test]
    fn a_film_the_camera_gave_nothing_for_is_none() {
        gst::init().expect("GStreamer");
        let file = std::env::temp_dir().join(format!("bek-film-none-{}", std::process::id()));
        if let Some(going) = Filming::new(&file, (640, 480), 1000, false) {
            assert!(!going.end());
        }
        _ = std::fs::remove_file(file);
    }

    #[test]
    fn a_film_has_its_pictures_whatever_its_width() {
        for width in [640, 235] {
            if let Some(film) = film(width) {
                let has = |name: &[u8]| film.windows(4).any(|four| four == name);
                assert!(has(b"avc1") && has(b"mdat"), "{width}: {} bytes", film.len());
            }
        }
    }
}
