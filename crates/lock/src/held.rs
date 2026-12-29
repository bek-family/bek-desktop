//! Which process is the lock: the one that holds a file in the session's
//! own folder. A second waits there for the first to end, so that a watcher
//! begun anew over a locked screen follows it to its end like the one before.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};

const LOCKED: &str = "locked";
const OPEN: &str = "open";

/// The file as the lock holds it.
pub struct Held(File);

/// The compositor's own: another session's lock is another.
fn place() -> io::Result<PathBuf> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no XDG_RUNTIME_DIR"))?;
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".to_owned());
    let display = display.rsplit('/').next().unwrap_or_default().to_owned();
    Ok(PathBuf::from(folder).join(format!("bek-lock-{display}")))
}

/// Whether a lock covers the screen, or ended without the password.
pub fn is_left() -> bool {
    place().and_then(std::fs::read_to_string).is_ok_and(|said| said == LOCKED)
}

/// This process the lock from now on; `waits` is called if another is, and
/// that one's end is waited for. None when it ended by the password: there
/// is nothing to lock any more.
///
/// # Errors
///
/// When there is no folder for the session.
pub fn take(waits: impl FnOnce()) -> io::Result<Option<Held>> {
    take_at(&place()?, waits)
}

fn take_at(path: &Path, waits: impl FnOnce()) -> io::Result<Option<Held>> {
    let mut options = OpenOptions::new();
    let mut file = options.read(true).write(true).create(true).truncate(false).open(path)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            waits();
            file.lock()?;
            let mut said = String::new();
            file.read_to_string(&mut said)?;
            if said == OPEN {
                return Ok(None);
            }
        }
        Err(TryLockError::Error(error)) => return Err(error),
    }
    let mut held = Held(file);
    held.say(LOCKED)?;
    Ok(Some(held))
}

impl Held {
    /// The password was right: whoever waits has nothing to lock.
    ///
    /// # Errors
    ///
    /// When it cannot be written.
    pub fn open(mut self) -> io::Result<()> {
        self.say(OPEN)
    }

    fn say(&mut self, word: &str) -> io::Result<()> {
        self.0.rewind()?;
        self.0.set_len(0)?;
        self.0.write_all(word.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::thread;

    /// A second lock waiting while the first `ends`: whether it locks.
    fn second_locks(name: &str, ends: impl FnOnce(Held)) -> bool {
        let path = std::env::temp_dir().join(format!("bek-held-{name}-{}", std::process::id()));
        let first = take_at(&path, || ()).expect("a file").expect("nobody has it");
        let (waiting, waits) = channel();
        let own = path.clone();
        let second = thread::spawn(move || {
            let held = take_at(&own, move || waiting.send(()).expect("heard"));
            held.expect("a file").is_some()
        });
        waits.recv().expect("it waits");
        ends(first);
        let locks = second.join().expect("it ends");
        _ = std::fs::remove_file(path);
        locks
    }

    #[test]
    fn a_lock_after_the_password_has_nothing_to_lock() {
        assert!(!second_locks("open", |held| held.open().expect("written")));
    }

    #[test]
    fn a_lock_after_one_that_fell_locks_again() {
        assert!(second_locks("fell", drop));
    }
}
