//! What is behind the windows: a picture on each monitor, as large as it is
//! there, drawn once and then no more held by the shell.

use std::path::{Path, PathBuf};

use bek_protocol::folders;
use bek_services::icons::{Drawn, premultiplied};
use bek_surface::{Edges, Error, LayerPlace, Level, Output, SurfaceId, Wayland};
use page::Change;
use render::{Bitmap, Canvas, Color};

use crate::news::{News, Post};

/// A monitor whose picture is not there yet, or cannot be read.
const PLAIN: Color = Color::rgb(0x000C_3951);

/// A monitor's ground.
pub struct Ground {
    pub id: SurfaceId,
    pub output: Output,
    /// How large it was as its picture was last asked for.
    painted: Option<(u32, u32)>,
}

impl Ground {
    /// # Errors
    ///
    /// When the compositor has no layers.
    pub fn open(wayland: &mut Wayland, output: Output) -> Result<Self, Error> {
        let place = LayerPlace {
            name: "bek-ground".to_owned(),
            level: Level::Back,
            edges: Edges::ALL,
            keeps: -1,
            output: Some(output.clone()),
            ..LayerPlace::default()
        };
        Ok(Self { id: wayland.open_layer(&place)?, output, painted: None })
    }

    /// Whether it is of another `size` than its picture is: the compositor
    /// says a size again each time something opens over it.
    pub fn is_unlike(&mut self, size: (u32, u32)) -> bool {
        self.painted.replace(size) != Some(size)
    }

    /// `drawn` shown on it, if it is so large; a plain colour, for none.
    pub fn show(&self, wayland: &mut Wayland, size: (u32, u32), drawn: Option<&Drawn>) {
        if wayland.pixels(self.id) != Some(size) {
            return;
        }
        let mut canvas = Canvas::new(size.0, size.1);
        canvas.clear(PLAIN);
        let bitmap = drawn.and_then(|drawn| {
            Bitmap::from_premultiplied(drawn.width, drawn.height, drawn.rgba.clone())
        });
        if let Some(bitmap) = bitmap {
            canvas.draw_bitmap(&bitmap, canvas.bounds(), 1.0);
        }
        wayland.show(self.id, &canvas, &Change::whole(&canvas));
    }
}

/// The picture for a monitor of `size` read, on a thread of its own.
pub fn paint(wallpaper: Option<&PathBuf>, size: (u32, u32), post: &Post) {
    let own = Path::new(folders::DEFAULTS).join("wallpaper.jpg");
    let paths = [wallpaper.cloned(), Some(own)];
    let post = post.clone();
    bek_services::aside("wallpaper", move || {
        let drawn = paths.into_iter().flatten().find_map(|path| {
            let read = image::ImageReader::open(&path).ok()?.with_guessed_format().ok()?.decode();
            let read = read.map_err(|error| log::warn!("{}: {error}", path.display())).ok()?;
            Some(covering(&read, size))
        });
        post.put(News::Ground(size, drawn));
    });
}

/// `picture` as large as `size`, what of it is over the sides left out.
fn covering(picture: &image::DynamicImage, (width, height): (u32, u32)) -> Drawn {
    let filter = image::imageops::FilterType::Triangle;
    let rgba = picture.resize_to_fill(width, height, filter).into_rgba8().into_raw();
    Drawn { width, height, rgba: premultiplied(rgba) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_covers_a_monitor_of_another_shape() {
        let picture = image::DynamicImage::new_rgb8(400, 100);
        let drawn = covering(&picture, (90, 160));
        assert_eq!((drawn.width, drawn.height, drawn.rgba.len()), (90, 160, 90 * 160 * 4));
    }
}
