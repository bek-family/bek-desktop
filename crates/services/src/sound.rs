//! The computer's sound: how loud it is, what it plays by and hears by.
//! PipeWire keeps it, and is spoken to by its `PulseAudio` side through
//! `pactl`, whose answers are JSON: a program every PipeWire desktop has, and
//! no C library here.

use std::io::{BufRead as _, BufReader};
use std::process::{Command, Stdio};

use serde::Deserialize;

use crate::{Result, ServiceError, aside};

/// The loudest a slider goes, in percent of what the hardware has as loud.
pub const LOUDEST: u32 = 100;
const OUTPUT: &str = "@DEFAULT_SINK@";
const INPUT: &str = "@DEFAULT_SOURCE@";

/// Something sound is played by, or heard by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    /// PipeWire's name for it.
    pub name: String,
    /// What it is called: `Built-in Audio Analog Stereo`.
    pub title: String,
    pub percent: u32,
    pub muted: bool,
}

/// The computer's sound as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sound {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    /// The names of those in use.
    pub output: String,
    pub input: String,
}

/// What is louder, quieter or silent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Output,
    Input,
}

impl Side {
    fn words(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Side::Output => ("sink", "sinks", OUTPUT),
            Side::Input => ("source", "sources", INPUT),
        }
    }
}

impl Sound {
    /// The sound as it is now.
    ///
    /// # Errors
    ///
    /// When there is no sound server.
    pub fn read() -> Result<Self> {
        Ok(Self {
            outputs: devices(&pactl(&["-f", "json", "list", "sinks"])?)?,
            inputs: devices(&pactl(&["-f", "json", "list", "sources"])?)?,
            output: pactl(&["get-default-sink"])?.trim().to_owned(),
            input: pactl(&["get-default-source"])?.trim().to_owned(),
        })
    }

    #[must_use]
    pub fn of(&self, side: Side) -> Option<&Device> {
        let (all, name) = match side {
            Side::Output => (&self.outputs, &self.output),
            Side::Input => (&self.inputs, &self.input),
        };
        all.iter().find(|device| device.name == *name)
    }
}

/// `side` as loud as `percent`, and heard.
///
/// # Errors
///
/// When there is no sound server.
pub fn set_volume(side: Side, percent: u32) -> Result<()> {
    let (kind, _, name) = side.words();
    let percent = percent.min(LOUDEST);
    pactl(&[&format!("set-{kind}-volume"), name, &format!("{percent}%")])?;
    pactl(&[&format!("set-{kind}-mute"), name, "0"]).map(drop)
}

/// `side` silent, or heard again.
///
/// # Errors
///
/// When there is no sound server.
pub fn toggle_mute(side: Side) -> Result<()> {
    let (kind, _, name) = side.words();
    pactl(&[&format!("set-{kind}-mute"), name, "toggle"]).map(drop)
}

/// The device of that name in use from now on.
///
/// # Errors
///
/// When there is no such device.
pub fn choose(side: Side, name: &str) -> Result<()> {
    let (kind, _, _) = side.words();
    pactl(&[&format!("set-default-{kind}"), name]).map(drop)
}

/// `changed` called each time the sound is otherwise.
pub fn watch(mut changed: impl FnMut() + Send + 'static) {
    aside("sound", move || {
        let mut command = Command::new("pactl");
        command.arg("subscribe").env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped());
        let Ok(mut child) = command.spawn() else {
            return log::warn!("no pactl: how loud it is is not followed");
        };
        let lines = child.stdout.take().map(|out| BufReader::new(out).lines());
        for line in lines.into_iter().flatten().map_while(std::result::Result::ok) {
            if matters(&line) {
                changed();
            }
        }
        _ = child.wait();
    });
}

/// Whether a line of `pactl subscribe` is of a device or of which is in use,
/// not of a program that plays.
fn matters(line: &str) -> bool {
    [" on sink #", " on source #", " on server"].iter().any(|of| line.contains(of))
}

fn pactl(arguments: &[&str]) -> Result<String> {
    let said = Command::new("pactl").args(arguments).env("LC_ALL", "C").output()?;
    if !said.status.success() {
        let why = String::from_utf8_lossy(&said.stderr).trim().to_owned();
        return Err(ServiceError::Answer(why));
    }
    Ok(String::from_utf8_lossy(&said.stdout).into_owned())
}

#[derive(Deserialize)]
struct Listed {
    name: String,
    description: String,
    mute: bool,
    #[serde(default)]
    monitor_source: String,
    volume: std::collections::BTreeMap<String, Channel>,
}

#[derive(Deserialize)]
struct Channel {
    value_percent: String,
}

fn devices(json: &str) -> Result<Vec<Device>> {
    let listed: Vec<Listed> =
        serde_json::from_str(json).map_err(|error| ServiceError::Answer(error.to_string()))?;
    // What an output plays can be heard too, but is nobody's microphone.
    let real = listed
        .into_iter()
        .filter(|it| !it.name.ends_with(".monitor") || !it.monitor_source.is_empty());
    let device = |listed: Listed| {
        let loud = listed
            .volume
            .values()
            .map(|channel| channel.value_percent.trim_end_matches('%').trim().parse().unwrap_or(0));
        let percent = loud.max().unwrap_or(0);
        Device { name: listed.name, title: listed.description, percent, muted: listed.mute }
    };
    Ok(real.map(device).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_are_read_and_an_outputs_echo_is_no_microphone() {
        let json = r#"[
            {"name": "alsa_input.usb", "description": "Mikrofon", "mute": true,
             "volume": {"front-left": {"value": 1, "value_percent": "40%", "db": "x"},
                        "front-right": {"value": 1, "value_percent": "55%", "db": "x"}}},
            {"name": "alsa_output.pci.monitor", "description": "Monitor", "mute": false,
             "volume": {"mono": {"value": 1, "value_percent": "100%", "db": "x"}}}]"#;
        let found = devices(json).unwrap();
        let (name, title) = ("alsa_input.usb".to_owned(), "Mikrofon".to_owned());
        assert_eq!(found, [Device { name, title, percent: 55, muted: true }]);
    }

    #[test]
    fn a_program_that_plays_changes_no_device() {
        assert!(matters("Event 'change' on sink #56"));
        assert!(matters("Event 'change' on server #-1"));
        assert!(!matters("Event 'new' on sink-input #90"));
        assert!(!matters("Event 'change' on client #12"));
    }
}
