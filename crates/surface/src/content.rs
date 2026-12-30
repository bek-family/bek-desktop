//! What is copied, pasted, dragged and dropped, between Bek's windows and
//! any other: words, a picture, files; and the types other programs name
//! them by.

use std::fmt::Write as _;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

pub(crate) const FILES: &str = "text/uri-list";
/// GNOME's files say with their list whether they are copied or cut.
pub(crate) const GNOME_FILES: &str = "x-special/gnome-copied-files";
pub(crate) const TEXTS: [&str; 5] =
    ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING", "TEXT"];
/// Pictures, those that lose nothing first.
pub(crate) const PICTURES: [&str; 4] = ["image/png", "image/webp", "image/jpeg", "image/bmp"];
/// What tells the keepers of the clipboard's past not to keep it: a password.
pub(crate) const SECRET: &str = "x-kde-passwordManagerHint";

/// What one program gives another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Content {
    pub text: Option<String>,
    /// A picture's file, and its type.
    pub picture: Option<(String, Vec<u8>)>,
    pub files: Vec<PathBuf>,
    /// Not to be kept by who remembers what was copied.
    pub secret: bool,
}

impl Content {
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: Some(text.into()), ..Self::default() }
    }

    #[must_use]
    pub fn files(files: Vec<PathBuf>) -> Self {
        Self { files, ..Self::default() }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_none() && self.picture.is_none() && self.files.is_empty()
    }

    /// The types it is offered as, the fullest first.
    pub(crate) fn types(&self) -> Vec<String> {
        let mut types = Vec::new();
        if !self.files.is_empty() {
            types.extend([FILES, GNOME_FILES].map(str::to_owned));
        }
        types.extend(self.picture.iter().map(|(kind, _)| kind.clone()));
        if self.text.is_some() || !self.files.is_empty() {
            types.extend(TEXTS.map(str::to_owned));
        }
        if self.secret {
            types.push(SECRET.to_owned());
        }
        types
    }

    /// Its bytes as one of those types.
    pub(crate) fn bytes(&self, kind: &str) -> Vec<u8> {
        if kind == SECRET {
            return b"secret".to_vec();
        }
        if kind == FILES {
            return uris(&self.files, "\r\n").into_bytes();
        }
        if kind == GNOME_FILES {
            return format!("copy\n{}", uris(&self.files, "\n").trim_end()).into_bytes();
        }
        if let Some((own, bytes)) = &self.picture
            && own == kind
        {
            return bytes.clone();
        }
        let paths = || {
            let names = self.files.iter().map(|file| file.to_string_lossy().into_owned());
            names.collect::<Vec<_>>().join("\n")
        };
        self.text.clone().unwrap_or_else(paths).into_bytes()
    }

    /// What of `offered` is asked for: files before a picture, and that
    /// before words.
    pub(crate) fn wanted(offered: &[String]) -> Option<String> {
        let mut order = [FILES].into_iter().chain(PICTURES).chain(TEXTS);
        order.find(|kind| offered.iter().any(|offer| offer == kind)).map(str::to_owned)
    }

    /// What came, by its type.
    pub(crate) fn read(kind: &str, bytes: Vec<u8>) -> Self {
        if kind == FILES {
            return Self::files(files_of(&String::from_utf8_lossy(&bytes)));
        }
        if PICTURES.contains(&kind) {
            return Self { picture: Some((kind.to_owned(), bytes)), ..Self::default() };
        }
        Self::text(String::from_utf8_lossy(&bytes))
    }
}

/// `files` as a list of addresses, `end` after each.
fn uris(files: &[PathBuf], end: &str) -> String {
    files.iter().fold(String::new(), |mut list, file| {
        let _ = write!(list, "{}{end}", uri_of(file));
        list
    })
}

/// A file's address: `file:///home/me/a%20b`.
#[must_use]
pub fn uri_of(file: &Path) -> String {
    let bytes = file.as_os_str().as_bytes();
    bytes.iter().fold("file://".to_owned(), |mut uri, byte| {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(byte) {
            uri.push(char::from(*byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
        uri
    })
}

/// The files of this computer in a list of addresses; its comments and what
/// is elsewhere left out.
fn files_of(list: &str) -> Vec<PathBuf> {
    list.lines().filter_map(|line| file_of(line.trim())).collect()
}

/// The file at an address, if it is on this computer.
#[must_use]
pub fn file_of(uri: &str) -> Option<PathBuf> {
    let path = uri.strip_prefix("file://")?;
    let path = &path[path.find('/')?..];
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        let coded = (byte == b'%').then(|| after.get(..2)).flatten();
        let coded =
            coded.and_then(|two| u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok());
        bytes.push(coded.unwrap_or(byte));
        rest = if coded.is_some() { &after[2..] } else { after };
    }
    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_go_as_addresses_and_come_back_as_they_were() {
        let files = vec![PathBuf::from("/home/me/Oʻzbek rasm 1%.png"), PathBuf::from("/tmp/a")];
        let content = Content::files(files.clone());
        let list = content.bytes(FILES);
        assert!(list.starts_with(b"file:///home/me/O%CA%BBzbek%20rasm%201%25.png\r\n"));
        assert_eq!(Content::read(FILES, list).files, files);
        let gnome = String::from_utf8(content.bytes(GNOME_FILES)).unwrap();
        assert_eq!((gnome.lines().next(), gnome.lines().count()), (Some("copy"), 3));
    }

    #[test]
    fn comments_and_files_elsewhere_are_left_out() {
        let list = "# copied\r\nhttps://bek.uz/a.png\r\nfile://localhost/tmp/b\r\n";
        assert_eq!(files_of(list), [PathBuf::from("/tmp/b")]);
    }

    #[test]
    fn a_file_is_wanted_before_a_picture_and_that_before_words() {
        let offered =
            |kinds: &[&str]| kinds.iter().map(|kind| (*kind).to_owned()).collect::<Vec<_>>();
        let all = offered(&["text/plain", "image/png", FILES]);
        assert_eq!(Content::wanted(&all).as_deref(), Some(FILES));
        assert_eq!(Content::wanted(&all[..2]).as_deref(), Some("image/png"));
        assert_eq!(Content::wanted(&all[..1]).as_deref(), Some("text/plain"));
        assert_eq!(Content::wanted(&offered(&["application/x-other"])), None);
    }

    #[test]
    fn a_password_says_that_it_is_one() {
        let content = Content { secret: true, ..Content::text("parol") };
        assert!(content.types().iter().any(|kind| kind == SECRET));
        assert_eq!(
            (content.bytes(SECRET), content.bytes("STRING")),
            (b"secret".to_vec(), b"parol".to_vec())
        );
        assert!(!Content::text("salom").types().iter().any(|kind| kind == SECRET));
    }
}
