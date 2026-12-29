//! `bek-settings`: what a person sets of the desktop, a page for each part;
//! and the store. `bek-settings <page>` opens at that one, in the window
//! there is, if one is open.

mod asked;
mod layouts;
mod pages;
mod settings;
mod window;

use std::process::ExitCode;

use crate::pages::Page;

fn main() -> ExitCode {
    let level = env_logger::Env::default().default_filter_or("warn");
    env_logger::Builder::from_env(level).init();
    let named = std::env::args().nth(1).unwrap_or_default();
    let page = if named.is_empty() { Some(Page::default()) } else { Page::named(&named) };
    let Some(page) = page else {
        let names: Vec<&str> = Page::ALL.iter().map(|page| page.name()).collect();
        eprintln!("bek-settings: a page is one of {}", names.join(", "));
        return ExitCode::from(2);
    };
    if let Err(error) = window::run(page) {
        eprintln!("bek-settings: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
