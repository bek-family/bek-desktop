//! Which of its pictures a camera is asked for. Left to itself it gives the
//! first of its list, for many the smallest.

use gstreamer as gst;
use gstreamer::prelude::*;

/// The kinds of pictures read here. Most webcams give their large ones as
/// JPEGs only.
const KINDS: [&str; 2] = ["video/x-raw", "image/jpeg"];
/// The largest picture asked for, in its pixels, Full HD's: a larger one costs
/// more to be read thirty times a second than it shows.
const MOST: i64 = 1920 * 1080;
/// How many pictures a second are enough to look smooth: a camera's largest
/// may come five times a second.
const SMOOTH: f64 = 24.0;

/// One of the camera's pictures.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sight {
    kind: &'static str,
    size: (i32, i32),
    /// How many a second at most.
    rate: gst::Fraction,
}

impl Sight {
    /// Those smooth first, then the larger, then the quicker, then those that
    /// are not to be decoded.
    fn worth(&self) -> (bool, i64, i64, bool) {
        let rate = f64::from(self.rate.numer()) / f64::from(self.rate.denom().max(1));
        let thousandths = (rate * 1000.0) as i64;
        (rate >= SMOOTH, self.pixels(), thousandths, self.kind == KINDS[0])
    }

    fn pixels(&self) -> i64 {
        i64::from(self.size.0) * i64::from(self.size.1)
    }

    /// One of what a camera says it has; none, for what is not of one size.
    fn of(said: &gst::StructureRef) -> Option<Self> {
        let kind = KINDS.into_iter().find(|kind| said.name() == *kind)?;
        let size = (said.get("width").ok()?, said.get("height").ok()?);
        Some(Self { kind, size, rate: quickest(said)? })
    }
}

/// The most pictures a second of what a camera says it has.
fn quickest(said: &gst::StructureRef) -> Option<gst::Fraction> {
    if let Ok(range) = said.get::<gst::FractionRange>("framerate") {
        return Some(range.max());
    }
    if let Ok(all) = said.get::<gst::List>("framerate") {
        let rates = all.iter().filter_map(|rate| rate.get::<gst::Fraction>().ok());
        return rates
            .max_by(|one, other| one.partial_cmp(other).unwrap_or(std::cmp::Ordering::Equal));
    }
    said.get("framerate").ok()
}

/// The best of what a camera says it has: the largest that is smooth.
fn best(all: &gst::CapsRef) -> Option<Sight> {
    let sights = all.iter().filter_map(Sight::of).filter(|sight| sight.pixels() <= MOST);
    sights.max_by(|one, other| one.worth().cmp(&other.worth()))
}

/// What the camera `device` is asked for: its best picture, or any of the
/// kinds read here, where it does not say which it has. Asked for no more than
/// "anything", PipeWire finds no camera to give.
pub fn asked_of(device: &gst::Device) -> gst::Caps {
    let Some(sight) = device.caps().and_then(|all| best(&all)) else {
        return gst::Caps::from_iter(KINDS.map(gst::Structure::new_empty));
    };
    log::info!("the camera is asked for {sight:?}");
    gst::Caps::builder(sight.kind)
        .field("width", sight.size.0)
        .field("height", sight.size.1)
        .field("framerate", sight.rate)
        .build()
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn of(all: &str) -> Option<(&'static str, (i32, i32))> {
        gst::init().unwrap();
        best(&gst::Caps::from_str(all).unwrap()).map(|sight| (sight.kind, sight.size))
    }

    #[test]
    fn a_camera_is_asked_for_its_largest_smooth_picture() {
        let webcam = "video/x-raw,format=YUY2,width=640,height=480,framerate=30/1;\
            video/x-raw,format=YUY2,width=1920,height=1080,framerate=5/1;\
            image/jpeg,width=1280,height=720,framerate={(fraction)30/1,(fraction)15/1};\
            image/jpeg,width=1920,height=1080,framerate={(fraction)15/1,(fraction)30/1};\
            image/jpeg,width=3840,height=2160,framerate=30/1";
        assert_eq!(of(webcam), Some(("image/jpeg", (1920, 1080))));
    }

    #[test]
    fn one_that_is_never_smooth_gives_its_largest_and_one_of_no_size_none() {
        let slow = "video/x-raw,width=320,height=240,framerate=15/1;\
            video/x-raw,width=640,height=480,framerate=[1/1,15/1]";
        assert_eq!(of(slow), Some(("video/x-raw", (640, 480))));
        assert_eq!(of("video/x-raw,width=[1,4096],height=[1,4096],framerate=30/1"), None);
        assert_eq!(of("audio/x-raw,rate=48000"), None);
    }
}
