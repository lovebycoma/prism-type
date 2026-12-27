//! The text of the settings window and the popup. Each language is one file
//! in `i18n/`, and code names a line by its section and key: `t("common.add")`.
//! A line missing in a language is shown in English.

use std::collections::HashMap;
use std::sync::OnceLock;

/// A language of the interface.
struct Language {
    /// The setting's value and the start of the locale.
    id: &'static str,
    /// Its own name, for the picker.
    name: &'static str,
    file: &'static str,
}

/// English first: the others fall back to it. To add one, copy `en.toml`,
/// translate it, and add its line here.
const LANGUAGES: [Language; 2] = [
    Language {
        id: "en",
        name: "English",
        file: include_str!("../i18n/en.toml"),
    },
    Language {
        id: "ko",
        name: "한국어",
        file: include_str!("../i18n/ko.toml"),
    },
];

type Texts = HashMap<String, String>;

static CHOSEN: OnceLock<Option<Texts>> = OnceLock::new();

/// Picks the language: one by its id, or `auto`, which follows the locale.
pub fn init(setting: &str) {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find(|v| !v.is_empty())
        .unwrap_or_default();
    let language = pick(setting, &locale);
    let texts = (language.id != LANGUAGES[0].id).then(|| read(language.file));
    let _ = CHOSEN.set(texts);
}

fn pick(setting: &str, locale: &str) -> &'static Language {
    let of = |id: &str| LANGUAGES.iter().find(|l| l.id == id);
    of(setting.trim())
        .or_else(|| of(locale.split(['_', '.', '@']).next().unwrap_or_default()))
        .unwrap_or(&LANGUAGES[0])
}

/// The languages to choose from: id and name.
pub fn languages() -> impl Iterator<Item = (&'static str, &'static str)> {
    LANGUAGES.iter().map(|l| (l.id, l.name))
}

/// A file's lines by `section.key`. The files are part of the program, and a
/// test reads each of them.
fn read(file: &str) -> Texts {
    let sections: HashMap<String, HashMap<String, String>> =
        toml::from_str(file).unwrap_or_default();
    sections
        .into_iter()
        .flat_map(|(section, lines)| {
            lines
                .into_iter()
                .map(move |(key, text)| (format!("{section}.{key}"), text))
        })
        .collect()
}

fn english() -> &'static Texts {
    static ENGLISH: OnceLock<Texts> = OnceLock::new();
    ENGLISH.get_or_init(|| read(LANGUAGES[0].file))
}

/// The text of a key.
pub fn t(key: &str) -> &str {
    let chosen = CHOSEN.get().and_then(Option::as_ref);
    chosen
        .and_then(|texts| texts.get(key))
        .or_else(|| english().get(key))
        .map_or(key, String::as_str)
}

/// The text of a key with its `{}` filled in.
pub fn tf(key: &str, arg: &str) -> String {
    t(key).replacen("{}", arg, 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::Path;

    /// The program's source, without this file.
    fn source() -> String {
        fn add(dir: &Path, all: &mut String) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    add(&path, all);
                } else if !path.ends_with("i18n.rs") {
                    all.push_str(&std::fs::read_to_string(path).unwrap());
                }
            }
        }
        let mut all = String::new();
        add(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        all
    }

    /// Every string in the source that looks like a key: `section.name`,
    /// with a section the English file has.
    fn keys_in(source: &str) -> BTreeSet<String> {
        let sections: BTreeSet<&str> = english()
            .keys()
            .filter_map(|k| Some(k.split_once('.')?.0))
            .collect();
        let word = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        };
        source
            .split('"')
            .filter(|s| {
                s.split_once('.')
                    .is_some_and(|(section, name)| sections.contains(section) && word(name))
            })
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn every_file_can_be_read() {
        for language in &LANGUAGES {
            let file: Result<toml::Table, _> = toml::from_str(language.file);
            assert!(file.is_ok(), "{}.toml: {}", language.id, file.unwrap_err());
            assert!(!read(language.file).is_empty(), "{}.toml", language.id);
        }
    }

    #[test]
    fn code_and_english_have_the_same_keys() {
        let used = keys_in(&source());
        let missing: Vec<_> = used
            .iter()
            .filter(|k| !english().contains_key(*k))
            .collect();
        assert!(missing.is_empty(), "not in en.toml: {missing:?}");
        let unused: Vec<_> = english().keys().filter(|k| !used.contains(*k)).collect();
        assert!(unused.is_empty(), "never used: {unused:?}");
    }

    /// A line may be missing in a translation (English shows then), but one
    /// that English lacks is a typo or a leftover, and what the program
    /// fills in must have a place.
    #[test]
    fn translations_fit_the_english() {
        for language in &LANGUAGES[1..] {
            for (key, text) in read(language.file) {
                let Some(english) = english().get(&key) else {
                    panic!("{}.toml: {key} is not in en.toml", language.id);
                };
                let places = |s: &str| s.matches("{}").count();
                assert_eq!(places(&text), places(english), "{}: {key}", language.id);
            }
        }
    }

    #[test]
    fn korean_is_complete() {
        let korean = read(LANGUAGES[1].file);
        let missing: Vec<_> = english()
            .keys()
            .filter(|k| !korean.contains_key(*k))
            .collect();
        assert!(missing.is_empty(), "not in ko.toml: {missing:?}");
    }

    #[test]
    fn the_language_follows_the_setting_then_the_locale() {
        assert_eq!(pick("ko", "en_US.UTF-8").id, "ko");
        assert_eq!(pick("auto", "ko_KR.UTF-8").id, "ko");
        assert_eq!(pick("auto", "C").id, "en");
        assert_eq!(pick("auto", "kok_IN").id, "en");
        assert_eq!(pick("en", "ko_KR.UTF-8").id, "en");
    }
}
