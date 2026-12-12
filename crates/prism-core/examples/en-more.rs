//! Filters wordfreq's rare English words for data/dict/en-more.txt:
//! en-more < words.txt > en-more.txt, one word per line, most frequent first.
//! Leaves out what would cost Korean or Japanese more than it gives English:
//! letters that type a Korean word (andjtdmf is 무엇을 in the wrong mode),
//! romaji of a Japanese word (suita), and words of four letters or fewer,
//! which are mostly abbreviations and make unknown Korean words switch
//! mid-word (뭉개 at andr). `en-more 4` keeps words from four letters on,
//! for data/dict/en-tech.txt (see scripts/gen-en-tech.py).

use std::io::{BufRead, Write};

use prism_core::{KoreanLayout, lexicon::Lexicon, romaji};

fn main() {
    let lex = Lexicon::global();
    // en-more 4 keeps shorter words too (for en-tech.txt).
    let min: usize = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(5);
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for word in stdin.lock().lines().map_while(Result::ok) {
        let word = word.trim();
        if word.len() < min || !word.bytes().all(|b| b.is_ascii_lowercase()) {
            continue;
        }
        let ko = KoreanLayout::Dubeolsik.compose(word);
        let syllables = ko.text.chars().all(prism_core::hangul::is_syllable);
        // A listed word, or one followed by a short ending (무엇 + 을).
        let chars: Vec<char> = ko.text.chars().collect();
        let korean = (chars.len().saturating_sub(2)..=chars.len())
            .filter(|&n| n > 0)
            .any(|n| {
                lex.ko_rank(&chars[..n].iter().collect::<String>())
                    .is_some()
            });
        if syllables && korean {
            continue;
        }
        let r = romaji::reading(word);
        if r.invalid == 0 && r.pending.is_empty() && lex.ja_rank(&r.kana).is_some() {
            continue;
        }
        let _ = writeln!(out, "{word}");
    }
}
