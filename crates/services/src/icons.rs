//! Programs' icons, by their names, as the icon themes have them, the
//! person's own before the others: the one of the size asked for or the
//! nearest larger, drawn once and kept.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use bek_protocol::folders;
use resvg::{tiny_skia, usvg};

use crate::gnome;

/// The themes looked in after the person's, the first first: Ubuntu's,
/// GNOME's, and the one every program puts its own in.
const THEMES: [&str; 3] = ["Yaru", "Adwaita", "hicolor"];

/// A picture: its sides, and its pixels, RGBA, alpha premultiplied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A folder of a theme's, and the sides its icons are for.
struct Shelf {
    /// Which theme's, by its place among them: an icon of the first that has
    /// it is taken, of whatever size.
    theme: usize,
    folder: PathBuf,
    least: u32,
    most: u32,
}

/// The icons there are.
#[derive(Default)]
pub struct Icons {
    shelves: Vec<Shelf>,
    kept: HashMap<(String, u32), Option<Drawn>>,
}

impl Icons {
    /// The themes' folders looked through; their icons only as they are
    /// asked for.
    #[must_use]
    pub fn new() -> Self {
        let shares = folders::shares().into_iter().map(|share| share.join("icons"));
        let roots: Vec<PathBuf> =
            [folders::home().join(".icons")].into_iter().chain(shares).collect();
        let read = |theme: &str| {
            let path = |root: &PathBuf| root.join(theme).join("index.theme");
            roots.iter().find_map(|root| fs::read_to_string(path(root)).ok())
        };
        let mut shelves = Vec::new();
        for (theme, (named, index)) in themes(gnome::icon_theme(), read).iter().enumerate() {
            for (name, least, most) in sizes_in(index) {
                let folders = roots.iter().map(|root| root.join(named).join(&name));
                shelves.extend(folders.filter(|it| it.is_dir()).map(|folder| Shelf {
                    theme,
                    folder,
                    least,
                    most,
                }));
            }
        }
        Self { shelves, kept: HashMap::new() }
    }

    /// The icon `name` (or a file's path), `side` pixels a side; none, when
    /// there is none.
    pub fn get(&mut self, name: &str, side: u32) -> Option<&Drawn> {
        let key = (name.to_owned(), side);
        if !self.kept.contains_key(&key) {
            let drawn = self.find(name, side).and_then(|path| draw(&path, side));
            self.kept.insert(key.clone(), drawn);
        }
        self.kept.get(&key)?.as_ref()
    }

    fn find(&self, name: &str, side: u32) -> Option<PathBuf> {
        if name.is_empty() {
            return None;
        }
        if name.starts_with('/') {
            return Some(PathBuf::from(name)).filter(|path| path.is_file());
        }
        // Some name a file though they mean an icon.
        let name =
            [".png", ".svg", ".xpm"].iter().find_map(|end| name.strip_suffix(end)).unwrap_or(name);
        let in_theme = self.shelves.iter().filter_map(|shelf| {
            let path = file_in(&shelf.folder, name)?;
            let far = if side < shelf.least {
                shelf.least - side
            } else {
                // One too small is worse than one too large.
                side.saturating_sub(shelf.most) * 4
            };
            Some(((shelf.theme, far), path))
        });
        let near = in_theme.min_by_key(|(place, _)| *place).map(|(_, path)| path);
        let pixmaps = folders::shares().into_iter().map(|share| share.join("pixmaps"));
        near.or_else(|| pixmaps.into_iter().find_map(|folder| file_in(&folder, name)))
    }
}

/// The themes there are, each with its `index.theme`: `own`, those it says it
/// comes after, and [`THEMES`].
fn themes(own: Option<String>, read: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut waiting: Vec<String> = THEMES.iter().rev().map(|name| (*name).to_owned()).collect();
    waiting.extend(own);
    while let Some(name) = waiting.pop() {
        if found.iter().any(|(there, _)| *there == name) {
            continue;
        }
        let Some(index) = read(&name) else {
            continue;
        };
        let after = index.lines().find_map(|line| line.trim().strip_prefix("Inherits="));
        // The last of all is every program's own, whoever names it before.
        let after = after.unwrap_or_default().split(',').map(str::trim).rev();
        waiting.extend(after.filter(|name| !THEMES.contains(name)).map(str::to_owned));
        found.push((name, index));
    }
    found
}

fn file_in(folder: &Path, name: &str) -> Option<PathBuf> {
    let files = ["svg", "png"].map(|kind| folder.join(format!("{name}.{kind}")));
    files.into_iter().find(|file| file.is_file())
}

