//! The desktop's own sounds, the phone's, made here rather than kept as
//! recordings: those a notification and an alarm come with (`melodies`),
//! each of notes, and a camera's shutter for a screenshot. Interleaved
//! stereo, played by PipeWire through `pacat`.

mod melodies;

use std::f64::consts::TAU;
use std::io::Write as _;
use std::process::{Child, Command, Stdio};

use crate::{Result, aside};

const RATE: u32 = 48_000;
/// How loud a sound is at its loudest, of the most a sample holds.
const LOUDNESS: f64 = 0.35;
/// How long a note takes to rise to its loudest: 5 ms, against a click.
const RISE: u32 = RATE / 200;
/// How loud the shutter is, of a tone's loudest.
const EFFECT_LOUD: f64 = 0.6;
/// A tone's name for no sound.
const NONE: &str = "none";

/// A tone: its name, what plays it, and its notes, each its beginning (in
/// steps of `step` ms), its pitch (MIDI's number: 69 is A4), its length in
/// steps and how loud it is, of 100; and how many steps the whole takes,
/// the quiet at its end too.
#[derive(Debug, PartialEq)]
pub struct Melody {
    name: &'static str,
    voice: Voice,
    step: u32,
    steps: u32,
    notes: &'static [(u32, u8, u32, u8)],
}

/// What a note is played by: how loud each of its overtones is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Voice {
    /// The note alone.
    Plain,
    Flute,
    String,
    Reed,
    Wood,
    Bell,
}

impl Voice {
    /// Its overtones: how many times higher than the note, and how loud.
    fn overtones(self) -> &'static [(f64, f64)] {
        match self {
            Voice::Plain => &[(1.0, 1.0)],
            Voice::Flute => &[(1.0, 1.0), (2.0, 0.25), (3.0, 0.08)],
            Voice::String => &[(1.0, 1.0), (2.0, 0.5), (3.0, 0.3), (4.0, 0.15)],
            Voice::Reed => &[(1.0, 1.0), (3.0, 0.35), (5.0, 0.15)],
            Voice::Wood => &[(1.0, 1.0), (4.0, 0.3), (10.0, 0.08)],
            Voice::Bell => &[(1.0, 1.0), (2.76, 0.4), (5.4, 0.15)],
        }
    }
}

impl Melody {
    /// Its samples, its loudest as loud as any tone's.
    #[must_use]
    pub fn samples(&self) -> Vec<i16> {
        let mut sound = vec![0.0; frames(self.step * self.steps)];
        for (at, pitch, steps, loud) in self.notes {
            let hz = 440.0 * 2f64.powf((f64::from(*pitch) - 69.0) / 12.0);
            let place = frames(at * self.step)..frames((at + steps) * self.step);
            if let Some(place) = sound.get_mut(place) {
                add_note(place, self.voice, hz, f64::from(*loud) / 100.0);
            }
        }
        stereo(&sound, LOUDNESS)
    }
}

/// What a tone is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Notification,
    Alarm,
}

/// The tone called `name`; none for no sound. A name there is no tone of is
/// the first's of its kind: an alarm is not to be missed for it.
#[must_use]
pub fn named(kind: Kind, name: &str) -> Option<&'static Melody> {
    let tones: &[Melody] = match kind {
        Kind::Notification => &melodies::NOTIFICATION_TONES,
        Kind::Alarm => &melodies::ALARM_TONES,
    };
    let named = tones.iter().find(|tone| tone.name == name);
    named.or(tones.first()).filter(|_| name != NONE)
}

/// Sound that plays until it ends, or until this is dropped.
pub struct Sounding(Child);

impl Drop for Sounding {
    fn drop(&mut self) {
        // Refused only when it has ended.
        _ = self.0.kill();
        _ = self.0.wait();
    }
}

