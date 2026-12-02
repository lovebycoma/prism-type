//! Decides whether a key sequence was typed in the wrong input mode.

use std::collections::HashMap;

use crate::hangul::{self, Composition};
use crate::layout::{Layouts, unshifted};
use crate::lexicon::Lexicon;
use crate::romaji;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    /// A Latin keyboard, for English.
    Latin,
    /// A Hangul input method, for Korean.
    Hangul,
    /// A romaji input method such as mozc, for Japanese.
    Kana,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::Latin, Lang::Hangul, Lang::Kana];

    pub fn code(self) -> u32 {
        self as u32
    }

    pub fn from_code(code: u32) -> Option<Lang> {
        Lang::ALL.get(code as usize).copied()
    }
}

/// The languages whose input methods are available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Langs(u8);

impl Langs {
    pub const NONE: Langs = Langs(0);

    pub fn of(langs: &[Lang]) -> Langs {
        Langs(langs.iter().fold(0, |bits, l| bits | 1 << l.code()))
    }

    pub fn has(self, lang: Lang) -> bool {
        self.0 & 1 << lang.code() != 0
    }

    pub fn count(self) -> u32 {
        self.0.count_ones()
    }
}

impl Default for Langs {
    fn default() -> Self {
        Langs::of(&[Lang::Latin, Lang::Hangul])
    }
}

/// The text that should replace a word, and the mode to continue in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judgement {
    pub text: String,
    pub lang: Lang,
}

const EN_PLAUSIBLE: f32 = -1.6;
const EN_IMPLAUSIBLE: f32 = -1.8;
const EN_PLAUSIBLE_UNKNOWN: f32 = -1.9;
const KO_PLAUSIBLE: f32 = -2.2;
const KO_IMPLAUSIBLE: f32 = -2.3;
const KO_UNSEEN_FLOOR: f32 = -2.6;
const KO_MARGIN: f32 = 0.4;
const KO_PREFIX_FLOOR: f32 = -3.2;
const EN_COMMON_RANK: u32 = 2_000;
const KO_RARE_RANK: u32 = 30_000;
const EN_PREFIX_IMPLAUSIBLE: f32 = -2.2;
const EN_RARE_RANK: u32 = 20_000;
const EN_RAREST_RANK: u32 = 25_000;
const KO_COMMON_RANK: u32 = 1_000;
// Thresholds on the morpheme split score (see `Lexicon::ja_segment_score`).
const JA_STRONG: f32 = -1.7;
const JA_WEAK: f32 = -2.4;
const JA_MARGIN: f32 = -1.05;
const JA_ENGLISH_OVERRIDE: f32 = -2.45;
const JA_PREFIX: f32 = -1.8;
const KA_ENGLISH_RANK: u32 = 5_000;
const JA_COMMON_RANK: u32 = 2_000;
// In Hangul mode, a Japanese word this common beats English this many times
// rarer.
const JA_OVER_EN_RANK: u32 = 1_000;
const JA_OVER_EN_RATIO: u32 = 30;
// How much more common a Korean word must be to replace a Japanese word typed
// in Kana mode.
const KO_OVER_JA: u32 = 8;
const ALT_KO_RANK: u32 = 5_000;
const ALT_KO_RARE_EN_RANK: u32 = 20_000;
const ALT_EN_RANK: u32 = 10_000;
const ALT_KO_UNKNOWN: f32 = -3.5;
// English that is sure once no Korean word can start with the keys.
const EN_SURE_RANK: u32 = 20_000;
// Where words learned from typing rank among dictionary words.
const USER_RANK: u32 = 1_500;
const EN_SURE_PREFIX: f32 = -2.0;

/// Korean particles and endings that often follow an English word.
const PARTICLES: &[&str] = &[
    "은",
    "는",
    "이",
    "가",
    "을",
    "를",
    "에",
    "의",
    "로",
    "으로",
    "와",
    "과",
    "도",
    "만",
    "에서",
    "에게",
    "한테",
    "께",
    "까지",
    "부터",
    "처럼",
    "보다",
    "랑",
    "이랑",
    "하고",
    "이나",
    "나",
    "이다",
    "입니다",
    "이에요",
    "예요",
    "이야",
    "야",
    "이고",
    "라고",
    "이라고",
    "에는",
    "에서는",
    "으로는",
    "로는",
    "에도",
    "으로도",
    "로도",
    "만큼",
    "마다",
    "밖에",
    "이란",
    "란",
    "인",
    "인데",
    "이면",
    "면",
    "하다",
    "해요",
    "했어요",
    "합니다",
    "했습니다",
    "하는",
    "한",
    "할",
    "해서",
    "하면",
    "했다",
    "해",
    "해줘",
    "하기",
    "했는데",
    "같은",
    "같아요",
    "쓰는",
    "써서",
];

/// Chat words made of jamo, written without full syllables.
const JAMO_WORDS: &[&str] = &[
    "ㅇㅇ", "ㄴㄴ", "ㄱㄱ", "ㅂㅂ", "ㅃㅃ", "ㄷㄷ", "ㅇㅋ", "ㄱㅅ", "ㄳ", "ㅈㅅ", "ㅊㅋ", "ㅎㅇ",
    "ㄹㅇ", "ㅇㅈ", "ㅅㄱ",
];

/// Romaji Japanese typists don't use even for loanwords: `c` outside `ch`,
/// or `q` (cafe, aqua).
fn odd_spelling(lower: &str) -> bool {
    let b = lower.as_bytes();
    b.iter()
        .enumerate()
        .any(|(i, &c)| c == b'q' || c == b'c' && b.get(i + 1) != Some(&b'h'))
}

/// Jamo-only slang such as ㅋㅋ, ㅠㅠ, or ㅇㅇ.
fn is_jamo_slang(c: &Composition) -> bool {
    c.syllables == 0
        && c.text.chars().count() >= 2
        && (c
            .text
            .chars()
            .all(|j| matches!(j, 'ㅋ' | 'ㅎ' | 'ㅠ' | 'ㅜ'))
            || JAMO_WORDS.contains(&c.text.as_str()))
}