/// The folders an `index.theme` names, with the sides each is for: its
/// scaled ones are left, whose icons are the same drawn larger.
fn sizes_in(index: &str) -> Vec<(String, u32, u32)> {
    let mut all: Vec<(String, HashMap<&str, &str>)> = Vec::new();
    for line in index.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
            all.push((name.to_owned(), HashMap::new()));
        } else if let (Some((key, value)), Some((_, own))) = (line.split_once('='), all.last_mut())
        {
            own.insert(key.trim(), value.trim());
        }
    }
    let shelf = |(name, own): (String, HashMap<&str, &str>)| {
        let number = |key: &str| own.get(key).and_then(|value| value.parse::<u32>().ok());
        let size = number("Size")?;
        if number("Scale").unwrap_or(1) != 1 || name == "Icon Theme" {
            return None;
        }
        let (least, most) = match own.get("Type").copied() {
            Some("Fixed") => (size, size),
            Some("Scalable") => {
                (number("MinSize").unwrap_or(size), number("MaxSize").unwrap_or(size))
            }
            _ => {
                let near = number("Threshold").unwrap_or(2);
                (size.saturating_sub(near), size + near)
            }
        };
        Some((name, least, most))
    };
    all.into_iter().filter_map(shelf).collect()
}

/// The picture in `path`, its longer side `side` pixels.
#[must_use]
pub fn draw(path: &Path, side: u32) -> Option<Drawn> {
    let bytes = fs::read(path).ok()?;
    if path.extension().is_some_and(|kind| kind == "svg") {
        of_svg(&bytes, side)
    } else {
        of_pixels(&bytes, side)
    }
}

fn of_svg(bytes: &[u8], side: u32) -> Option<Drawn> {
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default(), &usvg::Resolvers::default())
        .ok()?;
    let own = tree.size();
    let scale = side as f32 / own.width().max(own.height());
    let mut pixmap = tiny_skia::Pixmap::new(side, side)?;
    let left = (side as f32 - own.width() * scale) / 2.0;
    let top = (side as f32 - own.height() * scale) / 2.0;
    let place = tiny_skia::Transform::from_scale(scale, scale).post_translate(left, top);
    resvg::render(&tree, place, &mut pixmap.as_mut());
    Some(Drawn { width: side, height: side, rgba: pixmap.take() })
}

/// A PNG's or a JPEG's bytes as a picture whose longer side is `side`.
#[must_use]
pub fn of_pixels(bytes: &[u8], side: u32) -> Option<Drawn> {
    let image = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = image.dimensions();
    let longer = width.max(height).max(1);
    let fitted = |own: u32| (own * side / longer).max(1);
    let image = if longer == side {
        image
    } else {
        let filter = image::imageops::FilterType::Lanczos3;
        image::imageops::resize(&image, fitted(width), fitted(height), filter)
    };
    let (width, height) = image.dimensions();
    Some(Drawn { width, height, rgba: premultiplied(image.into_raw()) })
}

/// Pixels with their alpha multiplied in.
#[must_use]
pub fn premultiplied(mut rgba: Vec<u8>) -> Vec<u8> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_persons_theme_comes_first_and_those_it_comes_after_before_the_usual() {
        let read = |name: &str| match name {
            "Redmi" => Some("[Icon Theme]\nInherits=White, Adwaita,hicolor".to_owned()),
            "White" => Some("[Icon Theme]\nInherits=Redmi,gone".to_owned()),
            "Yaru" | "hicolor" => Some(String::new()),
            _ => None,
        };
        let names = |own: Option<&str>| {
            let all = themes(own.map(str::to_owned), read);
            all.into_iter().map(|(name, _)| name).collect::<Vec<_>>()
        };
        assert_eq!(names(Some("Redmi")), ["Redmi", "White", "Yaru", "hicolor"]);
        assert_eq!(names(None), ["Yaru", "hicolor"]);
    }

    #[test]
    fn a_themes_folders_are_for_the_sides_they_say() {
        let index = "[Icon Theme]\nName=A\n[48x48/apps]\nSize=48\nType=Fixed\n\
                     [scalable/apps]\nSize=128\nMinSize=8\nMaxSize=512\nType=Scalable\n\
                     [48x48@2/apps]\nSize=48\nScale=2\n[32x32/apps]\nSize=32\n";
        let expected = [("48x48/apps", 48, 48), ("scalable/apps", 8, 512), ("32x32/apps", 30, 34)];
        let expected = expected.map(|(name, least, most)| (name.to_owned(), least, most));
        assert_eq!(sizes_in(index), expected);
    }

    #[test]
    fn a_drawing_is_drawn_in_the_middle_of_its_square() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <rect width="20" height="10" fill="#ff0000"/></svg>"##;
        let drawn = of_svg(svg, 40).unwrap();
        let pixel = |x: usize, y: usize| &drawn.rgba[(y * 40 + x) * 4..][..4];
        assert_eq!((pixel(20, 20), pixel(20, 2)), (&[255, 0, 0, 255][..], &[0; 4][..]));
    }
}