/// `samples` played, `times` over.
///
/// # Errors
///
/// When there is no `pacat`.
pub fn play(samples: &[i16], times: u32) -> Result<Sounding> {
    let mut command = Command::new("pacat");
    command.args(["--playback", "--format=s16le", "--channels=2", "--client-name=Bek"]);
    command.arg(format!("--rate={RATE}")).stdin(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn()?;
    let bytes: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
    if let Some(mut to) = child.stdin.take() {
        // It ends as the program it writes to does.
        aside("a tone", move || _ = (0..times).try_for_each(|_| to.write_all(&bytes)));
    }
    Ok(Sounding(child))
}

/// How many frames `ms` take.
fn frames(ms: u32) -> usize {
    (RATE * ms / 1000) as usize
}

/// A note of `hz` added to what is in `place`, as long as that is: its
/// voice's overtones, rising quickly, then falling away to nothing by its
/// end, a higher one sooner.
fn add_note(place: &mut [f64], voice: Voice, hz: f64, loud: f64) {
    let (long, rise) = (place.len() as f64, f64::from(RISE));
    for (frame, sample) in (0..).map(f64::from).zip(place) {
        let turn = TAU * hz * frame / f64::from(RATE);
        let (gain, left) = if frame < rise {
            (frame / rise, 1.0)
        } else {
            let left = (long - frame) / (long - rise);
            (left.powi(2), left)
        };
        let overtones = voice.overtones().iter().zip(0..);
        let wave: f64 = overtones
            .map(|((times, level), nth)| (turn * times).sin() * level * left.powi(nth))
            .sum();
        *sample += wave * gain * loud;
    }
}

/// A camera's shutter, for a screenshot: two bursts of soft noise, the same
/// each time.
#[must_use]
pub fn shutter() -> Vec<i16> {
    /// The shutter opening and closing: when, for how long, in ms, and how
    /// loud; and how long both take.
    const BURSTS: [(u32, u32, f64); 2] = [(0, 30, 0.7), (70, 60, 1.0)];
    const LONG: u32 = 140;
    /// How long a burst takes to rise, in frames: 1 ms, against a click.
    const RISES: f64 = 48.0;
    let mut sound = vec![0.0; frames(LONG)];
    // Where the noise begins: any number but 0.
    let mut noise: u32 = 0x9E37_79B9;
    let mut last = 0.0;
    for (at, ms, loud) in BURSTS {
        let long = frames(ms);
        for (frame, sample) in sound.iter_mut().skip(frames(at)).take(long).enumerate() {
            // Marsaglia's xorshift; each with the one before it, softer to
            // the ear than either alone.
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let now = f64::from(noise) / f64::from(u32::MAX) * 2.0 - 1.0;
            let left = 1.0 - frame as f64 / long as f64;
            let rise = (frame as f64 / RISES).min(1.0);
            *sample = f64::midpoint(now, last) * left.powi(3) * rise * loud;
            last = now;
        }
    }
    stereo(&sound, LOUDNESS * EFFECT_LOUD)
}

/// `sound` for both sides, its loudest `loudness` of the most a sample
/// holds.
fn stereo(sound: &[f64], loudness: f64) -> Vec<i16> {
    let loudest = sound.iter().fold(0.0, |loudest: f64, sample| loudest.max(sample.abs()));
    let gain = if loudest > 0.0 { loudness * f64::from(i16::MAX) / loudest } else { 0.0 };
    sound.iter().flat_map(|sample| [(sample * gain).round() as i16; 2]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_alarm_of_no_known_tone_sounds_and_one_of_none_does_not() {
        assert_eq!(named(Kind::Alarm, "dawn").map(|tone| tone.name), Some("dawn"));
        assert!(named(Kind::Alarm, "of a later phone").is_some());
        assert!(named(Kind::Alarm, "none").is_none());
        let samples = named(Kind::Notification, "").unwrap().samples();
        let loudest = samples.iter().map(|sample| sample.unsigned_abs()).max();
        assert_eq!(loudest, Some((f64::from(i16::MAX) * LOUDNESS).round() as u16));
    }

    #[test]
    fn the_shutter_is_heard() {
        assert!(shutter().iter().any(|sample| sample.unsigned_abs() > 1000));
    }
}