/// True for a composition of complete syllables with no stray symbols.
fn ko_clean(c: &Composition) -> bool {
    c.is_clean() && c.text.chars().all(hangul::is_syllable)
}

/// The word's two readings: Latin text and Hangul composition.
struct Readings {
    latin: String,
    lower: String,
    /// True when the Latin reading has non-letters inside it, like `t'd`.
    latin_broken: bool,
    ko: Composition,
}

pub struct Detector<'a> {
    lex: &'a Lexicon,
    layouts: Layouts,
    langs: Langs,
    /// Words learned from typing, written in their language; they count as
    /// dictionary words.
    user: Option<&'a HashMap<String, Lang>>,
}

impl Default for Detector<'static> {
    fn default() -> Self {
        Detector::new(Lexicon::global(), Layouts::default())
    }
}

impl<'a> Detector<'a> {
    pub fn new(lex: &'a Lexicon, layouts: Layouts) -> Self {
        Detector {
            lex,
            layouts,
            langs: Langs::default(),
            user: None,
        }
    }

    /// Adds words learned from typing.
    pub fn with_user_words(mut self, words: &'a HashMap<String, Lang>) -> Self {
        self.user = (!words.is_empty()).then_some(words);
        self
    }

    fn user_word(&self, text: &str, lang: Lang) -> bool {
        self.user.is_some_and(|u| u.get(text) == Some(&lang))
    }

    fn ko_rank(&self, text: &str) -> Option<u32> {
        self.lex
            .ko_rank(text)
            .or_else(|| self.user_word(text, Lang::Hangul).then_some(USER_RANK))
    }

    /// True when some English word starts with these lowercase letters.
    fn en_prefix(&self, lower: &str) -> bool {
        self.lex.en_prefix_count(lower, 1) > 0
            || self.user.is_some_and(|u| {
                u.iter()
                    .any(|(w, &l)| l == Lang::Latin && w.starts_with(lower))
            })
    }

    /// True when some Korean word, learned ones included, starts with these keys.
    fn ko_keys_alive(&self, keys: &str) -> bool {
        let korean = self.layouts.korean;
        self.lex.ko_keys_alive(korean, keys)
            || self.user.is_some_and(|u| {
                let typed = korean.decompose(&korean.compose(keys).text);
                u.iter()
                    .any(|(w, &l)| l == Lang::Hangul && korean.decompose(w).starts_with(&typed))
            })
    }

    /// Limits conversions to languages with an input method.
    pub fn with_langs(mut self, langs: Langs) -> Self {
        self.langs = langs;
        self
    }

    fn readings(&self, keys: &str) -> Readings {
        let latin = self.layouts.latin.text(keys);
        let core = latin.trim_matches(|c: char| c.is_ascii_punctuation());
        let latin_broken = core.is_empty() || !core.chars().all(|c| c.is_ascii_alphabetic());
        Readings {
            lower: core.to_ascii_lowercase(),
            latin,
            latin_broken,
            ko: self.layouts.korean.compose(keys),
        }
    }

    fn en_rank(&self, r: &Readings) -> Option<u32> {
        if r.latin_broken {
            None
        } else {
            self.lex
                .en_rank(&r.lower)
                .or_else(|| self.user_word(&r.lower, Lang::Latin).then_some(USER_RANK))
        }
    }

    fn en_score(&self, r: &Readings, complete: bool) -> f32 {
        if r.latin_broken {
            -9.0
        } else {
            self.lex.en_score(&r.lower, complete)
        }
    }

    /// True when the case pattern only makes sense in English, like `GitHub` or `TV`.
    fn has_english_case(&self, keys: &str) -> bool {
        let latin: Vec<char> = self.layouts.latin.text(keys).chars().collect();
        let physical: Vec<char> = keys.chars().collect();
        let letters: Vec<char> = latin
            .iter()
            .copied()
            .filter(|c| c.is_ascii_alphabetic())
            .collect();
        if letters.len() >= 2 && letters.iter().all(|c| c.is_ascii_uppercase()) {
            return true;
        }
        let korean = self.layouts.korean;
        (0..latin.len()).any(|i| {
            if !latin[i].is_ascii_uppercase() || korean.shift_matters(physical[i]) {
                return false;
            }
            // Allow a late Shift release right after a shifted Korean key (RJwnj).
            !(i > 0
                && unshifted(physical[i - 1]).is_some()
                && korean.shift_matters(physical[i - 1]))
        })
    }

    /// Judges a finished word of physical keys. Returns `None` when the word
    /// should stay as typed.
    pub fn judge_word(&self, keys: &str, current: Lang) -> Option<Judgement> {
        if keys.chars().count() < 2 {
            return None;
        }
        let has = |l| self.langs.has(l);
        match current {
            Lang::Latin => {
                if has(Lang::Hangul)
                    && let Some(j) = self.latin_to_hangul(keys)
                {
                    return Some(j);
                }
                if has(Lang::Kana) {
                    return self.to_kana(keys);
                }
                None
            }
            Lang::Hangul => {
                let r = self.readings(keys);
                if let Some(ko_rank) = ko_clean(&r.ko).then(|| self.ko_rank(&r.ko.text)).flatten() {
                    // A very common English word beats a rare Korean one (for, not 랙).
                    let common_english = self.en_rank(&r).is_some_and(|e| e < EN_COMMON_RANK);
                    if !(common_english && ko_rank > KO_RARE_RANK) {
                        return None;
                    }
                }
                let rare_english = self.en_rank(&r).is_some_and(|rank| rank > EN_RARE_RANK);
                if has(Lang::Kana)
                    && !self.ko_plausible(&r)
                    && !(rare_english && ko_clean(&r.ko) && self.korean_shift(keys))
                    && let Some(j) = self.to_kana(keys)
                {
                    return Some(j);
                }
                // Neither reading was typed in its own mode, so a far more
                // common Japanese word beats rare English (kono, not kono).
                if has(Lang::Kana)
                    && !self.ko_plausible(&r)
                    && let Some(j) = self.common_kana(keys, &r)
                {
                    return Some(j);
                }
                if has(Lang::Latin) {
                    self.hangul_to_latin(keys)
                } else {
                    None
                }
            }
            Lang::Kana => self.kana_to_other(keys),
        }
    }

