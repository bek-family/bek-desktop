//! The computer's sound, its camera and its films for the app, by
//! GStreamer: what the phone's own hardware does for it there. Each part has
//! its own pipeline, begun as the app first asks and gone with what it was
//! for; what comes of one wakes the app's thread.

mod call;
mod camera;
mod film;
mod filming;
mod frames;
mod making;
mod microphone;
mod player;
mod sights;
mod song;

use std::time::Instant;

use apphost::{App, Cameras, Film, FilmAsk, OpenFilm};
use bek_protocol::Sense;
use bek_surface::Waker;
use gstreamer as gst;
use zbus::blocking::Connection;

use crate::inbox::Post;

/// What of the computer senses the person, and whether the app may use it:
/// none, when the person was not asked yet.
pub type Leave<'a> = &'a dyn Fn(Sense) -> Option<bool>;

/// All the app plays, records and sees.
pub struct Media {
    post: Post,
    song: song::Song,
    film: film::FilmShown,
    microphone: microphone::Microphone,
    camera: camera::Camera,
    call: call::Call,
    on_bus: player::OnBus,
}

impl Media {
    /// Nothing plays and nothing records; the camera and the microphone are
    /// not touched.
    pub fn new(post: Post) -> Self {
        if let Err(error) = gst::init() {
            log::error!("no sound and no films: {error}");
        }
        Self {
            song: song::Song::default(),
            film: film::FilmShown::default(),
            microphone: microphone::Microphone::default(),
            camera: camera::Camera::default(),
            call: call::Call::default(),
            on_bus: player::OnBus::default(),
            post,
        }
    }

    /// The app told how what it asked for goes on, before each update.
    pub fn tell(&mut self, app: &mut App) {
        app.set_audio(self.song.view());
        app.set_video_clock(self.film.clock());
        self.microphone.tell(app);
        self.camera.tell(app);
    }

    /// What the app asked for done, after each update. What needs leave that
    /// was not asked for yet is what is told: it is asked for, and the app
    /// hears of it as it has it.
    pub fn answer(&mut self, app: &mut App, leave: Leave<'_>) -> Option<Sense> {
        let waker = self.post.waker();
        self.song.answer(app, &waker);
        self.film.answer(app, &waker);
        let mut asks = self.microphone.answer(app, &waker, leave);
        asks = self.camera.answer(app, &waker, leave).or(asks);
        self.make(app);
        self.call.answer(app, (&waker, leave), &mut self.camera).or(asks)
    }

    /// The films it wants made, or looked into.
    fn make(&mut self, app: &mut App) {
        for ask in app.take_film_asks() {
            match ask {
                FilmAsk::Record { file, side } => {
                    self.camera.film_square(file, side, &self.post.waker());
                }
                FilmAsk::End { kept } => app.film_ended(self.camera.end_film(kept)),
                FilmAsk::Make(making) => making::make(making, self.post.clone()),
                FilmAsk::StopMaking(id) => making::stop(id),
                FilmAsk::Frames { file, moments, side } => {
                    making::look(file, moments, side, self.post.clone());
                }
            }
        }
    }

    /// What was decoded and seen since put on the app's page. Whether its
    /// page is to be drawn again.
    pub fn go_on(&mut self, app: &mut App) -> bool {
        if self.song.is_over() {
            app.refresh();
        }
        let film = self.film.go_on(app);
        let camera = self.camera.go_on(app);
        self.call.go_on(app, &self.camera) || film || camera
    }

    /// When it is to be looked at again though nothing woke the app: the
    /// clocks of what plays.
    pub fn next_wake(&self) -> Option<Instant> {
        self.microphone.next_wake().or(self.camera.next_wake())
    }

    /// Whether the app is to go on though nobody sees it: it plays, or
    /// speaks.
    pub fn is_heard(&self) -> bool {
        self.song.plays() || self.microphone.records() || self.call.goes_on()
    }

    /// The song paused, or on again: the keyboard's button.
    pub fn play_pause(&mut self, app: &mut App) {
        self.song.play_pause();
        app.set_audio(self.song.view());
        app.refresh();
    }

    /// What plays told to who has the keyboard's buttons; `app` is the
    /// app's name on the bus, and its title.
    pub fn tell_bus(&mut self, bus: Option<&Connection>, app: (&str, &str)) {
        self.on_bus.tell(self.song.now(), bus, app, &self.post);
    }
}

/// The cameras the computer has, as the phone names them: one at most, the
/// one that films, which a phone has on its back.
pub fn cameras() -> Cameras {
    let there = gst::init().is_ok() && camera::is_there();
    Cameras { back: there, ..Cameras::default() }
}

/// What opens a film for its first frame.
pub fn opener() -> OpenFilm {
    std::sync::Arc::new(|file| -> Option<Film> { making::first(file) })
}

/// Wakes the app's thread for what ends or fails in `pipeline`.
fn wake_at_end(pipeline: &impl gst::prelude::IsA<gst::Element>, waker: Waker) {
    use gst::prelude::*;
    let Some(bus) = pipeline.bus() else {
        return;
    };
    bus.set_sync_handler(move |_, message| {
        use gst::MessageView;
        if matches!(message.view(), MessageView::Eos(_) | MessageView::Error(_)) {
            waker.wake();
        }
        gst::BusSyncReply::Pass
    });
}

/// Whether what `pipeline` plays ended since it was last asked, or failed,
/// which is said.
fn has_ended(pipeline: &impl gst::prelude::IsA<gst::Element>) -> bool {
    use gst::prelude::*;
    let kinds = [gst::MessageType::Eos, gst::MessageType::Error];
    let Some(bus) = pipeline.bus() else {
        return false;
    };
    let Some(message) = bus.pop_filtered(&kinds) else {
        return false;
    };
    if let gst::MessageView::Error(error) = message.view() {
        log::warn!("{}: {}", pipeline.as_ref().name(), error.error());
    }
    true
}

fn millis(time: Option<gst::ClockTime>) -> u32 {
    time.map_or(0, |time| u32::try_from(time.mseconds()).unwrap_or(u32::MAX))
}
