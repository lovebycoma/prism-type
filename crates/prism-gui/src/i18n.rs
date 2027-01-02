//! The languages of the settings window and the popup, one file each in
//! `i18n/`.

use nokmagi::i18n::Language;

/// English first: the others fall back to it. To add one, copy `en.toml`,
/// translate it, and add its line here.
pub const LANGUAGES: &[Language] = &[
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

#[cfg(test)]
mod tests {
    use super::*;
    use nokmagi::i18n::{missing, problems};
    use std::path::Path;

    #[test]
    fn code_and_translations_fit_the_english() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        assert_eq!(problems(LANGUAGES, &source), Vec::<String>::new());
    }

    #[test]
    fn korean_is_complete() {
        assert_eq!(missing(LANGUAGES, "ko"), Vec::<String>::new());
    }
}