    /// For a word that stays as typed: its reading in another available
    /// language when that reading is a common word too, like `to` typed in
    /// Hangul mode (새). The next word may decide between them.
    pub fn alternative(&self, keys: &str, current: Lang) -> Option<Judgement> {
        let r = self.readings(keys);
        let to = |text: String, lang| Some(Judgement { text, lang });
        match current {
            Lang::Latin if self.langs.has(Lang::Hangul) && !self.has_english_case(keys) => {
                if is_jamo_slang(&r.ko) {
                    return to(r.ko.text.clone(), Lang::Hangul);
                }
                if !ko_clean(&r.ko) {
                    return None;
                }
                let known = match self.ko_rank(&r.ko.text) {
                    // A rare syllable alone (옥, 즈) needs the words around it.
                    // Rare English makes a less common Korean word likely too (vhs, 폰).
                    Some(rank) => {
                        let en = self.en_rank(&r);
                        rank < ALT_KO_RANK
                            || r.ko.syllables == 1 && en.is_none()
                            || rank < ALT_KO_RARE_EN_RANK && en.is_none_or(|e| e > EN_RARE_RANK)
                    }
                    // In no dictionary but made of real syllables, like 개빡침.
                    None => {
                        self.en_rank(&r).is_none()
                            && self.lex.ko_known_syllables(&r.ko.text)
                            && self.lex.ko_score(&r.ko.text, true) > ALT_KO_UNKNOWN
                    }
                };
                known.then(|| to(r.ko.text.clone(), Lang::Hangul))?
            }
            Lang::Hangul | Lang::Kana if self.langs.has(Lang::Latin) => {
                let common = self.en_rank(&r).is_some_and(|rank| rank < ALT_EN_RANK);
                (common || current == Lang::Hangul && self.rare_syllable(keys, &r))
                    .then(|| to(r.latin.clone(), Lang::Latin))?
            }
            _ => None,
        }
    }

    /// True for a short key sequence whose Hangul reading is one rare syllable,
    /// like `wm` (즈): more likely letters, such as an abbreviation.
    fn rare_syllable(&self, keys: &str, r: &Readings) -> bool {
        keys.len() <= 3
            && !r.latin_broken
            && r.ko.syllables == 1
            && ko_clean(&r.ko)
            && !self.korean_shift(keys)
            && self
                .lex
                .ko_rank(&r.ko.text)
                .is_none_or(|rank| rank > KO_RARE_RANK)
    }

    /// The keys read in `lang`, as that input method would show them.
    pub fn reading(&self, keys: &str, lang: Lang) -> String {
        match lang {
            Lang::Latin => self.layouts.latin.text(keys),
            Lang::Hangul => self.layouts.korean.compose(keys).text,
            Lang::Kana => {
                let r = self.kana(keys);
                r.complete().unwrap_or(r.kana)
            }
        }
    }

    /// True when the keys read as a dictionary word in `lang`.
    pub fn is_word(&self, keys: &str, lang: Lang) -> bool {
        if !self.langs.has(lang) {
            return false;
        }
        let r = self.readings(keys);
        match lang {
            Lang::Latin => self.en_rank(&r).is_some(),
            Lang::Hangul => ko_clean(&r.ko) && self.ko_rank(&r.ko.text).is_some(),
            Lang::Kana => {
                let reading = self.kana(keys);
                reading.is_clean()
                    && reading
                        .complete()
                        .is_some_and(|k| k.chars().count() >= 2 && self.lex.ja_rank(&k).is_some())
            }
        }
    }

    /// True when keys kept in `lang` are a dictionary word there without
    /// another reading, so they can decide an earlier ambiguous word.
    pub fn is_confident(&self, keys: &str, lang: Lang) -> bool {
        let r = self.readings(keys);
        let known = match lang {
            Lang::Latin => self.en_rank(&r).is_some(),
            Lang::Hangul => ko_clean(&r.ko) && self.ko_rank(&r.ko.text).is_some(),
            Lang::Kana => false,
        };
        known && self.alternative(keys, lang).is_none()
    }

    /// The kana a romaji input method would show for these keys.
    fn kana(&self, keys: &str) -> romaji::Reading {
        romaji::reading(&self.layouts.latin.text(keys))
    }

    /// True when a key was shifted to type a different Korean letter, like ㄸ.
    fn korean_shift(&self, keys: &str) -> bool {
        let korean = self.layouts.korean;
        keys.chars()
            .any(|k| unshifted(k).is_some() && korean.is_jamo_key(k) && korean.shift_matters(k))
    }

    fn ko_plausible(&self, r: &Readings) -> bool {
        ko_clean(&r.ko)
            && self.lex.ko_known_syllables(&r.ko.text)
            && self.lex.ko_score(&r.ko.text, true) >= KO_IMPLAUSIBLE
    }

    /// True when the kana splits well into Japanese morphemes, compared with
    /// how English the letters look.
    fn ja_likely(&self, kana: &str, en_score: f32) -> bool {
        let seg = self.lex.ja_segment_score(kana);
        seg > JA_STRONG || (seg > JA_WEAK && seg - en_score > JA_MARGIN)
    }

