//! The desktop's words in the person's language: Uzbek, Russian or English,
//! each of the three written as Fluent has it (`i18n/<language>.ftl`), with
//! the same keys in all. A word the language lacks is English's.

use std::cell::RefCell;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};

/// The languages there are, the first for whoever speaks none of them.
pub const LANGUAGES: [&str; 3] = ["en", "uz", "ru"];

struct Words {
    /// The person's language, then English.
    bundles: Vec<FluentBundle<FluentResource>>,
    language: String,
}

thread_local! {
    static WORDS: RefCell<Option<Words>> = const { RefCell::new(None) };
}

/// Which of the languages a locale (`uz_UZ.UTF-8`, `ru`) is.
#[must_use]
pub fn language_of(locale: &str) -> &'static str {
    let own = locale.split(['_', '-', '.', '@']).next().unwrap_or_default();
    LANGUAGES.into_iter().find(|language| *language == own).unwrap_or(LANGUAGES[0])
}

/// The program's words, from now on and on this thread, in `language`:
/// `sources` are each language's, by its name.
pub fn speak(language: &str, sources: &[(&str, &str)]) {
    let mut wanted = vec![language];
    if language != LANGUAGES[0] {
        wanted.push(LANGUAGES[0]);
    }
    let texts = wanted.iter().filter_map(|wanted| sources.iter().find(|(name, _)| name == wanted));
    let bundles = texts.map(|(name, text)| bundle(name, text)).collect();
    WORDS.set(Some(Words { bundles, language: language.to_owned() }));
}

fn bundle(language: &str, text: &str) -> FluentBundle<FluentResource> {
    let identifiers = language.parse().into_iter().collect();
    let mut bundle = FluentBundle::new(identifiers);
    // Marks that keep a value's direction apart are drawn as boxes by some
    // fonts, and none of the three languages needs them.
    bundle.set_use_isolating(false);
    let resource = FluentResource::try_new(text.to_owned()).unwrap_or_else(|(whole, errors)| {
        log::error!("{language}: words are written wrong: {errors:?}");
        whole
    });
    bundle.add_resource_overriding(resource);
    bundle
}

/// The language spoken.
#[must_use]
pub fn language() -> String {
    WORDS
        .with_borrow(|words| words.as_ref().map(|words| words.language.clone()))
        .unwrap_or_default()
}

/// The word `key`.
#[must_use]
pub fn t(key: &str) -> String {
    t_with(key, &[])
}

/// The word `key`, given `args`; the key itself, for a word that is nowhere.
#[must_use]
pub fn t_with(key: &str, args: &[(&str, FluentValue<'_>)]) -> String {
    let args: FluentArgs<'_> = args.iter().cloned().collect();
    let found = WORDS.with_borrow(|words| {
        words.as_ref()?.bundles.iter().find_map(|bundle| {
            let pattern = bundle.get_message(key)?.value()?;
            let mut errors = Vec::new();
            Some(bundle.format_pattern(pattern, Some(&args), &mut errors).into_owned())
        })
    });
    found.unwrap_or_else(|| key.to_owned())
}

/// The keys a language's words have, for a test to hold the three to each
/// other.
#[must_use]
pub fn keys(source: &str) -> Vec<&str> {
    let starts = |line: &&str| line.starts_with(|first: char| first.is_ascii_alphabetic());
    let names = source.lines().filter(starts).filter_map(|line| line.split_once('='));
    let mut keys: Vec<&str> = names.map(|(key, _)| key.trim()).collect();
    keys.sort_unstable();
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_the_languages_or_else_english_or_else_its_key() {
        let sources = [("en", "lock = Lock\nonly = Only\n"), ("uz", "lock = Qulflash\n")];
        speak("uz", &sources);
        assert_eq!([t("lock"), t("only"), t("none")], ["Qulflash", "Only", "none"]);
        assert_eq!(language(), "uz");
    }

    #[test]
    fn a_count_is_said_as_the_language_says_it() {
        let ru = "windows = { $count ->\n    [one] { $count } окно\n    [few] { $count } окна\n   *[many] { $count } окон\n}\n";
        speak("ru", &[("ru", ru)]);
        let said = |count: i32| t_with("windows", &[("count", count.into())]);
        assert_eq!([said(1), said(3), said(5)], ["1 окно", "3 окна", "5 окон"]);
    }

    #[test]
    fn a_locale_is_one_of_the_three_languages() {
        assert_eq!(
            ["uz_UZ.UTF-8", "ru-RU", "de_DE", "C"].map(language_of),
            ["uz", "ru", "en", "en"]
        );
    }
}
