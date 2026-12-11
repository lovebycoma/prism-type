//! Lists English words whose keys type a word of another language too, for
//! scripts/gen-context.py: ambiguous < words.txt prints `word ko ja` lines,
//! with `-` where the keys are no word (cmd 층 -, node - ので).

use std::io::{BufRead, Write};

use prism_core::{KoreanLayout, lexicon::Lexicon, romaji};

fn main() {
    let lex = Lexicon::global();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for word in stdin.lock().lines().map_while(Result::ok) {
        let word = word.trim();
        if word.len() < 2 || !word.bytes().all(|b| b.is_ascii_lowercase()) {
            continue;
        }
        let ko = KoreanLayout::Dubeolsik.compose(word);
        let ko = (ko.text.chars().all(prism_core::hangul::is_syllable)
            && lex.ko_rank(&ko.text).is_some())
        .then_some(ko.text);
        let r = romaji::reading(word);
        let ja = (r.invalid == 0
            && r.pending.is_empty()
            && r.kana.chars().count() >= 2
            && lex.ja_rank(&r.kana).is_some())
        // Only the usual spelling: nobody types `cara` for から.
        .then_some(r.kana)
        .filter(|kana| romaji::romaji(kana) == word);
        if ko.is_some() || ja.is_some() {
            let _ = writeln!(
                out,
                "{word} {} {}",
                ko.as_deref().unwrap_or("-"),
                ja.as_deref().unwrap_or("-")
            );
        }
    }
}