    /// Japanese typed while a Latin keyboard or Hangul was active.
    fn to_kana(&self, keys: &str) -> Option<Judgement> {
        // Shift makes a romaji engine type Latin letters, so it can't be Japanese.
        if self
            .layouts
            .latin
            .text(keys)
            .chars()
            .any(|c| c.is_ascii_uppercase())
        {
            return None;
        }
        let reading = self.kana(keys);
        if !reading.is_clean() {
            return None;
        }
        let kana = reading.complete()?;
        if kana.chars().count() < 2 {
            return None;
        }
        // A hyphen may be English (to-do), so the long vowel mark needs a
        // known word that isn't English without the hyphens.
        if kana.contains('ー') {
            let latin = self.layouts.latin.text(keys);
            let joined = latin.replace('-', "").to_ascii_lowercase();
            if self.lex.en_rank(&joined).is_some() {
                return None;
            }
            // A known word, or one that reads as Japanese without the marks.
            let bare: String = keys
                .chars()
                .filter(|&k| self.layouts.latin.output(k) != '-')
                .collect();
            let japanese = self.lex.ja_rank(&kana).is_some()
                || bare.chars().count() >= 4 && self.to_kana(&bare).is_some();
            return japanese.then_some(Judgement {
                text: latin,
                lang: Lang::Kana,
            });
        }
        let r = self.readings(keys);
        let japanese = match self.en_rank(&r) {
            // Rare English needs a Japanese word, not just Japanese-looking
            // kana (manga, but not insure as いんすれ); the rarest English
            // gives way to verb forms too (matte).
            Some(rank) => {
                let seg = self.lex.ja_segment_score(&kana);
                rank > EN_RARE_RANK
                    && match self.lex.ja_rank(&kana) {
                        Some(j) => j < JA_COMMON_RANK || seg > JA_STRONG,
                        None => rank > EN_RAREST_RANK && seg > JA_STRONG,
                    }
            }
            // Two kana is too little to tell an unknown word (niri → にり) apart.
            None => {
                (kana.chars().count() >= 3 || self.lex.ja_rank(&kana).is_some())
                    && self.ja_likely(&kana, self.en_score(&r, true))
            }
        };
        japanese.then(|| Judgement {
            text: self.layouts.latin.text(keys),
            lang: Lang::Kana,
        })
    }

    /// A common Japanese word whose letters are only rare English.
    fn common_kana(&self, keys: &str, r: &Readings) -> Option<Judgement> {
        let reading = self.kana(keys);
        let kana = reading.complete().filter(|_| reading.is_clean())?;
        let ja = self.lex.ja_rank(&kana).filter(|_| kana.chars().count() >= 2)?;
        let en = self.en_rank(r).unwrap_or(u32::MAX);
        // A single final n reads as English more often (bun, inn).
        let english_end = r.lower.ends_with('n') && !r.lower.ends_with("nn");
        (ja < JA_OVER_EN_RANK && en / ja >= JA_OVER_EN_RATIO && !english_end).then(|| Judgement {
            text: self.layouts.latin.text(keys),
            lang: Lang::Kana,
        })
    }

    /// English or Korean typed while a romaji input method was active.
    fn kana_to_other(&self, keys: &str) -> Option<Judgement> {
        let has = |l| self.langs.has(l);
        let r = self.readings(keys);
        let latin = || {
            has(Lang::Latin).then(|| Judgement {
                text: r.latin.clone(),
                lang: Lang::Latin,
            })
        };
        if self.has_english_case(keys) {
            return latin();
        }
        // A trailing `-` is the long vowel mark here, not punctuation (なー).
        let en_rank = if r.latin.ends_with('-') {
            None
        } else {
            self.en_rank(&r)
        };
        let reading = self.kana(keys);
        let ja_rank = reading
            .complete()
            .filter(|k| k.chars().count() >= 2)
            .and_then(|k| self.lex.ja_rank(&k));
        // Loanwords use rare spellings (ぱーてぃー, じぇっと) but are still
        // words, unless the letters are common English (the, not てぇ).
        let loanword = ja_rank.is_some()
            && en_rank.is_none_or(|rank| rank >= KA_ENGLISH_RANK)
            && !odd_spelling(&r.lower);
        if reading.is_clean() || loanword {
            // Clean romaji stays, unless it is common English that reads as poor Japanese.
            let kana = reading.complete().unwrap_or_default();
            let seg = self.lex.ja_segment_score(&kana);
            // Common English that reads as poor Japanese, or as no Japanese
            // word at all (kitchen, not きっちぇん).
            let english = en_rank.is_some_and(|rank| rank < KA_ENGLISH_RANK)
                && kana.chars().count() >= 2
                && (seg < JA_ENGLISH_OVERRIDE || ja_rank.is_none() && kana.chars().count() >= 3);
            if english {
                return latin();
            }
            let ko = &r.ko;
            // A Japanese word stays unless the Korean one is far more common
            // (so is 내, but sha stays しゃ rather than 놈).
            let korean = has(Lang::Hangul)
                && seg < JA_STRONG
                && ko_clean(ko)
                && self.ko_rank(&ko.text).is_some_and(|ko_rank| {
                    ja_rank.is_none_or(|ja| ja > ko_rank.saturating_mul(KO_OVER_JA))
                });
            return korean.then(|| Judgement {
                text: ko.text.clone(),
                lang: Lang::Hangul,
            });
        }
        if has(Lang::Hangul) {
            let ko = &r.ko;
            let ko_rank = ko_clean(ko).then(|| self.ko_rank(&ko.text)).flatten();
            let korean = match ko_rank {
                Some(_) => en_rank.is_none_or(|rank| rank > 2_000),
                None => {
                    en_rank.is_none()
                        && ko_clean(ko)
                        && self.lex.ko_known_syllables(&ko.text)
                        && self.lex.ko_score(&ko.text, true) > KO_PLAUSIBLE
                }
            };
            if korean {
                return Some(Judgement {
                    text: ko.text.clone(),
                    lang: Lang::Hangul,
                });
            }
            if en_rank.is_none()
                && let Some(split) = self.split_particle(keys)
            {
                return Some(split);
            }
        }
        if en_rank.is_some() || (!r.latin_broken && self.en_score(&r, true) > EN_PLAUSIBLE_UNKNOWN)
        {
            return latin();
        }
        None
    }

