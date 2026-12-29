//! What a locked monitor shows: the time, whose computer it is, and how much
//! of the password is written.

use bek_sdk::ui::{App, Node, Weight, button, icon};
use bek_services::power::Battery;
use bek_surface::words::{t, t_with};
use jiff::civil::DateTime;

const STYLE: &str = include_str!("../ui/lock.css");
/// The most dots that are drawn: no more letters are told of.
const DOTS: usize = 24;

/// What the lock is at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum At {
    #[default]
    Waiting,
    Checking,
    /// The last one was wrong; the next is taken in so many seconds.
    Wrong(u64),
}

/// What the page is made from; each monitor's has the same.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub now: DateTime,
    pub person: String,
    pub letters: usize,
    pub at: At,
    pub layout: Option<String>,
    pub battery: Option<Battery>,
    pub capitals: bool,
}

#[derive(Default)]
pub struct Face {
    pub shown: Shown,
    /// The picture behind, by its number on the page.
    pub ground: Option<u32>,
    pub pressed: bool,
}

impl App for Face {
    type Msg = ();

    fn view(&self) -> Node<()> {
        let Shown { now, person, .. } = &self.shown;
        let clock = format!("{:02}:{:02}", now.hour(), now.minute());
        let ground = self.ground.map(|number| Node::new("img").attr("src", number.to_string()));
        Node::new("x-lock")
            .child_if(ground)
            .child(Node::new("x-shade"))
            .child(
                Node::new("x-time")
                    .child(Node::new("h1").text(clock))
                    .child(Node::new("p").text(day(*now))),
            )
            .child(
                Node::new("x-ask")
                    .child(Node::new("b").text(person.clone()))
                    .child(self.field())
                    .child(Node::new("small").text(self.said())),
            )
            .child(self.foot())
    }

    fn update(&mut self, (): ()) {
        self.pressed = true;
    }

    fn style() -> &'static str {
        STYLE
    }
}

impl Face {
    /// The password's field: a dot a letter, and the button that gives it.
    fn field(&self) -> Node<()> {
        let letters = self.shown.letters;
        let dots = (0..letters.min(DOTS)).map(|_| Node::new("i"));
        let inside = if letters == 0 {
            Node::new("span").text(t("password"))
        } else {
            Node::new("x-dots").children(dots)
        };
        Node::new("x-secret")
            .class_if("wrong", matches!(self.shown.at, At::Wrong(_)))
            .attr("role", "textbox")
            .attr("aria-label", t("password"))
            .child(icon("lock"))
            .child(inside)
            .child(
                button("", Weight::Filled, ())
                    .attr("aria-label", t("unlock"))
                    .child(icon("arrow_forward")),
            )
    }

    fn said(&self) -> String {
        match self.shown.at {
            At::Checking => t("checking"),
            At::Wrong(0) => t("wrong"),
            At::Wrong(seconds) => t_with("wait", &[("seconds", (seconds as f64).into())]),
            At::Waiting if self.shown.capitals => t("capitals"),
            At::Waiting => t("write-password"),
        }
    }

    fn foot(&self) -> Node<()> {
        let layout = self.shown.layout.as_ref().map(|layout| {
            Node::new("x-hbox")
                .child(icon("language"))
                .child(Node::new("span").text(layout.to_uppercase()))
        });
        let battery = self.shown.battery.map(|battery| {
            let glyph = if battery.charging { "battery_charging_full" } else { "battery_full" };
            Node::new("x-hbox")
                .child(icon(glyph))
                .child(Node::new("span").text(format!("{}%", battery.percent)))
        });
        Node::new("x-foot").child_if(layout).child_if(battery)
    }
}

fn day(now: DateTime) -> String {
    let weekday = t(&format!("weekday-{}", now.date().weekday().to_monday_one_offset()));
    let month = t(&format!("month-of-{}", now.month()));
    let day = [("day", now.day().into()), ("month", month.into()), ("weekday", weekday.into())];
    t_with("long-day", &day)
}

impl Face {
    /// Whether the page would be the same made from `shown`: its seconds are
    /// not on it.
    #[must_use]
    pub fn is_as(&self, shown: &Shown) -> bool {
        let minute = |now: DateTime| (now.date(), now.hour(), now.minute());
        let same = minute(self.shown.now) == minute(shown.now);
        same && self.shown == Shown { now: self.shown.now, ..shown.clone() }
    }
}
