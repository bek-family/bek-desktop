//! The store: Bek's apps, installed, brought up to date and taken away.

use bek_sdk::ui::{ListTile, Node, Weight, button, dialog, empty, section};
use bek_services::store::{Offer, Standing};
use bek_surface::words::{t, t_with};

use super::ask;
use crate::asked::Asked;
use crate::settings::{Msg, Settings};

impl Settings {
    pub fn store(&self) -> Vec<Node<Msg>> {
        let Some(offers) = &self.state.offers else {
            if self.state.store_failed {
                let again = button(t("again"), Weight::Filled, ask(Asked::Store));
                return vec![empty("cloud_off", t("store-failed"), t("store-failed-about")), again];
            }
            return vec![empty("storefront", t("store-loads"), "")];
        };
        let about = Node::new("p").class("about").text(t("store-about"));
        vec![about, section(offers.iter().map(|offer| self.offer(offer)))]
    }

    fn offer(&self, offer: &Offer) -> Node<Msg> {
        let act = |words: &str, weight: Weight, message: Msg| {
            button(t(words), weight, message).class("small")
        };
        let install = || ask(Asked::Install(offer.name.clone()));
        let turned = match offer.standing {
            _ if self.state.busy.contains(&offer.name) => {
                Some(Node::new("small").text(t("working")))
            }
            Standing::New => Some(act("install", Weight::Filled, install())),
            Standing::Older => Some(act("update", Weight::Filled, install())),
            Standing::Installed if !offer.own => Some(Node::new("small").text(t("comes-with"))),
            Standing::Installed => None,
        };
        let remove =
            offer.own.then(|| act("remove", Weight::Quiet, Msg::Remove(Some(offer.name.clone()))));
        let size = format!("{} · {:.1} MB", offer.version, offer.size as f64 / 1e6);
        ListTile::new(offer.title.clone())
            .subtitle(format!("{}\n{size}", offer.about))
            .trailing(Node::new("x-end").child_if(turned).child_if(remove))
            .into()
    }

    pub fn asks_removal(&self, name: &str) -> Node<Msg> {
        let offers = self.state.offers.iter().flatten();
        let title = offers.clone().find(|offer| offer.name == name).map_or(name, |it| &it.title);
        dialog(
            t_with("remove-app", &[("app", title.into())]),
            t("remove-app-about"),
            [
                button(t("cancel"), Weight::Quiet, Msg::Remove(None)),
                button(t("remove"), Weight::Critical, ask(Asked::Remove(name.to_owned()))),
            ],
        )
    }
}
