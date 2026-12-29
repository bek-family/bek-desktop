//! Which program opens which files, for this desktop alone: GNOME's own
//! choices, beside, stay (`bek-mimeapps.list`, as the standard has a file
//! for each desktop).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use bek_protocol::folders;

use crate::Result;
use crate::programs::Program;

/// What a person chooses a program for: its name in the settings' words, and
/// its kinds, the first the one that is asked about.
pub const KINDS: [(&str, &[&str]); 7] = [
    ("web", &["x-scheme-handler/https", "x-scheme-handler/http", "text/html"]),
    ("mail", &["x-scheme-handler/mailto"]),
    ("folders", &["inode/directory"]),
    ("text", &["text/plain"]),
    ("pictures", &["image/png", "image/jpeg", "image/webp", "image/gif"]),
    ("songs", &["audio/mpeg", "audio/ogg", "audio/flac", "audio/mp4", "audio/x-wav"]),
    ("films", &["video/mp4", "video/webm", "video/x-matroska"]),
];

const GROUP: &str = "[Default Applications]";

fn own() -> PathBuf {
    folders::settings().join("bek-mimeapps.list")
}

/// The files that say it, the first the one that counts.
fn lists() -> Vec<PathBuf> {
    let settings = [own(), folders::settings().join("mimeapps.list")];
    let shares = folders::shares().into_iter().map(|share| share.join("applications"));
    let shares = shares.flat_map(|folder| {
        ["bek-mimeapps.list", "gnome-mimeapps.list", "mimeapps.list", "defaults.list"]
            .map(|name| folder.join(name))
    });
    settings.into_iter().chain(shares).collect()
}

/// The programs a list has first for each kind.
fn read(text: &str) -> BTreeMap<String, Vec<String>> {
    let inside = text.lines().map(str::trim).skip_while(|line| *line != GROUP).skip(1);
    let lines = inside.take_while(|line| !line.starts_with('['));
    let entry = |line: &str| {
        let (kind, programs) = line.split_once('=')?;
        let programs = programs.split(';').filter(|it| !it.is_empty()).map(str::to_owned);
        Some((kind.trim().to_owned(), programs.collect()))
    };
    lines.filter_map(entry).collect()
}

/// The program that opens `kind` now: the first a list names that is there,
/// else the first that says it opens it.
#[must_use]
pub fn opener<'a>(programs: &'a [Program], kind: &str) -> Option<&'a Program> {
    let named = lists().into_iter().filter_map(|list| fs::read_to_string(list).ok());
    let mut named = named.filter_map(|text| read(&text).remove(kind)).flatten();
    let there = |file: String| {
        let id = file.strip_suffix(".desktop")?;
        programs.iter().find(|program| program.id == id)
    };
    named.find_map(there).or_else(|| can_open(programs, kind).next())
}

/// The programs that say they open `kind`.
pub fn can_open<'a>(programs: &'a [Program], kind: &str) -> impl Iterator<Item = &'a Program> {
    programs.iter().filter(move |program| program.types.iter().any(|own| own == kind))
}

/// `program` opens each of `kinds` from now on.
///
/// # Errors
///
/// When it cannot be written.
pub fn choose(kinds: &[&str], program: &str) -> Result<()> {
    let text = fs::read_to_string(own()).unwrap_or_default();
    let mut chosen = read(&text);
    for kind in kinds {
        chosen.insert((*kind).to_owned(), vec![format!("{program}.desktop")]);
    }
    let lines = chosen.iter().map(|(kind, programs)| format!("{kind}={}\n", programs.join(";")));
    fs::create_dir_all(folders::settings())?;
    Ok(fs::write(own(), format!("{GROUP}\n{}", lines.collect::<String>()))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_read_in_its_own_group_only() {
        let text = "[Added Associations]\ntext/plain=no.desktop;\n\n[Default Applications]\n\
                    text/plain=a.desktop;b.desktop\nimage/png=c.desktop;\n[Other]\nx=y\n";
        let read = read(text);
        assert_eq!(read["text/plain"], ["a.desktop", "b.desktop"]);
        assert_eq!((read["image/png"].len(), read.len()), (1, 2));
    }
}
