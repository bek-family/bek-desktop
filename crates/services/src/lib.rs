//! What the desktop asks of the system, without any page: the session's and
//! the system's D-Bus services, sound, icons, and the programs there are.
//! What each says is read into plain values here, so that it is tested
//! without the service.

pub mod bluetooth;
pub mod cosmic;
pub mod gnome;
pub mod icons;
pub mod installed;
pub mod leave;
pub mod load;
pub mod network;
pub mod notices;
pub mod notifying;
pub mod object;
pub mod openers;
pub mod person;
pub mod place;
pub mod players;
pub mod portal;
pub mod power;
pub mod programs;
pub mod shortcuts;
pub mod sound;
pub mod store;
pub mod themes;
pub mod tones;
pub mod tray;

/// Why a service did not do what it was asked.
#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error("D-Bus: {0}")]
    Bus(#[from] zbus::Error),
    #[error("D-Bus: {0}")]
    Call(#[from] zbus::fdo::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("it answered what is not understood: {0}")]
    Answer(String),
    /// A network's, as it was joined.
    #[error("its password is not right")]
    WrongWord,
}

pub type Result<T> = std::result::Result<T, ServiceError>;

/// `work` on a thread of its own, named for who looks at them.
pub fn aside(name: &str, work: impl FnOnce() + Send + 'static) {
    if let Err(error) = std::thread::Builder::new().name(name.to_owned()).spawn(work) {
        log::error!("no thread for {name}: {error}");
    }
}
