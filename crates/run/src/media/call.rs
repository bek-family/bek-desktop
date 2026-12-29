//! A call by the app's own server: what the microphone hears goes on the
//! line and what the other says is played, and so with what the two cameras
//! see, by VP8 as browsers have it. The echo is the line's own to take out.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use apphost::{App, CallFrame, CallPicture, FRAME, VOICE_RATE, Voice};
use bek_protocol::Sense;
use bek_services::aside;
use bek_surface::Waker;
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app::{AppSink, AppSinkCallbacks, AppSrc};

use super::Leave;
use super::camera::Camera;
use super::frames::{Frame, Last, caps_of, sink};

/// How long a frame of sound is.
const TICK: Duration = Duration::from_millis(20);
/// The longest side of a picture that is sent.
const SENT: u32 = 640;
/// How long the other's next picture is waited for before it is asked
/// whether the call goes on.
const WAITS: Duration = Duration::from_millis(200);

/// The voices of a line: a pipeline that hears, and one that speaks.
struct Voices {
    of: Voice,
    hears: gst::Pipeline,
    speaks: gst::Pipeline,
}

impl Drop for Voices {
    fn drop(&mut self) {
        _ = self.hears.set_state(gst::State::Null);
        _ = self.speaks.set_state(gst::State::Null);
    }
}

/// The pictures of a line: this side's coded, the other's decoded.
struct Pictures {
    of: CallPicture,
    size: (u32, u32),
    coder: Option<(gst::Pipeline, AppSrc)>,
    other: Last,
    over: Arc<AtomicBool>,
}

impl Drop for Pictures {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        if let Some((pipeline, _)) = &self.coder {
            _ = pipeline.set_state(gst::State::Null);
        }
    }
}

/// The app's call, if it has one.
#[derive(Default)]
pub struct Call {
    voices: Option<Voices>,
    pictures: Option<Pictures>,
}

impl Call {
    pub fn goes_on(&self) -> bool {
        self.voices.is_some()
    }

    /// The devices given to the app's line, and taken from it as it ends.
    pub fn answer(
        &mut self,
        app: &mut App,
        (waker, leave): (&Waker, Leave<'_>),
        camera: &mut Camera,
    ) -> Option<Sense> {
        let voice = app.voice();
        if self.voices.as_ref().map(|voices| &voices.of) != voice.as_ref() {
            self.voices = None;
            if let Some(voice) = voice {
                match leave(Sense::Microphone) {
                    None => return Some(Sense::Microphone),
                    Some(hears) => self.voices = Voices::new(voice, hears),
                }
            }
        }
        let pictures = app.picture();
        if self.pictures.as_ref().map(|it| &it.of) != pictures.as_ref() {
            self.pictures = pictures.map(|of| Pictures::new(of, waker));
        }
        let films = self.pictures.as_ref().is_some_and(|it| it.of.is_filmed());
        match films.then(|| leave(Sense::Camera)) {
            Some(None) => return Some(Sense::Camera),
            Some(Some(true)) => camera.turn_on(waker),
            _ => {}
        }
        None
    }

    /// What the camera sees sent, and what the other's does shown. Whether
    /// the page shows something new.
    pub fn go_on(&mut self, app: &mut App, camera: &Camera) -> bool {
        let Some(pictures) = &mut self.pictures else {
            return false;
        };
        let shape = app.camera_view().map_or((9, 16), |sight| sight.shape);
        let mut shown = false;
        if pictures.of.is_filmed()
            && let Some(own) = camera.sees(shape, SENT)
        {
            pictures.send(&own);
            shown = app.put_camera_frame(own.width, own.height, own.rgba);
        }
        pictures.of.watch(app.sees_other());
        if let Some(Frame { width, height, rgba }) = pictures.other.take() {
            app.put_other_frame(width, height, rgba);
            shown = true;
        }
        shown
    }
}

fn pipeline(line: &str) -> Option<gst::Pipeline> {
    let made = gst::parse::launch(line).map_err(|error| log::error!("no calls: {error}")).ok()?;
    made.downcast().ok()
}

impl Voices {
    fn new(of: Voice, hears: bool) -> Option<Self> {
        let caps = format!("audio/x-raw,format=S16LE,rate={VOICE_RATE},channels=1");
        let source = if hears { "autoaudiosrc" } else { "audiotestsrc is-live=true wave=silence" };
        let hearing = pipeline(&format!(
            "{source} ! audioconvert ! audioresample ! {caps} ! appsink name=heard sync=false"
        ))?;
        let speaking = pipeline(&format!(
            "appsrc name=said is-live=true do-timestamp=true format=time caps={caps} \
             max-buffers=4 leaky-type=downstream ! audioconvert ! audioresample ! autoaudiosink"
        ))?;
        let voices = Self { of, hears: hearing, speaks: speaking };
        voices.hear()?;
        voices.speak()?;
        voices.hears.set_state(gst::State::Playing).ok()?;
        voices.speaks.set_state(gst::State::Playing).ok()?;
        Some(voices)
    }

