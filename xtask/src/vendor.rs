//! The compositor and the portal: programs of others, under the GPL, built
//! from their pinned commits with what `vendor/patches` changes, each by its
//! own toolchain.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Result, root, run};

/// The programs, by the names of their submodules and of what is built.
pub const PROGRAMS: [&str; 2] = ["cosmic-comp", "xdg-desktop-portal-cosmic"];

fn git(folder: &Path, arguments: &[&str]) -> Result<()> {
    run(Command::new("git").arg("-C").arg(folder).args(arguments))
}

/// Where a program's sources are with the patches on them.
pub fn sources(name: &str) -> PathBuf {
    root().join("target/vendor/sources").join(name)
}

/// Where the program is, once built.
pub fn built(name: &str) -> PathBuf {
    root().join("target/vendor").join(name).join("release").join(name)
}

/// The program's patches, in their order.
pub fn patches(name: &str) -> Result<Vec<PathBuf>> {
    let folder = root().join("vendor/patches").join(name);
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(folder)?.collect::<std::io::Result<Vec<_>>>()?;
    let mut patches: Vec<PathBuf> = entries.into_iter().map(|entry| entry.path()).collect();
    patches.sort();
    Ok(patches)
}

/// The program's sources at its commit, patched.
fn prepare(name: &str) -> Result<PathBuf> {
    let submodule = root().join("vendor").join(name);
    if !submodule.join("Cargo.toml").is_file() {
        let path = format!("vendor/{name}");
        git(&root(), &["submodule", "update", "--init", "--depth", "1", &path])?;
    }
    let sources = sources(name);
    if !sources.join(".git").exists() {
        fs::create_dir_all(&sources)?;
        run(Command::new("git").args(["clone", "--quiet"]).arg(&submodule).arg(&sources))?;
    }
    let head =
        Command::new("git").arg("-C").arg(&submodule).args(["rev-parse", "HEAD"]).output()?;
    let commit = String::from_utf8(head.stdout)?.trim().to_owned();
    git(&sources, &["fetch", "--quiet", "origin", &commit])?;
    git(&sources, &["reset", "--quiet", "--hard", &commit])?;
    for patch in patches(name)? {
        git(&sources, &["apply", &patch.to_string_lossy()])?;
    }
    Ok(sources)
}

/// The programs built as they are shipped: the `only` one, or both.
pub fn build(only: Option<&str>) -> Result<()> {
    if let Some(unknown) = only.filter(|name| !PROGRAMS.contains(name)) {
        return Err(format!("{unknown} is none of {}", PROGRAMS.join(", ")).into());
    }
    for name in PROGRAMS.into_iter().filter(|name| only.is_none_or(|only| only == *name)) {
        let sources = prepare(name)?;
        let mut cargo = Command::new("cargo");
        cargo.current_dir(sources).args(["build", "--release", "--locked"]);
        // Its own rust-toolchain.toml says which cargo this is to be.
        cargo.env_remove("RUSTUP_TOOLCHAIN").env_remove("CARGO");
        cargo.env("CARGO_TARGET_DIR", root().join("target/vendor").join(name));
        run(cargo.env("CARGO_PROFILE_RELEASE_LTO", "thin"))?;
    }
    Ok(())
}

/// Those that are not built yet.
pub fn missing() -> Vec<&'static str> {
    PROGRAMS.into_iter().filter(|name| !built(name).is_file()).collect()
}
