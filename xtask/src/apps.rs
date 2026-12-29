//! The Bek apps the desktop comes with, built from the commits `apps.list`
//! names, and the files by which a desktop knows them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use bek_protocol::bus::app_id;
use bek_protocol::entry::{Entry, Said};
use package::Manifest;

use crate::{Result, root, run};

/// The toolchain the apps are built by: the repository's own, whose
/// `wasm32-wasip2` they need.
const TOOLCHAIN: &str = "1.99.1";
const LANGUAGES: [&str; 2] = ["uz", "ru"];

struct App {
    name: String,
    repository: String,
    commit: String,
}

fn listed() -> Result<Vec<App>> {
    let list = fs::read_to_string(root().join("apps.list"))?;
    let lines = list.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
    let app = |line: &str| match line.split_whitespace().collect::<Vec<_>>()[..] {
        [name, repository, commit] => Ok(App {
            name: name.to_owned(),
            repository: repository.to_owned(),
            commit: commit.to_owned(),
        }),
        _ => Err(format!("apps.list: \"{line}\" is no app").into()),
    };
    lines.map(app).collect()
}

/// Every app built: the folder with `apps/`, `applications/` and `icons/` as
/// they are installed under `/usr/share`.
pub fn build() -> Result<PathBuf> {
    let to = root().join("target/apps");
    let (packages, entries) = (to.join("bek/apps"), to.join("applications"));
    let icons = to.join("icons/hicolor/256x256/apps");
    for folder in [&packages, &entries, &icons] {
        fs::create_dir_all(folder)?;
    }
    for app in listed()? {
        let package = package_of(&app)?;
        let component = fs::read(&package)?;
        let manifest = Manifest::of_component(&component)?;
        if manifest.name != app.name {
            return Err(format!("{} says that it is {}", app.name, manifest.name).into());
        }
        fs::write(packages.join(format!("{}.wasm", app.name)), component)?;
        let entry = entry_of(&manifest);
        fs::write(entries.join(entry.file_name()), entry.text())?;
        let icon = root().join("assets/icons").join(format!("{}.png", app.name));
        fs::copy(&icon, icons.join(format!("{}.png", app_id(&app.name))))
            .map_err(|error| format!("{}: {error}", icon.display()))?;
        println!("{} {}", manifest.name, manifest.version);
    }
    Ok(to)
}

/// The app's `.desktop` file as its manifest names it.
fn entry_of(manifest: &Manifest) -> Entry {
    let said = |language: &str| Said {
        language: language.to_owned(),
        title: manifest.title(language).to_owned(),
        about: manifest.about(language).to_owned(),
    };
    let said = std::iter::once("").chain(LANGUAGES).map(said).collect();
    Entry { name: manifest.name.clone(), said, icon: None }
}

/// The app's package, built if it is not there.
fn package_of(app: &App) -> Result<PathBuf> {
    let folder = match std::env::var_os("BEK_APPS") {
        Some(own) => Path::new(&own).join(&app.name),
        None => fetched(app)?,
    };
    let package = folder.join(format!("target/bek/{}.wasm", app.name));
    if !package.is_file() {
        let mut build = Command::new("bek-app");
        run(build.arg("build").current_dir(&folder).env("RUSTUP_TOOLCHAIN", TOOLCHAIN))?;
    }
    Ok(package)
}

/// The app's sources at its commit.
fn fetched(app: &App) -> Result<PathBuf> {
    let folder = root().join("target/sources").join(format!("{}-{}", app.name, app.commit));
    if folder.join("manifest.toml").is_file() {
        return Ok(folder);
    }
    fs::create_dir_all(&folder)?;
    let git = |arguments: &[&str]| run(Command::new("git").current_dir(&folder).args(arguments));
    git(&["init", "--quiet"])?;
    git(&["fetch", "--quiet", "--depth", "1", &app.repository, &app.commit])?;
    git(&["checkout", "--quiet", "FETCH_HEAD"])?;
    Ok(folder)
}
