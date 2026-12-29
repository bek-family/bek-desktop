//! The language of the desktop's own words, and of Bek's apps.

use bek_sdk::ui::{ListTile, Node, icon, section};
use bek_surface::words::{language_of, t};

use super::ask;
use crate::asked::{Asked, Preference};
use crate::settings::{Msg, Settings};

const LANGUAGES: [(&str, &str); 3] =
    [("uz-UZ", "Oʻzbekcha"), ("ru-RU", "Русский"), ("en-US", "English")];

impl Settings {
    pub fn language(&self) -> Vec<Node<Msg>> {
        let own = &self.state.preferences.language;
        let row = |locale: &str, title: String, on: bool| {
            let mark = on.then(|| icon("check").class("chosen"));
            ListTile::new(title)
                .trailing(Node::new("x-end").child_if(mark))
                .on_tap(ask(Asked::Prefer(Preference::Language(locale.to_owned()))))
                .into()
        };
        let mut rows = vec![row("", t("language-of-session"), own.is_empty())];
        rows.extend(LANGUAGES.map(|(locale, title)| {
            let on = !own.is_empty() && language_of(own) == language_of(locale);
            row(locale, title.to_owned(), on)
        }));
        vec![Node::new("p").class("about").text(t("language-about")), section(rows)]
    }
}
