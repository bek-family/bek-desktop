//! An app woken at the moment it asked for, with nobody before it: it does
//! what it has to, posts its notification, asks for its next wake, and ends.
//! One that is open is woken there instead.

use std::sync::Arc;
use std::time::{Duration, Instant};

use apphost::{App, Network, Setup};
use bek_protocol::Preferences;
use bek_surface::Waker;

use crate::answers::Reach;
use crate::inbox::Post;
use crate::instance::{self, Claimed};
use crate::options::Options;
use crate::package::Package;
use crate::window;

/// How long it may take, and how often it is looked at meanwhile.
const PATIENCE: Duration = Duration::from_secs(60);
const LOOKS: Duration = Duration::from_millis(20);

/// `package`'s app woken.
///
/// # Errors
///
/// When it cannot be run, or there is nobody to tell of what it does.
pub fn run(package: &Package, options: &Options) -> Result<(), Box<dyn std::error::Error>> {
    let name = &package.manifest.name;
    let (post, _inbox) = Post::new(Waker::of_nobody());
    let Claimed::First(instance) = instance::claim(name, options, &post)? else {
        return Ok(());
    };
    let network = Network::new(&[], false, Arc::new(|| {}));
    let preferences = Preferences::read();
    let mut setup: Setup = window::setup(package, &preferences, network);
    setup.woken = true;
    let mut app = App::start(&window::engine()?, &package.component, setup)?;
    let mut reach = Reach::new(name, Some(&instance), &post);
    reach.tell(&mut app);
    app.wake()?;
    reach.answer(&mut app);
    let until = Instant::now() + PATIENCE;
    while Instant::now() < until && app.is_asking() {
        std::thread::sleep(LOOKS);
        if app.wants_update(Instant::now()) {
            app.update()?;
            reach.answer(&mut app);
        }
    }
    apphost::flush_stores();
    Ok(())
}
