//! What the person installed themselves, wherever it came from, and each of it
//! taken away: asked about first, with what would go with it.

use bek_protocol::folders;
use bek_sdk::ui::{ListTile, Node, Weight, button, dialog, empty, icon};
use bek_services::installed::{Installed, OWN, Source, grouped};
use bek_surface::words::{t, t_with};

use super::{ask, group};
use crate::asked::Asked;
use crate::settings::{Msg, Settings};

/// How large a program's icon is, in the page's pixels.
pub const ICON: u32 = 36;

/// One the person would take away, and the packages that would go with it,
/// once that is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaving {
    pub key: String,
    pub with: Option<Vec<String>>,
}

impl Leaving {
    /// Whether the desktop itself would go with it.
    fn is_needed(&self) -> bool {
        self.with.iter().flatten().any(|name| name == OWN)
    }

    /// Whether the person may have it go: not before they are told what goes
    /// with it.
    fn may_go(&self) -> bool {
        self.with.is_some() && !self.is_needed()
    }
}

impl Settings {
    pub fn installed(&self) -> Vec<Node<Msg>> {
        let Some(all) = &self.state.installed else {
            return vec![empty("widgets", t("installed-loads"), "")];
        };
        if all.is_empty() {
            return vec![empty("widgets", t("installed-none"), t("installed-about"))];
        }
        let mut page = vec![Node::new("p").class("about").text(t("installed-about"))];
        for (place, installed) in grouped(all) {
            let names = ["from-packages", "from-snap", "from-flatpak", "from-files"];
            let name = names.get(usize::from(place)).copied().unwrap_or_default();
            let count = [("count", installed.len().into())];
            let rows = installed.into_iter().map(|it| self.one_installed(it)).collect();
            page.extend(group(t_with(name, &count), rows));
        }
        page
    }

    fn one_installed(&self, installed: &Installed) -> Node<Msg> {
        let key = installed.key();
        let size = format!("width:{ICON}px;height:{ICON}px");
        let picture = match self.state.pictures.get(&key) {
            Some(number) => Node::new("img").attr("src", number.to_string()),
            None => Node::new("x-tile").class("none").child(icon("widgets")),
        };
        let end = if self.state.busy.contains(&key) {
            Node::new("small").text(t("working"))
        } else {
            button(t("remove"), Weight::Quiet, Msg::Leave(Some(key.clone()))).class("small")
        };
        let row: Node<Msg> = ListTile::new(installed.title.clone())
            .subtitle(about(installed))
            .leading(picture.attr("style", size))
            .trailing(Node::new("x-end").child(end))
            .into();
        row.key(key)
    }

    /// What is asked before a program is taken away.
    pub fn asks_leaving(&self, leaving: &Leaving) -> Option<Node<Msg>> {
        let all = self.state.installed.iter().flatten();
        let installed = all.into_iter().find(|installed| installed.key() == leaving.key)?;
        let with = leaving.with.as_deref();
        let words = match (&installed.source, with) {
            (Source::Files(files), _) => {
                let files: Vec<String> = files.iter().map(|file| short(file)).collect();
                t_with("leaves-files", &[("files", files.join(", ").into())])
            }
            (_, None) => t("leaving-looks"),
            (_, Some(_)) if leaving.is_needed() => t("leaving-needed"),
            (_, Some([])) => t("leaves-alone"),
            (_, Some(with)) => t_with("leaves-with", &[("names", with.join(", ").into())]),
        };
        let cancel = button(t("cancel"), Weight::Quiet, Msg::Leave(None));
        let remove = leaving.may_go().then(|| {
            button(t("remove"), Weight::Critical, ask(Asked::Uninstall(leaving.key.clone())))
        });
        let title = t_with("remove-app", &[("app", installed.title.as_str().into())]);
        Some(dialog(title, words, [cancel].into_iter().chain(remove)))
    }
}

/// What it is called where it came from, how new it is, and from where.
fn about(installed: &Installed) -> String {
    let name = (installed.title != installed.name).then(|| installed.name.clone());
    let version = Some(installed.version.clone()).filter(|version| !version.is_empty());
    let site = match &installed.source {
        Source::Package(Some(site)) => Some(site.clone()),
        Source::Package(None) => Some(t("from-a-file")),
        Source::Files(files) => files.last().map(|file| short(file)),
        Source::Snap | Source::Flatpak { .. } => None,
    };
    let parts = [name.filter(|_| !matches!(installed.source, Source::Files(_))), version, site];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// A file as the person knows it: `~/.local/share/sis`.
fn short(file: &std::path::Path) -> String {
    let own = file.strip_prefix(folders::home());
    own.map_or_else(|_| file.display().to_string(), |own| format!("~/{}", own.display()))
}

#[cfg(test)]
mod tests {
    use bek_sdk::ui::App as _;

    use super::*;
    use crate::settings::State;

    fn settings(source: Source) -> Settings {
        let installed = Installed {
            name: "sis".to_owned(),
            title: "SIS".to_owned(),
            icon: String::new(),
            version: "1.2".to_owned(),
            source,
        };
        let state = State { installed: Some(vec![installed]), ..State::default() };
        Settings { state, ..Settings::default() }
    }

    #[test]
    fn nothing_goes_before_it_is_known_what_goes_with_it_nor_what_the_desktop_needs() {
        let mut settings = settings(Source::Package(None));
        let key = settings.state.installed.as_ref().unwrap()[0].key();
        settings.update(Msg::Leave(Some(key.clone())));
        assert_eq!(settings.asked, [Asked::Weigh(key)]);
        let mut leaving = settings.leaving.unwrap();
        assert!(!leaving.may_go());
        for (with, may) in [(vec![], true), (vec!["other"], true), (vec!["other", OWN], false)] {
            leaving.with = Some(with.into_iter().map(str::to_owned).collect());
            assert_eq!(leaving.may_go(), may);
        }
    }

    #[test]
    fn a_row_says_what_it_is_called_and_where_it_is_from() {
        let row = |source: Source| {
            let settings = settings(source);
            about(&settings.state.installed.as_ref().unwrap()[0])
        };
        assert_eq!(row(Source::Package(Some("dl.google.com".into()))), "sis · 1.2 · dl.google.com");
        assert_eq!(row(Source::Snap), "sis · 1.2");
        assert_eq!(row(Source::Files(vec!["/opt/sis".into()])), "1.2 · /opt/sis");
    }
}
