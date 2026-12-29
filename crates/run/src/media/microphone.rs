//! What is said near the computer recorded into a file of the app's: Ogg
//! Opus, as messengers have a voice message, or WAV, as the file is named.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use apphost::{App, RecorderAsk, Recording};
use bek_protocol::Sense;
use bek_surface::Waker;
use gstreamer as gst;
use gstreamer::prelude::*;

use super::Leave;

/// How often the app is told how loud it is and how long it has gone on.
const TOLD: Duration = Duration::from_millis(100);
/// How long the file is waited for to be whole, once it ends.
const PATIENCE: gst::ClockTime = gst::ClockTime::from_seconds(3);
/// How quiet, in decibels, is nothing at all.
const SILENCE: f64 = 50.0;

struct Going {
    pipeline: gst::Pipeline,
    loudness: Arc<AtomicU32>,
    before: Duration,
    since: Option<Instant>,
}

/// The microphone, and what it records.
#[derive(Default)]
pub struct Microphone {
    going: Option<Going>,
    /// A recording asked for before the person was: begun as they allow it.
    waits: Option<RecorderAsk>,
}

impl Microphone {
    pub fn tell(&mut self, app: &mut App) {
        if let Some(going) = &self.going {
            let ms = millis(going.length());
            let loudness = going.loudness.load(Ordering::Relaxed);
            app.set_recording(Recording { ms, paused: going.since.is_none(), loudness });
        }
    }

    pub fn answer(&mut self, app: &mut App, waker: &Waker, leave: Leave<'_>) -> Option<Sense> {
        let asks = self.waits.take().into_iter().chain(app.take_recorder_asks());
        for ask in asks.collect::<Vec<_>>() {
            match (&ask, leave(Sense::Microphone)) {
                (RecorderAsk::Start(_), None) => {
                    self.waits = Some(ask);
                    return Some(Sense::Microphone);
                }
                (RecorderAsk::Start(_), Some(false)) => app.recording_ended(0),
                (RecorderAsk::Start(file), Some(true)) => {
                    self.going = Going::new(file, waker);
                    if self.going.is_none() {
                        app.recording_ended(0);
                    }
                }
                (RecorderAsk::Pause, _) => self.hold(true),
                (RecorderAsk::Resume, _) => self.hold(false),
                (RecorderAsk::Stop, _) => {
                    let ms = self.going.take().map_or(0, Going::end);
                    app.recording_ended(ms);
                }
            }
        }
        None
    }

    fn hold(&mut self, held: bool) {
        if let Some(going) = &mut self.going {
            going.before = going.length();
            going.since = (!held).then(Instant::now);
            let state = if held { gst::State::Paused } else { gst::State::Playing };
            _ = going.pipeline.set_state(state);
        }
    }

    pub fn records(&self) -> bool {
        self.going.is_some()
    }

    pub fn next_wake(&self) -> Option<Instant> {
        self.going.as_ref()?.since.map(|_| Instant::now() + TOLD)
    }
}

impl Going {
    fn new(file: &Path, waker: &Waker) -> Option<Self> {
        let voice = file.extension().is_some_and(|kind| kind == "ogg");
        let coded = if voice { "opusenc bitrate=32000 ! oggmux" } else { "wavenc" };
        let rate = if voice { 48_000 } else { 16_000 };
        let line = format!(
            "autoaudiosrc ! audioconvert ! audioresample ! audio/x-raw,rate={rate},channels=1 \
             ! level interval=100000000 ! {coded} ! filesink name=file"
        );
        let made = gst::parse::launch(&line).map_err(|error| log::error!("no recording: {error}"));
        let pipeline = made.ok()?.downcast::<gst::Pipeline>().ok()?;
        pipeline.by_name("file")?.set_property("location", file);
        let loudness = Arc::new(AtomicU32::new(0));
        listen(&pipeline, &loudness, waker.clone());
        pipeline.set_state(gst::State::Playing).ok()?;
        Some(Self { pipeline, loudness, before: Duration::ZERO, since: Some(Instant::now()) })
    }

    fn length(&self) -> Duration {
        self.before + self.since.map_or(Duration::ZERO, |since| since.elapsed())
    }

    /// Ended, and its file whole: how long it is, or 0 when there is none.
    fn end(self) -> u32 {
        let ms = millis(self.length());
        _ = self.pipeline.set_state(gst::State::Playing);
        self.pipeline.send_event(gst::event::Eos::new());
        let kinds = [gst::MessageType::Eos, gst::MessageType::Error];
        let ended = self.pipeline.bus().and_then(|bus| bus.timed_pop_filtered(PATIENCE, &kinds));
        let whole = ended.is_some_and(|it| matches!(it.view(), gst::MessageView::Eos(_)));
        _ = self.pipeline.set_state(gst::State::Null);
        if whole { ms } else { 0 }
    }
}

/// How loud it is kept as the pipeline says it.
fn listen(pipeline: &gst::Pipeline, loudness: &Arc<AtomicU32>, waker: Waker) {
    let loudness = loudness.clone();
    let Some(bus) = pipeline.bus() else {
        return;
    };
    bus.set_sync_handler(move |_, message| {
        if let gst::MessageView::Element(element) = message.view()
            && let Some(level) = element.structure().filter(|it| it.name() == "level")
            && let Ok(peaks) = level.get::<gst::glib::ValueArray>("rms")
        {
            let decibels = peaks.iter().find_map(|peak| peak.get::<f64>().ok()).unwrap_or(-SILENCE);
            loudness.store(percent(decibels), Ordering::Relaxed);
            waker.wake();
        }
        gst::BusSyncReply::Pass
    });
}

/// Decibels under the loudest as a part of 100.
pub fn percent(decibels: f64) -> u32 {
    ((decibels + SILENCE) / SILENCE * 100.0).clamp(0.0, 100.0) as u32
}

fn millis(length: Duration) -> u32 {
    u32::try_from(length.as_millis()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loudest_is_a_hundred_and_silence_nothing() {
        assert_eq!([0.0, -25.0, -50.0, -90.0].map(percent), [100, 50, 0, 0]);
    }
}
