//! Notifications, and what each Bek app is let use.

use bek_protocol::{Corner, Sense};
use bek_sdk::ui::{ListTile, Node, switch};
use bek_surface::words::t;

use super::{ask, chosen, group, switched};
use crate::asked::{Asked, Preference};
use crate::settings::{Msg, Settings};

impl Settings {
    pub fn notifications(&self) -> Vec<Node<Msg>> {
        let preferences = &self.state.preferences;
        let quiet = switched(t("quiet"), t("quiet-about"), preferences.quiet, |on| {
            Asked::Prefer(Preference::Quiet(on))
        });
        let corners = [(Corner::TopRight, t("top")), (Corner::BottomRight, t("foot"))];
        let corner = chosen(t("where-shown"), &corners, preferences.corner, |corner| {
            ask(Asked::Prefer(Preference::Corner(corner)))
        });
        let clips = switched(t("clips"), t("clips-about"), preferences.clips, |on| {
            Asked::Prefer(Preference::Clips(on))
        });
        let mut page = vec![
            bek_sdk::ui::section([quiet]),
            Node::new("x-card").child(corner),
            bek_sdk::ui::section([clips]),
        ];
        let senses = preferences.allowed.iter().flat_map(|(app, allowed)| {
            allowed.iter().map(move |(sense, on)| self.allows(app, *sense, *on))
        });
        let senses: Vec<Node<Msg>> = senses.collect();
        if !senses.is_empty() {
            page.extend(group(t("allowed"), senses));
        }
        page
    }

    fn allows(&self, app: &str, sense: Sense, on: bool) -> Node<Msg> {
        let id = bek_protocol::bus::app_id(app);
        let program = self.state.programs.iter().find(|program| program.id == id);
        let name = match sense {
            Sense::Camera => "camera",
            Sense::Microphone => "microphone",
            Sense::Location => "location",
        };
        let own = app.to_owned();
        let switch =
            switch(on, move |on| ask(Asked::Prefer(Preference::Allow(own.clone(), sense, on))));
        ListTile::new(program.map_or(app, |program| &program.title))
            .subtitle(t(name))
            .trailing(switch)
            .into()
    }
}
