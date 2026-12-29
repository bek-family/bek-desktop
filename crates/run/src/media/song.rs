//! The app's song: played whole by the computer, paused, moved in, louder
//! and quicker at its own pitch.

use std::path::PathBuf;

use apphost::{App, AudioAsk, AudioView};
use bek_surface::Waker;
use gstreamer as gst;
use gstreamer::prelude::*;

use super::player::Now;
use super::{has_ended, millis, wake_at_end};

/// How loud a song is at first, in percent: as the computer's own volume has
/// it.
const VOLUME: u8 = 100;

/// What plays.
struct Playing {
    player: gst::Element,
    /// As the app names it, and where it is.
    path: String,
    file: PathBuf,
    paused: bool,
    speed: f64,
    /// Moved to once it knows how long it is, when it was asked before.
    ended: bool,
}

impl Drop for Playing {
    fn drop(&mut self) {
        _ = self.player.set_state(gst::State::Null);
    }
}

/// The song, and how loud it plays.
pub struct Song {
    playing: Option<Playing>,
    volume: u8,
}

impl Default for Song {
    fn default() -> Self {
        Self { playing: None, volume: VOLUME }
    }
}

impl Song {
    pub fn answer(&mut self, app: &mut App, waker: &Waker) {
        let asks = app.take_audio_asks();
        if asks.is_empty() {
            return;
        }
        for ask in asks {
            match ask {
                AudioAsk::Play(path) => {
                    let file = app.file_at(&path);
                    let volume = self.volume;
                    self.playing = file.and_then(|file| Playing::new(path, file, volume, waker));
                }
                ask => self.turn(&ask),
            }
        }
        app.set_audio(self.view());
        app.refresh();
    }

    fn turn(&mut self, ask: &AudioAsk) {
        if let AudioAsk::Volume(percent) = ask {
            self.volume = (*percent).min(100);
        }
        let Some(playing) = &mut self.playing else {
            return;
        };
        match ask {
            AudioAsk::Stop => self.playing = None,
            AudioAsk::Pause => playing.pause(true),
            AudioAsk::Resume => playing.pause(false),
            AudioAsk::Seek(ms) => playing.go(Some(u64::from(*ms)), playing.speed),
            AudioAsk::Speed(percent) => playing.go(None, f64::from(*percent) / 100.0),
            AudioAsk::Volume(percent) => {
                playing.player.set_property("volume", f64::from(*percent) / 100.0);
            }
            AudioAsk::Play(_) => {}
        }
    }

    pub fn view(&self) -> AudioView {
        let volume = self.volume;
        let Some(playing) = &self.playing else {
            return AudioView { volume, ..AudioView::default() };
        };
        AudioView {
            playing: Some(playing.path.clone()),
            paused: playing.paused,
            position_ms: millis(playing.player.query_position::<gst::ClockTime>()),
            duration_ms: millis(playing.player.query_duration::<gst::ClockTime>()),
            ended: playing.ended,
            volume,
        }
    }

    /// Whether the song came to its end since it was last asked.
    pub fn is_over(&mut self) -> bool {
        let Some(playing) = self.playing.as_mut().filter(|playing| !playing.ended) else {
            return false;
        };
        playing.ended = has_ended(&playing.player);
        playing.ended
    }

    pub fn plays(&self) -> bool {
        self.playing.as_ref().is_some_and(|playing| !playing.paused && !playing.ended)
    }

    pub fn play_pause(&mut self) {
        if let Some(playing) = &mut self.playing {
            playing.pause(!playing.paused);
        }
    }

    /// What plays, for others to show: its file's name, for a title.
    pub fn now(&self) -> Option<Now> {
        let playing = self.playing.as_ref().filter(|playing| !playing.ended)?;
        let title = playing.file.file_stem()?.to_string_lossy().into_owned();
        let length_ms = millis(playing.player.query_duration::<gst::ClockTime>());
        Some(Now { title, plays: !playing.paused, length_ms })
    }
}

impl Playing {
    fn new(path: String, file: PathBuf, volume: u8, waker: &Waker) -> Option<Self> {
        let uri = gst::glib::filename_to_uri(&file, None).ok()?;
        let player = gst::ElementFactory::make("playbin3").property("uri", uri.as_str());
        let player = player.property("volume", f64::from(volume) / 100.0).build();
        let player = player.map_err(|error| log::error!("no songs: {error}")).ok()?;
        // A song's cover is not shown here, and a quicker song keeps its pitch.
        player.set_property_from_str("flags", "audio+soft-volume");
        if let Ok(tempo) = gst::ElementFactory::make("scaletempo").build() {
            player.set_property("audio-filter", tempo);
        }
        wake_at_end(&player, waker.clone());
        player.set_state(gst::State::Playing).ok()?;
        Some(Self { player, path, file, paused: false, speed: 1.0, ended: false })
    }

    fn pause(&mut self, paused: bool) {
        self.paused = paused;
        let state = if paused { gst::State::Paused } else { gst::State::Playing };
        _ = self.player.set_state(state);
    }

    /// Moved to `ms` into it, or left where it is, played at `speed`.
    fn go(&mut self, ms: Option<u64>, speed: f64) {
        // Until it begins there is nowhere to move to.
        _ = self.player.state(gst::ClockTime::from_mseconds(500));
        let now = || self.player.query_position::<gst::ClockTime>().unwrap_or_default();
        let to = ms.map_or_else(now, gst::ClockTime::from_mseconds);
        let speed = speed.clamp(0.25, 4.0);
        let flags = gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE;
        let (set, none) = (gst::SeekType::Set, gst::SeekType::None);
        let moved = self.player.seek(speed, flags, set, to, none, gst::ClockTime::NONE);
        if moved.is_ok() {
            (self.speed, self.ended) = (speed, false);
        }
    }
}
