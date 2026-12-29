//! `bek-run`: a Bek app in a window of its own. The app is the phone's own
//! package, as it is; what it asks of the phone, the computer does.

mod answers;
mod cover;
mod inbox;
mod instance;
mod media;
mod options;
mod package;
mod people;
mod phone;
mod remembered;
mod window;
mod woken;

use std::process::ExitCode;

use bek_surface::Loop;

use crate::inbox::Post;
use crate::instance::Claimed;
use crate::options::{Options, USAGE};

fn main() -> ExitCode {
    let level = env_logger::Env::default().default_filter_or("warn");
    env_logger::Builder::from_env(level).init();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let folder = std::env::current_dir().unwrap_or_default();
    let options = match options::parse(&arguments, &folder) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("bek-run: {error}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("bek-run: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    let package = package::find(&options.app)?;
    if options.wake {
        return woken::run(&package, &options);
    }
    let (loops, wayland) = Loop::connect()?;
    let (post, inbox) = Post::new(loops.waker());
    let instance = match instance::claim(&package.manifest.name, &options, &post) {
        Ok(Claimed::First(instance)) => Some(instance),
        Ok(Claimed::Another) => return Ok(()),
        Err(error) => {
            log::warn!("no session bus: {error}");
            None
        }
    };
    window::Window::open((loops, wayland), package, (post, inbox), instance.as_ref()).run(options)
}
