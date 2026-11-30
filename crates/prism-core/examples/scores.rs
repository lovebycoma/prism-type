//! Prints detector scores for each argument, read as QWERTY keys.

use prism_core::{Detector, Lang, hangul, lexicon::Lexicon};

fn main() {
    let lex = Lexicon::global();
    let detector = Detector::default();
    for keys in std::env::args().skip(1) {
        let c = hangul::compose(&keys);
        println!(
            "{keys:14} en_rank={:>6?} en={:6.2} | {:10} clean={} ko_rank={:>6?} ko={:6.2} | word: latin={:?} hangul={:?}",
            lex.en_rank(&keys.to_lowercase()),
            lex.en_score(&keys, true),
            c.text,
            c.is_clean(),
            lex.ko_rank(&c.text),
            lex.ko_score(&c.text, true),
            detector.judge_word(&keys, Lang::Latin).map(|j| j.text),
            detector.judge_word(&keys, Lang::Hangul).map(|j| j.text),
        );
    }
}
