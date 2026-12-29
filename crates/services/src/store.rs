//! The apps there are for a person to install: listed by bek-family's store,
//! whose key signs the list, each app signed by its publisher. What is not
//! as the list says is not installed.

use std::fs;
use std::io::Read as _;
use std::path::PathBuf;
use std::time::Duration;

use bek_protocol::bus::app_id;
use bek_protocol::entry::{Entry as File, Said};
use bek_protocol::folders;
use package::{Entry, Index, Manifest, VerifyingKey, newer};

use crate::{Result, ServiceError};

const ADDRESS: &str = "https://bek-family.github.io/store";
/// The key the store's list is signed by, as the store's own page names it.
const KEY: [u8; 32] = [
    0xb0, 0x53, 0x18, 0x34, 0xdd, 0x3f, 0xac, 0xc0, 0xdf, 0x47, 0x93, 0x46, 0x64, 0xf1, 0x69, 0x8e,
    0x87, 0x43, 0xb0, 0x26, 0xcb, 0x72, 0xbe, 0x14, 0xae, 0x25, 0xc9, 0x8f, 0x26, 0x39, 0xf4, 0x4f,
];
const PATIENCE: Duration = Duration::from_secs(30);
/// The most a list or an app is let be.
const LARGEST: u64 = 64 << 20;
/// What a computer has none of: an app that needs one is not offered.
const PHONES: [&str; 3] = ["telephony", "messaging", "family"];
const LANGUAGES: [&str; 2] = ["uz", "ru"];

/// How an app stands on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    New,
    Installed,
    /// Installed, and the store has this newer version.
    Older,
}

/// An app of the store's.
#[derive(Clone, Debug)]
pub struct Offer {
    pub name: String,
    pub title: String,
    pub about: String,
    pub version: String,
    pub size: u64,
    pub standing: Standing,
    /// The person's own, which they may take away; not one the desktop came
    /// with.
    pub own: bool,
    entry: Entry,
}

