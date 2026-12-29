//! The desktop in a window of the session one works in: the compositor on
//! X11 or Wayland, with a bus, a home for settings and a runtime folder of
//! its own, so that nothing of the person's is touched.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Result, apps, cargo, root, run, vendor};

/// The compositor and the desktop in it. A desktop named on the compositor's
/// command line would begin too, and without its shortcuts: that is how it
/// runs a kiosk. In a window it tells nobody the names of its displays, so
/// they are looked for.
const DESKTOP: &str = r#"#!/bin/bash
"$BEK_ROOT/session/bin/bek-comp" "$1" &
comp=$!
for _ in {1..100}; do
	display=$(cd "$XDG_RUNTIME_DIR" && ls -d wayland-? 2> /dev/null | head -n 1)
	x11=$(pgrep -a -P "$comp" Xwayland | grep -om 1 ' :[0-9]*')
	[ -n "$display" ] && [ -n "$x11" ] && break
	kill -0 "$comp" 2> /dev/null || exit 1
	sleep 0.1
done
export WAYLAND_DISPLAY="$display" DISPLAY="${x11# }"
unset COSMIC_BACKEND
bek-lock --watch &
bek-shell &
wait "$comp"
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
    // The sockets of the last one.
    if runtime.exists() {
        fs::remove_dir_all(&runtime)?;
    }
    for folder in [&config, &runtime, &shared, &home.join("data"), &home.join("state")] {
        fs::create_dir_all(folder)?;
    }
    run(Command::new("chmod").arg("700").arg(&runtime))?;
    let desktop = home.join("desktop");
    fs::write(&desktop, DESKTOP)?;
    let own = std::env::var("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into());
    let session = root().join("session");
    let shares = format!("{}:{}:{own}", session.display(), packages.display());
    let mut bus = Command::new("dbus-run-session");
    bus.args(["--", "bash"]).arg(desktop).arg(vendor::built("cosmic-comp"));
    // The compositor's shortcuts find the desktop's programs by it.
    let path = std::env::var("PATH").unwrap_or_default();
    let programs = root().join("target/debug");
    bus.env("PATH", format!("{}:{}:{path}", programs.display(), session.join("bin").display()));
    bus.env("BEK_ROOT", root())
        .env("BEK_NESTED", "1")
        .env("BEK_SYSTEM_APPS", packages.join("bek/apps"))
        .env("BEK_DEFAULTS", &session)
        .env("XDG_CURRENT_DESKTOP", "Bek:GNOME")
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_DATA_DIRS", shares);
    keep_apart(&mut bus, &runtime);
    run(&mut bus)
}

/// The person's own session out of the desktop's reach: its sockets and its
/// locks go into a runtime folder of the desktop's. The screen and the sound
/// are named by their whole paths instead.
fn keep_apart(desktop: &mut Command, runtime: &Path) {
    let own = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    desktop.env("XDG_RUNTIME_DIR", runtime);
    desktop.env_remove("NOTIFY_SOCKET").env_remove("COSMIC_SESSION_SOCK");
    let Some(own) = own else {
        return;
    };
    desktop.env("PIPEWIRE_RUNTIME_DIR", &own);
    desktop.env("PULSE_SERVER", format!("unix:{}", own.join("pulse/native").display()));
    // On X11 it finds by itself which of its two ways there works.
    if let Some(display) = std::env::var_os("WAYLAND_DISPLAY") {
        desktop.env("WAYLAND_DISPLAY", own.join(display)).env("COSMIC_BACKEND", "winit");
    }
}
