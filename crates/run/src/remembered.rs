//! How large each app's window was when it was last closed. Where it stood
//! is the compositor's to say: a Wayland window neither knows nor chooses.

use std::collections::BTreeMap;
use std::path::PathBuf;

use bek_protocol::folders;
use serde::{Deserialize, Serialize};

/// A phone's page, for one opened the first time; and the least a page is
/// laid out in.
pub const FIRST: (u32, u32) = (412, 892);
pub const LEAST: (u32, u32) = (360, 480);

/// A window as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stood {
    pub size: (u32, u32),
    #[serde(default)]
    pub maximized: bool,
}

impl Default for Stood {
    fn default() -> Self {
        Self { size: FIRST, maximized: false }
    }
}

fn path() -> PathBuf {
    folders::config().join("windows.json")
}

/// How the window of `app` stood.
pub fn stood(app: &str) -> Stood {
    let all: BTreeMap<String, Stood> = bek_protocol::read(&path());
    let stood = all.get(app).copied().unwrap_or_default();
    let (width, height) = stood.size;
    Stood { size: (width.max(LEAST.0), height.max(LEAST.1)), ..stood }
}

/// It kept. One maximized keeps the size it goes back to.
pub fn keep(app: &str, now: Stood) {
    let mut all: BTreeMap<String, Stood> = bek_protocol::read(&path());
    let was = all.get(app).copied().unwrap_or_default();
    let now = if now.maximized { Stood { size: was.size, ..now } } else { now };
    if all.insert(app.to_owned(), now) != Some(now)
        && let Err(error) = bek_protocol::write(&path(), &all)
    {
        log::warn!("the window's size is not kept: {error}");
    }
}
