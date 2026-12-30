# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Bek Desktop is a Wayland session for Ubuntu 26.04 that installs beside GNOME: Bek's own panel, launcher, notifications, settings and lock (Rust, this repo) around System76's compositor and portal, with Bek's phone apps (`.wasm` of `bek:phone`) as windows. This repo belongs to the `bek-*` family. The parent folder's `CLAUDE.md` is about the Arche repos, and its language and design rules do not apply here.

## Commands

```sh
cargo xtask check                 # fmt --check, clippy with warnings denied, unit tests; must pass before every commit
cargo test -p bek-shell arrows    # unit tests of one crate whose names contain "arrows"
cargo deny check                  # licenses, advisories and sources, after a dependency changes
cargo xtask comp [name]           # build cosmic-comp and the portal; needed once before `nested` and `deb`
cargo xtask nested                # the desktop in a window, state kept in target/nested
cargo xtask test [--write]        # the desktop driven headless, compared with tests/goldens
cargo xtask apps | build | deb | vm
cargo run --release -p bek-surface --example frames   # how long a frame takes to draw
```

- The apt packages are listed in `README.md`. Only `bek-run` needs GStreamer and only `bek-lock` needs PAM, so the other crates can be tested with `-p` where those headers are missing.
- `test`, `nested`, `deb` and `vm` first build the apps of `apps.list`, which takes `bek-app` from bek-sdk. `BEK_APPS=../bek-apps` uses local checkouts instead, but an existing `target/bek/<name>.wasm` there is reused as it is: delete it to have the app rebuilt.
- `cargo xtask test` needs `sway`, `grim`, `wtype`, `faketime` and `libnotify-bin`. It runs every `tests/desktop/*.sh` except `session.sh` and has no filter. Each script gets its own home, D-Bus and headless sway at a fixed time, with the helpers of `inside.bash` (`act`, `click`, `write`, `away`, `shot`). Pictures and logs are in `target/test/<script>/`. Look at the changed pictures before keeping them with `--write`.

## Architecture

Crates, lowest first. Dependencies only go down this list:

- `protocol`: what the programs share. `folders` (every path), `Preferences` (one JSON file), the `dev.bek.*` D-Bus interfaces (`bus`), `.desktop` entries.
- `services`: the system without any page: NetworkManager, BlueZ, UPower, logind, notifications, tray, polkit, sound, programs, icons, the store, the compositor's settings (`cosmic`). Each service's answers are parsed into plain values so that they are tested without the service.
- `surface`: a Bek page in a Wayland window, used by every program. It does not depend on `services`.
- `run`, `shell`, `settings`, `lock`: the programs.

The page engine, renderer, widget library and app host are not in this repo. `page`, `render`, `apphost`, `package`, `bek-sdk` and the rest come from **bek-sdk's `desktop` branch** (not `main`), pinned in the root `Cargo.toml`. All of its `rev`s move together.

**How a program runs.** Everything is one thread around `surface::Loop`, with no async runtime:

1. `Loop::wait` returns `Event`s from the compositor, or returns when a deadline passes or a `Waker` is pinged.
2. Services are watched on threads (`services::aside`). They send a `News` or `Message` through a channel (`Post`), which pings the loop. Nothing on the loop's thread should block on D-Bus or a process.
3. Only what changed is drawn, and an idle program must use no CPU (under 1 % is an acceptance criterion). Anything timed goes through `next_wake`, not polling. What moves is paced by the compositor's frames (`Wayland::paced`), and surfaces that open and close are moved and faded by the compositor (`shell/moving.rs`), not redrawn.

**Pages.** The programs draw their own UI with bek-sdk's `ui::App` (state, `view`, `update`, `style`), held in a window by `surface::Widgets`. An app's page in `bek-run` is held by `PageView`. CSS lives in `crates/*/ui/*.css`, never in Rust strings.

**`bek-shell`.** `Shell` (`shell.rs` and `shell/`) owns one `State`. Each surface is a `Sheet<A: Face>` (`sheet.rs`) with a page from `pages/`. The state goes down to pages as `Rc<State>` when `untold` is set. What the person does comes back as `Order`s (`order.rs`, done in `shell/ordered.rs`), and what the services say comes as `News` (`news.rs`, done in `shell/came.rs`). Pages never call services. The dock (`shell/docking.rs`) hides under windows by the places the compositor tells of; what was copied is kept in `clips.rs` and pasted in `shell/past.rs`.

