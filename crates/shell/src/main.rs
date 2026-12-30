//! `bek-shell`: what is around the windows. One program with a surface for
//! each part; or, as `bek-shell do <act>`, a shortcut's word to it.

mod alarms;
mod art;
mod bus;
mod clips;
mod contacts;
mod ground;
mod news;
mod order;
mod pages;
mod sheet;
mod shell;
mod shots;
mod state;
mod takers;

use std::process::ExitCode;

use bek_protocol::bus::{Act, ShellProxy};

const USAGE: &str = "usage: bek-shell [do <act>]";

fn main() -> ExitCode {
    let level = env_logger::Env::default().default_filter_or("warn");
    env_logger::Builder::from_env(level).init();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match words[..] {
        [] => shell::run(),
        ["do", act] if Act::named(act).is_some() => told(act),
        ["do", _] => {
            let acts: Vec<String> = Act::ALL.iter().map(|act| act.name()).collect();
            let acts = acts.join(", ");
            eprintln!("bek-shell: an act is one of {acts}, program-1…9, new-window-1…9");
            return ExitCode::from(2);
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = done {
        eprintln!("bek-shell: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// The shell that runs told to do `act`.
fn told(act: &str) -> Result<(), Box<dyn std::error::Error>> {
    let session = zbus::blocking::Connection::session()?;
    Ok(ShellProxy::new(&session)?.act(act)?)
}
