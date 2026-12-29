//! The phone the app finds itself on: this computer, in the phone's words.
//! What a computer has not — calls, messages, a SIM — it says it has not.

use std::path::Path;

use apphost::{CatalogEntry, Context, Manifest, PhoneView, System};
use bek_protocol::{Preferences, folders};
use bek_surface::words::language_of;
use jiff::Zoned;
use jiff::tz::TimeZone;

/// What the app is told of where it runs.
pub fn context(preferences: &Preferences) -> Context {
    let locale = preferences.locale();
    let now = Zoned::now();
    let zone = TimeZone::system();
    let language = language_of(&locale).to_owned();
    let time_zone = zone.iana_name().unwrap_or("UTC").to_owned();
    let about = vec![("Model".to_owned(), "Bek Desktop".to_owned())];
    let system = System {
        dark: preferences.is_dark(),
        quiet: preferences.quiet,
        language: language.clone(),
        time_zone: time_zone.clone(),
        about,
        ..System::default()
    };
    Context {
        locale,
        time_zone,
        utc_offset: now.offset().seconds() / 60,
        fixed_millis: None,
        catalog: catalog(&language),
        system,
    }
}

/// The apps there are, for one that opens others or lists them.
fn catalog(language: &str) -> Vec<CatalogEntry> {
    let mut entries: Vec<CatalogEntry> = Vec::new();
    for folder in [folders::own_apps(), folders::SYSTEM_APPS.into()] {
        for manifest in manifests(&folder) {
            if entries.iter().all(|entry| entry.source != manifest.name) {
                entries.push(CatalogEntry {
                    name: manifest.title(language).to_owned(),
                    description: manifest.about(language).to_owned(),
                    source: manifest.name,
                    version: manifest.version,
                    publisher: manifest.publisher,
                });
            }
        }
    }
    entries
}

fn manifests(folder: &Path) -> impl Iterator<Item = Manifest> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let packages = entries
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|kind| kind == "wasm"));
    packages.filter_map(|path| Manifest::of_component(&std::fs::read(path).ok()?).ok())
}

/// The person's contacts, as the shell keeps them, and the place, when it is
/// known; no calls and no messages.
pub fn view(contacts: &str, place: Option<(f64, f64)>) -> PhoneView {
    let contacts = crate::people::read(contacts);
    PhoneView { contacts, place, ..PhoneView::default() }
}
