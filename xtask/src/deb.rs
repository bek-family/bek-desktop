//! The desktop's package: everything under `/usr`, and nothing else, so
//! that taking it out leaves the system as it was.

use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Result, apps, cargo, root, run, vendor};

const NAME: &str = "bek-desktop";
const PROGRAMS: [&str; 4] = ["bek-run", "bek-shell", "bek-settings", "bek-lock"];

/// What the programs run besides the libraries they are linked with, all of
/// it in Ubuntu's own archive; `libegl1`, Mesa's drivers and `Xwayland` are
/// the compositor's, which looks for them as it begins.
const DEPENDS: [&str; 27] = [
    "adwaita-icon-theme",
    "dbus-user-session",
    "dconf-gsettings-backend",
    "fonts-noto-color-emoji",
    "fonts-noto-core",
    "gnome-keyring",
    "gsettings-desktop-schemas",
    "gstreamer1.0-libav",
    "gstreamer1.0-pipewire",
    "gstreamer1.0-plugins-bad",
    "gstreamer1.0-plugins-base",
    "gstreamer1.0-plugins-good",
    "gstreamer1.0-plugins-ugly",
    "libegl1",
    "libgl1-mesa-dri",
    "libgles2",
    "libglib2.0-bin",
    "libpam-modules",
    "pipewire-pulse",
    "polkitd",
    "pulseaudio-utils",
    "wl-clipboard",
    "xdg-desktop-portal",
    "xdg-desktop-portal-gtk",
    "xdg-utils",
    "xkb-data",
    "xwayland",
];
/// What some of it needs, and the rest does without.
const RECOMMENDS: [&str; 9] = [
    "bluez",
    "ffmpeg",
    "geoclue-2.0",
    "hicolor-icon-theme",
    "network-manager",
    "power-profiles-daemon",
    "upower",
    "wireplumber",
    "xdg-terminal-exec",
];

/// The desktop's own programs, as they are shipped.
pub fn programs() -> Result<()> {
    let own = PROGRAMS.iter().flat_map(|name| ["--package", name]);
    run(cargo().args(["build", "--release", "--locked"]).args(own))
}

/// A tree of files as they are installed.
struct Tree(PathBuf);

impl Tree {
    /// The folder `to` of the tree, made.
    fn folder(&self, to: &str) -> Result<PathBuf> {
        let folder = self.0.join(to);
        fs::create_dir_all(&folder)?;
        Ok(folder)
    }

    fn put(&self, from: &Path, to: &str, mode: u32) -> Result<()> {
        let name = from.file_name().ok_or("a file has a name")?;
        self.put_as(from, &format!("{to}/{}", name.to_string_lossy()), mode)
    }

    fn put_as(&self, from: &Path, to: &str, mode: u32) -> Result<()> {
        let path = self.0.join(to);
        fs::create_dir_all(path.parent().ok_or("a file is in a folder")?)?;
        fs::copy(from, &path).map_err(|error| format!("{}: {error}", from.display()))?;
        Ok(fs::set_permissions(&path, fs::Permissions::from_mode(mode))?)
    }

    fn put_all(&self, from: &Path, to: &str) -> Result<()> {
        for entry in fs::read_dir(from)? {
            let path = entry?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if path.is_dir() {
                self.put_all(&path, &format!("{to}/{name}"))?;
            } else {
                self.put(&path, to, 0o644)?;
            }
        }
        Ok(())
    }
}

/// The package made: its file.
pub fn build() -> Result<PathBuf> {
    let missing = vendor::missing();
    if !missing.is_empty() {
        return Err(format!("not built yet: {}. cargo xtask comp", missing.join(", ")).into());
    }
    programs()?;
    let version = version()?;
    let folder = root().join("target/deb");
    let tree = Tree(folder.join(format!("{NAME}_{version}_amd64")));
    if tree.0.exists() {
        fs::remove_dir_all(&tree.0)?;
    }
    put_programs(&tree)?;
    put_session(&tree)?;
    tree.put_all(&apps::build()?, "usr/share")?;
    put_papers(&tree)?;
    let control = tree.folder("DEBIAN")?;
    fs::write(control.join("control"), describe(&tree, &version)?)?;
    let package = folder.join(format!("{NAME}_{version}_amd64.deb"));
    let mut make = Command::new("dpkg-deb");
    run(make.args(["--root-owner-group", "--build"]).arg(&tree.0).arg(&package))?;
    Ok(package)
}

fn version() -> Result<String> {
    let manifest = fs::read_to_string(root().join("Cargo.toml"))?;
    let line = manifest.lines().find_map(|line| line.strip_prefix("version = "));
    Ok(line.ok_or("the workspace has no version")?.trim_matches('"').to_owned())
}

fn put_programs(tree: &Tree) -> Result<()> {
    for name in PROGRAMS {
        tree.put(&root().join("target/release").join(name), "usr/bin", 0o755)?;
    }
    for name in vendor::PROGRAMS {
        tree.put(&vendor::built(name), "usr/lib/bek-desktop", 0o755)?;
    }
    let bin = root().join("session/bin");
    tree.put(&bin.join("bek-session"), "usr/bin", 0o755)?;
    tree.put(&bin.join("bek-comp"), "usr/lib/bek-desktop", 0o755)
}

