//! The desktop's tasks, as `cargo xtask <task>`:
//!
//! - `check`: formatting, lints (warnings refused) and unit tests, as every
//!   change must pass them;
//! - `apps`: the Bek apps of `apps.list` built, with their `.desktop` files,
//!   in `target/apps`;
//! - `build`: the desktop's own programs, as they are shipped;
//! - `comp`: the compositor and the portal, from their pinned commits;
//! - `nested`: the desktop in a window of the session one works in;
//! - `test`: the desktop driven in a compositor without a screen, and its
//!   pictures compared with those kept;
//! - `vm`: the package installed in a virtual machine, and taken out again;
//! - `deb`: the package.

mod apps;
mod deb;
mod nested;
mod test;
mod vendor;
mod vm;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const USAGE: &str =
    "usage: cargo xtask check | apps | build | comp [name] | nested | test [--write] | vm | deb";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments[..] {
        ["check"] => check(),
        ["apps"] => apps::build().map(|folder| println!("{}", folder.display())),
        ["build"] => deb::programs(),
        ["comp"] => vendor::build(None),
        ["comp", name] => vendor::build(Some(name)),
        ["nested"] => nested::run_desktop(),
        ["test"] => test::run_all(false),
        ["test", "--write"] => test::run_all(true),
        ["vm"] => vm::boot(),
        ["deb"] => deb::build().map(|package| println!("{}", package.display())),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The repository's folder: the one above this crate's.
fn root() -> PathBuf {
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    own.parent().unwrap_or(own).to_owned()
}

fn cargo() -> Command {
    let mut cargo = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()));
    cargo.current_dir(root());
    cargo
}

/// `command` run to its end.
fn run(command: &mut Command) -> Result<()> {
    let name = command.get_program().to_string_lossy().into_owned();
    let status = command.status().map_err(|error| format!("{name}: {error}"))?;
    if status.success() { Ok(()) } else { Err(format!("{name} failed: {command:?}").into()) }
}

fn check() -> Result<()> {
    run(cargo().args(["fmt", "--all", "--check"]))?;
    let lints = ["clippy", "--workspace", "--all-targets", "--quiet", "--", "--deny", "warnings"];
    run(cargo().args(lints))?;
    run(cargo().args(["test", "--workspace", "--quiet"]))?;
    println!("xtask: formatted, lint-free and tested");
    Ok(())
}
