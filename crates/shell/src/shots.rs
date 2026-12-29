//! Pictures of the screen: cut, kept among the person's pictures, put on the
//! clipboard, and told of.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use bek_protocol::folders;
use bek_surface::Picture;

use crate::news::{News, Post};

/// A box of a picture's pixels: left, top, width, height.
pub type Cut = (u32, u32, u32, u32);

/// A box drawn on a page of `size` as the pixels of `picture` under it.
#[must_use]
pub fn cut_of(
    ((x, y), (across, down)): ((f32, f32), (f32, f32)),
    size: (u32, u32),
    picture: &Picture,
) -> Cut {
    let scale = |at: f32, own: u32, whole: u32| {
        let at = at / own.max(1) as f32 * whole as f32;
        (at.round().max(0.0) as u32).min(whole)
    };
    let (left, right) = (scale(x, size.0, picture.width), scale(x + across, size.0, picture.width));
    let (top, foot) = (scale(y, size.1, picture.height), scale(y + down, size.1, picture.height));
    (left, top, (right - left).max(1), (foot - top).max(1))
}

/// `picture`, or `cut` of it, kept in a file named by `name`, and put on the
/// clipboard, on a thread of its own.
pub fn keep(picture: Arc<Picture>, cut: Option<Cut>, name: String, post: &Post) {
    let post = post.clone();
    bek_services::aside("screenshot", move || {
        let whole = (0, 0, picture.width, picture.height);
        let news = match written(&picture, cut.unwrap_or(whole), &name) {
            Ok(path) => {
                copy(&path);
                News::Shot(path)
            }
            Err(error) => {
                log::error!("the picture is not kept: {error}");
                News::Failed("shot-failed")
            }
        };
        post.put(news);
    });
}

fn written(picture: &Picture, cut: Cut, name: &str) -> Result<PathBuf, image::ImageError> {
    let folder = folders::link_shared()?.join("Pictures");
    let folder = std::fs::canonicalize(folder)?.join("Screenshots");
    std::fs::create_dir_all(&folder)?;
    let (left, top, width, height) = cut;
    let rgba = image::RgbaImage::from_raw(picture.width, picture.height, picture.rgba.clone());
    let rgba = rgba.ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidData))?;
    let cut = image::imageops::crop_imm(&rgba, left, top, width, height).to_image();
    let path = folder.join(format!("{name}.png"));
    cut.save_with_format(&path, image::ImageFormat::Png)?;
    Ok(path)
}

/// A file's picture on the clipboard: by a program of its own, for the shell
/// has the clipboard only while the person is on it.
fn copy(path: &Path) {
    let Ok(file) = std::fs::File::open(path) else {
        return;
    };
    let mut command = Command::new("wl-copy");
    command.args(["--type", "image/png"]).stdin(file).stdout(Stdio::null());
    if let Err(error) = command.status() {
        log::warn!("the picture is not on the clipboard: {error}");
    }
}

/// Files on the clipboard, by their addresses, for a file manager to paste.
pub fn copy_files(uris: &[String]) {
    let list = uris.join("\r\n");
    bek_services::aside("clipboard", move || {
        let mut command = Command::new("wl-copy");
        command.args(["--type", "text/uri-list"]).arg("--").arg(list).stdout(Stdio::null());
        if let Err(error) = command.status() {
            log::warn!("the files are not on the clipboard: {error}");
        }
    });
}

/// Words on the clipboard, by the same program.
pub fn copy_words(words: String) {
    bek_services::aside("clipboard", move || {
        let done = Command::new("wl-copy").arg("--").arg(words).stdout(Stdio::null()).status();
        if let Err(error) = done {
            log::warn!("the words are not on the clipboard: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_on_the_page_is_the_pixels_under_it_at_any_scale() {
        let picture = Picture { width: 3840, height: 2160, rgba: Vec::new() };
        let cut = cut_of(((100.0, 50.0), (200.0, 100.0)), (2560, 1440), &picture);
        assert_eq!(cut, (150, 75, 300, 150));
        let over = cut_of(((2500.0, 1400.0), (500.0, 500.0)), (2560, 1440), &picture);
        assert_eq!(over, (3750, 2100, 90, 60), "past the edges");
    }
}
