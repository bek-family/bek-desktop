//! How the desktop looks, for every page of it: the theme, the size of text,
//! motion, and the fonts of letters the phone's own typefaces have not. One
//! place says it, a file of the person's settings the programs watch
//! (bek-protocol names it); here is what a page makes of it.

use std::path::Path;

use render::{Color, Fonts};

use crate::Shows;

/// Bek's ground, as Bek UI's `--bek-ground` has it in each theme: what is
/// beside a page in a wide window.
const LIGHT: Color = Color::rgb(0x00FA_FCFD);
const DARK: Color = Color::rgb(0x000E_1826);
/// Under a panel whose page paints only its own boxes.
const CLEAR: Color = Color::rgb(0).with_alpha(0);
/// Where Ubuntu keeps Noto, its emoji among them.
const NOTO: [&str; 2] = ["/usr/share/fonts/truetype/noto", "/usr/share/fonts/opentype/noto"];

/// The look of the desktop's pages.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    /// How much larger text is than its page says.
    pub text: f32,
    /// How long what moves takes, times what is usual; none for no motion.
    pub pace: Option<f32>,
}

impl Default for Look {
    fn default() -> Self {
        Self { dark: false, text: 1.0, pace: Some(1.0) }
    }
}

impl Look {
    /// A window's page, `made_wide` or for a phone.
    #[must_use]
    pub fn window(self, made_wide: bool) -> Shows {
        let ground = if self.dark { DARK } else { LIGHT };
        Shows { dark: self.dark, made_wide, ground, pace: self.pace }
    }

    /// A panel's page, what is behind seen where it paints nothing.
    #[must_use]
    pub fn panel(self) -> Shows {
        Shows { ground: CLEAR, ..self.window(true) }
    }
}

/// The phone's fonts, with this computer's Noto behind them.
#[must_use]
pub fn fonts(look: Look) -> Fonts {
    let mut fonts = Fonts::new();
    for folder in NOTO.map(Path::new).into_iter().filter(|folder| folder.is_dir()) {
        fonts.more_in(folder);
    }
    fonts.set_text_scale(look.text);
    fonts
}
