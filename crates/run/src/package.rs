//! An app's package found and checked before anything of it runs. One the
//! desktop came with is root's, in root's folder; one the person installed
//! must be signed, and named as its file is.

use std::fs;
use std::path::{Path, PathBuf};

use apphost::Manifest;
use bek_protocol::folders;

/// Why a package is not run.
#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    #[error("there is no app called {0}")]
    None(String),
    #[error("{0} cannot be read: {1}")]
    Unread(PathBuf, std::io::Error),
    #[error("{0} is not an app, or was changed after it was signed: {1}")]
    Changed(PathBuf, String),
    #[error("{0} is signed by nobody")]
    Unsigned(PathBuf),
    #[error("{0} says that it is {1}")]
    Another(PathBuf, String),
}

/// An app's package.
pub struct Package {
    pub manifest: Manifest,
    pub component: Vec<u8>,
}

/// Whose package it is, which says how far it is trusted as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Whose {
    System,
    Persons,
    /// Named by its file, by a developer who has it there.
    Developers,
}

/// The package of `app`: its name, or its file.
///
/// # Errors
///
/// When there is none, or it is not to be trusted.
pub fn find(app: &str) -> Result<Package, PackageError> {
    if app.contains('/') || Path::new(app).extension().is_some_and(|it| it == "wasm") {
        return open(Path::new(app), Whose::Developers);
    }
    // The person's own is an update of the system's.
    let own = folders::own_apps().join(format!("{app}.wasm"));
    let system = Path::new(folders::SYSTEM_APPS).join(format!("{app}.wasm"));
    let own = own.is_file().then(|| open(&own, Whose::Persons));
    match own {
        Some(Ok(package)) => Ok(package),
        // One that was spoiled on the disk does not take the system's away.
        Some(Err(error)) if system.is_file() => {
            log::warn!("{error}: the one the system came with is run");
            open(&system, Whose::System)
        }
        Some(Err(error)) => Err(error),
        None if system.is_file() => open(&system, Whose::System),
        None => Err(PackageError::None(app.to_owned())),
    }
}

fn open(path: &Path, whose: Whose) -> Result<Package, PackageError> {
    let component = fs::read(path).map_err(|why| PackageError::Unread(path.to_owned(), why))?;
    let manifest = Manifest::of_component(&component)
        .map_err(|why| PackageError::Changed(path.to_owned(), why))?;
    if whose == Whose::Persons && manifest.publisher.is_empty() {
        return Err(PackageError::Unsigned(path.to_owned()));
    }
    let named = path.file_stem().is_some_and(|stem| stem.to_string_lossy() == manifest.name);
    if whose != Whose::Developers && !named {
        return Err(PackageError::Another(path.to_owned(), manifest.name));
    }
    Ok(Package { manifest, component })
}

/// Whether the app's own look (`ui/*.css` in its package) is made for wide
/// windows too.
pub fn is_made_wide(component: &[u8]) -> bool {
    let files = package::resources::of_component(component).unwrap_or_default();
    files.iter().any(|(path, text)| {
        let is_sheet = Path::new(path).extension().is_some_and(|kind| kind == "css");
        path.starts_with("ui/") && is_sheet && page::desktop::is_made_wide(text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_no_package_is_refused() {
        let path = std::env::temp_dir().join(format!("bek-no-app-{}.wasm", std::process::id()));
        fs::write(&path, b"not wasm").unwrap();
        let refused = open(&path, Whose::Developers).err();
        assert!(matches!(refused, Some(PackageError::Changed(..))), "{refused:?}");
        fs::remove_file(path).unwrap();
        assert!(matches!(find("no-such-app"), Err(PackageError::None(_))));
    }
}
