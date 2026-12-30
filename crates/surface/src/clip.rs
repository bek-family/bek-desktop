//! What was copied, as a keeper of the clipboard's past has it: all it was
//! offered as that is worth keeping, so that it is pasted later as it would
//! have been then.

use std::path::PathBuf;

use crate::Content;
use crate::content::{FILES, GNOME_FILES, PICTURES, SECRET, TEXTS};

/// Words with their looks, as browsers and offices copy them.
const PAGE: &str = "text/html";
/// Told with what the keeper gives back, for it to know its own.
const OWN: &str = "application/x-bek-kept";
/// The most of it kept: a picture of a large screen is about ten.
pub(crate) const MOST: u64 = 32 << 20;

/// Something copied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clip {
    /// Each type it was offered as, and its bytes as that.
    kinds: Vec<(String, Vec<u8>)>,
}

impl Clip {
    /// Of these types and bytes, as [`Clip::kinds`] had them.
    #[must_use]
    pub fn of(kinds: Vec<(String, Vec<u8>)>) -> Self {
        Self { kinds }
    }

    #[must_use]
    pub fn kinds(&self) -> &[(String, Vec<u8>)] {
        &self.kinds
    }

    fn one_of(&self, kinds: &[&str]) -> Option<&(String, Vec<u8>)> {
        self.kinds.iter().find(|(kind, _)| kinds.contains(&kind.as_str()))
    }

    #[must_use]
    pub fn text(&self) -> Option<String> {
        self.one_of(&TEXTS).map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
    }

    /// A picture's file.
    #[must_use]
    pub fn picture(&self) -> Option<&[u8]> {
        self.one_of(&PICTURES).map(|(_, bytes)| bytes.as_slice())
    }

    #[must_use]
    pub fn files(&self) -> Vec<PathBuf> {
        let list = self.one_of(&[FILES]);
        list.map(|(_, bytes)| Content::read(FILES, bytes.clone()).files).unwrap_or_default()
    }

    #[must_use]
    pub fn size(&self) -> usize {
        self.kinds.iter().map(|(_, bytes)| bytes.len()).sum()
    }

    /// Whether there is nothing in it to see: blanks are nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let blank = self.text().is_none_or(|text| text.trim().is_empty());
        blank && self.picture().is_none() && self.files().is_empty()
    }

    /// What of `offered` is asked for: one kind of words, one of pictures.
    pub(crate) fn wanted(offered: &[String]) -> Vec<String> {
        let first = |kinds: &[&str]| {
            let has = |kind: &&&str| offered.iter().any(|offer| offer == **kind);
            kinds.iter().find(has).map(|kind| (*kind).to_owned())
        };
        let each: [&[&str]; 5] = [&[FILES], &[GNOME_FILES], &TEXTS, &[PAGE], &PICTURES];
        each.into_iter().filter_map(first).collect()
    }

    /// Whether what is offered so is what the keeper gave back.
    pub(crate) fn is_own(offered: &[String]) -> bool {
        offered.iter().any(|kind| kind == OWN)
    }

    /// Whether what is offered so is not to be kept: a password.
    pub(crate) fn is_secret(offered: &[String]) -> bool {
        offered.iter().any(|kind| kind == SECRET)
    }

    /// The types it is offered as: words by every name they have.
    pub(crate) fn types(&self) -> Vec<String> {
        let words = self.one_of(&TEXTS).is_some();
        let own = self.kinds.iter().map(|(kind, _)| kind.as_str());
        let own = own.filter(|kind| !TEXTS.contains(kind));
        let texts = TEXTS.into_iter().filter(|_| words);
        own.chain(texts).chain([OWN]).map(str::to_owned).collect()
    }

    pub(crate) fn bytes(&self, kind: &str) -> Vec<u8> {
        let found = if TEXTS.contains(&kind) { self.one_of(&TEXTS) } else { self.one_of(&[kind]) };
        found.map(|(_, bytes)| bytes.clone()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(kinds: &[&str]) -> Vec<String> {
        kinds.iter().map(|kind| (*kind).to_owned()).collect()
    }

    #[test]
    fn words_are_kept_once_with_their_looks_and_given_by_every_name() {
        let offered = kinds(&["text/html", "STRING", "text/plain;charset=utf-8", "image/png"]);
        let wanted = Clip::wanted(&offered);
        assert_eq!(wanted, kinds(&["text/plain;charset=utf-8", "text/html", "image/png"]));
        let clip = Clip::of(vec![(wanted[0].clone(), b"salom".to_vec())]);
        assert!(clip.types().iter().any(|kind| kind == "UTF8_STRING"));
        assert_eq!(clip.bytes("STRING"), b"salom");
        assert!(Clip::is_own(&clip.types()) && !Clip::is_own(&offered));
    }

    #[test]
    fn blanks_are_nothing_and_files_are_something() {
        let words = |text: &str| Clip::of(vec![("text/plain".into(), text.into())]);
        assert!(words(" \n").is_empty() && !words("a").is_empty());
        let files = Clip::of(vec![(FILES.into(), b"file:///tmp/a%20b\r\n".to_vec())]);
        assert_eq!((files.is_empty(), files.files()), (false, vec![PathBuf::from("/tmp/a b")]));
    }
}
