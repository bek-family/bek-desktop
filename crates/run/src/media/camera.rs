//! The computer's camera as the app sees by it: its view on the page, photos
//! and films of it among the person's own, codes in it read.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use apphost::{App, CameraAsk, Filming as Told, PLAIN, Sight};
use bek_protocol::{Sense, folders};
use bek_surface::Waker;
use gstreamer as gst;
use gstreamer::prelude::*;
use jiff::Zoned;

use super::Leave;
use super::filming::Filming;
use super::frames::{Frame, Last, cut, sink};

/// The longest side of a view on the page: more is only drawn smaller.
const VIEW: u32 = 1280;
/// As large as the camera has it.
const WHOLE: u32 = u32::MAX;
/// How often the codes in the view are looked for, and how often the app is
/// told how its film goes on.
const LOOKS: Duration = Duration::from_millis(400);
/// What a film of the camera's, and one to be sent, take a second.
const FILM_KBITS: u32 = 6000;
const SENT_KBITS: u32 = 1000;
const QUALITY: u8 = 92;

/// The camera on.
struct On {
    pipeline: gst::Pipeline,
    last: Last,
}

impl Drop for On {
    fn drop(&mut self) {
        _ = self.pipeline.set_state(gst::State::Null);
    }
}

/// A film of what it sees: where, and in what shape.
struct Film {
    file: PathBuf,
    going: Filming,
    shape: (u32, u32),
    /// A square one is a message's, whose app is told of it otherwise.
    square: Option<u32>,
}

/// The computer's camera.
#[derive(Default)]
pub struct Camera {
    on: Option<On>,
    /// Whether it was tried, and is not there or taken by another.
    failed: bool,
    seen: Option<Frame>,
    sight: Sight,
    film: Option<Film>,
    /// A square film asked for before there was a picture for its size.
    begins: Option<(PathBuf, u32)>,
    looked: Option<Instant>,
}

/// Whether the computer has a camera.
pub fn is_there() -> bool {
    device().is_some()
}

/// The first camera there is, PipeWire's or the kernel's.
fn device() -> Option<gst::Device> {
    let monitor = gst::DeviceMonitor::new();
    monitor.add_filter(Some("Video/Source"), None)?;
    monitor.start().ok()?;
    let device = monitor.devices().into_iter().next();
    monitor.stop();
    device
}

impl Camera {
    /// The app told how its film goes on, before its update.
    pub fn tell(&mut self, app: &mut App) {
        let Some(film) = &self.film else {
            return;
        };
        let loudness = film.going.loudness();
        if film.square.is_some() {
            let ms = u32::try_from(film.going.length().as_millis()).unwrap_or(u32::MAX);
            app.set_film(Told { ms, loudness });
        } else {
            app.set_loudness(Some(loudness));
        }
    }

    /// The camera on while the app sees by it, and what it asked of it done.
    pub fn answer(&mut self, app: &mut App, waker: &Waker, leave: Leave<'_>) -> Option<Sense> {
        let sight = app.camera_view();
        match (sight, leave(Sense::Camera)) {
            (Some(_), None) => return Some(Sense::Camera),
            (Some(sight), Some(true)) => {
                self.sight = sight;
                self.turn_on(waker);
            }
            _ => self.turn_off(),
        }
        // As on the phone, a video has its sound by the camera's leave, unless
        // the microphone was refused by itself.
        let hears = leave(Sense::Microphone) != Some(false);
        for ask in app.take_camera_asks() {
            self.does(app, ask, hears);
        }
        None
    }

    /// On, for the app's page or a call.
    pub fn turn_on(&mut self, waker: &Waker) {
        if self.on.is_none() && !self.failed {
            self.on = On::new(waker);
            self.failed = self.on.is_none();
        }
    }

    pub fn turn_off(&mut self) {
        if self.film.is_none() {
            (self.on, self.seen, self.failed) = (None, None, false);
        }
    }

    fn does(&mut self, app: &mut App, ask: CameraAsk, hears: bool) {
        match ask {
            CameraAsk::Take => {
                let photo = self.seen.as_ref().and_then(|seen| self.shaped(seen, WHOLE));
                if let Some(name) = photo.and_then(|photo| keep_photo(&photo)) {
                    app.set_camera_last(name);
                }
                app.refresh();
            }
            CameraAsk::StartVideo => self.film_view(app, hears),
            CameraAsk::StopVideo => {
                let name = self.film.as_ref().and_then(|film| film.file.file_name());
                let name = name.map(|name| name.to_string_lossy().into_owned());
                if self.end_film(true) > 0
                    && let Some(name) = name
                {
                    app.set_camera_last(name);
                }
                app.refresh();
            }
            CameraAsk::PauseVideo | CameraAsk::ResumeVideo => {
                if let Some(film) = &mut self.film {
                    film.going.hold(ask == CameraAsk::PauseVideo);
                }
            }
            // There is one, and it is both.
            CameraAsk::UseFront(_) => {}
        }
    }

    fn film_view(&mut self, app: &mut App, hears: bool) {
        let view = self.seen.as_ref().and_then(|seen| self.shaped(seen, VIEW));
        let begun = view.and_then(|view| {
            let file = folders::shared().join("Movies").join(named("VID", "mp4"));
            let size = (view.width, view.height);
            let going = Filming::new(&file, size, FILM_KBITS, hears)?;
            Some(Film { file, going, shape: self.sight.shape, square: None })
        });
        if begun.is_none() {
            app.stop_recording();
            app.refresh();
        }
        self.film = begun;
    }