    fn latin_to_hangul(&self, keys: &str) -> Option<Judgement> {
        if self.has_english_case(keys) {
            return self.split_particle(keys);
        }
        let r = self.readings(keys);
        let ko = &r.ko;
        let to_hangul = || {
            Some(Judgement {
                text: ko.text.clone(),
                lang: Lang::Hangul,
            })
        };
        let ko_rank = if ko_clean(ko) {
            self.ko_rank(&ko.text)
        } else {
            None
        };
        if let Some(en_rank) = self.en_rank(&r)
            && r.latin.len() == r.lower.len()
        {
            return match ko_rank {
                Some(k) if en_rank > EN_RARE_RANK && k < KO_COMMON_RANK => to_hangul(),
                _ => None,
            };
        }
        if let Some(split) = self.split_particle(keys) {
            return Some(split);
        }
        if !ko_clean(ko) {
            return (is_jamo_slang(ko) && self.en_rank(&r).is_none())
                .then(&to_hangul)
                .flatten();
        }
        if let Some(rank) = ko_rank {
            // A rare one-syllable reading such as 즈 (wm) is no evidence alone.
            return (ko.syllables > 1 || rank <= KO_RARE_RANK)
                .then(to_hangul)
                .flatten();
        }
        let ko_score = self.lex.ko_score(&ko.text, true);
        let en_score = self.en_score(&r, true);
        // No English word even starts with these letters (입력시 from dlqfurtl).
        let no_english_start = r.latin_broken || !self.en_prefix(&r.lower);
        let clearly_korean = ko_score > KO_PLAUSIBLE
            || (ko_score > KO_UNSEEN_FLOOR && ko_score - en_score > KO_MARGIN)
            || (no_english_start && ko_score > KO_UNSEEN_FLOOR);
        if self.lex.ko_known_syllables(&ko.text) && en_score < EN_IMPLAUSIBLE && clearly_korean {
            return to_hangul();
        }
        None
    }

    fn hangul_to_latin(&self, keys: &str) -> Option<Judgement> {
        let r = self.readings(keys);
        let ko = &r.ko;
        if is_jamo_slang(ko) || r.latin_broken && r.latin.trim().len() == r.latin.len() {
            return None;
        }
        if let Some(ko_rank) = ko_clean(ko).then(|| self.ko_rank(&ko.text)).flatten()
            && !(self.en_rank(&r).is_some_and(|e| e < EN_COMMON_RANK) && ko_rank > KO_RARE_RANK)
        {
            return None;
        }
        let to_latin = || {
            Some(Judgement {
                text: r.latin.clone(),
                lang: Lang::Latin,
            })
        };
        let ko_score = self.lex.ko_score(&ko.text, true);
        let ko_plausible =
            ko_clean(ko) && self.lex.ko_known_syllables(&ko.text) && ko_score >= KO_IMPLAUSIBLE;
        if let Some(en_rank) = self.en_rank(&r) {
            // Shift for a Korean double consonant (ㄸ in 뜸) beats a rare
            // English word that happens to share the keys (Ema).
            if en_rank > EN_RARE_RANK && ko_clean(ko) && self.korean_shift(keys) {
                return None;
            }
            if !ko_plausible || (en_rank < 5_000 && ko_score < -1.8) {
                return to_latin();
            }
            return None;
        }
        if let Some(split) = self.split_particle(keys) {
            return Some(split);
        }
        if !ko_clean(ko) && self.en_score(&r, true) > EN_PLAUSIBLE_UNKNOWN {
            return to_latin();
        }
        None
    }

    /// Splits `GitHubdp` into `GitHub` + `에`.
    fn split_particle(&self, keys: &str) -> Option<Judgement> {
        let stem = self.particle_stem(keys)?;
        Some(Judgement {
            text: format!(
                "{}{}",
                self.layouts.latin.text(&keys[..stem]),
                self.layouts.korean.compose(&keys[stem..]).text
            ),
            lang: Lang::Hangul,
        })
    }

    /// The length of the English stem when the keys end in a Korean particle.
    fn particle_stem(&self, keys: &str) -> Option<usize> {
        if !keys.is_ascii() {
            return None;
        }
        let len = keys.len();
        (2..=len.saturating_sub(2)).rev().find(|&i| {
            let (stem, tail) = keys.split_at(i);
            let particle = self.layouts.korean.compose(tail);
            ko_clean(&particle)
                && PARTICLES.contains(&particle.text.as_str())
                && self.particle_stem_word(stem)
        })
    }

    /// True when the keys read as an English word that a Korean particle may follow.
    fn particle_stem_word(&self, stem: &str) -> bool {
        let r = self.readings(stem);
        if !r.latin.chars().all(|c| c.is_ascii_alphabetic()) {
            return false;
        }
        let max_rank = if r.latin.len() <= 3 { 3_000 } else { 30_000 };
        self.en_rank(&r).is_some_and(|rank| rank < max_rank)
            || (self.has_english_case(stem) && self.en_score(&r, true) > EN_PLAUSIBLE_UNKNOWN)
    }

    /// True when the keys are an English word followed by the start of a
    /// Korean particle (`dataf` on the way to data를), so romaji must wait.
    /// A stem that is also Japanese (`you` in yougo) keeps romaji going.
    fn particle_ahead(&self, keys: &str) -> bool {
        if !self.langs.has(Lang::Hangul) || !keys.is_ascii() {
            return false;
        }
        (2..keys.len()).any(|i| {
            let (stem, tail) = keys.split_at(i);
            PARTICLES
                .iter()
                .any(|p| self.layouts.korean.decompose(p).starts_with(tail))
                && self.particle_stem_word(stem)
                && self
                    .kana(stem)
                    .complete()
                    .is_none_or(|kana| self.lex.ja_rank(&kana).is_none())
        })
    }

    /// For an unfinished word in Latin mode that can no longer be English and
    /// ends in a complete Korean particle after an English word (`keyboardrk`):
    /// the number of keys that stay English.
    pub fn particle_prefix(&self, keys: &str) -> Option<usize> {
        if !self.langs.has(Lang::Hangul) {
            return None;
        }
        let r = self.readings(keys);
        if !r.latin_broken && self.en_prefix(&r.lower) || self.hangul_prefix(keys, false) {
            return None;
        }
        // Shift for ㄸ in `Emsms` (뜨는) means a Korean word, not `Em` + 는.
        self.particle_stem(keys).filter(|&stem| {
            !self.korean_shift(&keys[..stem]) || self.has_english_case(&keys[..stem])
        })
    }