fn fetch(file: &str) -> Result<Vec<u8>> {
    let agent = ureq::Agent::config_builder().timeout_global(Some(PATIENCE)).build();
    let agent = ureq::Agent::new_with_config(agent);
    let failed = |error: ureq::Error| ServiceError::Answer(format!("{file}: {error}"));
    let answer = agent.get(format!("{ADDRESS}/{file}")).call().map_err(failed)?;
    let mut bytes = Vec::new();
    answer.into_body().into_reader().take(LARGEST).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn unlike(why: String) -> ServiceError {
    ServiceError::Answer(why)
}

/// The store's apps for a computer, in `language`.
///
/// # Errors
///
/// When it is not reached, or its list is not signed by its key.
pub fn offers(language: &str) -> Result<Vec<Offer>> {
    let index = opened(&fetch("index.json")?, &fetch("index.sig")?)?;
    let entries = index.apps.into_iter();
    Ok(entries.filter_map(|entry| offer(entry, language)).collect())
}

fn opened(json: &[u8], signature: &[u8]) -> Result<Index> {
    let key = VerifyingKey::from_bytes(&KEY).map_err(|error| unlike(error.to_string()))?;
    Index::open(json, signature, &key).map_err(unlike)
}

fn offer(entry: Entry, language: &str) -> Option<Offer> {
    let manifest = entry.app();
    if PHONES.iter().any(|need| manifest.needs(need)) {
        return None;
    }
    let own = version_in(&own_file(&manifest.name));
    let system = PathBuf::from(folders::SYSTEM_APPS).join(format!("{}.wasm", manifest.name));
    let there = own.clone().or_else(|| version_in(&system));
    let standing = match there {
        None => Standing::New,
        Some(version) if newer(&manifest.version, &version) => Standing::Older,
        Some(_) => Standing::Installed,
    };
    Some(Offer {
        name: manifest.name.clone(),
        title: manifest.title(language).to_owned(),
        about: manifest.about(language).to_owned(),
        version: manifest.version,
        size: entry.size,
        standing,
        own: own.is_some(),
        entry,
    })
}

fn own_file(name: &str) -> PathBuf {
    folders::own_apps().join(format!("{name}.wasm"))
}

fn manifest_in(path: &PathBuf) -> Option<Manifest> {
    Manifest::of_component(&fs::read(path).ok()?).ok()
}

fn version_in(path: &PathBuf) -> Option<String> {
    manifest_in(path).map(|manifest| manifest.version)
}

/// The app fetched, checked, and put among the person's own.
///
/// # Errors
///
/// When it is not what the list says, or another publisher's than the one
/// installed.
pub fn install(offer: &Offer) -> Result<()> {
    let package = fetch(&offer.entry.file)?;
    let manifest = offer.entry.check(&package).map_err(unlike)?;
    let path = own_file(&manifest.name);
    // An update is only its own publisher's to give.
    if let Some(before) = manifest_in(&path)
        && before.publisher != manifest.publisher
    {
        return Err(unlike(format!("{} is another publisher's", manifest.name)));
    }
    fs::create_dir_all(folders::own_apps())?;
    let beside = path.with_extension("new");
    fs::write(&beside, &package)?;
    fs::rename(&beside, &path)?;
    let icon = icon_of(&offer.entry, &manifest.name);
    let icon = icon.map(|path| path.to_string_lossy().into_owned());
    let entry = file_of(&manifest, icon);
    fs::create_dir_all(entries())?;
    Ok(fs::write(entries().join(entry.file_name()), entry.text())?)
}

/// The app taken away; what it kept stays, for when it is installed again.
///
/// # Errors
///
/// When it is not the person's own.
pub fn remove(name: &str) -> Result<()> {
    fs::remove_file(own_file(name))?;
    for path in [entries().join(format!("{}.desktop", app_id(name))), icon_path(name)] {
        if let Err(error) = fs::remove_file(&path) {
            log::info!("{}: {error}", path.display());
        }
    }
    Ok(())
}

fn entries() -> PathBuf {
    folders::own_share().join("applications")
}

fn icon_path(name: &str) -> PathBuf {
    folders::data().join("icons").join(format!("{name}.png"))
}

/// The app's icon fetched, when its page has one that is as the list says.
fn icon_of(entry: &Entry, name: &str) -> Option<PathBuf> {
    let icon = entry.page.as_ref()?.icon.as_ref()?;
    let bytes = fetch(&icon.file).ok().filter(|bytes| icon.is(bytes))?;
    let path = icon_path(name);
    fs::create_dir_all(path.parent()?).ok()?;
    fs::write(&path, bytes).ok().map(|()| path)
}

fn file_of(manifest: &Manifest, icon: Option<String>) -> File {
    let said = |language: &str| Said {
        language: language.to_owned(),
        title: manifest.title(language).to_owned(),
        about: manifest.about(language).to_owned(),
    };
    let said = std::iter::once("").chain(LANGUAGES).map(said).collect();
    File { name: manifest.name.clone(), said, icon }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_another_signed_or_that_was_changed_is_refused() {
        let error = opened(b"{\"apps\": []}", &[7; 64]).unwrap_err();
        assert!(error.to_string().contains("not signed"), "{error}");
    }

    #[test]
    fn a_phones_app_is_not_offered_on_a_computer() {
        let entry = |permissions: &str| -> Entry {
            let json = format!(
                r#"{{"manifest": {{"name": "a", "display-name": "A", "version": "1.0.0",
                "description": "", "permissions": {permissions}, "translations": {{}}}},
                "publisher": "p", "file": "a.wasm", "size": 1, "sha256": ""}}"#
            );
            serde_json::from_str(&json).unwrap()
        };
        assert!(offer(entry(r#"["storage"]"#), "uz").is_some());
        assert!(offer(entry(r#"["telephony"]"#), "uz").is_none());
    }
}
