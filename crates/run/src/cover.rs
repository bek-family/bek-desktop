//! What is over the app's page, or in its place: why it stopped, with a way
//! to open it again; and leave asked for a camera, a microphone, the place.

use bek_protocol::Sense;
use bek_sdk::ui::{App, Node, Weight, button, icon};
use bek_surface::words::{speak, t, t_with};

const WORDS: [(&str, &str); 3] = [
    ("en", include_str!("../i18n/en.ftl")),
    ("uz", include_str!("../i18n/uz.ftl")),
    ("ru", include_str!("../i18n/ru.ftl")),
];
const STYLE: &str = include_str!("../ui/cover.css");

/// This program's words, in `language`.
pub fn speak_in(language: &str) {
    speak(language, &WORDS);
}

/// What the page is for.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Why {
    #[default]
    Opening,
    /// The app ended by itself, or could not begin: what the host says of it.
    Stopped(String),
    /// It asks for something that senses the person.
    Asks(Sense),
}

/// What the person pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    OpenAgain,
    Allow(bool),
}

/// The page over the app's.
#[derive(Default)]
pub struct Cover {
    /// The app's title.
    pub title: String,
    pub why: Why,
    pub pressed: Option<Press>,
}

/// What of an engine's words says why the app stopped: after the way there,
/// in its own numbers.
fn cause_of(why: &str) -> &str {
    let trap = why.rsplit_once("wasm trap: ").map(|(_, trap)| trap);
    trap.unwrap_or(why).lines().next().unwrap_or_default()
}

impl App for Cover {
    type Msg = Press;

    fn view(&self) -> Node<Press> {
        let page = Node::new("x-page").class("cover");
        match &self.why {
            Why::Opening => page,
            Why::Stopped(why) => page
                .child(icon("error"))
                .child(
                    Node::new("h1").text(t_with("stopped", &[("app", self.title.as_str().into())])),
                )
                .child(Node::new("p").text(t("stopped-about")))
                .child(Node::new("code").text(cause_of(why)))
                .child(button(t("open-again"), Weight::Filled, Press::OpenAgain)),
            Why::Asks(sense) => {
                let (name, key) = match sense {
                    Sense::Camera => ("photo_camera", "asks-camera"),
                    Sense::Microphone => ("mic", "asks-microphone"),
                    Sense::Location => ("location_on", "asks-location"),
                };
                page.child(icon(name))
                    .child(
                        Node::new("h1").text(t_with(key, &[("app", self.title.as_str().into())])),
                    )
                    .child(Node::new("p").text(t("asks-about")))
                    .child(button(t("allow"), Weight::Filled, Press::Allow(true)))
                    .child(button(t("deny"), Weight::Tonal, Press::Allow(false)))
            }
        }
    }

    fn update(&mut self, message: Press) {
        self.pressed = Some(message);
    }

    fn style() -> &'static str {
        STYLE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bek_surface::words::keys;

    #[test]
    fn each_language_has_every_word() {
        let [en, uz, ru] = WORDS.map(|(_, words)| keys(words));
        assert_eq!((&uz, &ru), (&en, &en));
    }

    #[test]
    fn a_stopped_app_shows_the_trap_and_not_the_way_there() {
        let said = "error while executing at wasm backtrace:\n  1: 0x2: wasm trap: out of fuel";
        assert_eq!(cause_of(said), "out of fuel");
        assert_eq!(cause_of("no such app\nmore"), "no such app");
    }
}
