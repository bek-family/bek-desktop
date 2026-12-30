//! What was copied, the last first, for the person to paste again; and what
//! of it they pinned, kept on the disk between sessions.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};

use bek_protocol::folders;
use bek_services::icons::{Drawn, premultiplied};
use bek_surface::Clip;

/// The most kept besides what is pinned, and the most bytes all of it has.
const MOST: usize = 50;
const MOST_BYTES: usize = 96 << 20;
/// How large a copied picture shows in the list: across and down.
const SHOWS: (u32, u32) = (340, 120);

/// Something copied.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptClip {
    pub id: u64,
    pub clip: Arc<Clip>,
    pub pinned: bool,
    /// Its picture's name among the shell's, and its size on the page.
    pub picture: Option<(String, (u32, u32))>,
}

/// All of it that is kept.
#[derive(Debug, Default)]
pub struct Clips {
    pub kept: Vec<KeptClip>,
    last_id: u64,
}

impl Clips {
    /// `clip` was copied now. Its number, when it was not there already.
    pub fn came(&mut self, clip: Clip) -> Option<u64> {
        if let Some(at) = self.kept.iter().position(|kept| *kept.clip == clip) {
            self.kept[..=at].rotate_right(1);
            return None;
        }
        self.last_id += 1;
        let (id, clip) = (self.last_id, Arc::new(clip));
        self.kept.insert(0, KeptClip { id, clip, pinned: false, picture: None });
        Some(id)
    }

    /// Those there is no more room for taken out: the oldest.
    pub fn take_old(&mut self) -> Vec<KeptClip> {
        let (mut count, mut bytes) = (0, 0);
        self.take(|kept| {
            (count, bytes) = (count + 1, bytes + kept.clip.size());
            count > MOST || bytes > MOST_BYTES
        })
    }

    /// Those not pinned that `are` so taken out.
    pub fn take(&mut self, mut are: impl FnMut(&KeptClip) -> bool) -> Vec<KeptClip> {
        self.kept.extract_if(.., |kept| !kept.pinned && are(kept)).collect()
    }

    pub fn of(&mut self, id: u64) -> Option<&mut KeptClip> {
        self.kept.iter_mut().find(|kept| kept.id == id)
    }

    /// Those pinned in the sessions before.
    pub fn read() -> Self {
        let mut clips = Self::default();
        let folders = fs::read_dir(folder()).into_iter().flatten().flatten();
        let mut numbers: Vec<u64> =
            folders.filter_map(|entry| entry.file_name().to_str()?.parse().ok()).collect();
        numbers.sort_unstable_by(|one, other| other.cmp(one));
        for id in numbers {
            let clip = read_from(&folder().join(id.to_string()));
            let clip = Arc::new(clip);
            clips.last_id = clips.last_id.max(id);
            clips.kept.push(KeptClip { id, clip, pinned: true, picture: None });
        }
        clips
    }
}

/// Where those pinned are: a folder for each, by its number.
fn folder() -> PathBuf {
    folders::data().join("clips")
}

/// What is pinned written, for the next session; or taken off the disk.
pub fn keep(id: u64, clip: &Clip, pinned: bool) {
    let own = folder().join(id.to_string());
    let done = if pinned { write_to(&own, clip) } else { fs::remove_dir_all(&own) };
    if let Err(error) = done {
        log::warn!("what is pinned of the clipboard is not kept so: {error}");
    }
}

/// A type as a file's name; no type has a `!` in it.
fn write_to(own: &Path, clip: &Clip) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
    // What was copied is nobody else's to read.
    fs::DirBuilder::new().recursive(true).mode(0o700).create(own)?;
    for (kind, bytes) in clip.kinds() {
        let path = own.join(kind.replace('/', "!"));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        io::Write::write_all(&mut file, bytes)?;
    }
    Ok(())
}

fn read_from(own: &Path) -> Clip {
    let files = fs::read_dir(own).into_iter().flatten().flatten();
    let kinds = files.filter_map(|file| {
        let kind = file.file_name().to_str()?.replace('!', "/");
        Some((kind, fs::read(file.path()).ok()?))
    });
    Clip::of(kinds.collect())
}

/// A copied picture as the list shows it, `scale` of the screen's pixels to
/// one of the page's; and its size there.
pub fn shown(clip: &Clip, scale: f32) -> Option<(Drawn, (u32, u32))> {
    let read = image::load_from_memory(clip.picture()?);
    let picture = read.map_err(|error| log::info!("a copied picture: {error}")).ok()?;
    let side = |side: u32| (side as f32 * scale).ceil() as u32;
    let small = picture.width() <= side(SHOWS.0) && picture.height() <= side(SHOWS.1);
    let picture = if small { picture } else { picture.thumbnail(side(SHOWS.0), side(SHOWS.1)) };
    let (width, height) = (picture.width(), picture.height());
    let own = |side: u32| (side as f32 / scale).ceil() as u32;
    let rgba = premultiplied(picture.into_rgba8().into_raw());
    Some((Drawn { width, height, rgba }, (own(width), own(height))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(words: &str) -> Clip {
        Clip::of(vec![("text/plain".to_owned(), words.into())])
    }

    #[test]
    fn what_is_copied_again_comes_first_and_is_there_once() {
        let mut clips = Clips::default();
        for word in ["a", "b", "c", "a"] {
            clips.came(words(word));
        }
        let texts: Vec<_> = clips.kept.iter().filter_map(|kept| kept.clip.text()).collect();
        assert_eq!(texts, ["a", "c", "b"]);
    }

    #[test]
    fn the_oldest_go_and_those_pinned_stay() {
        let mut clips = Clips::default();
        clips.came(words("pinned"));
        clips.kept[0].pinned = true;
        for number in 0..MOST + 3 {
            clips.came(words(&number.to_string()));
        }
        assert_eq!(clips.take_old().len(), 3);
        assert_eq!(clips.kept.len(), MOST + 1);
        assert!(clips.kept.last().unwrap().pinned);
        assert_eq!(clips.take(|_| true).len(), MOST, "all but the pinned");
    }

    #[test]
    fn what_is_pinned_is_read_back_as_it_was() {
        let folder = std::env::temp_dir().join(format!("bek-clips-{}", std::process::id()));
        let clip = Clip::of(vec![("text/html".to_owned(), b"<b>a</b>".to_vec())]);
        write_to(&folder, &clip).unwrap();
        assert_eq!(read_from(&folder), clip);
        fs::remove_dir_all(folder).unwrap();
    }
}
