//! The keyboard layouts there are, as X11's own list has them.

use std::fs;

const LIST: &str = "/usr/share/X11/xkb/rules/evdev.lst";

/// A layout: its code, its variant's, and what it is called.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    pub code: String,
    pub variant: String,
    pub title: String,
}

/// Every layout and variant, by title.
#[must_use]
pub fn all() -> Vec<Known> {
    let mut all = read(&fs::read_to_string(LIST).unwrap_or_default());
    all.sort_by(|one, other| one.title.cmp(&other.title));
    all
}

fn read(list: &str) -> Vec<Known> {
    let mut group = "";
    let mut all = Vec::new();
    for line in list.lines() {
        if let Some(name) = line.strip_prefix("! ") {
            group = name.trim();
            continue;
        }
        let Some((code, title)) = line.trim().split_once(char::is_whitespace) else {
            continue;
        };
        let (code, title) = (code.to_owned(), title.trim());
        match group {
            "layout" if code != "custom" => {
                all.push(Known { code, variant: String::new(), title: title.to_owned() });
            }
            "variant" => {
                if let Some((layout, title)) = title.split_once(": ") {
                    let (layout, title) = (layout.to_owned(), title.to_owned());
                    all.push(Known { code: layout, variant: code, title });
                }
            }
            _ => {}
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_and_their_variants_are_read() {
        let list = "! model\n  pc105           Generic\n\n! layout\n  uz              Uzbek\n\
                    \n! variant\n  latin           uz: Uzbek (Latin)\n\n! option\n  grp  Switching\n";
        let known = |code: &str, variant: &str, title: &str| Known {
            code: code.to_owned(),
            variant: variant.to_owned(),
            title: title.to_owned(),
        };
        assert_eq!(read(list), [known("uz", "", "Uzbek"), known("uz", "latin", "Uzbek (Latin)")]);
    }
}
