//! What the person had in GNOME, read once as they first come to Bek, for
//! the desktop to be theirs from the start: their dock and the programs on
//! it, and the keyboard's layouts; and their icons, each time. It is only
//! read.

use std::process::{Command, Stdio};

use bek_protocol::{Dock, Preferences};

use crate::cosmic::{self, Keyboard};

const DOCK: &str = "org.gnome.shell.extensions.dash-to-dock";
/// The settings of GNOME's that Bek has its own program for.
const OWN: [(&str, &str); 1] = [("org.gnome.Settings", "dev.bek.settings")];

/// One of the person's own settings, as Ubuntu's session has it; none where
/// there is no such.
fn get(schema: &str, key: &str) -> Option<String> {
    let mut command = Command::new("gsettings");
    command.args(["get", schema, key]).stdin(Stdio::null()).stderr(Stdio::null());
    // Not this session's layer over them.
    command.env_remove("DCONF_PROFILE").env("XDG_CURRENT_DESKTOP", "ubuntu:GNOME");
    let output = command.output().ok().filter(|output| output.status.success())?;
    Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The words in quotes of a list: `['a.desktop', 'b.desktop']`.
fn words(list: &str) -> Vec<&str> {
    list.split('\'').skip(1).step_by(2).collect()
}

/// The person's theme of icons.
#[must_use]
pub fn icon_theme() -> Option<String> {
    let theme = get("org.gnome.desktop.interface", "icon-theme")?;
    words(&theme).first().map(|name| (*name).to_owned())
}

/// The preferences with GNOME's dock and its programs, those kept already
/// after them.
pub fn take_dock(preferences: &mut Preferences) {
    let dock = Dock::default();
    let is = |key: &str| get(DOCK, key).map(|value| value == "true");
    let icon = get(DOCK, "dash-max-icon-size").and_then(|size| size.parse().ok());
    preferences.dock = Some(Dock {
        icon: icon.map_or(dock.icon, |icon: u32| icon.clamp(Dock::LEAST, Dock::MOST)),
        hides: is("dock-fixed").map_or(dock.hides, |fixed| !fixed),
        here: is("isolate-workspaces").unwrap_or(dock.here),
        trash: is("show-trash").unwrap_or(dock.trash),
        ..dock
    });
    let kept = get("org.gnome.shell", "favorite-apps").unwrap_or_default();
    preferences.pinned = pinned(&words(&kept), &preferences.pinned);
}

fn pinned(theirs: &[&str], own: &[String]) -> Vec<String> {
    let theirs = theirs.iter().map(|file| {
        let id = file.strip_suffix(".desktop").unwrap_or(file);
        OWN.iter().find(|(gnomes, _)| *gnomes == id).map_or(id, |(_, beks)| beks).to_owned()
    });
    let mut all: Vec<String> = Vec::new();
    for id in theirs.chain(own.iter().cloned()) {
        if !all.contains(&id) {
            all.push(id);
        }
    }
    all
}

/// GNOME's layouts of the keyboard taken, where the person has set none
/// here. Whether they were.
#[must_use]
pub fn take_layouts() -> bool {
    let own = cosmic::is_own(cosmic::COMP, Keyboard::KEY);
    let mut keyboard = Keyboard::read();
    let sources = get("org.gnome.desktop.input-sources", "sources").unwrap_or_default();
    let layouts = layouts(&sources);
    if own || layouts.is_empty() {
        return false;
    }
    keyboard.set_layouts(&layouts);
    let written = cosmic::write(cosmic::COMP, Keyboard::KEY, &keyboard);
    written.map_err(|error| log::error!("the layouts are not taken: {error}")).is_ok()
}

/// The layouts and their variants of `[('xkb', 'us'), ('xkb', 'ru+phonetic')]`;
/// what an input method types is none of them.
fn layouts(sources: &str) -> Vec<(String, String)> {
    let words = words(sources);
    let pairs = words.as_chunks::<2>().0.iter().filter(|[kind, _]| *kind == "xkb");
    pairs
        .map(|[_, layout]| {
            let (layout, variant) = layout.split_once('+').unwrap_or((layout, ""));
            (layout.to_owned(), variant.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn their_programs_come_first_and_each_is_there_once() {
        let list = "['google-chrome.desktop', 'org.gnome.Settings.desktop', 'a.desktop']";
        let own = ["a", "dev.bek.notes"].map(str::to_owned);
        let all = pinned(&words(list), &own);
        assert_eq!(all, ["google-chrome", "dev.bek.settings", "a", "dev.bek.notes"]);
        assert_eq!(pinned(&words("@as []"), &own), own);
    }

    #[test]
    fn layouts_are_read_with_their_variants_and_input_methods_left_out() {
        let read = layouts("[('xkb', 'us'), ('ibus', 'mozc'), ('xkb', 'ru+phonetic')]");
        let layout = |layout: &str, variant: &str| (layout.to_owned(), variant.to_owned());
        assert_eq!(read, [layout("us", ""), layout("ru", "phonetic")]);
        assert_eq!(layouts("@a(ss) []"), []);
    }
}
