//! How long a frame of a page takes to draw, by the processor alone, in
//! windows up to a whole 4K monitor: a list of a thousand rows scrolled by
//! two fingers, and the whole page drawn anew. Run it as it is shipped:
//! `cargo run --release --package bek-surface --example frames`.

use std::time::{Duration, Instant};

use bek_protocol::Preferences;
use bek_sdk::ui::{App, Node};
use bek_surface::look::Look;
use bek_surface::{What, Widgets};
use render::Fonts;

const FRAMES: usize = 200;
/// The windows: each one's name, its pixels, and how many of them a pixel
/// of the page is.
const WINDOWS: [(&str, (u32, u32), f32); 6] = [
    ("a phone's window", (412, 840), 1.0),
    ("a phone's window, 200 %", (824, 1680), 2.0),
    ("Full HD", (1920, 1080), 1.0),
    ("2560x1440, 125 %", (2560, 1440), 1.25),
    ("4K, 150 %", (3840, 2160), 1.5),
    ("4K, 200 %", (3840, 2160), 2.0),
];

#[derive(Default)]
struct List;

impl App for List {
    type Msg = ();

    fn view(&self) -> Node<()> {
        let rows = (0..1000).map(|row| {
            Node::new("div")
                .class("row")
                .child(Node::new("h3").text(format!("Oʻzbekiston gʻoyasi {row}")))
                .child(Node::new("p").text("Bugun, 10:00 · eslatma, ikki rasm va bitta ovoz bilan"))
        });
        Node::new("x-page").child(Node::new("x-scroll").class("rows").children(rows))
    }

    fn update(&mut self, (): ()) {}

    fn style() -> &'static str {
        ".rows { flex: 1; padding: 16px; gap: 12px; }
         .row { background: var(--surface); border-radius: 16px; padding: 14px 16px;
                box-shadow: 0 2px 8px #0002; }"
    }
}

/// The middle one, the one of a hundred that takes longest but five, and the
/// longest.
fn told(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let ms = |at: usize| times[at.min(times.len() - 1)].as_secs_f64() * 1000.0;
    let (middle, slow, most) = (ms(times.len() / 2), ms(times.len() * 95 / 100), ms(times.len()));
    println!("  {name:<10} {middle:6.2} ms, 95 of 100 within {slow:6.2} ms, at most {most:6.2} ms");
}

fn main() {
    let mut fonts = Fonts::new();
    let look = Look::of(&Preferences::default());
    for (name, size, scale) in WINDOWS {
        let mut list = Widgets::new(List, look.window(true));
        list.resize(size, scale);
        let began = Instant::now();
        list.draw(&mut fonts);
        println!("{name}: the first {:.1} ms", began.elapsed().as_secs_f64() * 1000.0);
        let at = (size.0 as f32 / scale / 2.0, size.1 as f32 / scale / 2.0);
        let mut scrolled = Vec::with_capacity(FRAMES);
        for _ in 0..FRAMES {
            let began = Instant::now();
            let what = What::Scroll { at, by: (0.0, 23.0), steps: (0.0, 0.0), ended: false };
            list.happened(&mut fonts, &what);
            if list.draw(&mut fonts).is_some() {
                scrolled.push(began.elapsed());
            }
        }
        assert_eq!(scrolled.len(), FRAMES, "every frame is another");
        told("scrolled", scrolled);
        let mut anew = Vec::new();
        for turn in 0..FRAMES / 10 {
            let look = Look { dark: turn % 2 == 0, ..look };
            list.set_shows(look.window(true));
            let began = Instant::now();
            list.draw(&mut fonts);
            anew.push(began.elapsed());
        }
        told("anew", anew);
    }
}
