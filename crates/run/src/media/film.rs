//! The app's film: its pictures put on the app's page as they are due, its
//! sound played beside them.

use apphost::{App, VideoAsk, VideoClock};
use bek_surface::Waker;
use gstreamer as gst;
use gstreamer::prelude::*;

use super::frames::{Frame, Last, sink};
use super::{has_ended, millis, wake_at_end};

struct Playing {
    player: gst::Element,
    last: Last,
    paused: bool,
    speed: f64,
}

impl Drop for Playing {
    fn drop(&mut self) {
        _ = self.player.set_state(gst::State::Null);
    }
}

/// The film the app plays, if it does.
#[derive(Default)]
pub struct FilmShown {
    playing: Option<Playing>,
}

impl FilmShown {
    pub fn answer(&mut self, app: &mut App, waker: &Waker) {
        let asks = app.take_video_asks();
        if asks.is_empty() {
            return;
        }
        for ask in asks {
            if let VideoAsk::Play(path) = &ask {
                self.playing = app.file_at(path).and_then(|file| Playing::new(&file, waker));
                if self.playing.is_none() {
                    app.video_ended();
                }
            }
            self.turn(&ask);
        }
        app.set_video_clock(self.clock());
        app.refresh();
    }

    fn turn(&mut self, ask: &VideoAsk) {
        let Some(playing) = &mut self.playing else {
            return;
        };
        match ask {
            VideoAsk::Play(_) => {}
            VideoAsk::Stop => self.playing = None,
            VideoAsk::Pause => playing.pause(true),
            VideoAsk::Resume => playing.pause(false),
            VideoAsk::Speed(percent) => playing.go(None, f64::from(*percent) / 100.0),
            VideoAsk::Seek(ms) => playing.go(Some(u64::from(*ms)), playing.speed),
            VideoAsk::Mute(mute) => playing.player.set_property("mute", *mute),
        }
    }

    pub fn clock(&self) -> VideoClock {
        let Some(playing) = &self.playing else {
            return VideoClock::default();
        };
        VideoClock {
            paused: playing.paused,
            position_ms: millis(playing.player.query_position::<gst::ClockTime>()),
            duration_ms: millis(playing.player.query_duration::<gst::ClockTime>()),
        }
    }

    /// The picture due put on the page; the app told as the film ends.
    /// Whether the page shows something new.
    pub fn go_on(&mut self, app: &mut App) -> bool {
        let Some(playing) = &self.playing else {
            return false;
        };
        let frame = playing.last.take();
        let shown = frame
            .is_some_and(|Frame { width, height, rgba }| app.put_video_frame(width, height, rgba));
        if has_ended(&playing.player) {
            app.video_ended();
            app.set_video_clock(self.clock());
            app.refresh();
        }
        shown
    }
}

impl Playing {
    fn new(file: &std::path::Path, waker: &Waker) -> Option<Self> {
        let uri = gst::glib::filename_to_uri(file, None).ok()?;
        let last = Last::default();
        let sink = sink(&last, waker.clone());
        let player = gst::ElementFactory::make("playbin3")
            .property("uri", uri.as_str())
            .property("video-sink", &sink)
            .build();
        let player = player.map_err(|error| log::error!("no films: {error}")).ok()?;
        wake_at_end(&player, waker.clone());
        player.set_state(gst::State::Playing).ok()?;
        Some(Self { player, last, paused: false, speed: 1.0 })
    }

    fn pause(&mut self, paused: bool) {
        self.paused = paused;
        let state = if paused { gst::State::Paused } else { gst::State::Playing };
        _ = self.player.set_state(state);
    }

    fn go(&mut self, ms: Option<u64>, speed: f64) {
        _ = self.player.state(gst::ClockTime::from_mseconds(500));
        let now = || self.player.query_position::<gst::ClockTime>().unwrap_or_default();
        let to = ms.map_or_else(now, gst::ClockTime::from_mseconds);
        let speed = speed.clamp(0.25, 4.0);
        let flags = gst::SeekFlags::FLUSH | gst::SeekFlags::KEY_UNIT;
        let (set, none) = (gst::SeekType::Set, gst::SeekType::None);
        if self.player.seek(speed, flags, set, to, none, gst::ClockTime::NONE).is_ok() {
            self.speed = speed;
        }
    }
}
