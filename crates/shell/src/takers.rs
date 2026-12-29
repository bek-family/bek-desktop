//! Which Bek apps take what is shared, as their packages say.

use std::fs;
use std::path::Path;

use bek_protocol::bus::{Shared, app_id};
use bek_protocol::folders;
use package::Manifest;

/// What a file is, by its name, as packages say what they take.
fn kind_of(name: &str) -> &'static str {
    const PICTURES: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];
    const FILMS: [&str; 6] = ["mp4", "m4v", "mov", "webm", "mkv", "avi"];
    let end = Path::new(name).extension().and_then(|end| end.to_str()).unwrap_or_default();
    let end = end.to_ascii_lowercase();
    if FILMS.contains(&&*end) {
        "videos"
    } else if PICTURES.contains(&&*end) {
        "pictures"
    } else {
        "files"
    }
}

fn takes(manifest: &Manifest, shared: &Shared) -> bool {
    if shared.files.is_empty() {
        return shared.words.is_some() && manifest.takes("words");
    }
    shared.files.iter().all(|(_, name)| manifest.takes(kind_of(name)))
}

/// The apps that take `shared`, but the one that shares it: each its name,
/// its title in `language` and its icon.
#[must_use]
pub fn of(shared: &Shared, from: &str, language: &str) -> Vec<(String, String, String)> {
    let mut found: Vec<Manifest> = Vec::new();
    for folder in [folders::own_apps(), folders::SYSTEM_APPS.into()] {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|end| end != "wasm") {
                continue;
            }
            let manifest = fs::read(&path).ok().and_then(|it| Manifest::of_component(&it).ok());
            // The person's own copy of an app is before the system's.
            if let Some(manifest) = manifest
                && found.iter().all(|other| other.name != manifest.name)
            {
                found.push(manifest);
            }
        }
    }
    found.retain(|manifest| manifest.name != from && takes(manifest, shared));
    let taker = |manifest: Manifest| {
        let title = manifest.title(language).to_owned();
        (manifest.name.clone(), title, app_id(&manifest.name))
    };
    let mut takers: Vec<_> = found.into_iter().map(taker).collect();
    takers.sort_by(|one, other| one.1.cmp(&other.1));
    takers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_takes_only_all_of_what_is_shared() {
        let mut manifest = Manifest::named("chat", "1.0.0");
        manifest.takes = vec!["pictures".into()];
        let files = |names: &[&str]| Shared::files(names.iter().map(Into::into));
        assert!(takes(&manifest, &files(&["a.PNG", "b.jpg"])));
        assert!(!takes(&manifest, &files(&["a.png", "b.pdf"])));
        assert!(!takes(&manifest, &Shared { words: Some("salom".into()), files: Vec::new() }));
    }
}
