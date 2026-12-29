//! Where the desktop's files are: its own, the apps', and the person's.

use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// The apps the desktop comes with, every person's; and what it comes with
/// that is no program: the compositor's settings as they are first, the
/// picture behind the windows.
const SYSTEM_APPS: &str = "/usr/share/bek/apps";
const DEFAULTS: &str = "/usr/share/bek-desktop";
/// The folders of the shared files as the phone has them, each with the
/// name the person's own has in `user-dirs.dirs`.
pub const SHARED: [(&str, &str); 5] = [
    ("Pictures", "XDG_PICTURES_DIR"),
    ("Movies", "XDG_VIDEOS_DIR"),
    ("Music", "XDG_MUSIC_DIR"),
    ("Documents", "XDG_DOCUMENTS_DIR"),
    ("Download", "XDG_DOWNLOAD_DIR"),
];

/// The person's folder.
#[must_use]
pub fn home() -> PathBuf {
    env::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// The folder a variable names, or `other` in the person's.
fn base(variable: &str, other: &str) -> PathBuf {
    let named = env::var_os(variable).map(PathBuf::from).filter(|path| path.is_absolute());
    named.unwrap_or_else(|| home().join(other))
}

/// The folder of the apps the desktop comes with; `BEK_SYSTEM_APPS` names
/// another, for the desktop run from its sources.
#[must_use]
pub fn system_apps() -> PathBuf {
    env::var_os("BEK_SYSTEM_APPS").map_or_else(|| PathBuf::from(SYSTEM_APPS), PathBuf::from)
}

/// The folder of what else it comes with; `BEK_DEFAULTS` names another.
#[must_use]
pub fn defaults() -> PathBuf {
    env::var_os("BEK_DEFAULTS").map_or_else(|| PathBuf::from(DEFAULTS), PathBuf::from)
}

/// Every program's settings of the person's.
#[must_use]
pub fn settings() -> PathBuf {
    base("XDG_CONFIG_HOME", ".config")
}

/// Every program's files of the person's: applications, icons.
#[must_use]
pub fn own_share() -> PathBuf {
    base("XDG_DATA_HOME", ".local/share")
}

/// The person's preferences and what the shell keeps between sessions.
#[must_use]
pub fn config() -> PathBuf {
    settings().join("bek-desktop")
}

/// Where the compositor of this session reads its settings, and only it: a
/// COSMIC beside has its own.
#[must_use]
pub fn compositor() -> PathBuf {
    config().join("compositor")
}

/// Bek's own files of the person's: apps, what they keep, contacts.
#[must_use]
pub fn data() -> PathBuf {
    own_share().join("bek")
}

/// What can be made again: apps compiled, icons drawn.
#[must_use]
pub fn cache() -> PathBuf {
    base("XDG_CACHE_HOME", ".cache").join("bek")
}

/// The apps the person installed.
#[must_use]
pub fn own_apps() -> PathBuf {
    data().join("apps")
}

/// What the app `name` keeps.
#[must_use]
pub fn data_of(name: &str) -> PathBuf {
    data().join("data").join(name)
}

/// The folder an app that needs `files` sees: the person's own folders under
/// the phone's names, and nothing else of theirs.
#[must_use]
pub fn shared() -> PathBuf {
    data().join("shared")
}

/// The folders all programs' files are looked for in: applications, icons,
/// the person's first.
#[must_use]
pub fn shares() -> Vec<PathBuf> {
    let own = own_share();
    let all = env::var_os("XDG_DATA_DIRS").filter(|all| !all.is_empty());
    let all = all.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut shares = vec![own];
    for folder in env::split_paths(&all).filter(|folder| folder.is_absolute()) {
        if !shares.contains(&folder) {
            shares.push(folder);
        }
    }
    shares
}

/// The person's own folders under the phone's names, linked in [`shared`].
/// A folder that is not there is made, as the first program to need it does.
///
/// # Errors
///
/// When one can neither be made nor linked.
pub fn link_shared() -> std::io::Result<PathBuf> {
    let written = std::fs::read_to_string(settings().join("user-dirs.dirs"));
    let (root, home) = (shared(), home());
    std::fs::create_dir_all(&root)?;
    for (name, variable) in SHARED {
        let target = own_folder(written.as_deref().unwrap_or(""), variable, &home)
            .unwrap_or_else(|| home.join(if name == "Movies" { "Videos" } else { name }));
        std::fs::create_dir_all(&target)?;
        link(&target, &root.join(name))?;
    }
    Ok(root)
}

/// `link` made to lead to `target`, whatever link was there; a folder there
/// is left as it is.
fn link(target: &Path, link: &Path) -> std::io::Result<()> {
    match std::fs::read_link(link) {
        Ok(now) if now == target => return Ok(()),
        Ok(_) => std::fs::remove_file(link)?,
        Err(_) if link.exists() => return Ok(()),
        Err(_) => {}
    }
    std::os::unix::fs::symlink(target, link)
}

/// The folder `variable` names in a `user-dirs.dirs`; none for one that is
/// the person's whole home, which no app is given.
fn own_folder(written: &str, variable: &str, home: &Path) -> Option<PathBuf> {
    let line =
        written.lines().find_map(|line| line.trim().strip_prefix(variable)?.strip_prefix('='));
    let path = line?.trim().trim_matches('"');
    let path = match path.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(path),
    };
    (path.is_absolute() && path != home && path.as_os_str() != OsStr::new("/")).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_persons_folders_are_read_and_their_home_is_none_of_them() {
        let written = "# made by xdg-user-dirs\nXDG_PICTURES_DIR=\"$HOME/Rasmlar\"\n\
                       XDG_MUSIC_DIR=\"/data/Music\"\nXDG_VIDEOS_DIR=\"$HOME/\"\n";
        let home = Path::new("/home/me");
        let of = |variable: &str| own_folder(written, variable, home);
        assert_eq!(of("XDG_PICTURES_DIR"), Some(PathBuf::from("/home/me/Rasmlar")));
        assert_eq!(of("XDG_MUSIC_DIR"), Some(PathBuf::from("/data/Music")));
        assert_eq!(of("XDG_VIDEOS_DIR"), None, "a folder that is turned off is the home");
        assert_eq!(of("XDG_DOCUMENTS_DIR"), None);
    }

    #[test]
    fn a_link_follows_the_folder_and_never_replaces_one() {
        let root = env::temp_dir().join(format!("bek-links-{}", std::process::id()));
        std::fs::create_dir_all(root.join("real")).unwrap();
        let at = root.join("Pictures");
        link(Path::new("/tmp/a"), &at).unwrap();
        link(Path::new("/tmp/b"), &at).unwrap();
        assert_eq!(std::fs::read_link(&at).unwrap(), Path::new("/tmp/b"));
        link(Path::new("/tmp/b"), &root.join("real")).unwrap();
        assert!(std::fs::read_link(root.join("real")).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
