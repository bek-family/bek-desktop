//! A file of the desktop's own, read and written whole: what is there is the
//! file before or the file after, never a part of one.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Why a file could not be kept.
#[derive(Debug, thiserror::Error)]
#[error("{path}: {why}")]
pub struct KeepError {
    path: PathBuf,
    why: io::Error,
}

/// What `path` says, or what is usual, when there is none or it is not to be
/// read: that is said, and the file left for the person to look at.
#[must_use]
pub fn read<T: DeserializeOwned + Default>(path: &Path) -> T {
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return T::default(),
        Err(error) => {
            log::warn!("{}: {error}", path.display());
            return T::default();
        }
    };
    serde_json::from_slice(&text).unwrap_or_else(|error| {
        log::warn!("{}: {error}", path.display());
        T::default()
    })
}

/// `value` written to `path`, its folder made.
///
/// # Errors
///
/// When the disk does not take it.
pub fn write<T: Serialize>(path: &Path, value: &T) -> Result<(), KeepError> {
    let kept = || {
        let text = serde_json::to_vec_pretty(value)?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let beside = path.with_extension(format!("{}.new", std::process::id()));
        let mut file = fs::File::create(&beside)?;
        file.write_all(&text)?;
        file.sync_all()?;
        fs::rename(&beside, path)
    };
    kept().map_err(|why: io::Error| KeepError { path: path.to_owned(), why })
}
