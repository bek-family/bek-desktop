//! The desktop in a window of the session one works in: the compositor on
//! X11 or Wayland, with a bus, a home for settings and a runtime folder of
//! its own, so that nothing of the person's is touched.

use std::fs;
use std::process::Command;

use crate::{Result, apps, cargo, root, run, vendor};

/// What is run inside, once the compositor is there: it is given this as
/// its one argument, and ends as this does.
const INSIDE: &str = r#"#!/bin/bash
export PATH="$BEK_ROOT/target/debug:$PATH"
bek-lock --watch &
exec bek-shell
"#;

/// The desktop run until its window is closed.
pub fn run_desktop() -> Result<()> {
    if vendor::missing().contains(&"cosmic-comp") {
        return Err("the compositor is not built: cargo xtask comp".into());
    }
    run(cargo().args(["build", "--bins"]))?;
    let packages = apps::build()?;
    let home = root().join("target/nested");
    let (config, runtime) = (home.join("config"), home.join("runtime"));
    let shared = home.join("share");
    for folder in [&config, &runtime, &shared, &home.join("data"), &home.join("state")] {
        fs::create_dir_all(folder)?;
    }
    run(Command::new("chmod").arg("700").arg(&runtime))?;
    let inside = home.join("inside");
    fs::write(&inside, INSIDE)?;
    run(Command::new("chmod").arg("+x").arg(&inside))?;
    let own = std::env::var("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into());
    let session = root().join("session");
    let shares = format!("{}:{}:{own}", session.display(), packages.display());
    let mut desktop = Command::new("dbus-run-session");
    desktop.arg("--").arg(vendor::built("cosmic-comp")).arg(&inside);
    desktop
        .env("BEK_ROOT", root())
        .env("BEK_NESTED", "1")
        .env("BEK_SYSTEM_APPS", packages.join("bek/apps"))
        .env("BEK_DEFAULTS", &session)
        .env("COSMIC_BACKEND", backend())
        .env("XDG_CURRENT_DESKTOP", "Bek:GNOME")
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("HOST_XDG_CONFIG_HOME", config.join("bek-desktop/compositor"))
        .env("HOST_XDG_STATE_HOME", home.join("state"))
        .env("XDG_DATA_DIRS", shares);
    // A Wayland session's socket is in the runtime folder: only X11's window
    // can have another.
    if backend() == "x11" {
        desktop.env("XDG_RUNTIME_DIR", &runtime).env_remove("WAYLAND_DISPLAY");
    }
    run(&mut desktop)
}

fn backend() -> &'static str {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() { "winit" } else { "x11" }
}
