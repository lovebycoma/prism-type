//! Prints detector scores for each argument, read as QWERTY keys.

use prism_core::{Detector, Lang, Langs, hangul, lexicon::Lexicon, romaji};

fn main() {
    let lex = Lexicon::global();
    let detector = Detector::default().with_langs(Langs::of(&Lang::ALL));
    for keys in std::env::args().skip(1) {
        let c = hangul::compose(&keys);
        let r = romaji::reading(&keys);
        let kana = r.complete().unwrap_or_default();
        println!(
            "{keys:16} en={:>6?} {:5.2} | {:8} ko={:>6?} {:5.2} | {kana:10} rare={} ja={:>6?} bi={:5.2} seg={:5.2} | latin={:?} hangul={:?} kana={:?}",
            lex.en_rank(&keys.to_lowercase()),
            lex.en_score(&keys, true),
            c.text,
            lex.ko_rank(&c.text),
            lex.ko_score(&c.text, true),
            r.rare,
            lex.ja_rank(&kana),
            lex.ja_score(&kana, true),
            lex.ja_segment_score(&kana),
            detector.judge_word(&keys, Lang::Latin).map(|j| j.text),
            detector.judge_word(&keys, Lang::Hangul).map(|j| j.text),
            detector.judge_word(&keys, Lang::Kana).map(|j| j.text),
        );
    }
}