fn put_session(tree: &Tree) -> Result<()> {
    let session = root().join("session");
    let (portal, share) = (session.join("portal"), "usr/share");
    tree.put(&session.join("bek.desktop"), "usr/share/wayland-sessions", 0o644)?;
    tree.put_all(&session.join("systemd"), "usr/lib/systemd/user")?;
    tree.put_all(&session.join("applications"), "usr/share/applications")?;
    tree.put_all(&session.join("cosmic"), "usr/share/bek-desktop/cosmic")?;
    tree.put_all(&session.join("pam.d"), "usr/lib/pam.d")?;
    tree.put(&session.join("dconf-profile"), "usr/share/bek-desktop", 0o644)?;
    tree.put(&root().join("assets/wallpaper.jpg"), "usr/share/bek-desktop", 0o644)?;
    let portals = format!("{share}/xdg-desktop-portal");
    tree.put(&portal.join("bek-portals.conf"), &portals, 0o644)?;
    tree.put(&portal.join("bek.portal"), &format!("{portals}/portals"), 0o644)?;
    let service = "org.freedesktop.impl.portal.desktop.bek.service";
    tree.put(&portal.join(service), &format!("{share}/dbus-1/services"), 0o644)?;
    for name in ["settings", "store"] {
        let icon = root().join("assets/icons").join(format!("{name}.png"));
        let to = format!("{share}/icons/hicolor/256x256/apps/dev.bek.{name}.png");
        tree.put_as(&icon, &to, 0o644)?;
    }
    Ok(())
}

/// The licenses, and the sources of the programs that are under the GPL, as
/// they were built: their commit's, and the patches.
fn put_papers(tree: &Tree) -> Result<()> {
    let to = format!("usr/share/doc/{NAME}");
    tree.put_as(&root().join("LICENSE"), &format!("{to}/LICENSE"), 0o644)?;
    let folder = tree.folder(&format!("{to}/sources"))?;
    let mut copyright = String::from(
        "The Bek desktop is by bek-family, under the MIT license (LICENSE).\n\n\
         With it come two programs of System76's, each run by itself and linked\n\
         with nothing of Bek's. Their sources, as they were built, are in the\n\
         folder `sources` beside this file: the commit's, and the patches.\n",
    );
    for (name, license) in vendor::PROGRAMS.iter().zip(["GPL-3.0-only", "GPL-3.0-or-later"]) {
        let archive = folder.join(format!("{name}.tar.gz"));
        let mut git = Command::new("git");
        git.arg("-C").arg(root().join("vendor").join(name));
        git.args(["archive", "--format=tar.gz", "--output"]).arg(&archive).arg("HEAD");
        run(&mut git)?;
        for patch in vendor::patches(name)? {
            tree.put(&patch, &format!("{to}/sources/{name}-patches"), 0o644)?;
        }
        writeln!(copyright, "\n{name}: {license}\n  https://github.com/pop-os/{name}")?;
    }
    copyright.push_str("\nThe GPL's text is in /usr/share/common-licenses/GPL-3.\n");
    Ok(fs::write(tree.0.join(&to).join("copyright"), copyright)?)
}

/// The libraries the programs are linked with, as Ubuntu's packages.
fn libraries(tree: &Tree) -> Result<String> {
    // dpkg-shlibdeps wants the folder of a source package.
    let folder = root().join("target/deb/shlibs");
    fs::create_dir_all(folder.join("debian"))?;
    fs::write(
        folder.join("debian/control"),
        format!("Source: {NAME}\n\nPackage: {NAME}\nArchitecture: any\n"),
    )?;
    let mut ask = Command::new("dpkg-shlibdeps");
    ask.current_dir(&folder).args(["-O", "--ignore-missing-info"]);
    let own = PROGRAMS.iter().map(|name| tree.0.join("usr/bin").join(name));
    let others = vendor::PROGRAMS.iter().map(|name| tree.0.join("usr/lib/bek-desktop").join(name));
    let said = ask.args(own.chain(others)).output()?;
    if !said.status.success() {
        return Err(String::from_utf8_lossy(&said.stderr).into_owned().into());
    }
    let said = String::from_utf8(said.stdout)?;
    let line = said.lines().find_map(|line| line.strip_prefix("shlibs:Depends="));
    Ok(line.ok_or("no library is needed: something is wrong")?.to_owned())
}

fn describe(tree: &Tree, version: &str) -> Result<String> {
    let size = Command::new("du").args(["-sk", "--exclude=DEBIAN"]).arg(&tree.0).output()?;
    let size = String::from_utf8(size.stdout)?;
    let size = size.split_whitespace().next().ok_or("du says nothing")?;
    Ok(format!(
        "Package: {NAME}\nVersion: {version}\nArchitecture: amd64\n\
         Maintainer: bek-family <noreply@bek-family.github.io>\nInstalled-Size: {size}\n\
         Section: x11\nPriority: optional\n\
         Homepage: https://github.com/bek-family/bek-desktop\n\
         Depends: {}, {}\nRecommends: {}\n\
         Description: The Bek desktop, a session beside GNOME\n \
         A Wayland session to choose at the login: Bek's panel, launcher,\n \
         notifications, settings and lock around every program, and Bek's own\n \
         apps as windows. GNOME stays as it is.\n",
        libraries(tree)?,
        DEPENDS.join(", "),
        RECOMMENDS.join(", "),
    ))
}
