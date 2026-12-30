//! How it looks: the theme, the accent, the picture behind, the text's size.

use bek_protocol::{Accent, Dock, Panel};
use bek_sdk::ui::{ListTile, Node, Weight, button, switch};
use bek_surface::words::t;

use super::{ask, chosen, group, switched};
use crate::asked::{Asked, Preference};
use crate::settings::{Msg, Settings};

const TEXTS: [u16; 6] = [85, 100, 115, 125, 150, 175];
/// How large the dock's icons may be, in its pixels.
const ICONS: [u32; 5] = [32, 38, 40, 48, 56];

impl Settings {
    pub fn look(&self) -> Vec<Node<Msg>> {
        let preferences = &self.state.preferences;
        let prefer = |preference: Preference| ask(Asked::Prefer(preference));
        let themes = [(false, t("light")), (true, t("dark"))];
        let theme = chosen(t("theme"), &themes, preferences.is_dark(), |dark| {
            prefer(Preference::Dark(dark))
        });
        let texts = TEXTS.map(|percent| (percent, format!("{percent}%")));
        let text = chosen(t("text-size"), &texts, preferences.text_percent, |percent| {
            prefer(Preference::Text(percent))
        });
        let motion = switched(t("motion"), t("motion-about"), preferences.motion, |on| {
            Asked::Prefer(Preference::Motion(on))
        });
        let tiling = switched(t("tiling"), t("tiling-about"), self.state.tiling, Asked::Tiling);
        let mut page = vec![Node::new("x-card").children([theme, self.accents(), text])];
        page.extend(group(t("wallpaper"), vec![self.wallpaper()]));
        page.extend(self.panel());
        page.extend(group(t("windows"), vec![tiling, motion]));
        page
    }

    /// Where the programs stand, and how their dock is.
    fn panel(&self) -> Vec<Node<Msg>> {
        let own = self.state.preferences.dock();
        let set = |dock: Dock| ask(Asked::Prefer(Preference::Dock(dock)));
        let kinds = [(Panel::Dock, t("panel-dock")), (Panel::Bar, t("panel-bar"))];
        let kind = chosen(t("panel-kind"), &kinds, own.panel, |panel| set(Dock { panel, ..own }));
        let icons = ICONS.map(|side| (side, side.to_string()));
        let icon = chosen(t("dock-icon"), &icons, own.icon, |icon| set(Dock { icon, ..own }));
        let row = |name: &str, about: Option<&str>, on: bool, turned: fn(&mut Dock, bool)| {
            let switch = switch(on, move |on| {
                let mut dock = own;
                turned(&mut dock, on);
                set(dock)
            });
            let tile = ListTile::new(t(name)).trailing(switch);
            Node::from(match about {
                Some(about) => tile.subtitle(t(about)),
                None => tile,
            })
        };
        let here = row("dock-here", Some("dock-here-about"), own.here, |dock, on| dock.here = on);
        let seconds =
            switched(t("seconds"), String::new(), self.state.preferences.clock_seconds, |on| {
                Asked::Prefer(Preference::Seconds(on))
            });
        if own.panel == Panel::Bar {
            let mut page = group(t("panel"), vec![here, seconds]);
            page.insert(1, Node::new("x-card").child(kind));
            return page;
        }
        let hides =
            row("dock-hides", Some("dock-hides-about"), own.hides, |dock, on| dock.hides = on);
        let trash = row("dock-trash", None, own.trash, |dock, on| dock.trash = on);
        let meters = self.state.preferences.meters;
        let meters = switched(t("meters"), t("meters-about"), meters, |on| {
            Asked::Prefer(Preference::Meters(on))
        });
        let mut page = group(t("panel"), vec![hides, here, trash, meters, seconds]);
        page.insert(1, Node::new("x-card").children([kind, icon]));
        page
    }

    fn accents(&self) -> Node<Msg> {
        let (dark, now) = (self.state.preferences.is_dark(), self.state.preferences.accent);
        let dot = |accent: Accent| {
            Node::new("x-dot")
                .class_if("on", accent == now)
                .attr("role", "radio")
                .attr("aria-checked", (accent == now).to_string())
                .attr("aria-label", t(name(accent)))
                .attr("style", format!("background:#{:06x}", accent.colour(dark)))
                .on_tap(ask(Asked::Prefer(Preference::Accent(accent))))
        };
        Node::new("x-choice")
            .child(Node::new("b").text(t("accent")))
            .child(Node::new("x-chips").children(Accent::ALL.map(dot)))
    }

    fn wallpaper(&self) -> Node<Msg> {
        let own = self.state.preferences.wallpaper.as_ref();
        let name = own.and_then(|path| path.file_name()).map(|name| name.to_string_lossy());
        let back = own.map(|_| {
            let own = ask(Asked::Prefer(Preference::OwnWallpaper));
            button(t("beks-own"), Weight::Quiet, own).class("small")
        });
        let pick = button(t("pick"), Weight::Tonal, ask(Asked::PickWallpaper)).class("small");
        ListTile::new(name.map_or_else(|| t("beks-own"), std::borrow::Cow::into_owned))
            .trailing(Node::new("x-end").child_if(back).child(pick))
            .into()
    }
}

fn name(accent: Accent) -> &'static str {
    match accent {
        Accent::Sea => "accent-sea",
        Accent::Blue => "accent-blue",
        Accent::Iris => "accent-iris",
        Accent::Pink => "accent-pink",
        Accent::Amber => "accent-amber",
    }
}
