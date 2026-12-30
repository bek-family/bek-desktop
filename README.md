# Bek Desktop

A Wayland session for Ubuntu 26.04, beside GNOME: Bek's panel, launcher,
notifications, settings and lock around every program, and Bek's own apps,
the phone's, as windows of their own. GNOME, and its settings, stay as they
are.

![The desktop: windows, and the dock under them](docs/screenshots/desktop.jpg)

| | |
| --- | --- |
| ![The launcher](docs/screenshots/launcher.jpg) The launcher, by `Super` | ![What was copied](docs/screenshots/clipboard.jpg) What was copied, by `Super+V` |
| ![The dark theme](docs/screenshots/dark.jpg) The dark theme | ![The shortcuts](docs/screenshots/shortcuts.jpg) Ubuntu's shortcuts, and the person's own |

![The lock](docs/screenshots/lock.jpg)

| Program | What it is |
| --- | --- |
| `bek-run` | One Bek app (a `.wasm` of `bek:phone`) in one Wayland window |
| `bek-shell` | The dock and the panel, launcher, Alt+Tab, notifications, what was copied, tray, quick settings, password questions, alarms, sharing, screenshots |
| `bek-settings` | Displays, keyboard, look, sound, networks, power, shortcuts, default programs, what the person installed, the store |
| `bek-lock` | The lock, a process of its own, and what locks when nobody is there |
| `cosmic-comp` | The compositor: System76's, with two small patches (GPL-3.0) |
| `xdg-desktop-portal-cosmic` | The portal: System76's, under a name of its own on the bus (GPL-3.0) |

## Install and remove

Download the package from the [latest release](https://github.com/bek-family/bek-desktop/releases/latest),
then:

```sh
sudo apt install ./bek-desktop_*_amd64.deb
```

Log out, choose **Bek** at the login's cogwheel, and log in.

```sh
sudo apt remove bek-desktop
```

takes out every file the package brought. What a person made stays, even
with `purge`: `~/.config/bek-desktop`, `~/.config/bek-mimeapps.list`,
`~/.config/dconf/bek`, `~/.local/share/bek`, `~/.local/state/bek-desktop` and
`~/.cache/bek`.

## Build

On Ubuntu 26.04, with [rustup](https://rustup.rs):

```sh
sudo apt install build-essential pkg-config git libpam0g-dev libxkbcommon-dev \
  libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \
  libwayland-dev libudev-dev libseat-dev libinput-dev libgbm-dev libegl-dev \
  libdisplay-info-dev libpixman-1-dev libsystemd-dev libpipewire-0.3-dev \
  libclang-dev dpkg-dev
cargo xtask comp   # the compositor and the portal, from their pinned commits;
                   # `comp cosmic-comp` is one of them alone
cargo xtask deb    # everything, as one package: target/deb/
```

The apps of `apps.list` are fetched at their commits and built by `bek-app`
(`cargo install --git https://github.com/bek-family/bek-sdk bek-app`).
`BEK_APPS=<folder>` names a folder of their checkouts instead.

| Task | What it does |
| --- | --- |
| `cargo xtask check` | Formatting, lints and unit tests; before every commit |
| `cargo xtask nested` | The desktop in a window of the session you work in |
| `cargo xtask test` | The desktop driven without a screen, its pictures compared with `tests/goldens`; `--write` keeps new ones |
| `cargo xtask vm` | The package in a virtual machine with Ubuntu's own desktop |
| `cargo xtask deb` | The package |

`cargo xtask test` needs `sway`, `grim`, `wtype`, `faketime` and
`libnotify-bin`.

## Where things are

- `crates/surface`: a page of Bek's in a Wayland window; every program is
  built on it.
- `crates/services`: D-Bus services, sound, programs, icons, the store, each
  read into plain values.
- `crates/protocol`: what the programs know of each other: folders,
  preferences, the `dev.bek.*` interfaces.
- `crates/run`, `shell`, `settings`, `lock`: the programs.
- `session/`: the login's entry, systemd's units, the portal's files, the
  compositor's settings.
- `vendor/`: the compositor and the portal, pinned, with `patches/`.
- `docs/`: decisions and tests, in Uzbek.

## License

MIT. The compositor and the portal are programs of their own under the GPL,
never linked with Bek's; the package carries their sources as they were
built, in `/usr/share/doc/bek-desktop/sources`.