    fn hear(&self) -> Option<()> {
        let microphone = self.hears.by_name("heard")?.downcast::<AppSink>().ok()?;
        let voice = self.of.clone();
        let hears = AppSinkCallbacks::builder().new_sample(move |sink| {
            let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
            if let Some(bytes) = sample.buffer().and_then(|buffer| buffer.map_readable().ok()) {
                let pairs = bytes.as_chunks::<2>().0.iter();
                let samples: Vec<i16> = pairs.map(|two| i16::from_le_bytes(*two)).collect();
                samples.chunks(FRAME).for_each(|frame| voice.hear(frame));
            }
            Ok(gst::FlowSuccess::Ok)
        });
        microphone.set_callbacks(hears.build());
        Some(())
    }

    /// A thread that says what the other does, a frame each time one is due.
    fn speak(&self) -> Option<()> {
        let said = self.speaks.by_name("said")?.downcast::<AppSrc>().ok()?;
        let voice = self.of.clone();
        aside("call", move || {
            let (began, mut nth) = (Instant::now(), 0);
            loop {
                let mut samples = [0; FRAME];
                voice.play(&mut samples);
                let bytes: Vec<u8> = samples.iter().flat_map(|it| it.to_le_bytes()).collect();
                if said.push_buffer(gst::Buffer::from_slice(bytes)).is_err() {
                    return;
                }
                nth += 1;
                std::thread::sleep((began + TICK * nth).saturating_duration_since(Instant::now()));
            }
        });
        Some(())
    }
}

impl Pictures {
    fn new(of: CallPicture, waker: &Waker) -> Self {
        let (other, over) = (Last::default(), Arc::new(AtomicBool::new(false)));
        decode(of.clone(), &other, waker, over.clone());
        Self { of, size: (0, 0), coder: None, other, over }
    }

    /// `frame` coded, and sent as it is.
    fn send(&mut self, frame: &Frame) {
        if !self.of.is_sent() {
            return;
        }
        let size = (frame.width, frame.height);
        if self.size != size || self.coder.is_none() {
            (self.size, self.coder) = (size, self.coder_of(size));
        }
        let Some((pipeline, source)) = &self.coder else {
            return;
        };
        if let Some(coder) = pipeline.by_name("coder") {
            let bits = i32::try_from(self.of.kbits().saturating_mul(1000)).unwrap_or(i32::MAX);
            coder.set_property("target-bitrate", bits);
        }
        if self.of.takes_key() {
            source.send_event(gstreamer_video::UpstreamForceKeyUnitEvent::builder().build());
        }
        _ = source.push_buffer(gst::Buffer::from_slice(frame.rgba.clone()));
    }

    fn coder_of(&self, (width, height): (u32, u32)) -> Option<(gst::Pipeline, AppSrc)> {
        let line = "appsrc name=seen is-live=true do-timestamp=true format=time max-buffers=2 \
                    leaky-type=downstream ! videoconvert ! vp8enc name=coder deadline=1 cpu-used=8 \
                    end-usage=cbr keyframe-max-dist=300 error-resilient=partitions \
                    ! appsink name=coded sync=false";
        let pipeline = pipeline(line)?;
        let source = pipeline.by_name("seen")?.downcast::<AppSrc>().ok()?;
        source.set_caps(Some(&caps_of(width, height)?));
        let coded = pipeline.by_name("coded")?.downcast::<AppSink>().ok()?;
        let of = self.of.clone();
        let sends = AppSinkCallbacks::builder().new_sample(move |sink| {
            let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
            if let Some(buffer) = sample.buffer()
                && let Ok(bytes) = buffer.map_readable()
            {
                let key = !buffer.flags().contains(gst::BufferFlags::DELTA_UNIT);
                of.send(CallFrame { key, data: bytes.to_vec() }, Instant::now());
            }
            Ok(gst::FlowSuccess::Ok)
        });
        coded.set_callbacks(sends.build());
        pipeline.set_state(gst::State::Playing).ok()?;
        Some((pipeline, source))
    }
}

/// A thread that decodes the other's pictures into `last` until it is over.
fn decode(of: CallPicture, last: &Last, waker: &Waker, over: Arc<AtomicBool>) {
    let sink = sink(last, waker.clone());
    aside("call pictures", move || {
        let line = "appsrc name=came is-live=true do-timestamp=true format=time \
                    caps=video/x-vp8 ! vp8dec name=decoder ! videoconvert name=last";
        let Some(pipeline) = pipeline(line) else {
            return;
        };
        let (Some(source), Some(convert)) = (pipeline.by_name("came"), pipeline.by_name("last"))
        else {
            return;
        };
        let Ok(source) = source.downcast::<AppSrc>() else {
            return;
        };
        let joined = pipeline.add(&sink).is_ok() && convert.link(&sink).is_ok();
        if !joined || pipeline.set_state(gst::State::Playing).is_err() {
            return;
        }
        while !over.load(Ordering::Relaxed) {
            if let Some(frame) = of.next(WAITS)
                && source.push_buffer(gst::Buffer::from_slice(frame.data)).is_err()
            {
                of.lose();
            }
        }
        _ = pipeline.set_state(gst::State::Null);
    });
}