**Between programs.** The shell is `dev.bek.Shell`. Shortcuts reach it as `bek-shell do <act>` (`bus::Act`), which is also how the tests drive it. It holds alarms, wakes and contacts for apps that are closed. Whoever changes `Preferences` writes the file and calls `say_changed`, and every program reads it again.

**`bek-lock`** is several processes: `--watch` (a systemd service that decides when to lock), `--screen` (covers the monitors), `--check` (checks one password through PAM and exits). If `--screen` dies, the compositor keeps the screen locked and the watcher starts it again.

**`bek-run`** hosts one app per process. `answers.rs`, `window/asks.rs` and `media/` do what the app asks of the "phone", and `phone.rs` says what this computer lacks. An app lets a file be dragged out of its window by naming it on the row's element (`data-file="Documents/a.txt"`).

**Session** (`session/`). `bek-session` → `bek-comp.service` → `bek-session.target` → shell and lock. `bek-comp` moves `XDG_CONFIG_HOME`, `XDG_STATE_HOME` and `XDG_DATA_DIRS` for the compositor and portal only. Whatever the compositor starts must therefore go through `bek-session --own <command>` to get the person's own folders back.

## Rules that must hold

`docs/decisions.md` has the reasons.

- **GNOME stays untouched.** GSettings go to the session's own dconf layer (`DCONF_PROFILE`), default programs to `bek-mimeapps.list`, compositor settings to `~/.config/bek-desktop/compositor`. Take paths from `protocol::folders`. The package writes only under `/usr` and has no maintainer scripts.
- **The GPL programs are never linked.** `cosmic-comp` and the portal (submodules in `vendor/`) are built and run on their own. Bek's crates write the compositor's RON files by its format (`services/src/cosmic.rs`) instead of using its crates. There are three small patches in `vendor/patches`, each with its reason in `docs/decisions.md`; more are to be avoided.
- **Dependencies** need a permissive license from `deny.toml`'s list and an allowed git source.

## What changes together

- **Words:** each program's `i18n/{en,uz,ru}.ftl` must have the same keys (a unit test checks it). Use `t` and `t_with`; no text for the person in code.
- **What comes from GNOME** (`services/src/gnome.rs`): the dock, its programs and the layouts are read once, while `Preferences::dock` is none; the icon theme every time.
- **Shortcuts:** defaults are in `services/src/shortcuts.rs`. Write the compositor's file from them with `BEK_WRITE=1 cargo test -p bek-services the_desktops_file`.
- **Window frame colours:** `session/cosmic/com.system76.CosmicTheme.*` is generated by `vendor/theme`, a separate workspace run by hand.
- **Installed files and runtime packages:** `xtask/src/deb.rs` lists both (`put_session`, `DEPENDS`, `RECOMMENDS`).
- **Rust version:** `rust-toolchain.toml`, `rust-version` in `Cargo.toml`, `TOOLCHAIN` in `xtask/src/apps.rs`, and `vendor/theme/rust-toolchain.toml`.
- **`apps.list`** has the same commits as bek-os's, except `chittak`.
- **`docs/`** is in Uzbek; code, comments and the README are in English. A design decision goes in `decisions.md`; what was tested, and where, goes in `testing.md`.

## Code style

The family's guide is `docs/code-style.md` in bek-sdk (`clippy.toml` mentions it, but it is not in this repo). What the lints do not say:

- Functions of at most 40 lines and 6 arguments (`clippy.toml`). Values that travel together are a struct or a tuple.
- Full words in names. Actions and modes are enums, never compared strings. Constants have a comment saying why they are what they are.
- Every module starts with `//!`, every public item has `///`, and functions returning `Result` have `# Errors`. An `#[allow]` has a `reason`.
- Libraries return `thiserror` types; only `xtask` and the programs' top level use `Box<dyn Error>`. A missing service or device is logged and gone on without, never a panic.
- `unsafe` is forbidden in the workspace.
- Unit tests sit beside the code, named as sentences: `arrows_choose_and_stay_among_what_is_found`.
- Commit subjects are plain sentences saying what is now so, sometimes with the crate in front (`bek-lock: …`), without `feat:`-style prefixes.
