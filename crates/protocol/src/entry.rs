//! An app's `.desktop` file, by which every desktop and file manager knows
//! it: its name in each language, its icon, and the files it opens. The
//! desktop's package has one for each app it comes with, and the store
//! writes one for each the person installs.

use std::fmt::Write as _;

use crate::bus::app_id;

/// What an app is called and says of itself in a language: `""` is for all
/// that are not named.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub language: String,
    pub title: String,
    pub about: String,
}

/// An app as its `.desktop` file has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub said: Vec<Said>,
    /// The icon's name or its file; none for the one named as the app is.
    pub icon: Option<String>,
}

/// The files each app opens, by their kinds: the ones that take a file they
/// are opened with.
const OPENS: [(&str, &str); 1] = [(
    "files",
    "image/png;image/jpeg;image/webp;image/gif;audio/mpeg;audio/ogg;audio/flac;audio/x-wav;\
     audio/mp4;video/mp4;video/webm;video/x-matroska;text/plain;text/markdown;",
)];

impl Entry {
    /// The file's name.
    #[must_use]
    pub fn file_name(&self) -> String {
        format!("{}.desktop", app_id(&self.name))
    }

    /// The file.
    #[must_use]
    pub fn text(&self) -> String {
        let id = app_id(&self.name);
        let mut text = String::from("[Desktop Entry]\nType=Application\nVersion=1.5\n");
        for said in &self.said {
            let key = |key: &str| match said.language.as_str() {
                "" => key.to_owned(),
                language => format!("{key}[{language}]"),
            };
            put(&mut text, &key("Name"), &said.title);
            if !said.about.is_empty() {
                put(&mut text, &key("Comment"), &said.about);
            }
        }
        put(&mut text, "Exec", &format!("bek-run {} %U", self.name));
        put(&mut text, "Icon", self.icon.as_deref().unwrap_or(&id));
        put(&mut text, "StartupWMClass", &id);
        // Another desktop beside has these apps too, as any other program.
        text.push_str("Categories=Utility;\nStartupNotify=true\nTerminal=false\n");
        if let Some((_, kinds)) = OPENS.iter().find(|(name, _)| *name == self.name) {
            put(&mut text, "MimeType", kinds);
        }
        text
    }
}

fn put(text: &mut String, key: &str, value: &str) {
    let value = value.replace('\\', "\\\\").replace('\n', "\\n");
    // A string takes all that is written to it.
    let _ = writeln!(text, "{key}={value}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_apps_file_says_its_name_in_each_language_and_what_it_opens() {
        let said = |language: &str, title: &str| Said {
            language: language.to_owned(),
            title: title.to_owned(),
            about: "bir\nikki".to_owned(),
        };
        let said = vec![said("", "Files"), said("uz", "Fayllar")];
        let entry = Entry { name: "files".to_owned(), said, icon: None };
        let text = entry.text();
        assert_eq!(entry.file_name(), "dev.bek.files.desktop");
        for line in
            ["Name=Files", "Name[uz]=Fayllar", "Comment=bir\\nikki", "Exec=bek-run files %U"]
        {
            assert!(text.lines().any(|own| own == line), "{line} in {text}");
        }
        assert!(text.contains("MimeType=image/png;") && text.contains("Icon=dev.bek.files\n"));
    }
}
