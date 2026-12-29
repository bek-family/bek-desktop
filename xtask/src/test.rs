//! The desktop driven where there is no screen: a compositor of its own
//! (sway, drawing in memory), the shell in it, a hand and a keyboard that do
//! what `tests/desktop` says, and each picture compared with the one kept in
//! `tests/goldens`. `--write` keeps the new ones.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Result, apps, cargo, root, run};

/// What it takes, all of it in Ubuntu's archive.
const TOOLS: [&str; 6] = ["sway", "grim", "wtype", "faketime", "dbus-run-session", "notify-send"];
/// How far a pixel's colour may be from the one kept: none of what is drawn
/// is a matter of chance.
const NEAR: u8 = 2;
/// How long a script may take, in seconds.
const PATIENCE: &str = "60";

pub fn run_all(write: bool) -> Result<()> {
    let missing: Vec<&str> = TOOLS.into_iter().filter(|tool| !is_there(tool)).collect();
    if !missing.is_empty() {
        return Err(format!("the test needs {}", missing.join(", ")).into());
    }
    run(cargo().args(["build", "--bins"]))?;
    run(cargo().args(["build", "--package", "bek-surface", "--example", "hand"]))?;
    let packages = apps::build()?;
    let mut scripts: Vec<PathBuf> = fs::read_dir(root().join("tests/desktop"))?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|end| end == "sh"))
        .filter(|path| path.file_stem().is_some_and(|name| name != "session"))
        .collect();
    scripts.sort();
    let mut unlike = Vec::new();
    for script in scripts {
        let name = script.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let shots = shots_of(&script, &name, &packages)?;
        println!("{name}: {} pictures", shots.len());
        unlike.extend(compared(&shots, write)?);
    }
    if unlike.is_empty() {
        println!("xtask: every picture is as it is kept");
        return Ok(());
    }
    Err(format!("not as they are kept: {}", unlike.join(", ")).into())
}

fn is_there(tool: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|folder| folder.join(tool).is_file())
}

/// The script run in a session of its own: the pictures it took.
fn shots_of(script: &Path, name: &str, packages: &Path) -> Result<Vec<PathBuf>> {
    let work = root().join("target/test").join(name);
    if work.exists() {
        fs::remove_dir_all(&work)?;
    }
    let shots = work.join("shots");
    fs::create_dir_all(&shots)?;
    let begin = root().join("tests/desktop/session.sh");
    let mut session = Command::new("timeout");
    session.arg(PATIENCE).arg("bash").arg(begin).arg(script);
    session.env("BEK_ROOT", root()).env("BEK_WORK", &work).env("BEK_APPS_AT", packages);
    run(&mut session)
        .map_err(|error| format!("{error}\nwhat it said is in {}", work.join("log").display()))?;
    let mut taken: Vec<PathBuf> =
        fs::read_dir(shots)?.filter_map(|entry| Some(entry.ok()?.path())).collect();
    taken.sort();
    if taken.is_empty() {
        return Err(format!("{name} took no picture: {}", work.join("log").display()).into());
    }
    Ok(taken)
}

/// The names of those that are not as they are kept.
fn compared(shots: &[PathBuf], write: bool) -> Result<Vec<String>> {
    let goldens = root().join("tests/goldens");
    let mut unlike = Vec::new();
    for shot in shots {
        let name = shot.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let golden = goldens.join(&name);
        if golden.is_file() && is_same(shot, &golden)? {
            continue;
        }
        if write {
            fs::copy(shot, &golden)?;
        } else {
            unlike.push(name);
        }
    }
    Ok(unlike)
}

fn is_same(one: &Path, other: &Path) -> Result<bool> {
    let (one, other) = (image::open(one)?.into_rgb8(), image::open(other)?.into_rgb8());
    let near = |(one, other): (&u8, &u8)| one.abs_diff(*other) <= NEAR;
    Ok(one.dimensions() == other.dimensions() && one.as_raw().iter().zip(other.as_raw()).all(near))
}
