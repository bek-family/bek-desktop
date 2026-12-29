//! Films made of others, to be sent: cut, smaller, silent; and pictures out
//! of one. FFmpeg does it, a program of its own, on a thread of its own.

use std::collections::HashSet;
use std::ffi::OsString;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use apphost::{Film, Made, Making};
use bek_services::aside;

use crate::inbox::{Message, Post};

/// The films the app wants no more, by their numbers.
static STOPPED: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

fn is_stopped(id: u32) -> bool {
    STOPPED.lock().is_ok_and(|stopped| stopped.as_ref().is_some_and(|ids| ids.contains(&id)))
}

/// The film of that number wanted no more.
pub fn stop(id: u32) {
    if let Ok(mut stopped) = STOPPED.lock() {
        stopped.get_or_insert_default().insert(id);
    }
}

/// `making` made, how far it is told as it goes.
pub fn make(making: Making, post: Post) {
    aside("film making", move || {
        let length = making.end_ms.or_else(|| first(&making.from).map(|film| film.length_ms));
        let length = length.unwrap_or(0).saturating_sub(making.start_ms).max(1);
        let made = made(&making)
            .spawn()
            .ok()
            .map(|child| (follow(child, &making, length, &post), &making));
        let whole = made.is_some_and(|(whole, _)| whole);
        if !whole {
            _ = std::fs::remove_file(&making.to);
        }
        post.put(Message::Made(making.id, if whole { Made::Whole } else { Made::Failed }));
    });
}

/// How far it goes told until it is done; whether it is whole.
fn follow(mut child: Child, making: &Making, length: u32, post: &Post) -> bool {
    let lines = child.stdout.take().map(|out| BufReader::new(out).lines());
    for line in lines.into_iter().flatten().map_while(Result::ok) {
        if is_stopped(making.id) {
            _ = child.kill();
        }
        if let Some(done) = percent_of(&line, length) {
            post.put(Message::Made(making.id, Made::Going(done)));
        }
    }
    child.wait().is_ok_and(|status| status.success())
}

/// How much of `length` ms a line of FFmpeg's `-progress` says is done.
fn percent_of(line: &str, length: u32) -> Option<u32> {
    let micros: u64 = line.strip_prefix("out_time_us=")?.parse().ok()?;
    Some(u32::try_from((micros / 1000 * 100 / u64::from(length)).min(99)).unwrap_or(99))
}

fn made(making: &Making) -> Command {
    let seconds = |ms: u32| format!("{:.3}", f64::from(ms) / 1000.0);
    let mut film = ffmpeg();
    film.args(["-progress", "pipe:1", "-ss", &seconds(making.start_ms)]);
    if let Some(end) = making.end_ms {
        film.args(["-to", &seconds(end)]);
    }
    film.arg("-i").arg(named(&making.from));
    let side = making.side.unwrap_or(u32::MAX);
    let fitted = format!(
        "scale='if(lt(iw,ih),2*trunc(min(iw,{side})/2),-2)':'if(lt(iw,ih),-2,2*trunc(min(ih,{side})/2))'"
    );
    film.args(["-vf", &fitted, "-b:v", &making.bitrate.to_string()]);
    film.args(if making.muted {
        &["-an"][..]
    } else {
        &["-ac", "2", "-b:a", "128k", "-c:a", "aac"]
    });
    film.args(["-c:v", "libx264", "-profile:v", "main", "-pix_fmt", "yuv420p"]);
    film.args(["-movflags", "+faststart", "-f", "mp4"]).arg(named(&making.to));
    film.stdout(Stdio::piped());
    film
}

fn ffmpeg() -> Command {
    let mut command = Command::new("ffmpeg");
    command.args(["-v", "error", "-nostats", "-y"]).stdin(Stdio::null());
    command
}

/// What the film in `file` shows at each of `moments`, for the app's picture
/// beside each.
pub fn look(file: PathBuf, moments: Vec<(u32, u32)>, side: u32, post: Post) {
    aside("film pictures", move || {
        for (ms, picture) in moments {
            if let Some((size, rgba)) = shown_at(&file, ms, Some(side)) {
                post.put(Message::FilmPicture(picture, size, rgba));
            }
        }
    });
}

/// The film's first picture, and how long it is; none for one that cannot
/// be read.
pub fn first(file: &Path) -> Option<Film> {
    let ((width, height), rgba) = shown_at(file, 0, None)?;
    let mut probe = Command::new("ffprobe");
    probe.args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]);
    let said = probe.arg(named(file)).stdin(Stdio::null()).output().ok()?;
    let seconds = String::from_utf8(said.stdout).ok()?.trim().parse::<f64>().unwrap_or(0.0);
    Some(Film { width, height, rgba, length_ms: (seconds * 1000.0) as u32 })
}

fn shown_at(file: &Path, ms: u32, side: Option<u32>) -> Option<((u32, u32), Vec<u8>)> {
    let mut command = ffmpeg();
    command.args(["-ss", &format!("{:.3}", f64::from(ms) / 1000.0), "-i"]).arg(named(file));
    if let Some(side) = side {
        let fitted = format!("scale={side}:{side}:force_original_aspect_ratio=decrease");
        command.args(["-vf", &fitted]);
    }
    command.args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "pipe:1"]);
    let png = command.output().ok().filter(|out| out.status.success())?.stdout;
    let frame = image::load_from_memory(&png).ok()?.into_rgba8();
    Some((frame.dimensions(), frame.into_raw()))
}

/// `file` as FFmpeg is told of one: a name that begins as an address is a
/// file's all the same.
fn named(file: &Path) -> OsString {
    let mut named = OsString::from("file:");
    named.push(file);
    named
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_far_a_film_is_is_read_from_what_ffmpeg_says() {
        assert_eq!(percent_of("out_time_us=1500000", 3000), Some(50));
        assert_eq!(percent_of("out_time_us=9000000", 3000), Some(99), "whole only as it ends");
        assert_eq!(percent_of("progress=continue", 3000), None);
    }
}