    /// Judges an unfinished word. Returns the language to switch to now.
    pub fn judge_prefix(&self, keys: &str, current: Lang) -> Option<Lang> {
        let has = |l| self.langs.has(l);
        match current {
            Lang::Latin => {
                let kana = has(Lang::Kana) && self.kana_prefix(keys, false);
                if has(Lang::Hangul) {
                    // When both readings are plausible, wait for the word to end.
                    if self.hangul_prefix(keys, true) {
                        return (!kana).then_some(Lang::Hangul);
                    }
                    if self.hangul_prefix(keys, false) {
                        return None;
                    }
                }
                (kana && self.kana_prefix(keys, true) && !self.particle_ahead(keys))
                    .then_some(Lang::Kana)
            }
            Lang::Hangul => {
                let ko = self.layouts.korean.compose(keys);
                // While the letters still read as romaji, English has to wait.
                let reading = self.kana(keys);
                if has(Lang::Kana)
                    && ko.lone_vowels > 0
                    && !is_jamo_slang(&ko)
                    && reading.invalid == 0
                    && reading.rare == 0
                {
                    return self.kana_prefix(keys, true).then_some(Lang::Kana);
                }
                let romaji = has(Lang::Kana) && reading.invalid == 0 && reading.rare == 0;
                (has(Lang::Latin)
                    && (self.latin_prefix(keys) || !romaji && self.latin_prefix_sure(keys)))
                .then_some(Lang::Latin)
            }
            Lang::Kana => {
                let reading = self.kana(keys);
                // Loanword spellings (je, wi, thi) are typed on purpose; only
                // common English (the) leaves romaji before the word ends.
                let r = self.readings(keys);
                let common_english = self.en_rank(&r).is_some_and(|rank| rank < KA_ENGLISH_RANK);
                if reading.invalid == 0 && (reading.rare == 0 || !common_english) {
                    return None;
                }
                if reading.invalid == 0 {
                    return has(Lang::Latin).then_some(Lang::Latin);
                }
                if has(Lang::Hangul) && self.hangul_prefix(keys, true) {
                    return Some(Lang::Hangul);
                }
                let english = !r.latin_broken
                    && self.en_prefix(&r.lower)
                    && self.en_score(&r, false) > EN_PLAUSIBLE;
                (has(Lang::Latin) && english).then_some(Lang::Latin)
            }
        }
    }

    /// True when the keys start a plausible Korean word. With `english_wins`,
    /// any English word starting with the same letters keeps the word as is.
    fn hangul_prefix(&self, keys: &str, english_wins: bool) -> bool {
        let r = self.readings(keys);
        let ko = &r.ko;
        if self.has_english_case(keys) {
            return false;
        }
        if english_wins && !r.latin_broken && self.en_prefix(&r.lower) {
            return false;
        }
        if ko.lone_vowels > 0 || ko.lone_consonants > 1 {
            return false;
        }
        let complete: String = if ko.lone_consonants == 1 {
            let Some(last) = ko.text.chars().last() else {
                return false;
            };
            if hangul::is_syllable(last) {
                return false;
            }
            ko.text.chars().take(ko.text.chars().count() - 1).collect()
        } else {
            ko.text.clone()
        };
        if complete.is_empty()
            || !complete.chars().all(hangul::is_syllable)
            || !self.lex.ko_known_syllables(&complete)
        {
            return false;
        }
        // No English word starts with these keys, so a plausible Korean
        // reading is enough; a weaker one will do when the letters look
        // nothing like English (dlq → 입).
        let ko = self.lex.ko_score(&complete, false);
        ko > KO_UNSEEN_FLOOR
            || (!english_wins || !self.en_prefix(&r.lower))
                && self.en_score(&r, false) < EN_PREFIX_IMPLAUSIBLE
                && ko > KO_PREFIX_FLOOR
    }

    /// True when the keys, typed in Hangul mode, start a plausible English word.
    fn latin_prefix(&self, keys: &str) -> bool {
        let r = self.readings(keys);
        let ko = &r.ko;
        if ko.lone_vowels == 0 || is_jamo_slang(ko) || r.latin_broken {
            return false;
        }
        if !self.en_prefix(&r.lower) {
            return false;
        }
        self.en_score(&r, false) > EN_PLAUSIBLE
    }

    /// True when the keys, typed in Hangul mode, can no longer become a Korean
    /// word but already read as English (`the` once it becomes `ther`).
    fn latin_prefix_sure(&self, keys: &str) -> bool {
        let r = self.readings(keys);
        // Shift for ㄲ, ㄸ, or ㅆ says Korean; a capital may also start a sentence.
        if r.latin_broken || is_jamo_slang(&r.ko) || self.korean_shift(keys) {
            return false;
        }
        let english = self.en_rank(&r).is_some_and(|rank| rank < EN_SURE_RANK)
            || (self.en_prefix(&r.lower) && self.en_score(&r, false) > EN_SURE_PREFIX);
        english && !self.ko_keys_alive(keys)
    }

