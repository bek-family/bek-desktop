//! `bek-lock`: the screen locked until the person's password is written.
//!
//! - `bek-lock` locks it: it asks the watcher, or where none runs is the
//!   lock itself;
//! - `bek-lock --watch` runs with the session: it locks when nobody is
//!   there, before the computer sleeps, and as logind asks;
//! - `bek-lock --screen` is the lock: it covers every monitor, and ends as
//!   the password is right. The compositor keeps the screen locked should it
//!   end otherwise;
//! - `bek-lock --check` reads a password and says whether it is right, in a
//!   process that ends with it, so that none stays in memory.

mod check;
mod face;
mod held;
mod screen;
mod typed;
mod watch;

use std::process::ExitCode;

const USAGE: &str = "usage: bek-lock [--watch]";

fn main() -> ExitCode {
    let level = env_logger::Env::default().default_filter_or("warn");
    env_logger::Builder::from_env(level).init();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match words[..] {
        [] => watch::ask().or_else(|error| {
            log::warn!("no watcher: {error}");
            screen::run()
        }),
        ["--screen"] => screen::run(),
        ["--watch"] => watch::run(),
        ["--check"] => return check::run(),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = done {
        eprintln!("bek-lock: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
