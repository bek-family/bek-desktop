//! `bek-theme <folder>`: the compositor's light and dark themes in Bek's
//! colours, written as its settings are.

use cosmic_config::{Config, CosmicConfigEntry};
use cosmic_theme::palette::{Srgb, Srgba};
use cosmic_theme::{CornerRadii, Theme, ThemeBuilder};

fn colour(hex: u32) -> Srgb {
    let part = |shift: u32| ((hex >> shift) & 0xff) as f32 / 255.0;
    Srgb::new(part(16), part(8), part(0))
}

/// A theme on Bek's ground, its card and its accent.
fn built(base: ThemeBuilder, (ground, card, accent): (u32, u32, u32)) -> Theme {
    let radii = CornerRadii { radius_s: [12.0; 4], ..CornerRadii::default() };
    let mut theme = base
        .bg_color(Srgba::from(colour(ground)))
        .primary_container_bg(Srgba::from(colour(card)))
        .accent(colour(accent))
        .corner_radii(radii)
        .build();
    theme.window_hint = Some(colour(accent));
    // No line around the window in front: its shadow and its title say it.
    theme.active_hint = 0;
    theme.gaps = (0, 8);
    // Where the frame's buttons have their pictures: COSMIC's own theme is
    // not in Ubuntu's archive.
    theme.icon_theme = "Adwaita".to_owned();
    theme
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args().nth(1).ok_or("usage: bek-theme <folder>")?;
    let folder = std::path::PathBuf::from(folder);
    // The tokens are bek-host's (crates/dom/src/bek-ui.css): --bek-ground,
    // --bek-card and --bek-accent.
    let light = built(ThemeBuilder::light(), (0xfafcfd, 0xffffff, 0x00665d));
    let dark = built(ThemeBuilder::dark(), (0x0e1826, 0x1a293c, 0x83e8d0));
    for (name, theme) in [
        ("com.system76.CosmicTheme.Light", light),
        ("com.system76.CosmicTheme.Dark", dark),
    ] {
        let config = Config::with_custom_path(name, Theme::VERSION, folder.clone())?;
        theme.write_entry(&config)?;
    }
    Ok(())
}