    /// A square of what the camera sees, `side` pixels, recorded into `file`
    /// for a message, from its next picture on.
    pub fn film_square(&mut self, file: PathBuf, side: u32, waker: &Waker) {
        self.turn_on(waker);
        self.begins = Some((file, side));
    }

    /// The film ended: how long it is, or 0 when there is none, or it is not
    /// `kept`.
    pub fn end_film(&mut self, kept: bool) -> u32 {
        self.begins = None;
        let Some(film) = self.film.take() else {
            return 0;
        };
        let ms = u32::try_from(film.going.length().as_millis()).unwrap_or(u32::MAX);
        if film.going.end() && kept {
            return ms;
        }
        _ = std::fs::remove_file(&film.file);
        0
    }

    /// The camera's next picture put on the page, and into the film. Whether
    /// the page shows something new.
    pub fn go_on(&mut self, app: &mut App) -> bool {
        let Some(frame) = self.on.as_ref().and_then(|on| on.last.take()) else {
            return false;
        };
        if let Some((file, side)) = self.begins.take() {
            let going = Filming::new(&file, (side, side), SENT_KBITS, true);
            self.film = going.map(|going| Film { file, going, shape: (1, 1), square: Some(side) });
        }
        if let Some(film) = &self.film
            && let Some(picture) =
                cut(&frame, film.shape, self.sight.zoom, film.square.unwrap_or(VIEW))
        {
            film.going.see(&picture);
        }
        let view = self.shaped(&frame, VIEW);
        if let Some(whole) = self.shaped(&frame, WHOLE) {
            app.set_photo_size((whole.width, whole.height));
        }
        self.look(app, &frame);
        self.seen = Some(frame);
        view.is_some_and(|view| app.put_camera_frame(view.width, view.height, view.rgba))
    }

    fn look(&mut self, app: &mut App, frame: &Frame) {
        let due = self.looked.is_none_or(|at| at.elapsed() >= LOOKS);
        if app.reads_codes() && due {
            app.give_code(apphost::code_in(frame.width, frame.height, &frame.rgba));
            self.looked = Some(Instant::now());
        }
    }

    /// What it sees now, in `shape`, for a call; none before its first
    /// picture.
    pub fn sees(&self, shape: (u32, u32), most: u32) -> Option<Frame> {
        cut(self.seen.as_ref()?, shape, PLAIN, most)
    }

    fn shaped(&self, frame: &Frame, most: u32) -> Option<Frame> {
        cut(frame, self.sight.shape, self.sight.zoom, most)
    }

    pub fn next_wake(&self) -> Option<Instant> {
        self.film.as_ref().map(|_| Instant::now() + LOOKS)
    }
}

impl On {
    fn new(waker: &Waker) -> Option<Self> {
        let source = device()?.create_element(None).ok()?;
        let (pipeline, last) = (gst::Pipeline::new(), Last::default());
        let element = |name: &str| gst::ElementFactory::make(name).build().ok();
        // Most webcams give their large pictures as JPEGs only.
        let (decode, convert) = (element("decodebin3")?, element("videoconvert")?);
        // Asked for no more than "anything", PipeWire finds no camera to give.
        let kinds = ["video/x-raw", "image/jpeg"].map(gst::Structure::new_empty);
        let pictures = element("capsfilter")?;
        pictures.set_property("caps", gst::Caps::from_iter(kinds));
        let sink = sink(&last, waker.clone());
        let sink = sink.upcast_ref::<gst::Element>();
        pipeline.add_many([&source, &pictures, &decode, &convert, sink]).ok()?;
        gst::Element::link_many([&source, &pictures, &decode]).ok()?;
        convert.link(sink).ok()?;
        let into = convert.static_pad("sink")?;
        decode.connect_pad_added(move |_, pad| {
            if !into.is_linked()
                && let Err(error) = pad.link(&into)
            {
                log::warn!("the camera's pictures are not understood: {error}");
            }
        });
        pipeline.set_state(gst::State::Playing).ok()?;
        Some(Self { pipeline, last })
    }
}

/// A photo kept among the person's pictures; its name.
fn keep_photo(photo: &Frame) -> Option<String> {
    let name = named("IMG", "jpg");
    let path = folders::shared().join("Pictures").join(&name);
    write_photo(photo, &path).map_err(|error| log::error!("{}: {error}", path.display())).ok()?;
    Some(name)
}

fn write_photo(photo: &Frame, path: &Path) -> Result<(), image::ImageError> {
    let rgb: Vec<u8> =
        photo.rgba.as_chunks::<4>().0.iter().flat_map(|it| [it[0], it[1], it[2]]).collect();
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(file, QUALITY);
    let kind = image::ExtendedColorType::Rgb8;
    image::ImageEncoder::write_image(encoder, &rgb, photo.width, photo.height, kind)
}

/// A photo's or a film's name, as the phone names them: by its moment.
fn named(kind: &str, ending: &str) -> String {
    format!("{kind}_{}.{ending}", Zoned::now().strftime("%Y%m%d_%H%M%S"))
}