    /// True when the keys start plausible romaji. With `english_wins`, any
    /// English word starting with the same letters makes it false.
    fn kana_prefix(&self, keys: &str, english_wins: bool) -> bool {
        if self.has_english_case(keys) {
            return false;
        }
        let latin = self.layouts.latin.text(keys);
        if !latin.chars().all(|c| c.is_ascii_alphabetic() || c == '-') {
            return false;
        }
        let lower = latin.to_ascii_lowercase();
        if english_wins && self.en_prefix(&lower) {
            return false;
        }
        // A hyphen may be English (to-do); wait for the whole word.
        if lower.contains('-') {
            return false;
        }
        let reading = romaji::reading(&lower);
        if reading.invalid > 0 || reading.rare > 0 || reading.kana.chars().count() < 2 {
            return false;
        }
        self.lex.ja_segment_score(&reading.kana) > JA_PREFIX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(keys: &str, lang: Lang) -> Option<String> {
        Detector::default().judge_word(keys, lang).map(|j| j.text)
    }

    #[test]
    fn converts_korean_typed_in_latin_mode() {
        for (keys, expected) in [
            ("dkssud", "안녕"),
            ("dkssudgktpdy", "안녕하세요"),
            ("rkatkgkqslek", "감사합니다"),
            ("gksrmf", "한글"),
            ("wjdakf", "정말"),
            ("tkfkd", "사랑"),
            ("dhksk", "와나"),
            ("zzz", "ㅋㅋㅋ"),
            ("RJwnj", "꺼줘"),
            ("rk", "가"),
            ("dlqfurtl", "입력시"),
        ] {
            assert_eq!(word(keys, Lang::Latin).as_deref(), Some(expected), "{keys}");
        }
    }

    #[test]
    fn keeps_english_in_latin_mode() {
        for keys in [
            "hello",
            "world",
            "the",
            "push",
            "git",
            "commit",
            "kubernetes",
            "teh",
            "this",
            "would",
            "function",
            "regex",
            "sudo",
            "pacman",
            "nixos",
            "fcitx",
            "code",
            "rust",
            "go",
            "do",
            "so",
            "no",
            "TV",
            "GitHub",
            "README",
            "iPhone",
        ] {
            assert_eq!(word(keys, Lang::Latin), None, "{keys}");
        }
    }

    #[test]
    fn converts_english_typed_in_hangul_mode() {
        for keys in [
            "hello",
            "world",
            "push",
            "git",
            "commit",
            "kubernetes",
            "this",
            "function",
            "sudo",
            "about",
            "python",
            "TV",
        ] {
            assert_eq!(word(keys, Lang::Hangul).as_deref(), Some(keys), "{keys}");
        }
    }

    #[test]
    fn keeps_korean_in_hangul_mode() {
        for keys in [
            "dkssud",
            "gotj",
            "go",
            "so",
            "do",
            "rkatkgkqslek",
            "zzz",
            "qkqh",
            "Ema",
            "dd",
            "ss",
            "Tkfka",
        ] {
            assert_eq!(word(keys, Lang::Hangul), None, "{keys}");
        }
    }

    #[test]
    fn splits_english_stem_and_particle() {
        assert_eq!(word("GitHubdp", Lang::Latin).as_deref(), Some("GitHub에"));
        assert_eq!(word("GitHubdp", Lang::Hangul).as_deref(), Some("GitHub에"));
        assert_eq!(word("filedmf", Lang::Latin).as_deref(), Some("file을"));
    }

    #[test]
    fn works_with_other_layouts() {
        use crate::layout::{KoreanLayout, LatinLayout};
        let lex = Lexicon::global();
        for latin in LatinLayout::ALL {
            for korean in KoreanLayout::ALL {
                let d = Detector::new(lex, Layouts { latin, korean });
                let ko_keys = korean.decompose("안녕하세요");
                let got = d.judge_word(&ko_keys, Lang::Latin).map(|j| j.text);
                assert_eq!(
                    got.as_deref(),
                    Some("안녕하세요"),
                    "{latin:?} {korean:?} {ko_keys}"
                );
                let en_keys = latin.keys_for("hello");
                let got = d.judge_word(&en_keys, Lang::Hangul).map(|j| j.text);
                assert_eq!(
                    got.as_deref(),
                    Some("hello"),
                    "{latin:?} {korean:?} {en_keys}"
                );
                assert_eq!(
                    d.judge_word(&en_keys, Lang::Latin),
                    None,
                    "{latin:?} {korean:?}"
                );
                assert_eq!(
                    d.judge_word(&ko_keys, Lang::Hangul),
                    None,
                    "{latin:?} {korean:?}"
                );
            }
        }
    }

    #[test]
    fn switches_mid_word() {
        let d = Detector::default();
        assert_eq!(d.judge_prefix("dks", Lang::Latin), Some(Lang::Hangul));
        assert_eq!(d.judge_prefix("thr", Lang::Latin), None);
        assert_eq!(d.judge_prefix("hel", Lang::Hangul), Some(Lang::Latin));
        assert_eq!(d.judge_prefix("dks", Lang::Hangul), None);
    }

    #[test]
    fn switches_to_english_once_korean_is_impossible() {
        let d = Detector::default();
        // 솓 can still become 소다, but no Korean word is typed with `ther`.
        assert_eq!(d.judge_prefix("the", Lang::Hangul), None);
        assert_eq!(d.judge_prefix("ther", Lang::Hangul), Some(Lang::Latin));
        assert_eq!(d.judge_prefix("relea", Lang::Hangul), Some(Lang::Latin));
        // Shift for a double consonant keeps Korean possible.
        assert_eq!(d.judge_prefix("coT", Lang::Hangul), None);
    }

    #[test]
    fn finds_a_particle_after_an_english_word() {
        let d = Detector::default();
        assert_eq!(d.particle_prefix("keyboardrk"), Some(8));
        assert_eq!(d.particle_prefix("GitHubdp"), Some(6));
        assert_eq!(d.particle_prefix("keyboardr"), None);
        // Still an English word in progress.
        assert_eq!(d.particle_prefix("desk"), None);
        // 내이 reads as Korean as a whole.
        assert_eq!(d.particle_prefix("sodl"), None);
    }

    #[test]
    fn rare_syllables_need_context() {
        let d = Detector::default();
        assert_eq!(word("wm", Lang::Latin), None);
        assert_eq!(word("rk", Lang::Latin).as_deref(), Some("가"));
        let alt = d.alternative("wm", Lang::Hangul).map(|j| (j.text, j.lang));
        assert_eq!(alt, Some(("wm".into(), Lang::Latin)));
        assert_eq!(d.alternative("rk", Lang::Hangul), None);
    }

    #[test]
    fn keeps_japanese_typed_in_kana_mode() {
        let all = Detector::default().with_langs(Langs::of(&Lang::ALL));
        // Long vowels, loanword spellings, and words that are also Korean.
        for keys in ["na-", "mo-", "pa-thi-", "jeikobu", "sha", "ao", "sofu", "matchi"] {
            assert_eq!(all.judge_word(keys, Lang::Kana).map(|j| j.text), None, "{keys}");
            for end in 3..keys.len() {
                assert_eq!(all.judge_prefix(&keys[..end], Lang::Kana), None, "{keys}");
            }
        }
        // Common English still leaves, even when it reads as kana.
        for keys in ["the", "kitchen", "coffee"] {
            assert_eq!(
                all.judge_word(keys, Lang::Kana).map(|j| j.lang),
                Some(Lang::Latin),
                "{keys}"
            );
        }
    }

    #[test]
    fn long_vowels_and_common_japanese_outside_kana_mode() {
        let all = Detector::default().with_langs(Langs::of(&Lang::ALL));
        let lang = |keys: &str, mode| all.judge_word(keys, mode).map(|j| j.lang);
        for keys in ["ko-hi-", "ge-mu", "me-ru", "nyu-su"] {
            assert_eq!(lang(keys, Lang::Latin), Some(Lang::Kana), "{keys}");
            assert_eq!(lang(keys, Lang::Hangul), Some(Lang::Kana), "{keys}");
        }
        for keys in ["to-do", "re-do", "e-mail", "co-op", "so-so", "go-to"] {
            assert_eq!(lang(keys, Lang::Latin), None, "{keys}");
        }
        // In Hangul mode neither reading was typed on purpose, so the far
        // more common one wins.
        for keys in ["kono", "sore", "kimi"] {
            assert_eq!(lang(keys, Lang::Hangul), Some(Lang::Kana), "{keys}");
            assert_eq!(lang(keys, Lang::Latin), None, "{keys}");
        }
        for keys in ["tune", "bun", "hen"] {
            assert_eq!(lang(keys, Lang::Hangul), Some(Lang::Latin), "{keys}");
        }
        // Rare English needs a real Japanese word.
        assert_eq!(lang("insure", Lang::Latin), None);
    }

    #[test]
    fn japanese_needs_a_japanese_input_method() {
        let all = Detector::default().with_langs(Langs::of(&Lang::ALL));
        let judge = |keys: &str, lang: Lang| all.judge_word(keys, lang).map(|j| (j.text, j.lang));
        assert_eq!(
            judge("arigatou", Lang::Latin),
            Some(("arigatou".into(), Lang::Kana))
        );
        assert_eq!(
            judge("watashiha", Lang::Hangul),
            Some(("watashiha".into(), Lang::Kana))
        );
        assert_eq!(judge("arigatou", Lang::Kana), None);
        assert_eq!(judge("made", Lang::Kana), None);
        assert_eq!(
            judge("hello", Lang::Kana),
            Some(("hello".into(), Lang::Latin))
        );
        assert_eq!(
            judge("dkssud", Lang::Kana),
            Some(("안녕".into(), Lang::Hangul))
        );
        for keys in ["hello", "sudo", "addon", "banana", "time"] {
            assert_eq!(judge(keys, Lang::Latin), None, "{keys}");
        }
        assert_eq!(
            Detector::default().judge_word("arigatou", Lang::Latin),
            None
        );
    }

    #[test]
    fn japanese_mid_word() {
        let d = Detector::default().with_langs(Langs::of(&Lang::ALL));
        assert_eq!(d.judge_prefix("hello", Lang::Kana), Some(Lang::Latin));
        assert_eq!(d.judge_prefix("dks", Lang::Kana), Some(Lang::Hangul));
        assert_eq!(d.judge_prefix("arigat", Lang::Kana), None);
        assert_eq!(d.judge_prefix("hel", Lang::Hangul), None);
    }

    #[test]
    fn finds_alternatives_for_ambiguous_words() {
        let d = Detector::default();
        let alt = |keys: &str, lang| d.alternative(keys, lang).map(|j| (j.text, j.lang));
        assert_eq!(alt("to", Lang::Hangul), Some(("to".into(), Lang::Latin)));
        assert_eq!(alt("rm", Lang::Latin), Some(("그".into(), Lang::Hangul)));
        assert_eq!(alt("dkssud", Lang::Hangul), None);
        assert!(d.is_confident("the", Lang::Latin));
        assert!(!d.is_confident("to", Lang::Latin) || alt("to", Lang::Latin).is_none());
    }

    #[test]
    fn unused_languages_stay_unloaded() {
        let words = [
            "dkssud", "hello", "arigatou", "to", "GitHubdp", "rkatk", "Ema",
        ];
        let lex = Lexicon::default();
        let d = Detector::new(&lex, Layouts::default())
            .with_langs(Langs::of(&[Lang::Latin, Lang::Hangul]));
        for w in words {
            for lang in [Lang::Latin, Lang::Hangul] {
                d.judge_word(w, lang);
                d.judge_prefix(w, lang);
                d.alternative(w, lang);
                d.is_confident(w, lang);
            }
        }
        assert!(
            !lex.loaded().2,
            "Japanese loaded without a Japanese input method"
        );

        let lex = Lexicon::default();
        let d = Detector::new(&lex, Layouts::default())
            .with_langs(Langs::of(&[Lang::Latin, Lang::Kana]));
        for w in words {
            for lang in [Lang::Latin, Lang::Kana] {
                d.judge_word(w, lang);
                d.judge_prefix(w, lang);
                d.alternative(w, lang);
                d.is_confident(w, lang);
            }
        }
        assert!(
            !lex.loaded().1,
            "Korean loaded without a Korean input method"
        );
    }

    #[test]
    fn short_unknown_words_stay_out_of_japanese() {
        let d = Detector::default().with_langs(Langs::of(&Lang::ALL));
        assert_eq!(d.judge_word("niri", Lang::Latin), None);
        assert!(d.judge_word("arigatou", Lang::Latin).is_some());
    }
}
