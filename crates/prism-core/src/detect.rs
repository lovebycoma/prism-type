//! Decides whether a key sequence was typed in the wrong input mode.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::hangul::{self, Composition};
use crate::layout::{KoreanLayout, LatinLayout, Layouts, shifted, unshifted};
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

/// Which language pairs auto-conversion may switch between, in either direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pairs {
    pub latin_hangul: bool,
    pub latin_kana: bool,
    pub hangul_kana: bool,
}

impl Pairs {
    pub const ALL: Pairs = Pairs {
        latin_hangul: true,
        latin_kana: true,
        hangul_kana: true,
    };

    pub fn allows(self, a: Lang, b: Lang) -> bool {
        use Lang::*;
        match (a, b) {
            (Latin, Hangul) | (Hangul, Latin) => self.latin_hangul,
            (Latin, Kana) | (Kana, Latin) => self.latin_kana,
            (Hangul, Kana) | (Kana, Hangul) => self.hangul_kana,
            _ => true,
        }
    }
}

impl Default for Pairs {
    fn default() -> Self {
        Pairs::ALL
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
/// How much likelier (log10) a name in no list and a particle must be than
/// one longer name: while the word is typed, and at its end.
const NAME_PARTICLE_ALIVE: f32 = 3.0;
const NAME_PARTICLE: f32 = 1.7;
const KO_PLAUSIBLE: f32 = -2.2;
const KO_IMPLAUSIBLE: f32 = -2.3;
const KO_UNSEEN_FLOOR: f32 = -2.6;
const KO_MARGIN: f32 = 0.4;
const KO_PREFIX_FLOOR: f32 = -3.2;
const EN_COMMON_RANK: u32 = 2_000;
const KO_RARE_RANK: u32 = 30_000;
/// English this common beats a Korean word web text rarely uses (flavor over 림팩).
const EN_OVER_SCARCE_RANK: u32 = 10_000;
const EN_PREFIX_IMPLAUSIBLE: f32 = -2.2;
const EN_RARE_RANK: u32 = 20_000;
/// English beats romaji mid-word when it is this many times more common.
const EN_OVER_ROMAJI: u32 = 3;
/// In Kana mode, keys that spell both a Korean and an English word become
/// English when the Korean word is this many times rarer (theo, not 소대).
const KO_OVER_ENGLISH: u32 = 4;
/// At a pause, a word the keys could still become beats the word they already
/// spell in another language when it is this many times more common.
const OVER_START: u32 = 3;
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
// The rank within which a Korean word replaces Japanese typed in Kana mode
// that is only a listed word's form (with a particle, or one kana short).
const KO_OVER_DERIVED_JA: u32 = 20_000;
// The rank within which two kana make a stem for a particle (あめが).
const JA_SHORT_STEM_RANK: u32 = 5_000;
/// A word that keys complete with the English letters after the cursor.
const JOINED_WORD_RANK: u32 = 20_000;
const ALT_KO_RANK: u32 = 5_000;
const ALT_KO_RARE_EN_RANK: u32 = 20_000;
const ALT_EN_RANK: u32 = 10_000;
const ALT_KO_UNKNOWN: f32 = -3.5;
// English that is sure once no Korean word can start with the keys.
const EN_SURE_RANK: u32 = 20_000;
// Where words learned from typing rank among dictionary words.
const USER_RANK: u32 = 1_500;
const EN_SURE_PREFIX: f32 = -2.0;
// A stem of three letters or fewer must be this common to take a particle,
// or less so once the word ended (mac에서는).
const SHORT_STEM_RANK: u32 = 3_000;
const SHORT_STEM_ENDED_RANK: u32 = 6_000;
// Parts of an English compound (read + me) must be this common.
const EN_COMPOUND_RANK: u32 = 3_000;
// Two consonant jamo typed in Hangul mode are chat (ㄱㄷ, ㅇㄷ, ㅁㅊ: re, de,
// and ac rank 564, 553, and 4560) unless their English reading is among the
// most common words (as, at, we): people send such chat alone, where nothing
// else can tell, and text typed in its own mode comes first.
const JAMO_PAIR_EN_RANK: u32 = 100;
// Letters typed in Latin mode turn into two jamo (ㄱㅅ, ㅁㄹ: rt and af rank
// 6626 and 7298) only when the English is no more common than this (dr, tv,
// vs, cd: 541 to 5908).
const JAMO_PAIR_FROM_LATIN_RANK: u32 = 6_000;
// English this common (the, is, so, think) marks an English sentence; rarer
// words such as nouns (github, code) appear in Korean sentences too.
const SENTENCE_EN_RANK: u32 = 100;

// A stem before a particle also counts as Japanese only when its reading is
// at most this many times rarer in Japanese than the stem is in English.
const STEM_JA_RATIO: u32 = 5;
// How much rarer a word with a particle counts than the word alone.
const PARTICLE_RANK_PENALTY: u32 = 2_000;
// A one-syllable word takes a particle only when this common (hand-kept
// words rank at 5000).
const PARTICLE_SHORT_STEM_RANK: u32 = 5_000;

/// A particle and the keys that type it.
type ParticleKeys = (&'static str, String);

/// Particles that may start mid-word, with the keys that type them on
/// `layout`, worked out once per layout. Verb-like endings (같은, 했어요)
/// would make too many words wait, so they are left out.
fn particle_keys(layout: KoreanLayout) -> &'static [ParticleKeys] {
    static CACHE: [OnceLock<Vec<ParticleKeys>>; KoreanLayout::ALL.len()] =
        [const { OnceLock::new() }; KoreanLayout::ALL.len()];
    static REMAPPED: Mutex<Vec<(KoreanLayout, &'static [ParticleKeys])>> = Mutex::new(Vec::new());
    let build = || -> Vec<ParticleKeys> {
        PARTICLES
            .iter()
            .filter(|p| !p.starts_with(['하', '해', '했', '합', '한', '할', '같']))
            .map(|&p| (p, layout.decompose(p)))
            .collect()
    };
    if let Some(slot) = KoreanLayout::ALL.iter().position(|&l| l == layout) {
        return CACHE[slot].get_or_init(build);
    }
    let mut kept = REMAPPED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, keys)) = kept.iter().find(|(l, _)| *l == layout) {
        return keys;
    }
    let keys: &'static [ParticleKeys] = Box::leak(build().into_boxed_slice());
    kept.push((layout, keys));
    keys
}

/// A word one typo away from an English word this common is English.
const TYPO_EN_RANK: u32 = 5_000;
/// The same for Korean.
const TYPO_KO_RANK: u32 = 10_000;
/// Letters typed in Latin mode that spell a Korean word stay when an English
/// word this many times more common is one typo away: slips in English are
/// that much rarer than words typed in the wrong mode. Japanese takes more,
/// since a word that stayed can't be put back by the next one.
const TYPO_OVER_KOREAN: u32 = 100;
const TYPO_OVER_JAPANESE: u32 = 300;
/// The same for either, right after an English word.
const TYPO_IN_ENGLISH: u32 = 30;
/// A listed word typed with this many keys is no typo of an English word.
const TYPO_LISTED_KEYS: usize = 5;
/// A word this common in the mode it was typed in was meant, whatever the text
/// around it says.
const COMMON_OWN_RANK: u32 = 5_000;
/// Syllables people put after a name or a noun in any form (눈나, 손야).
const CASUAL_ENDINGS: [&str; 3] = ["나", "네", "야"];
/// Where a word in no list ranks against such an English word.
const UNLISTED_RANK: u32 = 100_000;
/// A letter that is a word of its own ranks this high in English (a, I).
const LONE_LETTER_RANK: u32 = 50;

/// How much more common the other language's nearest word must be to win
/// over a nearest word in the mode the keys were typed in.
const TYPO_RATIO: u32 = 4;

/// After a Korean word, English that only en-more.txt has gives way to a
/// Korean word one typo away that is this many times more common.
const SLIP_RATIO: u32 = 100;
/// The same for a short stem before a particle (osrk is 내가, not os가),
/// when the stem is at least this rare.
const SLIP_STEM_RANK: u32 = 1_000;
const SLIP_STEM_RATIO: u32 = 300;

/// Calls `visit` with the keys one typo away from `keys`: two keys swapped,
/// one too many, a neighbor hit instead, or one missing. Keys are physical,
/// so typos are the same on every layout; `word_keys` are the keys that type
/// letters or jamo (`Layouts::word_keys`).
fn typo_variants(keys: &str, word_keys: &[char], mut visit: impl FnMut(&str)) {
    let chars: Vec<char> = keys.chars().collect();
    let mut v = String::with_capacity(keys.len() + 1);
    let rebuild = |v: &mut String, parts: &[&[char]]| {
        v.clear();
        for part in parts {
            v.extend(part.iter());
        }
    };
    for i in 0..chars.len() {
        if i + 1 < chars.len() && chars[i] != chars[i + 1] {
            rebuild(
                &mut v,
                &[&chars[..i], &[chars[i + 1], chars[i]], &chars[i + 2..]],
            );
            visit(&v);
        }
        rebuild(&mut v, &[&chars[..i], &chars[i + 1..]]);
        // One key too many is one hit twice or brushed beside another; in a
        // short word any other is a letter of its own (iso is not 내).
        let brushed = |o: Option<&char>| {
            o.is_some_and(|&o| o == chars[i] || neighbor_keys(o, word_keys).any(|n| n == chars[i]))
        };
        if chars.len() > 3
            || brushed(chars.get(i + 1))
            || brushed(i.checked_sub(1).and_then(|p| chars.get(p)))
        {
            visit(&v);
        }
        for n in neighbor_keys(chars[i], word_keys) {
            rebuild(&mut v, &[&chars[..i], &[n], &chars[i + 1..]]);
            visit(&v);
        }
    }
    // The first key is rarely the one left out, and on other layouts it may
    // be a punctuation key that the word was split at.
    for i in 1..=chars.len() {
        for &c in word_keys {
            rebuild(&mut v, &[&chars[..i], &[c], &chars[i..]]);
            visit(&v);
        }
    }
}

/// Keys next to `key` on the keyboard that type a letter or jamo, with
/// Shift held when it was.
fn neighbor_keys(key: char, word_keys: &[char]) -> impl Iterator<Item = char> {
    const ROWS: [&str; 4] = ["1234567890-=", "qwertyuiop[]", "asdfghjkl;'", "zxcvbnm,./"];
    let base = unshifted(key).unwrap_or(key);
    let shift = base != key;
    let mut out = Vec::new();
    for (row, keys) in ROWS.iter().enumerate() {
        let Some(col) = keys.find(base) else {
            continue;
        };
        let near = |r: usize, c: isize| {
            ROWS.get(r)
                .and_then(|k| k.chars().nth(usize::try_from(c).ok()?))
        };
        let col = col as isize;
        out.extend(
            [near(row, col - 1), near(row, col + 1)]
                .into_iter()
                .flatten(),
        );
        if row > 0 {
            out.extend(
                [near(row - 1, col), near(row - 1, col + 1)]
                    .into_iter()
                    .flatten(),
            );
        }
        out.extend(
            [near(row + 1, col - 1), near(row + 1, col)]
                .into_iter()
                .flatten(),
        );
    }
    out.retain(|c| word_keys.contains(c));
    out.into_iter()
        .filter_map(move |c| if shift { shifted(c) } else { Some(c) })
}

/// True when `particle` fits after a syllable ending in `last`: 이, 을, 은,
/// 과, 으로 follow a final consonant, and 가, 를, 는, 와, 로 a vowel.
fn particle_fits(last: char, particle: &str) -> bool {
    if !hangul::is_syllable(last) {
        return false;
    }
    let has_final = !(last as u32 - 0xAC00).is_multiple_of(28);
    let final_l = (last as u32 - 0xAC00) % 28 == 8;
    match particle {
        "이" | "을" | "은" | "과" | "이랑" | "이나" | "이다" | "이야" | "이고" | "이네"
        | "이죠" => has_final,
        "가" | "를" | "는" | "와" | "랑" | "나" | "야" | "네" | "죠" => !has_final,
        "으로" | "으로는" | "으로도" => has_final && !final_l,
        "로" | "로는" | "로도" => !has_final || final_l,
        _ => true,
    }
}

/// Japanese particles that follow an English word without a space
/// (Kitchenから, GitHubで).
const JA_PARTICLES: &[&str] = &[
    "の", "は", "が", "を", "に", "で", "と", "も", "へ", "や", "から", "まで", "より", "って",
    "だ", "です", "ね", "よ",
];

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
    "네",
    "이네",
    "죠",
    "이죠",
    "임",
    "쓰는",
    "써서",
];

/// Romaji Japanese typists don't use even for loanwords: `c` outside `ch`,
/// or `q` (cafe, aqua).
fn odd_spelling(lower: &str) -> bool {
    let b = lower.as_bytes();
    b.iter()
        .enumerate()
        .any(|(i, &c)| c == b'q' || c == b'c' && b.get(i + 1) != Some(&b'h'))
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

#[derive(Clone)]
pub struct Detector<'a> {
    lex: &'a Lexicon,
    layouts: Layouts,
    langs: Langs,
    pairs: Pairs,
    /// Words learned from typing, written in their language; they count as
    /// dictionary words.
    user: Option<&'a HashMap<String, Lang>>,
    /// The word follows a Korean one, where a slip is likelier than rare
    /// English.
    after_korean: bool,
    /// The previous word is English.
    after_english: bool,
    /// The previous word is Japanese, so a single kana is likely a particle.
    after_japanese: bool,
    /// The keys go on with a word already on screen in letters, so letters
    /// that spell nothing alone are no slip.
    mid_english: bool,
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
            pairs: Pairs::ALL,
            user: None,
            after_korean: false,
            after_english: false,
            after_japanese: false,
            mid_english: false,
        }
    }

    /// Tells the language of the word before.
    pub fn after(mut self, prev: Option<Lang>) -> Self {
        self.after_korean = prev == Some(Lang::Hangul);
        self.after_english = prev == Some(Lang::Latin);
        self.after_japanese = prev == Some(Lang::Kana);
        self
    }

    /// Tells that the keys go on with letters on screen.
    pub fn mid_english(mut self) -> Self {
        self.mid_english = true;
        self.after_korean = false;
        self
    }

    /// Adds words learned from typing.
    pub fn with_user_words(mut self, words: &'a HashMap<String, Lang>) -> Self {
        self.user = (!words.is_empty()).then_some(words);
        self
    }

    fn user_word(&self, text: &str, lang: Lang) -> bool {
        self.user.is_some_and(|u| u.get(text) == Some(&lang))
            && !match lang {
                Lang::Latin => self.meant_elsewhere(&self.layouts.latin.keys_for(text), lang),
                Lang::Hangul => self.meant_elsewhere(&self.layouts.korean.decompose(text), lang),
                Lang::Kana => false,
            }
    }

    /// True for keys that are no word in `typed`, the mode they were typed
    /// in, and one of the most common ones, or a particle, in another
    /// (`fmf` as 를). An undo or two never shows that they are a word of
    /// their own mode, so nothing learned keeps them there.
    pub fn meant_elsewhere(&self, keys: &str, typed: Lang) -> bool {
        // What was learned doesn't vouch for itself.
        let mut d = self.clone();
        d.user = None;
        let own = d.is_word(keys, typed)
            || typed == Lang::Hangul
                && (d.known_chat(keys)
                    || d.ko_word_with_particle(&d.layouts.korean.compose(keys).text));
        let within = |rank: Option<u32>, most| rank.is_some_and(|rank| rank <= most);
        !own && Lang::ALL.into_iter().any(|to| {
            to != typed
                && d.can(typed, to)
                && match to {
                    Lang::Latin => within(d.word_rank(keys, to), EN_COMMON_RANK),
                    Lang::Hangul => {
                        within(d.word_rank(keys, to), KO_COMMON_RANK) || d.particle_keys(keys)
                    }
                    Lang::Kana => {
                        d.is_word(keys, to)
                            && (d.kana(keys).complete())
                                .is_some_and(|k| within(d.ja_rank(keys, &k), JA_COMMON_RANK))
                    }
                }
        })
    }

    fn ko_rank(&self, text: &str) -> Option<u32> {
        let word = self.ko_word_rank(text);
        if word.is_some_and(|rank| !self.lex.ko_uncounted(rank)) {
            return word;
        }
        // A counted word with a particle (기침에) says more than the same
        // form in a dictionary.
        self.ko_particle_rank(text).or(word)
    }

    /// A Korean word as listed or learned, without particle splitting.
    fn ko_word_rank(&self, text: &str) -> Option<u32> {
        self.lex
            .ko_rank(text)
            .filter(|&rank| !(self.lex.ko_uncounted(rank) && self.other_word(text)))
            .or_else(|| self.user_word(text, Lang::Hangul).then_some(USER_RANK))
    }

    /// The rank of the kana that `keys` type. A word of ja-more.txt gives way
    /// to a listed English or Korean one.
    fn ja_rank(&self, keys: &str, kana: &str) -> Option<u32> {
        let rank = self.lex.ja_rank(kana)?;
        if self.lex.ja_uncounted(rank) {
            if self.layouts.korean.kind() == KoreanLayout::Romaja {
                return None;
            }
            let r = self.readings(keys);
            let korean = || ko_clean(&r.ko) && self.ko_rank(&r.ko.text).is_some();
            if self.en_rank(&r).is_some() || self.langs.has(Lang::Hangul) && korean() {
                return None;
            }
        }
        Some(rank)
    }

    /// Whether the keys of a Korean word are a listed English or Japanese
    /// word too, a particle after the Japanese one or not: a word nobody
    /// counted in text gives way to those. On Romaja nearly any word reads
    /// as one.
    fn other_word(&self, text: &str) -> bool {
        if self.layouts.korean.kind() == KoreanLayout::Romaja {
            return true;
        }
        let keys = self.layouts.korean.decompose(text);
        let latin = self.layouts.latin.text(&keys).to_ascii_lowercase();
        // The keys of Hangul may type punctuation around a word (cement,).
        let latin = latin.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        let kana = || {
            self.kana(&keys).complete().is_some_and(|kana| {
                let listed = |word: &str| self.lex.ja_rank(word).is_some();
                listed(&kana)
                    || (JA_PARTICLES.iter()).any(|p| kana.strip_suffix(p).is_some_and(&listed))
            })
        };
        self.lex.en_rank(latin).is_some() || self.langs.has(Lang::Kana) && kana()
    }

    /// A known word followed by a particle that fits it, like 밈이 for a new
    /// word 밈: the lists hold whole words, so new words lack their forms.
    fn ko_particle_rank(&self, text: &str) -> Option<u32> {
        // Most words end in no particle; check that before splitting.
        if !PARTICLES
            .iter()
            .any(|p| text.len() > p.len() && text.ends_with(p))
            || !text.chars().all(hangul::is_syllable)
        {
            return None;
        }
        text.char_indices().skip(1).find_map(|(i, _)| {
            let (stem, tail) = text.split_at(i);
            let last = stem.chars().next_back()?;
            (PARTICLES.contains(&tail) && particle_fits(last, tail))
                .then(|| self.particle_stem_rank(stem))
                .flatten()
                .map(|rank| rank.saturating_add(PARTICLE_RANK_PENALTY))
        })
    }

    /// True for any listed word followed by a particle that fits it (행을,
    /// 층에): typed in Hangul mode it is Korean, however rare the word.
    pub fn ko_word_with_particle(&self, text: &str) -> bool {
        text.chars().all(hangul::is_syllable)
            && text.char_indices().skip(1).any(|(i, _)| {
                let (stem, tail) = text.split_at(i);
                PARTICLES.contains(&tail)
                    && stem
                        .chars()
                        .next_back()
                        .is_some_and(|last| particle_fits(last, tail))
                    && self.ko_word_rank(stem).is_some()
            })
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
        self.lex.ko_keys_alive(self.layouts.korean, keys) || self.ko_keys_alive_common(keys)
    }

    fn ko_keys_alive_common(&self, keys: &str) -> bool {
        let korean = self.layouts.korean;
        self.lex.ko_keys_alive_common(korean, keys)
            || self.user.is_some_and(|u| {
                let ko = korean.compose(keys).text;
                let typed = korean.decompose(&ko);
                // Comparing the first consonant rules out most words before
                // the slower check.
                let initial = ko.chars().next().and_then(hangul::initial);
                u.iter().any(|(w, &l)| {
                    l == Lang::Hangul
                        && (initial.is_none()
                            || w.chars().next().and_then(hangul::initial) == initial)
                        && korean.decompose(w).starts_with(&typed)
                })
            })
            || self.particle_alive(keys)
    }

    /// The rank of a word a particle may follow. Rare words, and one
    /// syllable less common than hand-kept words, are too likely chance
    /// (fork as 래가).
    fn particle_stem_rank(&self, stem: &str) -> Option<u32> {
        let limit = if stem.chars().count() == 1 {
            PARTICLE_SHORT_STEM_RANK
        } else {
            KO_RARE_RANK
        };
        self.ko_word_rank(stem).filter(|&rank| rank <= limit)
    }

    /// True when the keys are a known word followed by the start of a
    /// particle (밈 + ㅇ on the way to 밈이).
    fn particle_alive(&self, keys: &str) -> bool {
        let korean = self.layouts.korean;
        let particles = particle_keys(korean);
        let longest = particles.iter().map(|(_, k)| k.len()).max().unwrap_or(0);
        keys.char_indices().skip(1).any(|(j, _)| {
            let (stem, tail) = keys.split_at(j);
            // The cheap test first: some particle starts with the tail.
            if tail.len() > longest || !particles.iter().any(|(_, k)| k.starts_with(tail)) {
                return false;
            }
            let stem = korean.compose(stem);
            let Some(last) = stem.text.chars().next_back() else {
                return false;
            };
            stem.lone_vowels == 0
                && stem.lone_consonants == 0
                && stem.text.chars().all(hangul::is_syllable)
                && particles
                    .iter()
                    .any(|(p, k)| k.starts_with(tail) && particle_fits(last, p))
                && self.particle_stem_rank(&stem.text).is_some()
        })
    }

    /// Limits conversions to languages with an input method.
    pub fn with_langs(mut self, langs: Langs) -> Self {
        self.langs = langs;
        self
    }

    /// Limits conversions to the language pairs the user allows.
    pub fn with_pairs(mut self, pairs: Pairs) -> Self {
        self.pairs = pairs;
        self
    }

    /// True when a word typed in `from` may be converted to `to`.
    pub(crate) fn can(&self, from: Lang, to: Lang) -> bool {
        self.langs.has(to) && self.pairs.allows(from, to)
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
        let letters: Vec<char> = latin
            .iter()
            .copied()
            .filter(|c| c.is_ascii_alphabetic())
            .collect();
        if letters.len() >= 2 && letters.iter().all(|c| c.is_ascii_uppercase()) {
            return true;
        }
        self.stray_capital(keys)
    }

    /// True when a capital sits on a key Shift doesn't change in Hangul and
    /// no late Shift release explains it (the A of QNA, not the N).
    fn stray_capital(&self, keys: &str) -> bool {
        let latin: Vec<char> = self.layouts.latin.text(keys).chars().collect();
        let physical: Vec<char> = keys.chars().collect();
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

    /// True when Korean typed fast explains the capitals Hangul has no use
    /// for: Shift for a double consonant let go late (었어 as djTDj, 않았어요
    /// as dksgdkTDJdy).
    pub fn late_shift(&self, keys: &str) -> bool {
        let korean = self.layouts.korean;
        let (mut held, mut late) = (false, false);
        for k in keys.chars() {
            if unshifted(k).is_none() {
                held = false;
            } else if korean.shift_matters(k) {
                held = true;
            } else if held {
                late = true;
            } else {
                return false;
            }
        }
        late && ko_clean(&korean.compose(keys))
    }

    /// The same while a Korean word starts with the keys (EKF on the way to
    /// 딸이).
    pub fn late_shift_alive(&self, keys: &str) -> bool {
        self.late_shift(keys) && self.lex.ko_keys_alive(self.layouts.korean, keys)
    }

    /// True for two or more letters, all capitals.
    fn capitals(&self, keys: &str) -> bool {
        let latin = self.layouts.latin.text(keys);
        latin.len() >= 2 && latin.chars().all(|c| c.is_ascii_uppercase())
    }

    /// True for capitals alone that Hangul would not be typed with (QNA for
    /// 뿜, KTX): an acronym, whatever the dictionaries say.
    /// On 세벌식, where Shift changes nearly every key, capitals whose
    /// Hangul is no Korean typing count too: symbols among them or a final
    /// consonant standing alone (KTX as 5;ㅄ, OS as 9ㄶ on 390).
    pub fn acronym(&self, keys: &str) -> bool {
        self.capitals(keys)
            && (self.stray_capital(keys) || self.capitals_not_korean(keys))
            && !self.hangul_digits(keys)
    }

    /// True when every key types a digit in Hangul mode, as capitals do on
    /// 세벌식 (Shift+M is 1 on 390): typed in Hangul mode they were digits
    /// (16자), not an acronym.
    pub fn hangul_digits(&self, keys: &str) -> bool {
        let korean = self.layouts.korean;
        !keys.is_empty()
            && keys
                .chars()
                .all(|k| !korean.is_jamo_key(k) && korean.symbol(k).is_ascii_digit())
    }

    /// A token typed in Hangul mode that starts with a number with a point
    /// or comma inside (see [`Self::hangul_decimal`]), punctuation before
    /// it and what follows a mark after it kept as typed (4.0(기술): the
    /// text, or `None`.
    pub fn hangul_decimal_token(&self, token: &str) -> Option<String> {
        let korean = self.layouts.korean;
        let keys: Vec<char> = token.chars().collect();
        let mark = |k: char| !korean.is_jamo_key(k) && !korean.symbol(k).is_ascii_digit();
        let start = keys.iter().take_while(|&&k| mark(k)).count();
        let mut end = start
            + keys[start..]
                .iter()
                .take_while(|&&k| self.decimal_digit(k) || self.decimal_point(k))
                .count();
        while end > start && self.decimal_point(keys[end - 1]) {
            end -= 1;
        }
        if keys.get(end).is_some_and(|&k| !mark(k)) {
            return None;
        }
        let number = self.hangul_decimal(&keys[start..end])?;
        let mut text: String = keys[..start].iter().map(|&k| korean.symbol(k)).collect();
        text.push_str(&number);
        let mut run = String::new();
        for &k in &keys[end..] {
            if korean.is_jamo_key(k) {
                run.push(k);
            } else {
                text.push_str(&korean.compose(&std::mem::take(&mut run)).text);
                text.push(korean.symbol(k));
            }
        }
        text.push_str(&korean.compose(&run).text);
        Some(text)
    }

    /// A key typed in Hangul mode that is a digit in a number: one Hangul
    /// mode types as a digit, or a jamo key that types one in Latin mode.
    fn decimal_digit(&self, k: char) -> bool {
        let korean = self.layouts.korean;
        if korean.is_jamo_key(k) {
            self.layouts.latin.output(k).is_ascii_digit()
        } else {
            korean.symbol(k).is_ascii_digit()
        }
    }

    /// A key typed in Hangul mode that is the point or comma of a number.
    fn decimal_point(&self, k: char) -> bool {
        let korean = self.layouts.korean;
        let c = if korean.is_jamo_key(k) {
            self.layouts.latin.output(k)
        } else {
            korean.symbol(k)
        };
        matches!(c, '.' | ',')
    }

    /// A number with a point or comma inside typed in Hangul mode, some of
    /// its digits on keys that type jamo there (4.0 as 4.ㅋ on 세벌식 390):
    /// the number, or `None`. One part must be digits for sure (typed as
    /// digits, or jamo that [`Self::hangul_number`] reads as digits), so a
    /// lone jamo among them (ㅋ) is a digit too, unless it is a word.
    fn hangul_decimal(&self, keys: &[char]) -> Option<String> {
        let (latin, korean) = (self.layouts.latin, self.layouts.korean);
        if !keys.iter().any(|&k| korean.is_jamo_key(k))
            || !keys
                .iter()
                .all(|&k| self.decimal_digit(k) || self.decimal_point(k))
        {
            return None;
        }
        let parts: Vec<String> = keys
            .split(|&k| self.decimal_point(k))
            .map(|part| part.iter().collect())
            .collect();
        // One key is one character on screen (ㅋ, not 쿄 for 04), which the
        // session counts on.
        let one_each =
            |part: &String| korean.compose(part).text.chars().count() == part.chars().count();
        if parts.len() < 2 || parts.iter().any(|p| p.is_empty() || !one_each(p)) {
            return None;
        }
        let sure = |part: &str| self.hangul_digits(part) || self.hangul_number(part).is_some();
        let word = |part: &str| {
            let ko = korean.compose(part);
            part.chars().all(|k| korean.is_jamo_key(k))
                && ko_clean(&ko)
                && self.ko_rank(&ko.text).is_some()
        };
        if !parts.iter().any(|p| sure(p))
            || parts
                .iter()
                .any(|p| !sure(p) && (word(p) || p.chars().count() > 1))
        {
            return None;
        }
        Some(
            keys.iter()
                .map(|&k| {
                    if korean.is_jamo_key(k) {
                        latin.output(k)
                    } else {
                        korean.symbol(k)
                    }
                })
                .collect(),
        )
    }

    /// Digits or punctuation typed in Hangul mode on keys that type jamo
    /// there: 세벌식's number row (1. as ㅎ., 24 as ㅆㅛ) or a Dvorak comma
    /// (ㅈ after a bracket). The digits or the mark, unless the jamo are a
    /// listed word (큐) or chat with no final consonant standing alone
    /// (ㅠㅠ). Punctuation counts one key alone. Typing stays in Hangul.
    pub fn hangul_number(&self, keys: &str) -> Option<Judgement> {
        let (latin, korean) = (self.layouts.latin, self.layouts.korean);
        // Digits, maybe with a mark after them (2. as ㅆㅕ on 세벌식 390
        // with Dvorak, whose . is the e key).
        let n = keys.chars().count();
        let digits = keys.chars().enumerate().all(|(i, k)| {
            let c = latin.output(k);
            c.is_ascii_digit() || n >= 2 && i == n - 1 && c.is_ascii_punctuation()
        });
        let mark = keys.chars().count() == 1
            && keys.chars().all(|k| {
                latin.output(k).is_ascii_punctuation() && !latin.output(k).is_ascii_alphanumeric()
            });
        if keys.is_empty() || !(digits || mark) || !keys.chars().any(|k| korean.is_jamo_key(k)) {
            return None;
        }
        let ko = korean.compose(keys);
        if ko_clean(&ko) && self.ko_rank(&ko.text).is_some() {
            return None;
        }
        // A final consonant with no syllable before it is no Korean typing.
        if !korean.stray_final(keys)
            && (self.jamo_chat(keys) || self.stretched_korean(keys).is_some())
        {
            return None;
        }
        Some(Judgement {
            text: latin.text(keys),
            lang: Lang::Hangul,
        })
    }

    /// A number typed the way Hangul mode types it on 세벌식 (Shift+, and
    /// Shift+L for 26) among Korean, read from keys typed in Latin mode
    /// (<Lifs as 26만, hh<Ljdz as ㄴㄴ26임): the Hangul text, or `None`.
    /// The Korean must be listed words or jamo chat, the last a word.
    fn hangul_number_word(&self, keys: &[char]) -> Option<String> {
        let (latin, korean) = (self.layouts.latin, self.layouts.korean);
        let digit = |k: char| !korean.is_jamo_key(k) && korean.symbol(k).is_ascii_digit();
        if !keys
            .iter()
            .any(|&k| digit(k) && latin.output(k) != korean.symbol(k))
            || !keys.iter().all(|&k| digit(k) || korean.is_jamo_key(k))
            || !keys.last().is_some_and(|&k| korean.is_jamo_key(k))
        {
            return None;
        }
        // English as typed stays (Our, not 9대 on 390).
        let all: String = keys.iter().collect();
        if self.en_rank(&self.readings(&all)).is_some() {
            return None;
        }
        let mut text = String::new();
        let mut i = 0;
        while i < keys.len() {
            let is_digit = digit(keys[i]);
            let n = keys[i..]
                .iter()
                .take_while(|&&k| digit(k) == is_digit)
                .count();
            let run: String = keys[i..i + n].iter().collect();
            i += n;
            if is_digit {
                text.extend(run.chars().map(|k| korean.symbol(k)));
                continue;
            }
            let ko = korean.compose(&run);
            let word = ko_clean(&ko) && self.ko_rank(&ko.text).is_some();
            if !(word || i < keys.len() && self.jamo_chat(&run)) {
                return None;
            }
            text.push_str(&ko.text);
        }
        Some(text)
    }

    /// True for capitals followed by keys that type Hangul syllables
    /// (CPUdhs, CPU온): no English stem for a particle.
    fn acronym_then_korean(&self, keys: &str) -> bool {
        let latin = self.layouts.latin.text(keys);
        if !keys.is_ascii() || latin.len() != keys.len() {
            return false;
        }
        let stem = latin.chars().take_while(char::is_ascii_uppercase).count();
        let rest = self.layouts.korean.compose(&keys[stem..]);
        stem >= 2
            && stem < keys.len()
            && keys[stem..].chars().all(|k| self.small_jamo_key(k))
            && ko_clean(&rest)
            && rest.syllables > 0
    }

    /// The length of an acronym that a Korean word follows without a space
    /// (PC방 typed as PCqkd).
    fn acronym_stem(&self, keys: &str) -> Option<usize> {
        let latin = self.layouts.latin.text(keys);
        if !keys.is_ascii() || latin.len() != keys.len() {
            return None;
        }
        // Capitals that type a number in Hangul mode before a Korean word
        // are that number (100만 on 세벌식), not an acronym.
        if self
            .hangul_number_word(&keys.chars().collect::<Vec<_>>())
            .is_some()
        {
            return None;
        }
        let capitals = latin.chars().take_while(char::is_ascii_uppercase).count();
        let korean = self.layouts.korean;
        // The last capitals may be doubled consonants of the Korean word
        // (A씨 typed as ATl).
        let shifted = keys[..capitals]
            .chars()
            .rev()
            .take_while(|&k| korean.shift_matters(k))
            .count();
        (capitals - shifted..=capitals)
            .rev()
            .find(|&stem| self.acronym_stem_at(keys, &latin, stem))
    }

    /// Keys typed in Hangul mode right after an acronym that already became
    /// letters: its last capitals and a Korean word or particle (the E는 of
    /// README는), when the Hangul of the whole is broken (ㄸ는, not 까지).
    pub fn acronym_rest(&self, keys: &str) -> Option<String> {
        let (latin, korean) = (self.layouts.latin, self.layouts.korean);
        if !self.can(Lang::Hangul, Lang::Latin) || ko_clean(&korean.compose(keys)) {
            return None;
        }
        let capitals = keys
            .char_indices()
            .take_while(|&(_, k)| latin.output(k).is_ascii_uppercase() && korean.is_jamo_key(k))
            .map(|(i, k)| i + k.len_utf8());
        let mut ends: Vec<usize> = capitals.collect();
        ends.reverse();
        ends.into_iter().find_map(|at| {
            let (head, rest) = keys.split_at(at);
            let word = korean.compose(rest);
            let known = ko_clean(&word)
                && word.syllables > 0
                && (PARTICLES.contains(&word.text.as_str())
                    || self.ko_rank(&word.text).is_some()
                    || self.ko_particle_rank(&word.text).is_some());
            known.then(|| format!("{}{}", latin.text(head), word.text))
        })
    }

    /// Keys typed in Hangul mode right after a colon that starts the token
    /// (:wq as :ㅈㅂ): a command, the letters, when the Hangul is no Korean
    /// word and no chat of one jamo repeated (:ㅋㅋ).
    pub fn colon_command(&self, keys: &str) -> Option<String> {
        let (latin, korean) = (self.layouts.latin, self.layouts.korean);
        let r = self.readings(keys);
        let first = r.ko.text.chars().next()?;
        let repeated = r.ko.text.chars().count() >= 2 && r.ko.text.chars().all(|c| c == first);
        let korean_word = ko_clean(&r.ko)
            && (self.ko_rank(&r.ko.text).is_some() || self.ko_particle_rank(&r.ko.text).is_some());
        (self.can(Lang::Hangul, Lang::Latin)
            && keys
                .chars()
                .all(|k| korean.is_jamo_key(k) && latin.output(k).is_ascii_lowercase())
            && !repeated
            && !korean_word
            && self.phrase(keys).is_none())
        .then(|| latin.text(keys))
    }

    /// Letters whose first key types a mark in Hangul mode (Dvorak's W is
    /// < there with `us` for Hangul, and Y on 세벌식 390): the mark and the
    /// rest as letters, when the rest is an English word, in capitals or
    /// common, and the whole is none (<ESC typed as WESC; not Sunt as :unt
    /// on Dvorak). Typing knew Hangul mode for the mark.
    pub fn mark_then_english(&self, keys: &str) -> Option<String> {
        let (latin, korean) = (self.layouts.latin, self.layouts.korean);
        let first = keys.chars().next()?;
        let rest = &keys[first.len_utf8()..];
        let mark = korean.symbol(first);
        if !self.can(Lang::Hangul, Lang::Latin)
            || korean.is_jamo_key(first)
            || !mark.is_ascii_punctuation()
            || !latin.output(first).is_ascii_alphabetic()
            || rest
                .chars()
                .filter(|&k| latin.output(k).is_ascii_alphabetic())
                .count()
                < 2
        {
            return None;
        }
        let r = self.readings(rest);
        let capitals = r.latin.chars().all(|c| !c.is_ascii_lowercase());
        (self
            .en_rank(&r)
            .is_some_and(|rank| capitals || rank < EN_RARE_RANK)
            && self.en_rank(&self.readings(keys)).is_none())
        .then(|| format!("{mark}{}", latin.text(rest)))
    }

    /// A Korean word followed by an acronym without a space, and maybe a
    /// particle after it (캐시OS typed as zotlOS, 감사OS에): the Hangul and
    /// then the letters, with typing still in Hangul.
    pub fn korean_then_acronym(&self, keys: &str) -> Option<Judgement> {
        let latin = self.layouts.latin.text(keys);
        if !self.can(Lang::Hangul, Lang::Latin) || !keys.is_ascii() || latin.len() != keys.len() {
            return None;
        }
        let korean = self.layouts.korean;
        // The particle: small letters after the capitals, or nothing.
        let after = keys
            .chars()
            .rev()
            .take_while(|&k| self.small_jamo_key(k))
            .count();
        let end = keys.len() - after;
        let particle = korean.compose(&keys[end..]);
        if after > 0 && !(ko_clean(&particle) && PARTICLES.contains(&particle.text.as_str())) {
            return None;
        }
        let tail = latin[..end]
            .chars()
            .rev()
            .take_while(char::is_ascii_uppercase)
            .count();
        let stem = end - tail;
        let (head, acronym) = (&keys[..stem], &keys[stem..end]);
        // A capital on a key Shift doesn't change (the S of OS) shows the
        // letters; a late Shift release (RJwnj, 꺼줘) would leave the whole
        // word Korean.
        // A final consonant after the head's syllable is Korean typing
        // (결과값 typed with Shift for ㅄ on 세벌식).
        let letters = self.latin_capital(acronym)
            || self.capitals_not_korean(acronym)
                && (acronym.chars().any(|k| !korean.is_jamo_key(k))
                    || korean.stray_final(&keys[..end]))
            // Shift types signs on a chord keyboard.
            || korean.chorded() && self.lone_letters(acronym).is_some();
        if stem < 2 || !self.capitals(acronym) || !letters {
            return None;
        }
        let whole = korean.compose(keys);
        if ko_clean(&whole) && self.ko_rank(&whole.text).is_some() {
            return None;
        }
        let word = korean.compose(head);
        // The head must be a Korean word and no English one (macOS, dataOS),
        // which chords never are.
        let english = !korean.chorded()
            && self
                .lex
                .en_rank(&latin[..stem].to_lowercase())
                .is_some_and(|rank| rank <= EN_RARE_RANK);
        (ko_clean(&word) && self.ko_rank(&word.text).is_some() && !english).then(|| Judgement {
            text: format!("{}{}{}", word.text, &latin[stem..end], particle.text),
            lang: Lang::Hangul,
        })
    }

    /// True for a Korean word pressed in chords with capitals after it so
    /// far (거A on the way to 거AI): the word's end decides.
    fn chords_then_capitals(&self, keys: &str) -> bool {
        let head = keys.trim_end_matches(|k| self.layouts.latin.output(k).is_ascii_uppercase());
        if !self.layouts.korean.chorded() || head.is_empty() || head.len() == keys.len() {
            return false;
        }
        let word = self.layouts.korean.compose(head);
        ko_clean(&word) && self.ko_rank(&word.text).is_some()
    }

    fn acronym_stem_at(&self, keys: &str, latin: &str, stem: usize) -> bool {
        let (head, rest) = (&keys[..stem], &keys[stem..]);
        let korean = self.layouts.korean;
        // The Korean part may hold capitals Hangul needs (PC였다).
        let korean_keys = rest.chars().all(|k| {
            self.small_jamo_key(k)
                || korean.is_jamo_key(k) && k.is_ascii_uppercase() && korean.shift_matters(k)
        });
        // Two of one doubled consonant are chat (ㅉㅉ는), not WW는.
        let doubled = stem == 2
            && head
                .chars()
                .all(|k| head.starts_with(k) && korean.shift_matters(k));
        if stem == 0
            || doubled
            || self.hangul_digits(head)
            || rest.len() < 2
            || !korean_keys
            || !(self.capital_letters(head) || !ko_clean(&korean.compose(head)))
        {
            return false;
        }
        let word = korean.compose(rest);
        // One capital is a label (A씨, B형) only before a listed word, and
        // never when the letters are or look like an English word (Ago).
        if stem == 1 {
            return self.latin_capital(head)
                && ko_clean(&word)
                && self.ko_rank(&word.text).is_some()
                && self.lex.en_rank(&latin.to_lowercase()).is_none()
                // A name in no list still looks English (Behr).
                && self.lex.en_score(&latin.to_lowercase(), true) < EN_IMPLAUSIBLE;
        }
        // After capitals Hangul can't explain (SK), real syllables will do.
        let known = self.ko_rank(&word.text).is_some()
            || (self.stray_capital(head) || self.capitals_not_korean(head))
                && self.lex.ko_known_syllables(&word.text);
        ko_clean(&word) && known
    }

    /// Letters and digits typed in Hangul mode as one word, where digits
    /// type jamo (세벌식's number row): mp3 as ㅎㅍㅂ, 3D, 1km, rand32,
    /// maybe with a particle after them (mp3는). The keys must leave a final
    /// consonant with no vowel before it, which Korean typing never does,
    /// and the letters must look like English or an abbreviation. The text,
    /// with typing still in Hangul, or `None`.
    fn hangul_letters_digits(&self, keys: &str) -> Option<Judgement> {
        let (latin, korean) = (self.layouts.latin, self.layouts.korean);
        let chars: Vec<char> = keys.chars().collect();
        let last_digit = chars
            .iter()
            .rposition(|&k| korean.is_jamo_key(k) && latin.output(k).is_ascii_digit())?;
        let whole = korean.compose(keys);
        if ko_clean(&whole) && self.ko_rank(&whole.text).is_some() {
            return None;
        }
        // The shortest stem first, so a particle splits off (mp3는).
        (last_digit + 1..=chars.len()).find_map(|split| {
            let stem: String = chars[..split].iter().collect();
            let rest: String = chars[split..].iter().collect();
            let particle = korean.compose(&rest);
            if !rest.is_empty()
                && !(rest.chars().all(|k| self.small_jamo_key(k))
                    && ko_clean(&particle)
                    && PARTICLES.contains(&particle.text.as_str()))
            {
                return None;
            }
            // Punctuation the Hangul shows was meant (비교: on Gallium, where
            // the colon key is I).
            if korean
                .compose(&stem)
                .text
                .chars()
                .any(|c| c.is_ascii_punctuation())
            {
                return None;
            }
            let text = latin.text(&stem);
            let letters: Vec<&str> = text
                .split(|c: char| c.is_ascii_digit())
                .filter(|run| !run.is_empty())
                .collect();
            (self.english_with_digits(&text)
                // Hangul broken in another way (ㅐㅇ십ㅆ for rand32) needs an
                // English word among the letters.
                && (korean.stray_final(&stem)
                    || !ko_clean(&korean.compose(&stem))
                        && letters.iter().any(|run| {
                            run.len() >= 3
                                && self.lex.en_rank(&run.to_ascii_lowercase()).is_some()
                        }))
                && !self.jamo_chat(&stem))
            .then(|| Judgement {
                text: text + &particle.text,
                lang: Lang::Hangul,
            })
        })
    }

    /// Letters typed in Latin mode with digits on jamo keys, then a Korean
    /// word or particle (fcitx5용 as fcitx5j4a on 세벌식 390, where those
    /// digits stay in the word): the letters and the Korean, as the token
    /// would read with the digits apart (fcitx5용 on 두벌식).
    pub fn digits_then_korean(&self, keys: &str) -> Option<Judgement> {
        let (latin, korean) = (self.layouts.latin, self.layouts.korean);
        if !self.can(Lang::Latin, Lang::Hangul) || !keys.is_ascii() {
            return None;
        }
        let whole = korean.compose(keys);
        if ko_clean(&whole) && self.ko_rank(&whole.text).is_some() {
            return None;
        }
        keys.char_indices()
            .rev()
            .filter(|&(_, k)| korean.is_jamo_key(k) && latin.output(k).is_ascii_digit())
            .map(|(i, _)| keys.split_at(i + 1))
            .find(|(stem, rest)| {
                let word = korean.compose(rest);
                !rest.is_empty()
                    && rest.chars().all(|k| self.small_jamo_key(k))
                    && ko_clean(&word)
                    && (PARTICLES.contains(&word.text.as_str())
                        || self.ko_rank(&word.text).is_some())
                    && self.english_with_digits(&latin.text(stem))
            })
            .map(|(stem, rest)| Judgement {
                text: latin.text(stem) + &korean.compose(rest).text,
                lang: Lang::Hangul,
            })
    }

    /// Keys typed in Hangul mode after a name and a dot that turned into
    /// letters (AGENTS.): the part is letters too, maybe with a particle
    /// (md에 as 히에 on 세벌식 390), unless its Hangul is a common Korean
    /// word (TODO.안녕). Returns the text.
    pub fn letters_after_dot(&self, keys: &str) -> Option<String> {
        let (latin, korean) = (self.layouts.latin, self.layouts.korean);
        // Keys that type no jamo (archaic ones on 안마태) are left to the
        // engine, which composes them.
        if !self.can(Lang::Hangul, Lang::Latin)
            || !keys.is_ascii()
            || !keys.chars().all(|k| korean.is_jamo_key(k))
        {
            return None;
        }
        let common = |keys: &str| {
            let word = korean.compose(keys);
            ko_clean(&word)
                && self
                    .ko_rank(&word.text)
                    .is_some_and(|rank| rank <= ALT_KO_RANK)
        };
        if common(keys) {
            return None;
        }
        // A particle first (md + 에, not mdjc).
        (1..keys.len())
            .rev()
            .chain(std::iter::once(keys.len()))
            .map(|i| keys.split_at(i))
            .find(|(stem, rest)| {
                (rest.is_empty() || self.particle_keys(rest))
                    && latin.text(stem).chars().all(|c| c.is_ascii_alphanumeric())
                    && !common(stem)
                    && !self.jamo_chat(stem)
            })
            .map(|(stem, rest)| latin.text(stem) + &korean.compose(rest).text)
    }

    /// Digits typed on jamo keys in Hangul mode, then a Korean word (3시에
    /// as ㅂ시에 on 세벌식, where the number row types jamo): the digits,
    /// when their jamo make no syllable and no chat (ㅋㅋ진짜 stays).
    fn hangul_number_then_word(&self, keys: &str) -> Option<Judgement> {
        let (latin, korean) = (self.layouts.latin, self.layouts.korean);
        let lead = keys
            .chars()
            .take_while(|&k| korean.is_jamo_key(k) && latin.output(k).is_ascii_digit())
            .count();
        if lead == 0 || lead == keys.len() || !keys.is_ascii() {
            return None;
        }
        let (number, rest) = keys.split_at(lead);
        let (digits, word) = (korean.compose(number), korean.compose(rest));
        let whole = korean.compose(keys);
        let listed =
            |text: &str| self.ko_rank(text).is_some() || self.ko_particle_rank(text).is_some();
        (digits.syllables == 0
            && whole.text == format!("{}{}", digits.text, word.text)
            && !(ko_clean(&whole) && listed(&whole.text))
            && !self.jamo_chat_typed(number)
            && ko_clean(&word)
            && word.syllables > 0
            && listed(&word.text))
        .then(|| Judgement {
            text: latin.text(number) + &word.text,
            lang: Lang::Hangul,
        })
    }

    /// True when Latin text is letters and digits whose letters look like
    /// English (mp3, fcitx5, S26U).
    fn english_with_digits(&self, text: &str) -> bool {
        let english = |run: &str| {
            // Capitals running into a small letter are no English case
            // (AIj8 for AI의 on 390).
            if run.as_bytes().windows(3).any(|w| {
                w[0].is_ascii_uppercase() && w[1].is_ascii_uppercase() && w[2].is_ascii_lowercase()
            }) {
                return false;
            }
            let r = self.readings(&self.layouts.latin.keys_for(run));
            run.len() <= 2
                || run.chars().all(|c| c.is_ascii_uppercase())
                || self.en_rank(&r).is_some()
                || self.en_score(&r, true) > EN_PLAUSIBLE_UNKNOWN
        };
        let mut letters = text
            .split(|c: char| c.is_ascii_digit())
            .filter(|run| !run.is_empty())
            .peekable();
        text.chars().all(|c| c.is_ascii_alphanumeric())
            && text.chars().any(|c| c.is_ascii_digit())
            && letters.peek().is_some()
            && letters.all(english)
    }

    /// True for a key that types a jamo in Hangul mode without Shift (a
    /// small letter on 두벌식; `;` and `/` too on 세벌식).
    fn small_jamo_key(&self, k: char) -> bool {
        self.layouts.korean.is_jamo_key(k) && !self.layouts.latin.output(k).is_ascii_uppercase()
    }

    /// True for capitals whose Hangul is no Korean typing: symbols among
    /// jamo, or a final consonant standing alone (KTX as 5;ㅄ, OS as 9ㄶ on
    /// 세벌식 390, where Shift changes nearly every key). Not symbols alone.
    fn capitals_not_korean(&self, keys: &str) -> bool {
        let korean = self.layouts.korean;
        // Archaic jamo (옛글) are no symbols: the engine composes them.
        let symbol = |k: char| !korean.is_jamo_key(k) && korean.symbol(k).is_ascii();
        self.capitals(keys)
            && !self.hangul_digits(keys)
            && keys.chars().all(|k| korean.is_jamo_key(k) || symbol(k))
            // Symbols alone were meant as such (ZZZP for ---> on 순아래).
            && keys.chars().any(|k| korean.is_jamo_key(k))
            && (keys.chars().any(symbol) || korean.stray_final(keys))
    }

    /// What a token typed on a chord keyboard with no two keys pressed
    /// together is, when that and its letters say so: English to go on in
    /// (Hold, :help, fcitx5), or capitals, after which Hangul mostly goes on
    /// (NOTE:, MP3). Shift types signs there, which nobody mixes so.
    pub(crate) fn lone_letters(&self, keys: &str) -> Option<Lang> {
        if !self.can(Lang::Hangul, Lang::Latin) {
            return None;
        }
        let korean = self.layouts.korean;
        let latin = self.layouts.latin.text(keys);
        let core = latin.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        let letters = core.chars().filter(char::is_ascii_alphabetic).count();
        let capital = core.chars().any(|c| c.is_ascii_uppercase());
        if letters < 2 {
            return None;
        }
        if !core.chars().any(|c| c.is_ascii_lowercase()) {
            // One sign repeated (영화;;) and brackets (「」) were meant. Two
            // arrows are not: people write SW and AS far more.
            let signs: Vec<char> = keys
                .chars()
                .filter(|&k| self.layouts.latin.output(k).is_ascii_uppercase())
                .map(|k| korean.symbol(k))
                .collect();
            let meant = signs.iter().all(|&c| c == signs[0])
                || signs.iter().all(|&c| "「」『』〈〉".contains(c));
            return (!meant).then_some(Lang::Hangul);
        }
        // A command (:wq, :q!). One letter may be a face (>ㅅ<).
        if latin.starts_with(':')
            && latin.is_ascii()
            && latin.trim_end_matches('!').len() == core.len() + 1
            && let Some(at) = keys.find(|k| self.layouts.latin.output(k).is_ascii_alphabetic())
            && at == 1
            && self.colon_command(&keys[1..=core.len()]).is_some()
        {
            return Some(Lang::Latin);
        }
        // A word alone is judged as any other.
        if !capital
            && (letters < 3 || core == latin)
            && core.bytes().all(|b| b.is_ascii_lowercase())
        {
            return None;
        }
        // Chat before a mark (ㅇㅋ!) is a few consonants or vowels alone.
        let jamo: String = korean
            .pressed(&keys.chars().map(|k| (k, false)).collect::<Vec<_>>())
            .chars()
            .filter(|&c| hangul::is_jamo(c))
            .collect();
        let vowels = jamo.chars().filter(|&c| hangul::is_vowel(c)).count();
        if !capital
            && (vowels == 0 || vowels == jamo.chars().count())
            && (letters < 4 || self.lex.ko_jamo_chat(&jamo))
        {
            return None;
        }
        core.split(|c: char| !c.is_ascii_alphabetic())
            .filter(|w| !w.is_empty())
            .all(|w| {
                let lower = w.to_ascii_lowercase();
                let rank = self.lex.en_main_rank(&lower);
                match w.len() {
                    1 => true,
                    _ if w.bytes().all(|b| b.is_ascii_uppercase()) => true,
                    2 => rank.is_some_and(|rank| rank <= EN_COMMON_RANK),
                    n => {
                        rank.is_some()
                            || self.lex.en_tech(&lower)
                            || self.user_word(&lower, Lang::Latin)
                            || n > 3 && self.lex.en_score(&lower, true) > EN_PLAUSIBLE
                    }
                }
            })
            .then_some(Lang::Latin)
    }

    /// Where the letters of such a token begin when Korean comes before it:
    /// the marks that lead it are what they show. A key that types a letter
    /// and shows a mark (Gallium's I is `:`) is a letter when a word starts
    /// with it (It, not `I!dir`).
    pub(crate) fn letters_start(&self, keys: &str) -> Option<usize> {
        let letter = |k: char| self.layouts.latin.output(k).is_ascii_alphabetic();
        let first = keys.find(letter)?;
        let marks =
            keys.find(|k| letter(k) && !self.layouts.korean.symbol(k).is_ascii_punctuation());
        if marks == Some(first) {
            return marks;
        }
        let latin = self.layouts.latin.text(&keys[first..]);
        let end = latin
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(latin.len());
        let word = &latin[..end];
        let whole = word.len() > 1
            && (word.bytes().all(|b| b.is_ascii_uppercase())
                || self.lex.en_main_rank(&word.to_lowercase()).is_some());
        if whole { Some(first) } else { marks }
    }

    /// True when a token typed so before English may have been letters or
    /// marks meant in English too: `1.`, `--->`, `I`, not ㅎ or ㅇㅋ.
    pub(crate) fn may_be_letters(&self, keys: &str) -> bool {
        let latin = self.layouts.latin.text(keys);
        let core = latin.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        if !core.chars().any(|c| c.is_ascii_alphabetic()) || core.len() == 1 && core == latin {
            return !core.bytes().any(|b| b.is_ascii_lowercase())
                || self
                    .lex
                    .en_main_rank(core)
                    .is_some_and(|rank| rank <= LONE_LETTER_RANK);
        }
        self.lone_letters(keys).is_some()
    }

    /// True for chat in initial consonants more used than its letters (ㄱㅅ
    /// over rt), which no English on the page or before it takes away.
    pub fn known_chat(&self, keys: &str) -> bool {
        // A capital on a key Shift doesn't change is a letter (DD for ㅇㅇ).
        let r = self.readings(keys);
        !self.latin_capital(keys)
            && self.listed_chat(keys, &r)
            // Where the list says nothing of the letters, they are no word.
            && (self.chat_counted(keys) || self.lex.en_main_rank(&r.lower).is_none())
    }

    /// True for the keys the list of chat was counted on.
    fn chat_counted(&self, keys: &str) -> bool {
        self.layouts.korean == KoreanLayout::Dubeolsik
            && self.layouts.latin == LatinLayout::Qwerty
            && keys.is_ascii()
    }

    /// Chat the list has. It was counted against the letters on the 두벌식
    /// keys of QWERTY, so where the keys type others (ls is ㅈㄴ on 세벌식
    /// 390) those must be no English word people use.
    fn listed_chat(&self, keys: &str, r: &Readings) -> bool {
        self.lex.ko_jamo_chat(&r.ko.text)
            && (self.chat_counted(keys)
                || self
                    .lex
                    .en_main_rank(&r.lower)
                    .is_none_or(|rank| rank > EN_RARE_RANK))
    }

    /// True for capitals that type different doubled consonants alone (RT as
    /// ㄲㅆ, QR as ㅃㄲ): nobody chats so, but for a few (ㅆㄲ).
    fn doubled_letters(&self, keys: &str) -> bool {
        let r = self.readings(keys);
        let text = &r.ko.text;
        self.capitals(keys)
            && text.chars().all(|c| "ㄲㄸㅃㅆㅉ".contains(c))
            && text.chars().any(|c| !text.starts_with(c))
            && !self.listed_chat(keys, &r)
    }

    /// True for capitals typed in Hangul mode after an acronym that go on
    /// spelling it: one of them types nothing Hangul needs Shift for.
    pub fn more_capitals(&self, keys: &str) -> bool {
        let latin = self.layouts.latin.text(keys);
        self.can(Lang::Hangul, Lang::Latin)
            && latin.chars().all(|c| c.is_ascii_uppercase())
            && (self.capital_letters(keys) || self.capital_key(keys))
            && !self.hangul_digits(keys)
    }

    /// True for capitals that type jamo alone, no syllable (the E of ASE).
    pub fn capitals_as_jamo(&self, keys: &str) -> bool {
        let latin = self.layouts.latin.text(keys);
        self.can(Lang::Hangul, Lang::Latin)
            && !keys.is_empty()
            && latin.chars().all(|c| c.is_ascii_uppercase())
            && self
                .layouts
                .korean
                .compose(keys)
                .text
                .chars()
                .all(hangul::is_jamo)
    }

    /// True for keys that finish an English word begun with `capital` and
    /// type jamo alone in Hangul mode (ay after P).
    pub fn ends_in_jamo(&self, capital: char, keys: &str) -> bool {
        self.can(Lang::Hangul, Lang::Latin)
            && self.is_word(&format!("{capital}{keys}"), Lang::Latin)
            && self
                .layouts
                .korean
                .compose(keys)
                .text
                .chars()
                .all(hangul::is_jamo)
    }

    /// Capitals typed in Hangul mode that show letters were meant.
    fn capital_letters(&self, keys: &str) -> bool {
        self.latin_capital(keys) || self.capitals_not_korean(keys)
    }

    /// True when the keys type one complete Korean particle (dp for 에).
    pub fn particle_keys(&self, keys: &str) -> bool {
        let r = self.layouts.korean.compose(keys);
        ko_clean(&r) && PARTICLES.contains(&r.text.as_str())
    }

    /// True when a capital is typed on a key Shift doesn't change in Hangul
    /// (A for ㅁ): English, since ㄲ or ㅆ need Shift but ㅁ doesn't.
    fn latin_capital(&self, keys: &str) -> bool {
        let korean = self.layouts.korean;
        keys.chars()
            .zip(self.layouts.latin.text(keys).chars())
            .any(|(k, c)| {
                c.is_ascii_uppercase() && korean.is_jamo_key(k) && !korean.shift_matters(k)
            })
    }

    /// True when the keys read in Hangul as chat written in jamo alone
    /// (초성체: ㅇㅇ, ㄱㅅ, ㅋㅋㅋ, ㅇㅋㅠㅠ) rather than English typed in Hangul
    /// mode (test, css): one jamo repeated, or consonants (maybe ending in a
    /// repeated vowel) whose English reading is no common word. Two
    /// consonants are chat unless the English is fairly common (dr, tv). A
    /// vowel standing alone before consonants means English (naver as
    /// ㅜㅁㅍㄷㄱ), and capitals on keys Shift doesn't change are English (AF).
    fn jamo_chat(&self, keys: &str) -> bool {
        // Chat types initial consonants: finals standing alone (ㄻㄻ for CC
        // on 세벌식 390) were letters.
        !self.layouts.korean.stray_final(keys) && self.jamo_chat_typed(keys)
    }

    /// `jamo_chat` that also takes finals standing alone, which before a
    /// Korean word are a typo rather than letters (ㄴㄹ을 on 세벌식 390).
    fn jamo_chat_typed(&self, keys: &str) -> bool {
        let r = self.readings(keys);
        let jamo: Vec<char> = r.ko.text.chars().collect();
        if r.ko.syllables != 0
            || jamo.len() < 2
            || !jamo.iter().all(|&j| hangul::is_jamo(j))
            || self.latin_capital(keys)
        {
            return false;
        }
        if jamo.iter().all(|&j| j == jamo[0])
            || self.after_korean
                && self.listed_chat(keys, &r)
                && self
                    .en_rank(&r)
                    .is_none_or(|rank| rank >= JAMO_PAIR_EN_RANK)
        {
            return true;
        }
        let tail = jamo
            .iter()
            .rev()
            .take_while(|&&j| j == jamo[jamo.len() - 1])
            .count();
        let head = &jamo[..jamo.len()
            - if hangul::is_vowel(jamo[jamo.len() - 1]) {
                tail
            } else {
                0
            }];
        if head.is_empty() || !head.iter().all(|&j| hangul::is_consonant(j)) {
            return false;
        }
        // Chat rarely starts with Shift for one doubled consonant and goes
        // on without it, as an English word with its capital does (Esc).
        let mut letters = keys.chars();
        let capitalized = jamo.len() >= 3
            && letters.next().is_some_and(|c| c.is_ascii_uppercase())
            && letters.all(|c| c.is_ascii_lowercase())
            && !r.lower.chars().all(|c| r.lower.starts_with(c));
        let common = if capitalized {
            u32::MAX
        } else if jamo.len() == 2 {
            JAMO_PAIR_EN_RANK
        } else {
            EN_RARE_RANK
        };
        self.en_rank(&r).is_none_or(|rank| rank >= common)
    }

    /// Like `jamo_chat`, for turning letters typed in Latin mode into jamo,
    /// which takes more: beyond two letters they must also look unlike
    /// English (dzdz, not a name such as sasa).
    fn jamo_chat_from_latin(&self, keys: &str) -> bool {
        if !self.jamo_chat_typed(keys) {
            return false;
        }
        let r = self.readings(keys);
        let first = r.lower.chars().next();
        let repeated = r.lower.chars().all(|c| Some(c) == first);
        if r.lower.len() == 2
            && !repeated
            && self
                .en_rank(&r)
                .is_some_and(|rank| rank < JAMO_PAIR_FROM_LATIN_RANK)
        {
            return false;
        }
        r.lower.len() <= 2 || repeated || self.en_score(&r, true) < EN_IMPLAUSIBLE
    }

    /// True for one capital typed in Hangul mode that no Korean typing
    /// explains: on a key Shift doesn't change (U, G), or one whose Hangul
    /// is a final with no vowel (D as ㄺ on 세벌식 390).
    fn capital_key(&self, keys: &str) -> bool {
        let mut chars = keys.chars();
        let (Some(k), None) = (chars.next(), chars.next()) else {
            return false;
        };
        self.latin_capital(keys)
            || self.layouts.latin.output(k).is_ascii_uppercase()
                && self.layouts.korean.is_jamo_key(k)
                && self.layouts.korean.stray_final(keys)
    }

    /// Jamo chat typed in Hangul mode right after a digit that is a common
    /// English word was a unit (1km as 1ㄱㅎ on 세벌식 390): chat follows
    /// no number, though one jamo repeated (3ㅋㅋ) still is chat. Returns
    /// the letters. Keys that type the number in Hangul mode may lead them
    /// (Shift+M for 1 on 390).
    pub fn unit_after_number(&self, keys: &str) -> Option<String> {
        let (whole, korean) = (keys, self.layouts.korean);
        let digits = keys
            .chars()
            .take_while(|&k| !korean.is_jamo_key(k) && korean.symbol(k).is_ascii_digit())
            .count();
        let (number, keys) = keys.split_at(digits);
        let number: String = number.chars().map(|k| korean.symbol(k)).collect();
        // One capital after the number (3D as LD on 세벌식 최종), unless the
        // letters are a common English word (OR, with O as 9 on 순아래).
        if !number.is_empty()
            && self.can(Lang::Hangul, Lang::Latin)
            && self.capital_key(keys)
            && self
                .en_rank(&self.readings(whole))
                .is_none_or(|rank| rank >= EN_OVER_SCARCE_RANK)
        {
            return Some(number + &self.layouts.latin.text(keys));
        }
        let r = self.readings(keys);
        let first = r.ko.text.chars().next()?;
        (self.can(Lang::Hangul, Lang::Latin)
            && self.jamo_chat(keys)
            && !r.ko.text.chars().all(|j| j == first)
            && self
                .lex
                .en_main_rank(&r.lower)
                .is_some_and(|rank| rank < EN_RARE_RANK))
        .then(|| number + &self.layouts.latin.text(keys))
    }

    /// True when letters typed in Latin mode read better as jamo chat than
    /// as English (rr for ㄱㄱ, dz for ㅇㅋ; not tv).
    pub fn chat_from_latin(&self, keys: &str) -> bool {
        self.can(Lang::Latin, Lang::Hangul) && self.jamo_chat_from_latin(keys)
    }

    /// A Korean word stretched with jamo, as chat does (아녀ㅕㅕㅕ, 리로이ㅣㅣㅣ,
    /// 웃겨ㅋㅋ): the syllables read as Korean and only jamo follow. Returns the
    /// Hangul reading.
    fn stretched_korean(&self, keys: &str) -> Option<String> {
        let r = self.readings(keys);
        let text = &r.ko.text;
        let head: String = text
            .chars()
            .take_while(|&c| hangul::is_syllable(c))
            .collect();
        let tail = &text[head.len()..];
        // One jamo repeated (ㅕㅕㅕ, ㅋㅋ), or once when it stretches the last
        // vowel (녀ㅕ).
        let first = tail.chars().next()?;
        let last_vowel = head.chars().next_back().and_then(hangul::vowel_of);
        let stretch = tail.chars().all(|j| j == first)
            && (tail.chars().count() >= 2 || last_vowel == Some(first));
        if head.is_empty()
            || !hangul::is_jamo(first)
            || !stretch
            || self.latin_capital(keys)
            || self.en_rank(&r).is_some()
        {
            return None;
        }
        let korean = self.ko_rank(&head).is_some()
            || self.lex.ko_known_syllables(&head)
                && self.lex.ko_score(&head, true) >= KO_IMPLAUSIBLE;
        korean.then(|| text.clone())
    }

    /// A hand-kept phrase with letters or jamo (T야, ㄹㅇㅋㅋ) these keys
    /// type, in whatever mode they were typed.
    pub fn phrase(&self, keys: &str) -> Option<&'static str> {
        if !self.langs.has(Lang::Hangul) || keys.chars().count() < 2 {
            return None;
        }
        crate::lexicon::ko_phrases()
            .iter()
            .copied()
            .find(|p| self.phrase_keys(p).is_some_and(|k| k == keys))
    }

    /// A hand-kept phrase with digits or punctuation (G-스팟, 몰?루, 10UBD)
    /// that `token`, every key since the last space, types.
    pub fn token_phrase(&self, token: &str) -> Option<&'static str> {
        self.token_phrases()
            .find(|(_, keys)| keys == token)
            .map(|(p, _)| p)
    }

    /// True when `token` is how such a phrase starts, so nothing in it
    /// converts until the space shows whether it is the phrase.
    pub fn token_phrase_prefix(&self, token: &str) -> bool {
        !token.is_empty()
            && self
                .token_phrases()
                .any(|(_, keys)| keys.starts_with(token))
    }

    /// True when the keys read as English so common that it only appears
    /// in English sentences (the, is, think), unlike nouns such as github
    /// that Korean sentences borrow.
    pub fn sentence_english(&self, keys: &str) -> bool {
        let r = self.readings(keys);
        self.en_rank(&r)
            .is_some_and(|rank| rank <= SENTENCE_EN_RANK)
    }

    /// Like `sentence_english`, for a word in small letters.
    pub fn sentence_word(&self, word: &str) -> bool {
        self.lex
            .en_rank(word)
            .is_some_and(|rank| rank <= SENTENCE_EN_RANK)
    }

    /// True for three or more different jamo typed in Hangul mode that are
    /// no hand-kept phrase (ㅁㄴㅇㄹ, not ㅋㅋㅋ or ㄹㅇㅋㅋ): chat, or letters
    /// typed in the wrong mode (asdf).
    pub fn mashed_jamo(&self, keys: &str) -> bool {
        let r = self.readings(keys);
        let first = r.ko.text.chars().next();
        !r.latin_broken
            && r.ko.text.chars().count() >= 3
            && r.ko.text.chars().any(|c| Some(c) != first)
            && self.jamo_chat(keys)
            && self.phrase(keys).is_none()
    }

    /// True for three or more jamo typed in Hangul mode whose keys type
    /// only marks in Latin mode (ㅌㅌㅌㅋ for ---> on 세벌식 390 with
    /// Dvorak): chat, or marks typed in the wrong mode. One jamo repeated
    /// (ㅋㅋㅋ) is chat.
    pub fn jamo_marks(&self, keys: &str) -> bool {
        let korean = self.layouts.korean;
        let text = korean.compose(keys).text;
        let first = text.chars().next();
        keys.chars().count() >= 3
            && keys.chars().all(|k| {
                korean.is_jamo_key(k) && {
                    let c = self.layouts.latin.output(k);
                    c.is_ascii_punctuation()
                }
            })
            && text.chars().all(crate::hangul::is_jamo)
            && text.chars().any(|c| Some(c) != first)
            && self.phrase(keys).is_none()
    }

    /// True when the keys read as English that can start a noun phrase with
    /// the next word (en extra, api key): neither a function word (so, to)
    /// nor rare English (sk, rm). Words held for context don't wait past
    /// English nouns after such a word.
    pub fn phrase_english(&self, keys: &str) -> bool {
        let r = self.readings(keys);
        self.en_rank(&r)
            .is_some_and(|rank| rank > SENTENCE_EN_RANK && rank < ALT_EN_RANK)
    }

    /// True when the keys type one of the most common Korean words (내, 그),
    /// which a sentence of English borrowed into Korean doesn't undo.
    pub fn sentence_korean(&self, keys: &str) -> bool {
        let ko = self.layouts.korean.compose(keys);
        ko_clean(&ko)
            && self
                .ko_rank(&ko.text)
                .is_some_and(|rank| rank <= SENTENCE_EN_RANK)
    }

    /// True when keys typed in Hangul mode are an address or path (www.
    /// google.com, user@mail.net, docs/readme): letters joined by `.`, `/`,
    /// `:`, or `@`, no part a Korean word, every part plausible English, and
    /// one a known English word of three letters or more.
    pub fn latin_address(&self, token: &str) -> bool {
        if !self.can(Lang::Hangul, Lang::Latin) {
            return false;
        }
        let latin = &self.layouts.latin;
        let korean = self.layouts.korean;
        // In Sebeolsik, keys such as `/` type jamo, so they join nothing.
        let joins =
            |k: char| !korean.is_jamo_key(k) && matches!(latin.output(k), '.' | '/' | ':' | '@');
        // Only between parts: a dot ending the token ends a sentence (임.).
        let token = token.trim_end_matches(joins);
        if !token.chars().any(joins) {
            return false;
        }
        let runs: Vec<String> = token
            .split(|k: char| !korean.is_jamo_key(k) || !latin.output(k).is_ascii_alphabetic())
            .filter(|run| !run.is_empty())
            .map(str::to_string)
            .collect();
        // Hangul Korean typing doesn't leave (홏ㄱ, ㅑㅐ for ghcr.io), neither
        // chat nor a typo, shows letters even where the English is unknown.
        let broken = |run: &str, r: &Readings| {
            run.chars().count() >= 2
                && !ko_clean(&r.ko)
                && !self.jamo_chat(run)
                && !self.korean_typo(&r.ko)
        };
        let readings: Vec<Readings> = runs.iter().map(|run| self.readings(run)).collect();
        // Two such parts outweigh a rare Korean word among the rest
        // (ghcr.io/thsi, not 소냐).
        let letters = runs
            .iter()
            .zip(&readings)
            .filter(|(run, r)| broken(run, r))
            .count()
            >= 2;
        let mut known = false;
        for (run, r) in runs.iter().zip(&readings) {
            if let Some(rank) = ko_clean(&r.ko).then(|| self.ko_rank(&r.ko.text)).flatten()
                && !(letters && rank > ALT_KO_RANK)
            {
                return false;
            }
            let rank = self.en_rank(r);
            if rank.is_none()
                && self.en_score(r, true) <= EN_PLAUSIBLE_UNKNOWN
                && !broken(run, r)
                && !letters
            {
                return false;
            }
            known |= rank.is_some() && r.lower.len() >= 3;
        }
        known || letters
    }

    /// A token the code protection kept whole (digits or a hyphen in it:
    /// K-팝, ㄴㄴ26임., S26U), with each part judged as a word of its own.
    /// Parts split at digits, hyphens, punctuation ending the token, and a
    /// capital after a small letter on a key Shift doesn't change in Hangul
    /// (ssS26U → ss|S|26|U). A single letter or a part with English case
    /// stays English; jamo chat goes with Korean parts (ㄴㄴ…임). Returns the
    /// text, the language typing goes on in, and whether any part is Korean.
    /// None for code (other punctuation, a dot inside), or when a part would
    /// go to Japanese.
    pub fn token_parts(&self, token: &str, current: Lang) -> Option<(String, Lang, bool)> {
        self.token_parts_after(token, current, None)
    }

    /// `token_parts`, knowing the language of the word before the token:
    /// marks typed in Hangul mode follow the letter typed before them, as
    /// the Latin layout has them after English (---> on Dvorak with us for
    /// Hangul) and as typed after Korean (8개( ).
    pub fn token_parts_after(
        &self,
        token: &str,
        current: Lang,
        before_word: Option<Lang>,
    ) -> Option<(String, Lang, bool)> {
        if current == Lang::Kana {
            return None;
        }
        let latin = self.layouts.latin;
        let korean = self.layouts.korean;
        let letter = |k: char| {
            latin.output(k).is_ascii_alphabetic()
                || current == Lang::Hangul && korean.is_jamo_key(k)
        };
        let keys: Vec<char> = token.chars().collect();
        // Trailing sentence punctuation (임.) is not part of the code check.
        let end = keys.len()
            - keys
                .iter()
                .rev()
                .take_while(|&&k| {
                    !letter(k) && matches!(latin.output(k), '.' | ',' | '!' | '?' | '~' | ':' | ')')
                })
                .count();
        // Capitals with a dot each (P.S., U.S.) are an abbreviation.
        let dotted = keys.len() >= 4
            && keys.chunks(2).all(|pair| {
                pair.len() == 2
                    && latin.output(pair[0]).is_ascii_uppercase()
                    && latin.output(pair[1]) == '.'
            });
        if dotted {
            let to = if current == Lang::Hangul && !self.can(current, Lang::Latin) {
                return None;
            } else {
                current
            };
            return Some((latin.text(token), to, false));
        }
        // Marks alone in Hangul mode, capitals that type marks there among
        // them, are the marks shown (---> as ---P on 세벌식 390; not U) as ')
        // on 안마태, where the mark ends the word).
        if current == Lang::Hangul
            && keys[..end]
                .iter()
                .any(|&k| !latin.output(k).is_ascii_alphanumeric())
            && keys
                .iter()
                .all(|&k| !korean.is_jamo_key(k) && korean.symbol(k).is_ascii_punctuation())
        {
            return None;
        }
        if current == Lang::Latin
            && let Some(text) = self.hangul_number_word(&keys[..end])
        {
            let tail: String = keys[end..].iter().map(|&k| latin.output(k)).collect();
            return Some((text + &tail, Lang::Hangul, true));
        }
        // A layout with jamo on the digit keys (세벌식) types words with them.
        if current == Lang::Latin
            && keys
                .iter()
                .any(|&k| latin.output(k).is_ascii_digit() && korean.is_jamo_key(k))
        {
            return None;
        }
        // `&` joins capitals (Q&A, R&D).
        let ampersand = keys[..end].iter().any(|&k| latin.output(k) == '&');
        let separator =
            |k: char| latin.output(k).is_ascii_digit() || matches!(latin.output(k), '-' | '&');
        // Punctuation that leads the token stands apart from it (;rand32,
        // (v2), like the punctuation that ends it.
        let start = keys[..end]
            .iter()
            .take_while(|&&k| !letter(k) && !separator(k))
            .count();
        if current == Lang::Hangul
            && let Some(number) = self.hangul_decimal_token(token)
        {
            return Some((number, Lang::Hangul, false));
        }
        if keys[start..end]
            .iter()
            .any(|&k| !letter(k) && !separator(k))
        {
            return None;
        }
        // In romaji `-` is the long vowel mark (ko-hi-, こーひー).
        let hyphen = |k: char| match current {
            Lang::Hangul => korean.symbol(k) == '-',
            _ => latin.output(k) == '-',
        };
        if token.chars().any(hyphen) && self.langs.has(Lang::Kana) {
            let r = self.kana(token);
            if r.is_clean() && r.complete().is_some() {
                return None;
            }
        }
        // Runs of letters and the keys between them.
        let mut runs: Vec<(String, String)> = Vec::new();
        let mut run = String::new();
        let mut between = String::new();
        for (i, &k) in keys.iter().enumerate() {
            let capital_starts = i < end
                && !run.is_empty()
                && latin.output(k).is_ascii_uppercase()
                && !korean.shift_matters(k)
                && keys[i - 1..i]
                    .iter()
                    .all(|&p| latin.output(p).is_ascii_lowercase());
            if i < end && letter(k) && !capital_starts {
                run.push(k);
                continue;
            }
            if !run.is_empty() {
                runs.push((std::mem::take(&mut run), std::mem::take(&mut between)));
            }
            if i < end && letter(k) {
                run.push(k);
            } else {
                between.push(k);
            }
        }
        if !run.is_empty() {
            runs.push((run, std::mem::take(&mut between)));
        }
        if runs.len() < 2 && keys.iter().all(|&k| letter(k)) {
            return None;
        }
        // One word behind punctuation ("ㅃㅃㅃ, (안녕) is judged like the
        // word alone, not by its case.
        if runs.len() == 1 && start > 0 && keys[start..end].iter().all(|&k| letter(k)) {
            return None;
        }
        // One letter before punctuation is a label: a capital is English
        // (Q. A:), but a jamo stays (ㄱ. ㄴ.), and so does ㅉ.
        if end == 1
            && let [(part, _)] = runs.as_slice()
            && let [k] = part.chars().collect::<Vec<_>>().as_slice()
            && (current != Lang::Hangul
                || !latin.output(*k).is_ascii_uppercase()
                || korean.compose(part).text == "ㅉ")
        {
            return None;
        }
        // Letters alone that are a listed English word (QnA) are one word.
        if keys.iter().all(|&k| latin.output(k).is_ascii_alphabetic())
            && self.en_rank(&self.readings(token)).is_some()
        {
            return None;
        }
        // Whether the token is a number: digits elsewhere in it, or one part
        // that only a list marker follows (1., 1)).
        let shown: String = keys[..end]
            .iter()
            .map(|&k| match current {
                // Jamo on the screen, never digits (ㅂ is the 3 key on 390).
                Lang::Hangul if korean.is_jamo_key(k) => '가',
                Lang::Hangul => korean.symbol(k),
                _ => latin.output(k),
            })
            .collect();
        let numeric = |part: &str| {
            let digits_elsewhere =
                shown.chars().filter(char::is_ascii_digit).count() > part.chars().count();
            let marker = runs.len() == 1
                && keys[end..]
                    .iter()
                    .chain(keys[start + part.chars().count()..end].iter())
                    .all(|&k| matches!(latin.output(k), '.' | ')'));
            part.chars().count() > 1 || digits_elsewhere || marker
        };
        let mut langs: Vec<Lang> = runs
            .iter()
            .map(|(part, _)| {
                let single = part.chars().count() == 1
                    && (!ampersand || part.chars().all(|k| latin.output(k).is_ascii_uppercase()));
                // Digits typed in Hangul mode are digits, not letters: Shift+M
                // is 1 on 세벌식 390 (shown as typed), and the number row
                // types jamo (read as the digits). One such capital is a
                // digit only among numbers (1., 1), 4.0), not in K-팝.
                if current == Lang::Hangul && self.hangul_digits(part) && numeric(part) {
                    return Lang::Hangul;
                }
                if current == Lang::Hangul && self.hangul_number(part).is_some() {
                    return Lang::Latin;
                }
                // Judged like the word before a space (있어. as dlTDj.), but
                // capitals between hyphens are letters (BY-SA).
                let late = current == Lang::Hangul
                    && (runs.len() == 1 || !self.capitals(part))
                    && !self.acronym(part)
                    && self.late_shift(part);
                let english =
                    single || !late && (self.has_english_case(part) || self.latin_capital(part));
                if english && (current == Lang::Latin || self.can(current, Lang::Latin)) {
                    Lang::Latin
                } else if english {
                    current
                } else {
                    self.judge_word(part, current).map_or(current, |j| j.lang)
                }
            })
            .collect();
        if langs.contains(&Lang::Kana) {
            return None;
        }
        // Inside a token the parts are context for each other: from Latin
        // mode, the rarest English that is a listed Korean word is Korean
        // (ss26dla → ㄴㄴ26임), unless it has a capital Korean has no use for
        // (VH1).
        if current == Lang::Latin && self.can(Lang::Latin, Lang::Hangul) {
            for (lang, (part, _)) in langs.iter_mut().zip(&runs) {
                let r = self.readings(part);
                if *lang == Lang::Latin
                    && !self.latin_capital(part)
                    && self.en_rank(&r).is_some_and(|rank| rank > EN_RAREST_RANK)
                    && ko_clean(&r.ko)
                    && self
                        .ko_rank(&r.ko.text)
                        .is_some_and(|rank| rank <= ALT_KO_RANK)
                {
                    *lang = Lang::Hangul;
                }
            }
        }
        let any_korean = langs.contains(&Lang::Hangul);
        if any_korean {
            for (lang, (part, _)) in langs.iter_mut().zip(&runs) {
                if *lang == Lang::Latin && part.chars().count() > 1 && self.jamo_chat(part) {
                    *lang = Lang::Hangul;
                }
            }
        }
        let typed = |k: char| match current {
            Lang::Hangul => korean.symbol(k),
            _ => latin.output(k),
        };
        // The last part may end in a particle, as a word does
        // (fcitx5-hangul에서, not fcitx5-ㅗ무혀ㅣ에서).
        let last_split = (runs.len() >= 2 && langs.last() == Some(&Lang::Hangul))
            .then(|| self.particle_split(&runs.last()?.0))
            .flatten()
            .filter(|j| j.lang == Lang::Hangul);
        let mut text = String::new();
        for (i, ((part, before), &lang)) in runs.iter().zip(&langs).enumerate() {
            // Marks next to letters were typed with the letters in mind, as
            // the Latin layout has them (K-팝 on 세벌식 최종, where the hyphen
            // key types `)`; ---> on Dvorak with us for Hangul), not between
            // Korean parts (가)와).
            let previous = if i > 0 {
                Some(langs[i - 1])
            } else {
                before_word
            };
            let by_latin = current == Lang::Hangul && previous.unwrap_or(lang) == Lang::Latin;
            text.extend(before.chars().map(|k| {
                if by_latin && !korean.is_jamo_key(k) {
                    latin.output(k)
                } else {
                    typed(k)
                }
            }));
            match &last_split {
                Some(j) if i + 1 == runs.len() => text.push_str(&j.text),
                _ => text.push_str(&self.reading(part, lang)),
            }
        }
        let after_latin = current == Lang::Hangul && langs.last() == Some(&Lang::Latin);
        text.extend(between.chars().map(|k| {
            if after_latin && !korean.is_jamo_key(k) {
                latin.output(k)
            } else {
                typed(k)
            }
        }));
        // Typing goes on in Korean when the token has Korean in it (ㄴㄴS26U
        // then 임), else in the last part's language.
        let capitals = runs
            .iter()
            .all(|(part, _)| latin.text(part).chars().all(|c| c.is_ascii_uppercase()));
        let then = if any_korean || current == Lang::Hangul && capitals {
            Lang::Hangul
        } else {
            *langs.last()?
        };
        Some((text, then, any_korean))
    }

    /// True when keys typed in Hangul mode are English words joined by
    /// hyphens (en-extra) and the Hangul reading is not Korean.
    pub fn hyphenated_english(&self, token: &str) -> bool {
        let hyphen = |k: char| self.layouts.korean.symbol(k) == '-';
        if !token.chars().any(hyphen) || !self.can(Lang::Hangul, Lang::Latin) {
            return false;
        }
        let parts: Vec<&str> = token.split(hyphen).collect();
        if parts.len() < 2 || parts.iter().any(|p| p.is_empty()) {
            return false;
        }
        // In romaji `-` is the long vowel mark (ko-hi-wo, こーひーを).
        if self.can(Lang::Hangul, Lang::Kana) {
            let r = self.kana(token);
            if r.is_clean() && r.complete().is_some() {
                return false;
            }
        }
        let english = parts.iter().all(|p| {
            let r = self.readings(p);
            !r.latin_broken
                && (self.en_rank(&r).is_some() || self.en_score(&r, true) > EN_PLAUSIBLE_UNKNOWN)
        });
        let korean = parts.iter().all(|p| {
            let ko = self.layouts.korean.compose(p);
            ko_clean(&ko) && self.ko_rank(&ko.text).is_some()
        });
        english && !korean
    }

    fn token_phrases(&self) -> impl Iterator<Item = (&'static str, String)> + '_ {
        let has = self.langs.has(Lang::Hangul);
        crate::lexicon::ko_phrases()
            .iter()
            .filter(move |p| {
                has && p
                    .chars()
                    .any(|c| !c.is_alphabetic() && !hangul::is_hangul(c))
            })
            .filter_map(|&p| Some((p, self.token_keys(p)?)))
    }

    /// The keys for a phrase with digits or punctuation: those come from the
    /// Latin layout, which types them in either mode.
    fn token_keys(&self, text: &str) -> Option<String> {
        let mut keys = String::new();
        for c in text.chars() {
            let one = c.to_string();
            if hangul::is_hangul(c) {
                keys.push_str(&self.layouts.korean.decompose(&one));
            } else if c.is_ascii_graphic() {
                keys.push_str(&self.layouts.latin.keys_for(&one));
            } else {
                return None;
            }
        }
        Some(keys)
    }

    /// The physical keys that type `text`, Hangul through the Korean layout
    /// and the rest through the Latin one.
    fn phrase_keys(&self, text: &str) -> Option<String> {
        let mut keys = String::new();
        for c in text.chars() {
            let one = c.to_string();
            if hangul::is_hangul(c) {
                keys.push_str(&self.layouts.korean.decompose(&one));
            } else if c.is_ascii_alphabetic() {
                keys.push_str(&self.layouts.latin.keys_for(&one));
            } else {
                // Digits and punctuation end a word, so the keys never match.
                return None;
            }
        }
        Some(keys)
    }

    /// Judges a finished word of physical keys. Returns `None` when the word
    /// should stay as typed.
    pub fn judge_word(&self, keys: &str, current: Lang) -> Option<Judgement> {
        if current == Lang::Hangul
            && let Some(j) = self.hangul_number(keys)
        {
            return Some(j);
        }
        // A number typed on keys with letters in Latin mode, then a unit or
        // one capital (1km as Mkm on 세벌식 390), before acronyms take the
        // capitals.
        let number_keys = keys
            .chars()
            .take_while(|&k| {
                !self.layouts.korean.is_jamo_key(k)
                    && self.layouts.korean.symbol(k).is_ascii_digit()
            })
            .count();
        if current == Lang::Hangul && number_keys > 0 {
            if let Some(text) = self.unit_after_number(keys) {
                return Some(Judgement {
                    text,
                    lang: Lang::Hangul,
                });
            }
            // A Korean word after it was meant as shown (26만 as KUifs on
            // 세벌식 최종), not an acronym, unless the letters are English
            // (Our, with O as 9 on 세벌식 390).
            let word = self.layouts.korean.compose(&keys[number_keys..]);
            if ko_clean(&word)
                && self
                    .en_rank(&self.readings(keys))
                    .is_none_or(|rank| rank >= EN_RARE_RANK)
                && word.syllables > 0
                && (self.ko_rank(&word.text).is_some()
                    || self.ko_particle_rank(&word.text).is_some())
            {
                return None;
            }
        }
        if keys.chars().count() < 2 {
            // One capital on a key Shift doesn't change is a letter (U, G):
            // nobody holds Shift for ㅕ. So is one whose Hangul is a final
            // with no vowel (D as ㄺ on 세벌식 390): no Korean typing.
            // Typing stays in Hangul.
            return (current == Lang::Hangul
                && self.can(Lang::Hangul, Lang::Latin)
                && self.capital_key(keys))
            .then(|| Judgement {
                text: self.layouts.latin.text(keys),
                lang: Lang::Hangul,
            });
        }
        if current == Lang::Latin {
            return self
                .leaves_latin(keys)
                .filter(|j| !self.english_typo(keys, j));
        }
        let has = |l| self.can(current, l);
        match current {
            Lang::Latin => None,
            Lang::Hangul => {
                let r = self.readings(keys);
                // An acronym in capitals: the letters, with typing still in
                // Hangul, since Korean mostly follows (KTX 탔음).
                if has(Lang::Latin) && self.capitals(keys) {
                    let english = self.acronym(keys)
                        || self.doubled_letters(keys)
                        || !self.jamo_chat(keys) && self.hangul_to_latin(keys).is_some();
                    return english.then(|| Judgement {
                        text: r.latin.clone(),
                        lang: Lang::Hangul,
                    });
                }
                if let Some(j) = self.korean_then_acronym(keys) {
                    return Some(j);
                }
                if let Some(j) = self.hangul_number_then_word(keys) {
                    return Some(j);
                }
                // Out-of-order jamo that the engine corrected (kgsrnr shows
                // 한국), unless the letters are English (hard, 목이).
                if self.en_rank(&r).is_none()
                    && !self.has_english_case(keys)
                    && let Some(rank) = self.korean_out_of_order(keys, &r)
                    && !(has(Lang::Kana)
                        && self
                            .ja_rank(keys, &self.reading(keys, Lang::Kana))
                            .is_some_and(|ja| ja < rank))
                {
                    return None;
                }
                if has(Lang::Latin)
                    && let Some(j) = self.hangul_letters_digits(keys)
                {
                    return Some(j);
                }
                if has(Lang::Latin) && self.shifted_english(keys) {
                    return self.hangul_to_latin(keys);
                }
                if ko_clean(&r.ko)
                    && self.ko_rank(&r.ko.text).is_none()
                    && self.ko_word_with_particle(&r.ko.text)
                    && !self.has_english_case(keys)
                {
                    return None;
                }
                if let Some(ko_rank) = ko_clean(&r.ko).then(|| self.ko_rank(&r.ko.text)).flatten()
                    && !self.english_over(&r, ko_rank)
                {
                    return None;
                }
                let rare_english = self.en_rank(&r).is_some_and(|rank| rank > EN_RARE_RANK);
                // One real syllable (덤, not in the list alone) only gives way
                // to a Japanese dictionary word, not to kana that merely parses
                // (えじゃ).
                let syllables = ko_clean(&r.ko)
                    && r.ko.syllables == 1
                    && self.lex.ko_known_syllables(&r.ko.text);
                if has(Lang::Kana)
                    && !self.ko_plausible(&r)
                    && !(rare_english && ko_clean(&r.ko) && self.korean_shift(keys))
                    && let Some(j) = self.to_kana(keys)
                    && !(syllables
                        && self
                            .ja_rank(keys, &self.reading(keys, Lang::Kana))
                            .is_none())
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
                if has(Lang::Latin) && !self.chat_then_korean(keys, &r) {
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
            // Jamo slang that needs Shift (ㄲㄲ) reads as capitals in Latin mode.
            Lang::Latin
                if self.can(Lang::Latin, Lang::Hangul) && self.jamo_chat_from_latin(keys) =>
            {
                to(r.ko.text.clone(), Lang::Hangul)
            }
            Lang::Latin if self.can(Lang::Latin, Lang::Hangul) && !self.has_english_case(keys) => {
                if !ko_clean(&r.ko) {
                    return None;
                }
                let known = match self.ko_rank(&r.ko.text) {
                    // A rare syllable alone (옥, 크) needs the words around it.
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
            Lang::Hangul | Lang::Kana if self.can(current, Lang::Latin) => {
                let common = self.en_rank(&r).is_some_and(|rank| rank < ALT_EN_RANK);
                // Three or more different jamo may be letters too (ㅁㄴㅇㄹ
                // hello is asdf hello); English after them decides.
                let mash =
                    current == Lang::Hangul && (self.mashed_jamo(keys) || self.jamo_marks(keys));
                (common || mash || current == Lang::Hangul && self.rare_syllable(keys, &r))
                    .then(|| to(r.latin.clone(), Lang::Latin))?
            }
            _ => None,
        }
    }

    /// The Korean word that keys typed in Latin mode spell when they were
    /// left as typed only because they may be an English typo (anf, 물).
    /// Korean after them says they were that word.
    pub fn korean_or_typo(&self, keys: &str) -> Option<Judgement> {
        if !self.can(Lang::Latin, Lang::Hangul) {
            return None;
        }
        self.latin_to_hangul(keys)
            .filter(|j| self.english_typo(keys, j))
    }

    /// The Korean reading of an English word between held words, when it is
    /// a Korean word and the English is not common (vhs, 폰), so the word
    /// flips with them.
    pub fn bridge_reading(&self, keys: &str) -> Option<String> {
        if !self.can(Lang::Latin, Lang::Hangul) || self.has_english_case(keys) {
            return None;
        }
        let r = self.readings(keys);
        let common = self.en_rank(&r).is_some_and(|rank| rank < ALT_EN_RANK);
        (!common && ko_clean(&r.ko) && self.ko_rank(&r.ko.text).is_some())
            .then(|| r.ko.text.clone())
    }

    /// True when the keys read as one rare Hangul syllable that letters
    /// explain better, like `zm` (크).
    pub fn rare_reading(&self, keys: &str) -> bool {
        self.rare_syllable(keys, &self.readings(keys))
    }

    /// True for a short key sequence whose Hangul reading is one rare
    /// syllable, like `zm` (크): more likely letters, such as an abbreviation.
    /// Words that are common on the web (앱) don't count as rare, even though
    /// they rank below every subtitle word.
    fn rare_syllable(&self, keys: &str, r: &Readings) -> bool {
        keys.len() <= 3
            && !r.latin_broken
            && r.ko.syllables == 1
            && ko_clean(&r.ko)
            && !self.korean_shift(keys)
            && self
                .lex
                .ko_rank(&r.ko.text)
                .is_none_or(|rank| rank > KO_RARE_RANK && !self.lex.ko_web_common(rank))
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

    /// True while more keys could make these a word of `lang`: some word
    /// there starts with them.
    pub fn starts_word(&self, keys: &str, lang: Lang) -> bool {
        if !self.langs.has(lang) {
            return false;
        }
        match lang {
            Lang::Latin => {
                let letters = self.layouts.latin.text(keys).to_lowercase();
                self.lex.en_prefix_count(&letters, 1) > 0
            }
            Lang::Hangul => self.lex.ko_keys_alive_common(self.layouts.korean, keys),
            Lang::Kana => {
                // Letters still on their way to kana (th, ky) go on too.
                let reading = self.kana(keys);
                let shifted = self.layouts.latin.text(keys);
                !shifted.chars().any(|c| c.is_ascii_uppercase())
                    && reading.invalid == 0
                    && (reading.kana.is_empty() || self.lex.ja_prefix_count(&reading.kana, 1) > 0)
            }
        }
    }

    /// True when the keys typed so far in `own` begin a word far more common
    /// than the one they spell in `target` (wor could become work but spells
    /// 잭; made could become まで but is an English word). Not available for
    /// Hangul, which has no prefix ranks.
    pub fn starts_more_common(&self, keys: &str, own: Lang, target: Lang) -> bool {
        let r = self.readings(keys);
        let start = match own {
            Lang::Latin if target == Lang::Kana => {
                return self.english_over_romaji(keys, &self.kana(keys));
            }
            Lang::Latin if !r.latin_broken => self.lex.en_prefix_best_rank(&r.lower),
            Lang::Kana => Some(self.kana(keys))
                .filter(|reading| reading.invalid == 0)
                .and_then(|reading| self.ja_start_rank(&reading)),
            _ => None,
        };
        start
            .zip(self.word_rank(keys, target))
            .is_some_and(|(start, rank)| start.saturating_mul(OVER_START) < rank)
    }

    /// The rank of the word the keys read as in `lang` (not for kana).
    pub fn word_rank(&self, keys: &str, lang: Lang) -> Option<u32> {
        if !self.langs.has(lang) {
            return None;
        }
        let r = self.readings(keys);
        match lang {
            Lang::Latin => self.en_rank(&r),
            Lang::Hangul => self.ko_rank(&r.ko.text).filter(|_| ko_clean(&r.ko)),
            Lang::Kana => None,
        }
    }

    /// True when the keys, typed in `lang`, are a common word there: the text
    /// around it is no reason to read it as English (눈 on a page about sns).
    /// Never for Latin mode.
    pub fn common_own_word(&self, keys: &str, lang: Lang) -> bool {
        let common = |rank: u32| rank <= COMMON_OWN_RANK;
        match lang {
            Lang::Latin => false,
            Lang::Hangul => {
                let ko = self.layouts.korean.compose(keys);
                ko_clean(&ko)
                    && (self.ko_word_rank(&ko.text))
                        .is_some_and(|rank| common(rank) || self.lex.ko_web_common(rank))
            }
            Lang::Kana => (self.kana(keys).complete())
                .and_then(|kana| self.ja_rank(keys, &kana))
                .is_some_and(common),
        }
    }

    /// True for a common Korean word with a casual ending that its form
    /// doesn't take (눈나, not sns나), or a particle with one (은가).
    fn casual_korean(&self, text: &str) -> bool {
        text.char_indices().skip(1).any(|(i, _)| {
            let (stem, tail) = text.split_at(i);
            let casual = CASUAL_ENDINGS.contains(&tail);
            (casual || tail == "가" && PARTICLES.contains(&stem))
                && (self.ko_word_rank(stem)).is_some_and(|rank| rank <= COMMON_OWN_RANK)
        })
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
                        .is_some_and(|k| k.chars().count() >= 2 && self.ja_rank(keys, &k).is_some())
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
            Lang::Kana => self.is_word(keys, lang),
        };
        known && self.alternative(keys, lang).is_none()
    }

    /// The kana a romaji input method would show for these keys.
    fn kana(&self, keys: &str) -> romaji::Reading {
        romaji::reading(&self.layouts.romaji(keys))
    }

    /// True when a key was shifted to type a different Korean letter, like ㄸ.
    pub fn korean_shift(&self, keys: &str) -> bool {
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
            if self.lex.en_main_rank(&joined).is_some() {
                return None;
            }
            // A known word, or one that reads as Japanese without the marks.
            let bare: String = keys
                .chars()
                .filter(|&k| self.layouts.latin.output(k) != '-')
                .collect();
            let japanese = self.ja_rank(keys, &kana).is_some()
                || bare.chars().count() >= 4 && self.to_kana(&bare).is_some();
            return japanese.then_some(Judgement {
                text: self.layouts.romaji(keys),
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
                // Common English only gives way to a more common Japanese
                // word, or to kana one character short of one (rerun, not
                // れるん).
                let listed = self.lex.en_main_rank(&r.lower).is_some();
                rank > EN_RARE_RANK
                    && match self.ja_rank(keys, &kana) {
                        Some(j) => j < JA_COMMON_RANK || seg > JA_STRONG && (!listed || j < rank),
                        None => {
                            rank > EN_RAREST_RANK
                                && seg > JA_STRONG
                                && (!listed || self.lex.ja_one_longer_rank(&kana).is_some())
                        }
                    }
            }
            // Two kana is too little to tell an unknown word (niri → にり) apart.
            None => {
                let rank = self.ja_rank(keys, &kana);
                let known = rank.is_some();
                let uncounted = rank.is_some_and(|rank| self.lex.ja_uncounted(rank));
                // A typo of a common English word that is no Japanese word
                // people use much (aagin, intto, siite) is still English.
                let english_typo = (uncounted || !known)
                    && self.lex.ja_segment_score(&kana) <= JA_STRONG
                    && keys.len() >= 4
                    && !r.latin_broken
                    && self
                        .near_english(keys)
                        .is_some_and(|rank| rank <= TYPO_EN_RANK);
                let long = kana.chars().count() >= 3;
                // The parts of a word of ja-more.txt need no look (あざける).
                long && uncounted && !english_typo
                    || (long || known)
                        && !english_typo
                        && self.ja_likely(&kana, self.en_score(&r, true))
            }
        };
        japanese.then(|| Judgement {
            text: self.layouts.romaji(keys),
            lang: Lang::Kana,
        })
    }

    /// A common Japanese word whose letters are only rare English.
    fn common_kana(&self, keys: &str, r: &Readings) -> Option<Judgement> {
        // Shift makes a romaji engine keep Latin letters, and a Space after
        // them stays in its preedit, so the word would be lost (AI).
        if r.latin.chars().any(|c| c.is_ascii_uppercase()) {
            return None;
        }
        let reading = self.kana(keys);
        let kana = reading.complete().filter(|_| reading.is_clean())?;
        let ja = self
            .ja_rank(keys, &kana)
            .filter(|_| kana.chars().count() >= 2)?;
        let en = self.en_rank(r).unwrap_or(u32::MAX);
        // A single final n reads as English more often (bun, inn).
        let english_end = r.lower.ends_with('n') && !r.lower.ends_with("nn");
        (ja < JA_OVER_EN_RANK && en / ja >= JA_OVER_EN_RATIO && !english_end).then(|| Judgement {
            text: self.layouts.romaji(keys),
            lang: Lang::Kana,
        })
    }

    /// English or Korean typed while a romaji input method was active.
    /// True when the romaji starts with a dictionary word that holds all
    /// its rare spellings, and plain romaji follows (めでぃあは,
    /// せきゅりてぃを): a loanword with a particle or more after it.
    fn loanword_start(&self, keys: &str, reading: &romaji::Reading) -> bool {
        if reading.rare == 0 || reading.complete().is_none() || !keys.is_ascii() {
            return false;
        }
        (3..keys.len()).rev().any(|i| {
            let head = self.kana(&keys[..i]);
            head.rare == reading.rare
                && head.pending.is_empty()
                && head.invalid == 0
                && head.kana.chars().count() >= 3
                && self.ja_rank(&keys[..i], &head.kana).is_some()
        })
    }

    fn kana_to_other(&self, keys: &str) -> Option<Judgement> {
        let has = |l| self.can(Lang::Kana, l);
        let r = self.readings(keys);
        // Laughter in Japanese chat (ww, wwww), like ㅋㅋ.
        if r.lower.len() >= 2 && r.lower.chars().all(|c| c == 'w') {
            return None;
        }
        let latin = || {
            has(Lang::Latin).then(|| Judgement {
                text: r.latin.clone(),
                lang: Lang::Latin,
            })
        };
        if self.has_english_case(keys) {
            // Japanese with an English word in it (sekainoKitchen): the
            // engine keeps both, so leave it to the engine.
            let head: String = keys
                .chars()
                .take_while(|&k| !self.layouts.latin.output(k).is_ascii_uppercase())
                .collect();
            let japanese = self.kana(&head);
            if japanese.is_clean() && japanese.complete().is_some_and(|k| k.chars().count() >= 2) {
                return None;
            }
            return latin();
        }
        // A trailing `-` is the long vowel mark here, not punctuation (なー).
        let en_rank = if r.latin.ends_with('-') {
            None
        } else {
            self.en_rank(&r)
        };
        let reading = self.kana(keys);
        // A single kana after Japanese is a particle or a word in its own
        // right (彼 と).
        if self.after_japanese && reading.complete().is_some_and(|k| k.chars().count() == 1) {
            return None;
        }
        let ja_rank = reading
            .complete()
            .filter(|k| k.chars().count() >= 2)
            .and_then(|k| self.ja_rank(keys, &k));
        // A word with a particle (あめが) is as Japanese as the word: on the
        // Romaja keyboard its Korean reading (아메가) is clean Hangul too.
        let ja_with_particle = ja_rank.or_else(|| {
            let kana = reading.complete()?;
            JA_PARTICLES.iter().find_map(|p| {
                let stem = kana.strip_suffix(p)?;
                // Two kana are a stem only when common (あめ, not あど).
                let n = stem.chars().count();
                (n >= 2)
                    .then(|| self.ja_rank(keys, stem))
                    .flatten()
                    .filter(|&rank| n > 2 || rank <= JA_SHORT_STEM_RANK)
            })
        });
        // Kana that a listed word continues by one more is likely a form
        // the list splits differently (まって of まってい).
        let ja_with_particle = ja_with_particle.or_else(|| {
            let kana = reading.complete().filter(|k| k.chars().count() >= 3)?;
            self.lex.ja_one_longer_rank(&kana)
        });
        // Loanwords use rare spellings (ぱーてぃー, じぇっと) but are still
        // words, unless the letters are common English (the, not てぇ).
        let loanword = (ja_rank.is_some() || self.loanword_start(keys, &reading))
            && en_rank.is_none_or(|rank| rank >= KA_ENGLISH_RANK)
            && !odd_spelling(&r.lower);
        if reading.is_clean() || loanword {
            // Clean romaji stays, unless it is common English that reads as poor Japanese.
            let kana = reading.complete().unwrap_or_default();
            let seg = self.lex.ja_segment_score(&kana);
            // Common English that reads as poor Japanese, or as no Japanese
            // word at all (kitchen, not きっちぇん).
            let english = en_rank.is_some_and(|rank| rank <= KA_ENGLISH_RANK)
                && kana.chars().count() >= 2
                && (seg < JA_ENGLISH_OVERRIDE || ja_rank.is_none() && kana.chars().count() >= 3)
                // The same goes for loanword spellings missing from every list
                // (winona).
                || reading.rare > 0
                    && ja_with_particle.is_none()
                    && self.lex.en_main_rank(&r.lower).is_some();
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
                    if self.lex.ko_uncounted(ko_rank) {
                        return false;
                    }
                    ja_with_particle.is_none_or(|ja| ja > ko_rank.saturating_mul(KO_OVER_JA))
                        // Japanese only derived from a listed word gives
                        // way to a common Korean word (미안, not あね+と).
                        || ja_rank.is_none() && ko_rank <= KO_OVER_DERIVED_JA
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
                Some(ko) => en_rank
                    .is_none_or(|rank| rank > 2_000 && ko < rank.saturating_mul(KO_OVER_ENGLISH)),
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

    /// The word of another language that keys typed in Latin mode spell.
    fn leaves_latin(&self, keys: &str) -> Option<Judgement> {
        let has = |l| self.can(Lang::Latin, l);
        if has(Lang::Hangul)
            && let Some(text) = self.hangul_number_word(&keys.chars().collect::<Vec<_>>())
        {
            return Some(Judgement {
                text,
                lang: Lang::Hangul,
            });
        }
        // A mark that leads letters (:q, :wq with : on a letter key
        // on Dvorak) makes a command, not jamo chat; syllables may
        // still be meant (봐 as ;/f on 세벌식 390).
        if has(Lang::Hangul)
            && let Some(j) = self.latin_to_hangul(keys)
            && !(self
                .layouts
                .latin
                .text(keys)
                .starts_with(|c: char| c.is_ascii_punctuation())
                && !j.text.chars().any(hangul::is_syllable))
        {
            return Some(j);
        }
        if has(Lang::Kana) {
            let kana = self.to_kana(keys)?;
            // Marks that lead a word make no long vowels alone (--->
            // on 세벌식 순아래, where - is a jamo key).
            if self
                .layouts
                .latin
                .text(keys)
                .starts_with(|c: char| c.is_ascii_punctuation())
                && kana.text.chars().all(|c| c == 'ー' || c.is_ascii())
            {
                return None;
            }
            // One real syllable (덤) beats kana that is no word (えじゃ).
            let r = self.readings(keys);
            let syllable = has(Lang::Hangul)
                && ko_clean(&r.ko)
                && r.ko.syllables == 1
                && self.lex.ko_known_syllables(&r.ko.text)
                && self
                    .ja_rank(keys, &self.reading(keys, Lang::Kana))
                    .is_none();
            return Some(if syllable {
                Judgement {
                    text: r.ko.text.clone(),
                    lang: Lang::Hangul,
                }
            } else {
                kana
            });
        }
        None
    }

    /// True when keys typed in Latin mode are likelier a typo of a common
    /// English word than the word `to` they spell (anf is and, not 물).
    /// Text in the other language around them says they are that word.
    fn english_typo(&self, keys: &str, to: &Judgement) -> bool {
        let latin = self.layouts.latin;
        if self.after_korean
            || self.after_japanese
            || !keys.chars().all(|k| latin.output(k).is_ascii_lowercase())
        {
            return false;
        }
        let (rank, ratio) = match to.lang {
            // The web list comes after the others however common its words are.
            Lang::Hangul => (
                self.ko_rank(&to.text).map(|rank| {
                    if self.lex.ko_web_common(rank) {
                        KO_COMMON_RANK
                    } else {
                        rank
                    }
                }),
                TYPO_OVER_KOREAN,
            ),
            Lang::Kana => (
                self.ja_rank(keys, &self.reading(keys, Lang::Kana)),
                TYPO_OVER_JAPANESE,
            ),
            Lang::Latin => return false,
        };
        // A typo rarely spells a longer word that a list has, and chat
        // people send (ㅋㅋ, ㅇㅋ) is typed far more than its letters.
        let repeated =
            to.text.chars().all(hangul::is_jamo) && to.text.chars().all(|c| to.text.starts_with(c));
        if rank.is_some() && keys.chars().count() >= TYPO_LISTED_KEYS
            || to.lang == Lang::Hangul && (repeated || self.known_chat(keys))
        {
            return false;
        }
        let ratio = if self.after_english {
            TYPO_IN_ENGLISH
        } else {
            ratio
        };
        let rank = rank.unwrap_or(UNLISTED_RANK);
        self.near_english(keys)
            .is_some_and(|en| en.saturating_mul(ratio) <= rank)
    }

    fn latin_to_hangul(&self, keys: &str) -> Option<Judgement> {
        let r = self.readings(keys);
        if self.has_english_case(keys) {
            // A whole English word with a capital (Mark, York) is no stem
            // with a Korean ending.
            return self
                .en_rank(&r)
                .is_none()
                .then(|| self.split_particle(keys))
                .flatten();
        }
        let ko = &r.ko;
        let to_hangul = || {
            Some(Judgement {
                text: ko.text.clone(),
                lang: Lang::Hangul,
            })
        };
        // A word nobody counted in text is no more likely than a typo of a
        // common English word (dotn, not 애수).
        let typo = || {
            (self.lex.ko_rank(&ko.text)).is_some_and(|rank| self.lex.ko_uncounted(rank))
                && self
                    .near_english(keys)
                    .is_some_and(|rank| rank <= TYPO_EN_RANK)
        };
        let ko_rank = if ko_clean(ko) {
            self.ko_rank(&ko.text).filter(|_| !typo())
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
            // From Latin mode a stretch takes two jamo and letters unlike
            // English (enn is えん, not 두ㅜ).
            if let Some(text) = self.stretched_korean(keys)
                && text
                    .chars()
                    .rev()
                    .take_while(|&c| hangul::is_jamo(c))
                    .count()
                    >= 2
                && self.en_score(&r, true) < EN_IMPLAUSIBLE
            {
                return Some(Judgement {
                    text,
                    lang: Lang::Hangul,
                });
            }
            if self.jamo_chat_from_latin(keys) {
                return to_hangul();
            }
            return self.typo_to_hangul(keys, &r).then(|| Judgement {
                text: self
                    .reordered(keys, ko)
                    .map_or_else(|| ko.text.clone(), |(text, _)| text),
                lang: Lang::Hangul,
            });
        }
        if let Some(rank) = ko_rank {
            // A rare one-syllable reading such as 크 (zm) isn't enough evidence
            // on its own. One that is common in chat (뭐, 헐) is, except in an
            // English sentence.
            return (ko.syllables > 1
                || rank <= KO_RARE_RANK
                || !self.after_english && self.lex.ko_web_common(rank))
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
        self.typo_to_hangul(keys, &r).then(to_hangul).flatten()
    }

    /// `typo_of` for letters typed in Latin mode that become Hangul: after
    /// the digits or punctuation that may lead it (3시에 on 세벌식), every
    /// key must type a jamo, or the Hangul shown would hold punctuation
    /// (Workman's i is `;` in Hangul mode, so "ayiw is no typo of 모ㄱ).
    fn typo_to_hangul(&self, keys: &str, r: &Readings) -> bool {
        let korean = self.layouts.korean;
        keys.chars()
            .skip_while(|&k| !korean.is_jamo_key(k))
            .all(|k| korean.is_jamo_key(k))
            && self.typo_of(keys, r, Lang::Hangul)
    }

    /// Chat jamo before a Korean word (ㄹㅇ임, ㅁㅊ놈), typed in Hangul mode.
    fn chat_then_korean(&self, keys: &str, r: &Readings) -> bool {
        let ko = &r.ko;
        let lead = ko
            .text
            .chars()
            .take_while(|&c| hangul::is_consonant(c))
            .count();
        let rest: String = ko.text.chars().skip(lead).collect();
        lead >= 2
            && !rest.is_empty()
            && rest.chars().all(hangul::is_syllable)
            && keys.is_ascii()
            && self.jamo_chat_typed(&keys[..lead.min(keys.len())])
            && !self.latin_capital(keys)
            && self.en_rank(r).is_none()
            // Three capitals that are a listed word are an acronym (QQQ는).
            && !(lead >= 3
                && r.latin.len() == keys.len()
                && r.latin[..lead].chars().all(|c| c.is_ascii_uppercase())
                && self.lex.en_rank(&r.lower[..lead]).is_some())
            && (self.ko_rank(&rest).is_some() || PARTICLES.contains(&rest.as_str()))
            // Finals standing alone before a particle alone were letters
            // when they spell English (sns에 as ㄴㅅㄴ에 on 세벌식 390); one
            // alone is often a typo.
            && !(PARTICLES.contains(&rest.as_str())
                && self.layouts.korean.stray_finals(&keys[..lead.min(keys.len())]) >= 2
                && self
                    .lex
                    .en_main_rank(&self.readings(&keys[..lead.min(keys.len())]).lower)
                    .is_some())
    }

    /// Two chat jamo and one more consonant, which may start a Korean word
    /// (ㅁㅊㄷ on the way to ㅁㅊ다, though the letters spell ace).
    fn chat_then_consonant(&self, keys: &str, r: &Readings) -> bool {
        keys.len() == 3
            && r.ko.text.chars().count() == 3
            && r.ko.text.chars().all(hangul::is_consonant)
            && self.jamo_chat(&keys[..2])
            && !self.latin_capital(keys)
    }

    /// A very common English word beats a rare Korean one typed with the same
    /// keys (for, not 랙), and a common one beats a word that web text uses
    /// only now and then (flavor, not 림팩). Nobody types English with
    /// punctuation or a capital in the middle (콘 is `;do` on Dvorak, 얘 is dO).
    fn english_over(&self, r: &Readings, ko_rank: u32) -> bool {
        let word = r.latin.trim_end_matches([',', '.']);
        let small = |c: char| c.is_ascii_lowercase();
        if !word.chars().all(|c| c.is_ascii_alphabetic())
            || word.contains(small) && word.chars().skip(1).any(|c| !small(c))
        {
            return false;
        }
        self.en_rank(r).is_some_and(|e| {
            e < EN_COMMON_RANK && ko_rank > KO_RARE_RANK
                || e < EN_OVER_SCARCE_RANK && self.lex.ko_scarce(ko_rank)
        })
    }

    /// Shift on a key it doesn't change in Hangul (A for ㅁ), with no late
    /// release to explain it, was typed for a capital: keys that are a
    /// listed English word are English though the Hangul is a word too
    /// (Alt, not 밋).
    fn shifted_english(&self, keys: &str) -> bool {
        if keys.chars().count() < 2 || !self.stray_capital(keys) {
            return false;
        }
        let r = self.readings(keys);
        self.en_rank(&r).is_some() && !self.typo_of(keys, &r, Lang::Hangul)
    }

    fn hangul_to_latin(&self, keys: &str) -> Option<Judgement> {
        let r = self.readings(keys);
        let ko = &r.ko;
        // Capitals on keys Shift doesn't change in Hangul (AF, not ㅁㄹ) are
        // English, even when the jamo read as slang; ㄲㄲ needs Shift.
        let slang = self.jamo_chat(keys) || self.stretched_korean(keys).is_some();
        // An acronym and a Korean word typed with keys that type no
        // letters in Latin mode (PC방 as PC;fa on 세벌식 390).
        if r.latin_broken
            && !slang
            && self.acronym_stem(keys).is_some()
            && let Some(split) = self.split_particle(keys)
        {
            return Some(split);
        }
        if slang || r.latin_broken {
            return None;
        }
        if self.shifted_english(keys) {
            return Some(Judgement {
                text: r.latin.clone(),
                lang: Lang::Latin,
            });
        }
        if let Some(ko_rank) = ko_clean(ko).then(|| self.ko_rank(&ko.text)).flatten()
            && !self.english_over(&r, ko_rank)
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
            if (self.after_korean || !ko_clean(ko)) && self.hangul_slip(keys, &r, Some(en_rank)) {
                return None;
            }
            if en_rank < EN_OVER_SCARCE_RANK
                && self
                    .ko_rank(&ko.text)
                    .is_some_and(|k| self.lex.ko_scarce(k))
            {
                return to_latin();
            }
            // Shift for a Korean double consonant (ㄸ in 뜸) beats a rare
            // English word that happens to share the keys (Ema), while some
            // Korean word starts that way (none with 쌔애, so Todo).
            if en_rank > EN_RARE_RANK
                && ko_clean(ko)
                && self.korean_shift(keys)
                && self.ko_keys_alive(keys)
            {
                return None;
            }
            if !ko_plausible || (en_rank < 5_000 && ko_score < -1.8) {
                return to_latin();
            }
            return None;
        }
        if ko_clean(ko) && self.casual_korean(&ko.text) {
            return None;
        }
        if let Some(split) = self.split_particle(keys) {
            return Some(split);
        }
        if !ko_clean(ko)
            && !self.hangul_slip(keys, &r, None)
            && (self.typo_of(keys, &r, Lang::Latin)
                || self.en_score(&r, true) > EN_PLAUSIBLE_UNKNOWN
                    && !self.korean_typo(ko)
                    && !self.typo_of(keys, &r, Lang::Hangul))
        {
            return to_latin();
        }
        // Shift on a key it doesn't change (F for ㄹ, K for ㅏ), with no
        // late release of Shift to explain it, was typed for a letter when
        // the Hangul is no plausible Korean (Fkeys as 라됸, myKey): nobody
        // holds Shift for ㄹ.
        if ko_clean(ko)
            && !ko_plausible
            && keys.chars().count() >= 3
            && self.stray_capital(keys)
            && !self.typo_of(keys, &r, Lang::Hangul)
        {
            return to_latin();
        }
        None
    }

    /// True for Korean with one stray jamo among known syllables, which a
    /// typo leaves (않아 typed as 암ㅎ아), so letters that are no English
    /// word are no reason to switch.
    fn korean_typo(&self, ko: &hangul::Composition) -> bool {
        let syllables: String = ko
            .text
            .chars()
            .filter(|&c| hangul::is_syllable(c))
            .collect();
        ko.syllables >= 2
            && ko.lone_consonants + ko.lone_vowels == 1
            && self.lex.ko_known_syllables(&syllables)
            && self.lex.ko_score(&syllables, true) > KO_PLAUSIBLE
    }

    /// The Hangul fcitx5-hangul shows when the jamo of one syllable were typed
    /// out of order (kgs is 한). With more than one such syllable it wasn't a
    /// slip (hane is はね, not 모두).
    fn fix_jamo_order(&self, keys: &str, ko: &hangul::Composition) -> Option<hangul::Composition> {
        let korean = self.layouts.korean;
        if ko_clean(ko) {
            return None;
        }
        let ko = korean.compose_reordered(keys);
        let mut rest = keys;
        let mut wrong = 0;
        for c in ko.text.chars() {
            let right = korean.decompose(c.encode_utf8(&mut [0; 4]));
            let (typed, next) = rest.split_at_checked(right.len())?;
            wrong += usize::from(typed != right);
            rest = next;
        }
        (wrong == 1 && rest.is_empty()).then_some(ko)
    }

    /// The Korean word those keys show, with its rank.
    fn reordered(&self, keys: &str, ko: &hangul::Composition) -> Option<(String, u32)> {
        let ko = self.fix_jamo_order(keys, ko).filter(ko_clean)?;
        let rank = self.ko_rank(&ko.text)?;
        Some((ko.text, rank))
    }

    /// The rank of the `reordered` Korean word, unless an equally common
    /// English word is one typo away (dnoe is done, not 우대) or the Korean word
    /// is rare and the keys read as English plus a particle (ls를, not 니를).
    fn korean_out_of_order(&self, keys: &str, r: &Readings) -> Option<u32> {
        let (_, rank) = self.reordered(keys, &r.ko)?;
        ((rank <= KO_RARE_RANK || self.split_particle(keys).is_none())
            && (r.latin_broken || self.near_english(keys).is_none_or(|en| en > rank)))
        .then_some(rank)
    }

    /// The Hangul to show when all of the keys convert to Hangul.
    pub fn displayed_hangul(&self, keys: &str) -> String {
        let ko = self.layouts.korean.compose(keys);
        self.reordered(keys, &ko).map_or(ko.text, |(text, _)| text)
    }

    /// True when the keys read as a Korean word with one typo in it, and
    /// as no English word with one that is as common.
    pub fn looks_like_korean_typo(&self, keys: &str) -> bool {
        let r = self.readings(keys);
        if self.korean_out_of_order(keys, &r).is_some() {
            return true;
        }
        let korean = self.near_korean(keys);
        self.korean_typo(&r.ko)
            || korean.is_some_and(|ko| {
                r.latin_broken || self.near_english(keys).is_none_or(|en| ko <= en)
            })
    }

    /// True for keys typed in Hangul mode that are a Korean word with one
    /// typo in it rather than English: `english` is the rank of the English
    /// they spell, if any. Letters that spell nothing are a slip of the mode
    /// they were typed in unless a word as common is one typo away in
    /// English too. English that people write (cpu, fps, sdk) never is one,
    /// however common the Korean word next to it: only the rarest list's is,
    /// after a Korean word.
    fn hangul_slip(&self, keys: &str, r: &Readings, english: Option<u32>) -> bool {
        if english.is_some()
            && (self.lex.en_main_rank(&r.lower).is_some()
                || self.lex.en_tech(&r.lower)
                || self.user_word(&r.lower, Lang::Latin))
        {
            return false;
        }
        self.slip_over(keys, r, english, 0, SLIP_RATIO)
    }

    /// `hangul_slip`, over English rarer than `min` whose rank is `ratio`
    /// times the Korean word's.
    fn slip_over(
        &self,
        keys: &str,
        r: &Readings,
        english: Option<u32>,
        min: u32,
        ratio: u32,
    ) -> bool {
        let (latin, korean) = (self.layouts.latin, self.layouts.korean);
        let short = keys.chars().count() < 4;
        if self.mid_english
            || english.is_some_and(|en| !self.after_korean || en <= min)
            || r.latin_broken
            || !keys
                .chars()
                .all(|k| latin.output(k).is_ascii_alphabetic() && korean.is_jamo_key(k))
            || self.stray_capital(keys)
            || self.capitals(keys)
            // A capital says the English was meant (kWh, EHR에, Edy).
            || (english.is_some() || short) && r.latin.bytes().any(|b| b.is_ascii_uppercase())
            // A few consonants alone are chat or letters, no broken word, and
            // so is a syllable the keys only imply (sq as 스ㅋ on Romaja).
            || short
                && (!r.ko.text.chars().any(|c| hangul::is_syllable(c) || hangul::is_vowel(c))
                    || korean.decompose(&r.ko.text) != keys)
        {
            return false;
        }
        // Two or three letters that spell nothing say no more than a slip.
        if self.after_korean && english.is_none() && short {
            return true;
        }
        let Some(ko) = self.near_korean(keys).filter(|&ko| ko <= TYPO_KO_RANK) else {
            return false;
        };
        if let Some(en) = english {
            return en / ratio > ko;
        }
        let en = self.near_english(keys);
        if self.after_korean {
            return en.is_none_or(|en| ko / TYPO_RATIO <= en);
        }
        // Three letters say little: common English missing any one of its
        // letters, the first too, keeps them (uch).
        let en = if short {
            en.into_iter().chain(self.first_letter_missing(r)).min()
        } else {
            en
        };
        en.is_none_or(|en| (!short || en > TYPO_EN_RANK) && ko * TYPO_RATIO <= en)
    }

    /// The rank of the most common English word that is the letters with one
    /// more in front.
    fn first_letter_missing(&self, r: &Readings) -> Option<u32> {
        ('a'..='z')
            .filter_map(|c| self.lex.en_main_rank(&format!("{c}{}", r.lower)))
            .min()
    }

    /// The rank of the most common English word one typo away from the keys.
    fn near_english(&self, keys: &str) -> Option<u32> {
        let latin = self.layouts.latin;
        let mut best = None;
        typo_variants(keys, &self.layouts.word_keys(), |v| {
            let text = latin.text(v).to_lowercase();
            if let Some(rank) = self.lex.en_main_rank(&text) {
                best = Some(best.map_or(rank, |b: u32| b.min(rank)));
            }
        });
        best
    }

    /// The rank of the most common Korean word one typo away from `keys`.
    fn near_korean(&self, keys: &str) -> Option<u32> {
        let mut best = None;
        typo_variants(keys, &self.layouts.word_keys(), |v| {
            let ko = self.layouts.korean.compose(v);
            if ko_clean(&ko)
                && let Some(rank) = self.ko_rank(&ko.text)
            {
                best = Some(best.map_or(rank, |b: u32| b.min(rank)));
            }
        });
        best
    }

    /// True for a word of neither language that is one typo away from a
    /// common word of `to` and from nothing as common in the mode it was
    /// typed in (thakn for thank, dkdsud for 안녕). Shown in the language it
    /// was meant in, the typo is plain to see and to fix.
    fn typo_of(&self, keys: &str, r: &Readings, to: Lang) -> bool {
        // Letters only: `:` on Workman's ㅖ key is no typo to take out.
        let latin = self.layouts.latin;
        if keys.chars().count() < 4
            || r.latin_broken
            || !keys.chars().all(|k| latin.output(k).is_ascii_alphabetic())
        {
            return false;
        }
        // A Japanese word in romaji is no typo of anything.
        if self.langs.has(Lang::Kana)
            && self
                .kana(keys)
                .complete()
                .is_some_and(|k| self.ja_rank(keys, &k).is_some())
        {
            return false;
        }
        let (en, ko) = (self.near_english(keys), self.near_korean(keys));
        let (near, limit, other) = match to {
            Lang::Latin => (en, TYPO_EN_RANK, ko),
            _ => (ko, TYPO_KO_RANK, en),
        };
        near.is_some_and(|rank| rank <= limit && other.is_none_or(|o| o / TYPO_RATIO > rank))
    }

    /// True when the keys type a Japanese particle in romaji (kara, de).
    pub fn ja_particle(&self, keys: &str) -> bool {
        self.langs.has(Lang::Kana)
            && self
                .kana(keys)
                .complete()
                .is_some_and(|k| JA_PARTICLES.contains(&k.as_str()))
    }

    /// The length of the English stem when a finished word is an English
    /// word followed by a Japanese particle in romaji (kitchenkara →
    /// kitchen + から), or `None`. A one-kana particle (de, no) needs a
    /// common stem or one with English case, since many words end so.
    pub fn ja_particle_stem(&self, keys: &str) -> Option<usize> {
        if !self.langs.has(Lang::Kana) || !keys.is_ascii() {
            return None;
        }
        let r = self.readings(keys);
        let japanese = self
            .kana(keys)
            .complete()
            .is_some_and(|k| self.ja_rank(keys, &k).is_some());
        let korean = ko_clean(&r.ko) && self.ko_rank(&r.ko.text).is_some();
        if self.en_rank(&r).is_some() || japanese || korean {
            return None;
        }
        let latin = self.layouts.latin;
        (3..keys.len().saturating_sub(1)).rev().find(|&i| {
            let (stem, tail) = keys.split_at(i);
            // A romaji engine keeps Shift letters as Latin, and an English
            // word is capitalized at its start (Kitchen, GitHub), not inside
            // romaji (sekainoKitchen).
            let stem_text = latin.text(stem);
            let capital_inside = stem_text.chars().skip(1).any(|c| c.is_ascii_uppercase())
                && !stem_text.starts_with(|c: char| c.is_ascii_uppercase());
            if capital_inside || latin.text(tail).chars().any(|c| c.is_ascii_uppercase()) {
                return false;
            }
            let Some(kana) = self.kana(tail).complete() else {
                return false;
            };
            if !JA_PARTICLES.contains(&kana.as_str()) || !self.particle_stem_word(stem, true, false)
            {
                return false;
            }
            let short = kana.chars().count() == 1;
            let r = self.readings(stem);
            let rank = self.en_rank(&r);
            let common = rank.is_some_and(|rank| rank < ALT_EN_RANK);
            // A capital alone doesn't make a stem in no list: SkyScene is
            // not SkySce + ね.
            let word = rank.is_some() || self.en_compound(stem, &r);
            !short || common || word && self.has_english_case(stem)
        })
    }

    /// Splits `GitHubdp` into `GitHub` + `에`.
    /// Splits a finished word into an English stem and a Korean particle
    /// (`macdptjsms` → mac에서는), or `None`.
    pub fn particle_split(&self, keys: &str) -> Option<Judgement> {
        // A whole English word (dark, desk) is not a stem and a particle.
        if !self.can(Lang::Latin, Lang::Hangul) || self.en_rank(&self.readings(keys)).is_some() {
            return None;
        }
        self.split_particle(keys)
    }

    fn split_particle(&self, keys: &str) -> Option<Judgement> {
        // At the word's end a less common short stem will do (mac에서는),
        // unless the whole word reads as Korean (여관에, not du관에).
        let whole = self.layouts.korean.compose(keys);
        let korean = ko_clean(&whole) && self.ko_rank(&whole.text).is_some();
        // A romaji word (hogo, ほご) is not a stem and a particle either.
        let japanese = self.langs.has(Lang::Kana)
            && self
                .kana(keys)
                .complete()
                .is_some_and(|k| self.ja_rank(keys, &k).is_some());
        if japanese {
            return None;
        }
        let stem = self
            .acronym_stem(keys)
            .filter(|_| !korean)
            .or_else(|| self.particle_stem(keys, !korean))?;
        // So does a Korean word with a typo in it (sorrk for 내가).
        let stem_word = self.readings(&keys[..stem]);
        if let Some(en) = self.en_rank(&stem_word)
            && !korean
            && self.slip_over(
                keys,
                &self.readings(keys),
                Some(en),
                SLIP_STEM_RANK,
                SLIP_STEM_RATIO,
            )
        {
            return None;
        }
        // The whole word as Korean beats a stem and a particle (내가, not
        // so가), unless capitals show the English (GitHub가).
        if korean && !self.has_english_case(&keys[..stem]) {
            return None;
        }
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
    /// `ended` allows less common short stems, once the word is complete.
    fn particle_stem(&self, keys: &str, ended: bool) -> Option<usize> {
        if !keys.is_ascii() {
            return None;
        }
        let len = keys.len();
        let particle_at = |i: usize| {
            let particle = self.layouts.korean.compose(&keys[i..]);
            ko_clean(&particle) && PARTICLES.contains(&particle.text.as_str())
        };
        let unlikely = ended && !self.ko_plausible(&self.readings(keys));
        let loose = |i: usize| unlikely || ended && self.particle_misfit(&keys[..i], &keys[i..]);
        let name_odds = if ended {
            NAME_PARTICLE
        } else {
            NAME_PARTICLE_ALIVE
        };
        // A stem that is a word or an acronym first (GUI + 에는), then one
        // that only looks English by its case (GUIdp + 는 would be wrong).
        (2..=len.saturating_sub(2))
            .rev()
            .find(|&i| particle_at(i) && self.solid_stem(&keys[..i], ended, loose(i)))
            .or_else(|| {
                (2..=len.saturating_sub(2)).rev().find(|&i| {
                    let stem = &keys[..i];
                    particle_at(i)
                        && !self.acronym_then_korean(stem)
                        && (self.particle_stem_word(stem, ended, loose(i))
                            && (self.solid_stem(stem, ended, loose(i))
                                || self.english_then_acronym(stem, ended)
                                || self.particle_odds(stem, keys, ended) > name_odds)
                            || ended && self.name_stem(stem, keys)
                            || self.en_compound(stem, &self.readings(stem))
                            || ended && self.tech_stem(stem, keys)
                            || ended && self.broken_stem(stem, keys))
                })
            })
    }

    /// True when the stem is an English word common enough to take a
    /// particle. A short one must be common, since many Korean words start
    /// with such keys; `loose` lifts that for a complete word whose Hangul
    /// reading is no Korean (git에 as 햣에, dev에), chat jamo aside.
    fn stem_rank_ok(&self, stem: &str, r: &Readings, ended: bool, loose: bool) -> bool {
        let max_rank = match r.latin.len() {
            ..=3 if ended => SHORT_STEM_ENDED_RANK,
            ..=3 => SHORT_STEM_RANK,
            _ => 30_000,
        };
        let Some(rank) = self.en_rank(r) else {
            return false;
        };
        rank < max_rank
            || loose
                && r.latin.len() <= 3
                && self.lex.en_main_rank(&r.lower).is_some()
                // Finals standing alone are no chat (sns as ㄴㅅㄴ on 세벌식
                // 390); one alone is often a typo.
                && (!self.jamo_chat_typed(stem)
                    || self.layouts.korean.stray_finals(stem) >= 2)
    }

    /// True when some particle's keys start with these.
    pub fn particle_starts(&self, keys: &str) -> bool {
        particle_keys(self.layouts.korean)
            .iter()
            .any(|(_, k)| k.starts_with(keys))
    }

    /// The particle these keys type (에, 에서는), if they type one.
    pub fn particle_text(&self, keys: &str) -> Option<String> {
        let particle = self.layouts.korean.compose(keys);
        (ko_clean(&particle) && PARTICLES.contains(&particle.text.as_str()))
            .then_some(particle.text)
    }

    /// True when the particle's form shows the stem is letters, not the
    /// Hangul they type: 를 can't follow 층, but follows cmd read aloud
    /// (씨엠디). Only for stems without a vowel letter, which are read by
    /// letter names; of those only L, M, N, and R end in a consonant.
    fn particle_misfit(&self, stem: &str, particle: &str) -> bool {
        let latin = self.layouts.latin.text(stem).to_ascii_lowercase();
        if latin.is_empty()
            || !latin
                .chars()
                .all(|c| c.is_ascii_lowercase() && !"aeiou".contains(c))
        {
            return false;
        }
        let korean = self.layouts.korean;
        let (word, particle) = (korean.compose(stem), korean.compose(particle));
        let Some(last) = word.text.chars().next_back() else {
            return false;
        };
        let spoken = match latin.chars().next_back() {
            Some('l' | 'r') => '알',
            Some('m' | 'n') => '안',
            _ => '아',
        };
        ko_clean(&word)
            && !particle_fits(last, &particle.text)
            && particle_fits(spoken, &particle.text)
    }

    /// True for a stem that is an English word common enough to take a
    /// particle, or an acronym in capitals (GUI, API).
    fn solid_stem(&self, stem: &str, ended: bool, loose: bool) -> bool {
        let r = self.readings(stem);
        if !r.latin.chars().all(|c| c.is_ascii_alphabetic()) {
            return false;
        }
        self.stem_rank_ok(stem, &r, ended, loose)
            || r.latin.len() >= 2 && r.latin.chars().all(|c| c.is_ascii_uppercase())
    }

    /// True for a technical term (en-tech.txt) that a particle may follow
    /// at the word's end (xlsx로), unless the word is a Korean typo.
    fn tech_stem(&self, stem: &str, keys: &str) -> bool {
        let r = self.readings(stem);
        !r.latin_broken && self.lex.en_tech(&r.lower) && self.near_korean(keys).is_none()
    }

    /// True for a stem in no list that can only be letters (webp, heic):
    /// its Hangul reading has syllables and stray jamo, neither it nor the
    /// whole word is one typo away from a Korean word, the whole word is
    /// no English typo and no romaji, and it looks more like English than the
    /// word with the particle's keys does.
    fn broken_stem(&self, stem: &str, keys: &str) -> bool {
        let r = self.readings(stem);
        if r.latin.len() < 3
            || !r.latin.chars().all(|c| c.is_ascii_lowercase())
            || r.ko.syllables == 0
            || r.ko.is_clean()
            || self.korean_typo(&r.ko)
            || self.stretched_korean(stem).is_some()
            || self.near_korean(stem).is_some()
            || self.near_korean(keys).is_some()
            || self.near_english(keys).is_some()
            || self.langs.has(Lang::Kana) && self.kana(keys).invalid == 0
        {
            return false;
        }
        let stem_score = self.en_score(&r, true);
        (self.lex.en_rank(&r.lower).is_some() || stem_score > EN_PLAUSIBLE_UNKNOWN)
            && self.en_score(&self.readings(keys), true) < stem_score
    }

    /// True when the keys read as an English word that a Korean particle may follow.
    fn particle_stem_word(&self, stem: &str, ended: bool, loose: bool) -> bool {
        let r = self.readings(stem);
        if !r.latin.chars().all(|c| c.is_ascii_alphabetic()) {
            return false;
        }
        self.stem_rank_ok(stem, &r, ended, loose)
            || (self.has_english_case(stem) && self.en_score(&r, true) > EN_PLAUSIBLE_UNKNOWN)
            || self.english_then_acronym(stem, ended)
    }

    /// True for one capital and then small letters, as names are written.
    pub fn name_case(&self, keys: &str) -> bool {
        let latin = self.layouts.latin.text(keys);
        let mut letters = latin.chars();
        letters.next().is_some_and(|c| c.is_ascii_uppercase())
            && latin.len() >= 2
            && letters.all(|c| c.is_ascii_lowercase())
            && !self.mark_then_korean(keys)
    }

    /// True when the first key types a digit or a mark in Hangul mode and
    /// the rest reads as Korean (5년차 as Khesof on 세벌식 390).
    fn mark_then_korean(&self, keys: &str) -> bool {
        keys.chars().next().is_some_and(|first| {
            let rest = &keys[first.len_utf8()..];
            !self.layouts.korean.is_jamo_key(first)
                && (self.is_word(rest, Lang::Hangul) || self.ko_plausible(&self.readings(rest)))
        })
    }

    /// How much likelier (log10) the letters of `keys` are as `stem` and a
    /// Korean particle than as English that goes on after it: Persoted is
    /// one name, though its last keys type 읻 with Gallium.
    fn particle_odds(&self, stem: &str, keys: &str, ended: bool) -> f32 {
        let total = |keys: &str, complete: bool| {
            let letters = self.layouts.latin.text(keys).to_lowercase();
            let n = letters.chars().count() + usize::from(complete);
            self.lex.en_score(&letters, complete) * n as f32
        };
        total(stem, true) - total(keys, ended)
    }

    /// True for a name in no list (Prismtype) that a particle follows at the
    /// word's end: one capital and small letters that look English, while the
    /// particle's keys don't go on like English and the whole is no Korean.
    fn name_stem(&self, stem: &str, keys: &str) -> bool {
        let r = self.readings(stem);
        self.name_case(stem)
            && !self.mark_then_korean(keys)
            && r.latin.len() >= 4
            && self.en_score(&r, true) > EN_PLAUSIBLE_UNKNOWN
            && self.particle_odds(stem, keys, true) > NAME_PARTICLE
            && !self.ko_plausible(&self.readings(keys))
            && !self.korean_typo(&self.layouts.korean.compose(keys))
            && self.near_korean(keys).is_none()
    }

    /// True for English in small letters that ends in an acronym
    /// (postmarketOS, webOS): the small letters alone make a stem, and a
    /// capital on a key Shift doesn't change shows the acronym.
    fn english_then_acronym(&self, stem: &str, ended: bool) -> bool {
        let latin = self.layouts.latin.text(stem);
        if !stem.is_ascii() || latin.len() != stem.len() {
            return false;
        }
        let tail = latin
            .chars()
            .rev()
            .take_while(char::is_ascii_uppercase)
            .count();
        let head = &stem[..stem.len() - tail];
        let small = |s: &str| s.chars().all(|c| c.is_ascii_lowercase());
        head.len() >= 3
            && small(head)
            && self.capitals(&stem[head.len()..])
            && self.capital_letters(&stem[head.len()..])
            && (self.particle_stem_word(head, ended, false)
                || self.en_compound(head, &self.readings(head)))
    }

    /// True for a word that joins two common English words, like `readme` or
    /// `username`, and doesn't read as Korean.
    fn en_compound(&self, stem: &str, r: &Readings) -> bool {
        let lower = &r.lower;
        if r.latin_broken || lower.len() < 5 {
            return false;
        }
        let common = |w: &str| {
            self.lex
                .en_rank(w)
                .is_some_and(|rank| rank < EN_COMPOUND_RANK)
        };
        // A capital first letter is English too (Readme), not ㄲ, and so is
        // one that starts the second word (fastText).
        let capitals = |i: usize| {
            !self.korean_shift(&stem[1..])
                || r.latin.is_char_boundary(i)
                    && r.latin[1..]
                        .char_indices()
                        .all(|(j, c)| !c.is_ascii_uppercase() || j + 1 == i)
        };
        (2..=lower.len() - 2).any(|i| common(&lower[..i]) && common(&lower[i..]) && capitals(i))
            && !(ko_clean(&r.ko) && self.ko_rank(&r.ko.text).is_some())
    }

    /// True when the keys are an English word followed by the start of a
    /// Korean particle (`dataf` on the way to data를), so romaji must wait.
    /// A stem that is about as common in Japanese (`you` in yougo) keeps
    /// romaji going; a loanword reading (main as まいん) doesn't.
    fn particle_ahead(&self, keys: &str) -> bool {
        if !self.can(Lang::Latin, Lang::Hangul) || !keys.is_ascii() {
            return false;
        }
        (2..keys.len()).any(|i| {
            let (stem, tail) = keys.split_at(i);
            let en = self.en_rank(&self.readings(stem)).unwrap_or(u32::MAX);
            particle_keys(self.layouts.korean)
                .iter()
                .any(|(_, k)| k.starts_with(tail))
                && self.particle_stem_word(stem, false, false)
                && self.kana(stem).complete().is_none_or(|kana| {
                    self.ja_rank(stem, &kana)
                        .is_none_or(|ja| ja > en.saturating_mul(STEM_JA_RATIO))
                })
        })
    }

    /// For an unfinished word in Latin mode that can no longer be English and
    /// ends in a complete Korean particle after an English word (`keyboardrk`):
    /// the number of keys that stay English.
    pub fn particle_prefix(&self, keys: &str) -> Option<usize> {
        if !self.can(Lang::Latin, Lang::Hangul) {
            return None;
        }
        let r = self.readings(keys);
        if !r.latin_broken && self.en_prefix(&r.lower) || self.hangul_prefix(keys, false) {
            return None;
        }
        // A number typed as Hangul mode types it (100만 on 세벌식) waits for
        // the word's end, where it turns whole.
        if self
            .hangul_number_word(&keys.chars().collect::<Vec<_>>())
            .is_some()
        {
            return None;
        }
        // Shift for ㄸ in `Emsms` (뜨는) means a Korean word, not `Em` + 는.
        self.particle_stem(keys, false).filter(|&stem| {
            !self.korean_shift(&keys[..stem]) || self.has_english_case(&keys[..stem])
        })
    }

    /// True when `keys` typed right after `stem`, English letters already on
    /// screen, make a complete Korean particle (Magisk|sms → Magisk는) and
    /// the letters together are no English (ta|sk stays task).
    pub fn joined_particle(&self, stem: &str, keys: &str) -> bool {
        if !self.can(Lang::Latin, Lang::Hangul)
            || stem.len() < 2
            || !stem.chars().all(|c| c.is_ascii_alphabetic())
            || !keys.chars().all(|c| c.is_ascii_alphabetic())
        {
            return false;
        }
        let particle = self.layouts.korean.compose(keys);
        if !ko_clean(&particle) || !PARTICLES.contains(&particle.text.as_str()) {
            return false;
        }
        let whole = format!("{stem}{}", self.layouts.latin.text(keys)).to_ascii_lowercase();
        !self.en_prefix(&whole)
    }

    /// True when `keys` typed in Hangul mode right before English letters on
    /// screen (`following` starts with them) complete a more common English
    /// word with them (c|ode, not s|me) and their Hangul reading is no
    /// Korean word.
    pub fn joins_following(&self, keys: &str, following: &str) -> bool {
        let rest: String = following
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .collect();
        if !self.can(Lang::Hangul, Lang::Latin) || rest.len() < 2 || keys.len() > 8 {
            return false;
        }
        let r = self.readings(keys);
        if !r.latin.chars().all(|c| c.is_ascii_alphabetic()) {
            return false;
        }
        let whole = format!("{}{rest}", r.lower);
        // The letters on screen alone must be the rarer word (ode, not me).
        let rest_rank = self.lex.en_rank(&rest.to_ascii_lowercase());
        // A capital on a key Shift doesn't change in Hangul was meant as a
        // letter (Z|en): any English word will do.
        let known = self.lex.en_rank(&whole).is_some_and(|rank| {
            self.latin_capital(keys)
                || rank < JOINED_WORD_RANK && rest_rank.is_none_or(|rest| rank < rest)
        });
        known && !(ko_clean(&r.ko) && self.ko_rank(&r.ko.text).is_some())
    }

    /// True while `keys` typed in Hangul mode right after English on screen
    /// may still become a particle (ㄴ on the way to Magisk는), or start
    /// with a complete one (는데).
    pub fn joined_particle_alive(&self, keys: &str) -> bool {
        let particles = particle_keys(self.layouts.korean);
        particles
            .iter()
            .any(|(_, k)| k.starts_with(keys) || keys.starts_with(k.as_str()))
    }

    /// True when `keys` start with a complete particle (는, 에서도).
    pub fn joined_particle_complete(&self, keys: &str) -> bool {
        particle_keys(self.layouts.korean)
            .iter()
            .any(|(_, k)| keys.starts_with(k.as_str()))
    }

    /// Mid-word, after a clearly English word: English typed in Hangul mode
    /// switches once the keys spell a common English word whose Hangul
    /// reading is no Korean word (the build 소… → the build the), instead of
    /// waiting for the space because a Korean word could still start so.
    pub fn context_prefix(&self, keys: &str, current: Lang, prev: Lang) -> Option<Lang> {
        if current != Lang::Hangul || prev != Lang::Latin || !self.can(current, Lang::Latin) {
            return None;
        }
        let r = self.readings(keys);
        if r.latin_broken || self.jamo_chat(keys) || self.korean_shift(keys) {
            return None;
        }
        // While the letters still read as romaji, Japanese decides first.
        if self.can(current, Lang::Kana) {
            let reading = self.kana(keys);
            if reading.invalid == 0 && reading.rare == 0 {
                return None;
            }
        }
        let common = self.en_rank(&r).is_some_and(|rank| rank < EN_COMMON_RANK);
        let korean_word = ko_clean(&r.ko) && self.ko_rank(&r.ko.text).is_some();
        (common && !korean_word).then_some(Lang::Latin)
    }

    /// Judges an unfinished word and returns the language to switch to right
    /// away, if any.
    pub fn judge_prefix(&self, keys: &str, current: Lang) -> Option<Lang> {
        let has = |l| self.can(current, l);
        match current {
            Lang::Latin => {
                let kana = has(Lang::Kana) && self.kana_prefix(keys, false);
                let typo = |lang| {
                    let text = self.reading(keys, lang);
                    self.english_typo(keys, &Judgement { text, lang })
                };
                if has(Lang::Hangul) {
                    // When both readings are plausible, wait for the word to end.
                    if self.hangul_prefix(keys, true) {
                        return (!kana && !typo(Lang::Hangul)).then_some(Lang::Hangul);
                    }
                    if self.hangul_prefix(keys, false) {
                        return None;
                    }
                }
                (kana
                    && self.kana_prefix(keys, true)
                    && !self.particle_ahead(keys)
                    && !typo(Lang::Kana))
                .then_some(Lang::Kana)
            }
            Lang::Hangul => {
                // Capitals alone are an acronym in a Korean sentence (CPU온도,
                // KTX를): the word's end decides and typing stays in Hangul.
                if self.capitals(keys) || self.chords_then_capitals(keys) {
                    return None;
                }
                // A number typed on keys with letters in Latin mode, then
                // keys that start a Korean word (2개 as Kkr on 세벌식 최종).
                let korean = self.layouts.korean;
                let number = keys
                    .chars()
                    .take_while(|&k| !korean.is_jamo_key(k) && korean.symbol(k).is_ascii_digit())
                    .count();
                if number > 0
                    && number < keys.len()
                    && self.ko_keys_alive(&keys[number..])
                    && self
                        .lex
                        .en_prefix_best_rank(&self.readings(keys).lower)
                        .is_none_or(|rank| rank >= EN_OVER_SCARCE_RANK)
                {
                    return None;
                }
                let ko = self.layouts.korean.compose(keys);
                // While the letters still read as romaji, English has to wait.
                let reading = self.kana(keys);
                let english =
                    has(Lang::Latin) && has(Lang::Kana) && self.english_over_romaji(keys, &reading);
                if has(Lang::Kana)
                    && ko.lone_vowels > 0
                    && !self.jamo_chat(keys)
                    && reading.invalid == 0
                    && reading.rare == 0
                    && !english
                {
                    return (self.kana_prefix(keys, true) && !self.particle_ahead(keys))
                        .then_some(Lang::Kana);
                }
                let romaji =
                    has(Lang::Kana) && reading.invalid == 0 && reading.rare == 0 && !english;
                (has(Lang::Latin)
                    && (self.latin_prefix(keys) || !romaji && self.latin_prefix_sure(keys))
                    && !self.korean_typo_prefix(keys)
                    // Longer keys that spell nothing yet are on their way.
                    && !(self.after_korean && {
                        let r = self.readings(keys);
                        let english = self.en_rank(&r);
                        (english.is_some() || keys.chars().count() < 4)
                            && self.hangul_slip(keys, &r, english)
                    }))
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
                    // It could still become a Japanese word (うぇぶさいと).
                    let spelled = romaji::romaji(&reading.kana) + &reading.pending;
                    let japanese = self.lex.ja_romaji_best_rank(&spelled).is_some();
                    return (!japanese && has(Lang::Latin)).then_some(Lang::Latin);
                }
                if has(Lang::Hangul) && self.hangul_prefix(keys, true) {
                    return Some(Lang::Hangul);
                }
                // When Korean is plausible too (춤 vs cna), wait for the word to end.
                if has(Lang::Hangul) && self.hangul_prefix(keys, false) {
                    return None;
                }
                let english = !r.latin_broken
                    && self.en_prefix(&r.lower)
                    && self.en_score(&r, false) > EN_PLAUSIBLE;
                // When the romaji engine reads other letters than the Latin
                // layout types (mozc on QWERTY, English on Gallium), the
                // English reading of keys typed here is chance: Korean waits
                // like in Hangul mode while a Korean word starts with the
                // keys (설 on the way to 설치, whose keys spell vhs).
                let korean = has(Lang::Hangul)
                    && self.layouts.kana_differs()
                    && self.ko_keys_alive_common(keys);
                (has(Lang::Latin) && english && !korean).then_some(Lang::Latin)
            }
        }
    }

    /// True when letters that still read as romaji start an English word
    /// far more common than any Japanese word they start (amaz: amazing over
    /// 甘酒), so English need not wait for the word's end.
    fn english_over_romaji(&self, keys: &str, reading: &romaji::Reading) -> bool {
        let r = self.readings(keys);
        if r.latin_broken || reading.invalid > 0 || r.latin.len() != r.lower.len() {
            return false;
        }
        let Some(en) = self
            .lex
            .en_prefix_best_rank(&r.lower)
            .filter(|&rank| rank <= EN_RARE_RANK)
        else {
            return false;
        };
        self.ja_start_rank(reading)
            .is_none_or(|ja| en.saturating_mul(EN_OVER_ROMAJI) < ja)
    }

    /// True when a word that switched to English mid-word, typed in `from`
    /// mode, was Japanese after all: its letters start no English word any
    /// more (abo, then k) and read as romaji.
    pub fn left_english_for_romaji(&self, keys: &str, from: Lang) -> bool {
        let r = self.readings(keys);
        self.can(from, Lang::Kana)
            && !r.latin_broken
            && !self.en_prefix(&r.lower)
            && !self.lex.en_more_starts(&r.lower)
            && self.kana_prefix(keys, false)
    }

    /// The romaji of a word that switched to Hangul mid-word and was a
    /// Japanese one after all: listed, while its Hangul is broken
    /// (akemashiteomedetou, whose start is 마듬).
    pub fn left_korean_for_romaji(&self, keys: &str) -> Option<Judgement> {
        let kana = (self.can(Lang::Latin, Lang::Kana))
            .then(|| self.kana(keys))?
            .complete()
            .filter(|k| k.chars().count() >= 3)?;
        let listed = self.ja_rank(keys, &kana).is_some();
        (listed && !ko_clean(&self.readings(keys).ko)).then(|| Judgement {
            text: self.layouts.romaji(keys),
            lang: Lang::Kana,
        })
    }

    /// The best rank among Japanese words the romaji read so far may start.
    fn ja_start_rank(&self, reading: &romaji::Reading) -> Option<u32> {
        let spelled = romaji::romaji(&reading.kana);
        let pending = reading.pending.as_str();
        // `sh` may be spelled `s` in the index (shi and si both type し).
        let starts = [pending, &pending[..pending.len().min(1)]];
        let whole = starts
            .iter()
            .filter_map(|p| self.lex.ja_romaji_best_rank(&format!("{spelled}{p}")))
            .min();
        // Japanese has no spaces: after complete words another may start.
        let next = (!reading.kana.is_empty()
            && self.lex.ja_segment_score(&reading.kana) > JA_STRONG)
            .then(|| {
                starts
                    .iter()
                    .filter(|p| !p.is_empty())
                    .filter_map(|p| self.lex.ja_romaji_best_rank(p))
                    .min()
            })
            .flatten();
        match (whole, next) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// True when keys typed in Hangul mode that no Korean word starts with
    /// would start one but for a single key, a neighbor typed by mistake or
    /// one too many (뭐 typed as ㅁㅠㅓ), and the letters are no English word
    /// and start no common one (abj): the word's end decides instead.
    fn korean_typo_prefix(&self, keys: &str) -> bool {
        let r = self.readings(keys);
        if keys.len() < 3 || !keys.is_ascii() || r.latin_broken {
            return false;
        }
        // A technical term (flac on the way to 림책) is no reason to switch.
        if self.en_rank(&r).is_some() && !self.lex.en_tech(&r.lower)
            || self
                .lex
                .en_prefix_best_rank(&r.lower)
                .is_some_and(|rank| rank <= EN_COMMON_RANK)
            || self.en_prefix_user(&r.lower)
        {
            return false;
        }
        let alive = |variant: &str| {
            variant.len() >= 2 && self.lex.ko_keys_alive(self.layouts.korean, variant)
        };
        // Out-of-order jamo that the engine corrects (kgs for 한).
        if (self.fix_jamo_order(keys, &r.ko))
            .is_some_and(|ko| alive(&self.layouts.korean.decompose(&ko.text)))
        {
            return true;
        }
        let word_keys = self.layouts.word_keys();
        (0..keys.len()).any(|i| {
            let (head, tail) = (&keys[..i], &keys[i + 1..]);
            alive(&format!("{head}{tail}"))
                || neighbor_keys(keys.as_bytes()[i] as char, &word_keys)
                    .any(|n| alive(&format!("{head}{n}{tail}")))
        })
    }

    /// True when a learned English word starts with `lower`.
    fn en_prefix_user(&self, lower: &str) -> bool {
        self.user.is_some_and(|u| {
            u.iter()
                .any(|(w, &l)| l == Lang::Latin && w.starts_with(lower))
        })
    }

    /// True when the keys start a plausible Korean word. With `english_wins`,
    /// any English word starting with the same letters keeps the word as is.
    fn hangul_prefix(&self, keys: &str, english_wins: bool) -> bool {
        let r = self.readings(keys);
        let ko = &r.ko;
        if self.has_english_case(keys) {
            return false;
        }
        // A key that types a jamo on 세벌식 may lead a word typed in Latin
        // mode (봐 as ;/f on 390): no English word starts with `;` and one
        // letter after it, while `:` and `/` lead commands and paths (:wq
        // on Dvorak) and ;rand32 is code.
        let led = r.latin.starts_with(';') && !(r.lower.len() >= 2 && self.en_prefix(&r.lower));
        let english_start = !led && self.en_prefix(&r.lower);
        if english_wins && !r.latin_broken && english_start {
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
            || (!english_wins || !english_start)
                && (led || self.en_score(&r, false) < EN_PREFIX_IMPLAUSIBLE)
                && ko > KO_PREFIX_FLOOR
    }

    /// True when the keys, typed in Hangul mode, start a plausible English word.
    fn latin_prefix(&self, keys: &str) -> bool {
        let r = self.readings(keys);
        let ko = &r.ko;
        if ko.lone_vowels == 0 || self.jamo_chat(keys) || r.latin_broken {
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
        if self.prefix_sure(keys, true) {
            return true;
        }
        // The consonant that two chat jamo waited for brought no vowel, so
        // what the first three keys spelled stands (arc in arcs).
        let r = self.readings(keys);
        keys.len() == 4
            && r.ko.text.chars().count() == 4
            && r.ko.text.chars().all(hangul::is_consonant)
            && self.chat_then_consonant(&keys[..3], &self.readings(&keys[..3]))
            && self.prefix_sure(&keys[..3], false)
    }

    /// True for a known English word with a capital first whose Hangul starts
    /// no Korean word, with that Shift or without (Text as ㅆㄷㅌㅅ).
    fn capitalized_english(&self, keys: &str, r: &Readings) -> bool {
        let mut plain = keys.chars();
        let Some(first) = plain.next().and_then(unshifted) else {
            return false;
        };
        let rest = plain.as_str();
        rest.chars().all(|k| unshifted(k).is_none())
            && self.en_rank(r).is_some_and(|rank| rank < EN_SURE_RANK)
            && !self.ko_keys_alive(&format!("{first}{rest}"))
            && self
                .judge_word(keys, Lang::Hangul)
                .is_some_and(|j| j.lang == Lang::Latin && j.text == r.latin)
    }

    fn prefix_sure(&self, keys: &str, wait: bool) -> bool {
        let r = self.readings(keys);
        // Shift for ㄲ, ㄸ, or ㅆ says Korean, unless it starts a sentence.
        if r.latin_broken
            || self.jamo_chat_typed(keys)
            || self.korean_shift(keys) && !self.capitalized_english(keys, &r)
            || self.chat_then_korean(keys, &r)
            || (wait && self.chat_then_consonant(keys, &r))
        {
            return false;
        }
        let english = self.en_rank(&r).is_some_and(|rank| rank < EN_SURE_RANK)
            || (self.en_prefix(&r.lower) && self.en_score(&r, false) > EN_SURE_PREFIX);
        // A common English word doesn't wait for scarce Korean words.
        let common = self
            .en_rank(&r)
            .is_some_and(|rank| rank < EN_OVER_SCARCE_RANK);
        english
            && if common {
                !self.ko_keys_alive_common(keys)
            } else {
                !self.ko_keys_alive(keys)
            }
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
        let reading = romaji::reading(&self.layouts.romaji(keys).to_ascii_lowercase());
        if reading.invalid > 0 || reading.rare > 0 || reading.kana.chars().count() < 2 {
            return false;
        }
        // Letters still waiting must look like the start of romaji: one
        // letter, a doubled one (kk), or ky, sh, ch, ts. `dw` and `lt` rarely
        // are, so endw and enlt wait for 둥지 and 뒷.
        let pending = reading.pending.as_bytes();
        if pending.len() >= 2
            && !(pending[0] == pending[1]
                || matches!(pending[1], b'y' | b'h')
                || pending[..2] == *b"ts")
        {
            return false;
        }

        // A weak split counts only while a Japanese word starts with the
        // kana; かかお + た may still become kakaotalk.
        let seg = self.lex.ja_segment_score(&reading.kana);
        seg > JA_STRONG || seg > JA_PREFIX && self.lex.ja_prefix_count(&reading.kana, 1) > 0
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
    fn dictionary_words_give_way_to_counted_ones() {
        // 녹다 is in the dictionary, and its keys are a listed English word.
        assert_eq!(word("shrek", Lang::Latin), None);
        assert_eq!(word("works", Lang::Latin), None);
        // One typo from dont, not 애수.
        assert_eq!(word("dotn", Lang::Latin), None);
        assert_eq!(word("dotn", Lang::Hangul), None);
        assert_eq!(
            word("ansvndwlfmf", Lang::Latin).as_deref(),
            Some("문풍지를")
        );
        let all = Detector::default().with_langs(Langs::of(&Lang::ALL));
        for mode in [Lang::Latin, Lang::Hangul] {
            // One typo from site, not しいて.
            assert!(
                all.judge_word("siite", mode)
                    .is_none_or(|j| j.lang != Lang::Kana)
            );
            assert_eq!(
                all.judge_word("akemashiteomedetou", mode).map(|j| j.lang),
                Some(Lang::Kana)
            );
        }
    }

    #[test]
    fn an_address_typed_in_hangul_mode() {
        let d = Detector::default();
        // Parts whose Hangul Korean typing doesn't leave (홏ㄱ, ㅑㅐ) are
        // letters, and outweigh a rare Korean word (소냐).
        assert!(d.latin_address("ghcr.io/thsi"));
        assert!(d.latin_address("ghcr.io/user"));
        assert!(d.latin_address("www.naver.com"));
        // Chat and Korean words joined by a dot stay.
        assert!(!d.latin_address("zz.bb"));
        assert!(!d.latin_address("dkssud.gktpdy"));
        assert!(!d.latin_address("ghcr.io/dkssud"));
    }

    #[test]
    fn a_korean_word_then_an_acronym() {
        let d = Detector::default();
        for (keys, expected) in [
            ("zotlOS", "캐시OS"),
            ("dkssudTV", "안녕TV"),
            ("rkatkOSdp", "감사OS에"),
        ] {
            let j = d.korean_then_acronym(keys);
            assert_eq!(j.map(|j| j.text).as_deref(), Some(expected), "{keys}");
            assert_eq!(
                word(keys, Lang::Hangul).as_deref(),
                Some(expected),
                "{keys}"
            );
        }
        // English with an acronym takes a particle (postmarketOS라고).
        assert_eq!(
            d.particle_split("postmarketOSfkrh")
                .map(|j| j.text)
                .as_deref(),
            Some("postmarketOS라고")
        );
        // English before the capitals, and capitals Hangul types (ㅆㅆ).
        for keys in ["macOS", "iOS", "dataOS", "eotkdTT"] {
            assert!(d.korean_then_acronym(keys).is_none(), "{keys}");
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
            // Chat sent alone: nothing else can tell it from re, de, or ac.
            "re",
            "de",
            "ac",
            "dedi",
            "acek",
            "Tkfka",
        ] {
            assert_eq!(word(keys, Lang::Hangul), None, "{keys}");
        }
    }

    #[test]
    fn capital_before_implausible_hangul_is_english() {
        // No Korean word starts with 쌔애; 뜸 (Ema) is kept above.
        assert_eq!(word("Todo", Lang::Hangul).as_deref(), Some("Todo"));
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
                let d = Detector::new(
                    lex,
                    Layouts {
                        latin,
                        korean,
                        kana: None,
                    },
                );
                let ko_keys = korean.decompose("안녕하세요");
                let got = d.judge_word(&ko_keys, Lang::Latin).map(|j| j.text);
                assert_eq!(
                    got.as_deref(),
                    Some("안녕하세요"),
                    "{latin:?} {korean:?} {ko_keys}"
                );
                let en_keys = latin.keys_for("hello");
                let got = d.judge_word(&en_keys, Lang::Hangul).map(|j| j.text);
                // On the Romaja keyboard hello types 헬로, a word of its own.
                let want = (korean.compose(&en_keys).text != "헬로").then_some("hello");
                assert_eq!(got.as_deref(), want, "{latin:?} {korean:?} {en_keys}");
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
    fn a_capitalized_word_switches_like_a_small_one() {
        let d = Detector::default();
        for word in ["Text", "Test", "Then", "Tree"] {
            assert_eq!(
                d.judge_prefix(word, Lang::Hangul),
                Some(Lang::Latin),
                "{word}"
            );
        }
        // 쏘다 may follow, and Shift for ㄲ or ㅆ is Korean.
        for keys in ["The", "Rk", "Rkw", "Tkd", "EJr"] {
            assert_eq!(d.judge_prefix(keys, Lang::Hangul), None, "{keys}");
        }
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
        assert_eq!(word("zm", Lang::Latin), None);
        assert_eq!(word("rk", Lang::Latin).as_deref(), Some("가"));
        let alt = d.alternative("zm", Lang::Hangul).map(|j| (j.text, j.lang));
        assert_eq!(alt, Some(("zm".into(), Lang::Latin)));
        assert_eq!(d.alternative("rk", Lang::Hangul), None);
        // 앱 and 탭 are common on the web but missing from subtitles.
        assert_eq!(d.alternative("doq", Lang::Hangul), None);
        assert_eq!(d.alternative("xoq", Lang::Hangul), None);
    }

    #[test]
    fn keeps_japanese_typed_in_kana_mode() {
        let all = Detector::default().with_langs(Langs::of(&Lang::ALL));
        // Long vowels, loanword spellings, and words that are also Korean.
        for keys in [
            "na-", "mo-", "pa-thi-", "jeikobu", "sha", "ao", "sofu", "matchi",
        ] {
            assert_eq!(
                all.judge_word(keys, Lang::Kana).map(|j| j.text),
                None,
                "{keys}"
            );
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
    fn unlisted_letters_take_a_particle() {
        let d = Detector::default().with_langs(Langs::of(&Lang::ALL));
        let judge = |keys: &str, lang: Lang| d.judge_word(keys, lang).map(|j| j.text);
        for (keys, want) in [("webpfh", "webp로"), ("heicdptj", "heic에서")] {
            assert_eq!(judge(keys, Lang::Hangul).as_deref(), Some(want), "{keys}");
            assert_eq!(judge(keys, Lang::Latin).as_deref(), Some(want), "{keys}");
        }
        // A Korean typo with a particle stays Korean (뭐ㅓ가, ㅁ안해).
        for keys in ["anjjrk", "adksgo"] {
            assert_eq!(judge(keys, Lang::Hangul), None, "{keys}");
        }
    }

    #[test]
    fn acronyms_typed_in_hangul_mode() {
        let d = Detector::default().with_langs(Langs::of(&[Lang::Latin, Lang::Hangul]));
        let judge = |keys: &str| d.judge_word(keys, Lang::Hangul).map(|j| (j.text, j.lang));
        // The letters, with typing still in Hangul.
        for keys in ["QNA", "KTX", "TV"] {
            assert_eq!(judge(keys), Some((keys.to_string(), Lang::Hangul)));
        }
        // Shift that Hangul needs, or released late, is Korean.
        for keys in ["RR", "QN", "Qn"] {
            assert_eq!(judge(keys), None, "{keys}");
        }
        for (keys, text) in [
            ("PCqkd", "PC방"),
            ("CPUdhseh", "CPU온도"),
            ("SKgkdlslrtm", "SK하이닉스"),
            ("USBfmf", "USB를"),
            // One capital labels a listed word, with its doubled consonant.
            ("ATlsms", "A씨는"),
            ("Bgud", "B형"),
        ] {
            assert_eq!(judge(keys), Some((text.to_string(), Lang::Hangul)));
            assert_eq!(
                d.judge_word(keys, Lang::Latin).map(|j| j.text),
                Some(text.to_string())
            );
        }
        // English words and names keep their capital.
        for keys in ["Ago", "Behr"] {
            assert_eq!(d.judge_word(keys, Lang::Latin), None, "{keys}");
        }
        let parts = |token: &str| d.token_parts(token, Lang::Hangul).map(|p| (p.0, p.1));
        assert_eq!(parts("Q&A"), Some(("Q&A".to_string(), Lang::Hangul)));
        assert_eq!(parts("AT&T"), Some(("AT&T".to_string(), Lang::Hangul)));
        // One word behind punctuation is judged like the word alone.
        assert_eq!(parts("\"QQQ"), None);
        assert_eq!(parts("(dkssud"), None);
        assert_eq!(parts("r&s"), Some(("ㄱ&ㄴ".to_string(), Lang::Hangul)));
        // The Korean part may need Shift; doubled jamo are chat.
        assert_eq!(judge("PCduTek"), Some(("PC였다".to_string(), Lang::Hangul)));
        assert_eq!(judge("ETFek"), Some(("ETF다".to_string(), Lang::Hangul)));
        assert_eq!(judge("QQQsms"), Some(("QQQ는".to_string(), Lang::Hangul)));
        assert_eq!(judge("WWsms"), None);
        // Short English stems whose Hangul reading is no Korean take a
        // particle; chat jamo before a Korean word stay.
        for (keys, text) in [("devdp", "dev에"), ("gitfmf", "git를"), ("srcdp", "src에")] {
            assert_eq!(
                d.judge_word(keys, Lang::Latin).map(|j| j.text),
                Some(text.to_string())
            );
        }
        for keys in ["fddla", "TQsha", "cmddp"] {
            assert_eq!(judge(keys), None, "{keys}");
        }
        // The particle's form decides between letters and the Hangul they
        // type: 를 can't follow 층, and 을 doesn't follow cmd read aloud.
        assert_eq!(judge("cmdfmf"), Some(("cmd를".to_string(), Lang::Hangul)));
        assert_eq!(judge("dnsfmf"), Some(("dns를".to_string(), Lang::Hangul)));
        // A listed word with a particle that fits it stays, however rare.
        for keys in ["cmddmf", "cmddp", "goddmf", "enddmf"] {
            assert_eq!(judge(keys), None, "{keys}");
        }
        // One letter before punctuation is a label.
        for token in ["Q.", "A:", "Q)", "P.S."] {
            assert_eq!(parts(token), Some((token.to_string(), Lang::Hangul)));
        }
        for token in ["r.", "s)", "W."] {
            assert_eq!(parts(token), None, "{token}");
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
        // more common one wins. In Latin mode, rare English (kono) gives way.
        for keys in ["kono", "sore", "kimi"] {
            assert_eq!(lang(keys, Lang::Hangul), Some(Lang::Kana), "{keys}");
        }
        assert_eq!(lang("sore", Lang::Latin), None);
        // Shift means Latin letters, never kana.
        for keys in ["AI", "KONO"] {
            let j = all.judge_word(keys, Lang::Hangul).unwrap();
            assert_eq!((j.text.as_str(), j.lang), (keys, Lang::Hangul));
        }
        assert_eq!(lang("kono", Lang::Latin), Some(Lang::Kana));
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
    fn out_of_order_jamo_stay_korean() {
        // fcitx5-hangul corrects the order, so the screen shows 한국.
        let d = Detector::default();
        assert_eq!(d.judge_word("kgsrnr", Lang::Hangul), None);
        assert_eq!(d.judge_prefix("hws", Lang::Hangul), None);
        assert_eq!(
            d.judge_word("kdssud", Lang::Latin).map(|j| j.text),
            Some("안녕".to_string())
        );
        // English words and their typos stay as letters.
        for word in ["hard", "it", "dnoe"] {
            let j = d.judge_word(word, Lang::Hangul);
            assert_eq!(j.map(|j| j.text).as_deref(), Some(word));
        }
        // More than one out-of-order syllable isn't a slip (はね, not 모두).
        assert_eq!(d.fix_jamo_order("hane", &d.readings("hane").ko), None);
        // The same applies to 세벌식, where finals have their own keys.
        let s390 = Detector::new(
            Lexicon::global(),
            Layouts {
                korean: KoreanLayout::Sebeolsik390,
                ..Layouts::default()
            },
        );
        let mut keys: Vec<char> = KoreanLayout::Sebeolsik390
            .decompose("한국")
            .chars()
            .collect();
        keys.swap(0, 1);
        let keys: String = keys.into_iter().collect();
        assert_eq!(s390.judge_word(&keys, Lang::Hangul), None);
    }

    #[test]
    fn punctuation_and_inner_capitals_are_not_english() {
        // Nobody types do as dO, so it is 얘.
        let d = Detector::default();
        assert_eq!(d.judge_word("dO", Lang::Hangul), None);
        // 콘 is typed as ;do on this layout.
        let dvorak = Layouts {
            latin: LatinLayout::Dvorak,
            ..Layouts::default()
        };
        let d = Detector::new(Lexicon::global(), dvorak);
        let keys = dvorak.korean.decompose("콘");
        assert_eq!(d.judge_word(&keys, Lang::Hangul), None);
        // One-syllable chat words convert, but not in an English sentence.
        let d = Detector::default();
        let keys = Layouts::default().korean.decompose("뭐");
        assert_eq!(
            d.judge_word(&keys, Lang::Latin).map(|j| j.text),
            Some("뭐".to_string())
        );
        let d = d.after(Some(Lang::Latin));
        assert_eq!(d.judge_word(&keys, Lang::Latin), None);
    }

    #[test]
    fn words_typed_in_kana_mode_stay_japanese() {
        let d = Detector::default().with_langs(Langs::of(&Lang::ALL));
        // web is common, but it is also how うぇぶさいと begins.
        assert_eq!(d.judge_prefix("web", Lang::Kana), None);
        assert_eq!(d.judge_word("webusaito", Lang::Kana), None);
        // After Japanese, a single kana is a particle; elsewhere it could be
        // 새.
        let after = d.clone().after(Some(Lang::Kana));
        assert_eq!(after.judge_word("to", Lang::Kana), None);
        // Common English beats rare kana, and vice versa.
        for word in ["rerun", "detonate"] {
            assert_eq!(d.judge_word(word, Lang::Latin), None, "{word}");
        }
        for word in ["openai", "videogame"] {
            let j = d.judge_word(word, Lang::Kana);
            assert_eq!(j.map(|j| j.lang), Some(Lang::Latin), "{word}");
        }
    }

    #[test]
    fn japanese_mid_word() {
        let d = Detector::default().with_langs(Langs::of(&Lang::ALL));
        assert_eq!(d.judge_prefix("hello", Lang::Kana), Some(Lang::Latin));
        assert_eq!(d.judge_prefix("dks", Lang::Kana), Some(Lang::Hangul));
        assert_eq!(d.judge_prefix("arigat", Lang::Kana), None);
        // hello and help are far more common than anything へl starts;
        // いま is as common as image, so that waits.
        assert_eq!(d.judge_prefix("hel", Lang::Hangul), Some(Lang::Latin));
        assert_eq!(d.judge_prefix("ima", Lang::Hangul), None);
        // かかお + た is a weak split that no Japanese word continues.
        assert_eq!(d.judge_prefix("kakaota", Lang::Latin), None);
        // KakaoTalk switches because it is on the hand-kept list, which has
        // its own rank.
        assert_eq!(d.judge_prefix("kakaota", Lang::Hangul), Some(Lang::Latin));
        assert_eq!(
            d.judge_word("kakaotalk", Lang::Hangul).map(|j| j.lang),
            Some(Lang::Latin)
        );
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
    fn particles_follow_compounds_and_terms() {
        let d = Detector::default();
        let ko = |keys: &str| d.judge_word(keys, Lang::Latin).map(|j| j.text);
        assert_eq!(ko("readmedml"), Some("readme의".into()));
        assert_eq!(ko("Readmedml"), Some("Readme의".into()));
        assert_eq!(ko("githubdp"), Some("github에".into()));
        assert_eq!(ko("readme"), None);
    }

    #[test]
    fn korean_typos_wait_for_the_word_end() {
        let d = Detector::default();
        // 뭐 typed as ㅁㅠㅓ: abj starts no common English word.
        assert_eq!(d.judge_prefix("abj", Lang::Hangul), None);
        // 않아 typed as 암ㅎ아 is no English either.
        assert_eq!(d.judge_word("dkagdk", Lang::Hangul), None);
        // English words still switch mid-word (fork, not 래가).
        assert_eq!(d.judge_prefix("fork", Lang::Hangul), Some(Lang::Latin));
    }

    #[test]
    fn typos_show_in_the_language_meant() {
        let d = Detector::default();
        // thank and with, typed in Hangul mode with two keys swapped.
        assert_eq!(word("thakn", Lang::Hangul).as_deref(), Some("thakn"));
        assert_eq!(word("wiht", Lang::Hangul).as_deref(), Some("wiht"));
        // 안녕 and 감사합니다 with a wrong and a missing key, in Latin mode.
        assert_eq!(word("dkdsud", Lang::Latin).as_deref(), Some("앙녕"));
        assert_eq!(
            word("rkatgkqslek", Lang::Latin).as_deref(),
            Some("감ㅅ합니다")
        );
        // Typos in the mode they were meant in stay.
        assert_eq!(d.judge_word("becuase", Lang::Latin), None);
        assert_eq!(d.judge_word("dkagdk", Lang::Hangul), None);
        // Words of neither language near no common word stay too.
        assert_eq!(d.judge_word("tmux", Lang::Latin), None);
        assert_eq!(d.judge_word("nginx", Lang::Latin), None);
        // An English typo is no Japanese (again, into).
        let all = Detector::default().with_langs(Langs::of(&Lang::ALL));
        assert_eq!(all.judge_word("aagin", Lang::Latin), None);
        assert_eq!(all.judge_word("intto", Lang::Latin), None);
    }

    #[test]
    fn known_words_take_particles() {
        // 밈 is a hand-kept word; its forms with particles are Korean too.
        let d = Detector::default();
        assert_eq!(d.judge_word("aladl", Lang::Hangul), None);
        assert_eq!(d.judge_prefix("alad", Lang::Hangul), None);
        assert_eq!(
            d.judge_word("aladl", Lang::Latin).map(|j| j.text),
            Some("밈이".into())
        );
        // A particle must fit the word: 가 never follows 놈.
        assert!(d.ko_particle_rank("놈가").is_none());
        assert!(d.ko_particle_rank("놈이").is_some());
    }

    #[test]
    fn respects_disabled_pairs() {
        let all = Langs::of(&Lang::ALL);
        let no_en_ko = Detector::default().with_langs(all).with_pairs(Pairs {
            latin_hangul: false,
            ..Pairs::ALL
        });
        assert_eq!(no_en_ko.judge_word("dkssud", Lang::Latin), None);
        assert_eq!(no_en_ko.judge_word("hello", Lang::Hangul), None);
        assert_eq!(no_en_ko.alternative("rm", Lang::Latin), None);
        assert_eq!(
            no_en_ko.judge_word("arigatou", Lang::Latin).map(|j| j.lang),
            Some(Lang::Kana)
        );
        let no_en_ja = Detector::default().with_langs(all).with_pairs(Pairs {
            latin_kana: false,
            ..Pairs::ALL
        });
        assert_eq!(
            no_en_ja.judge_word("arigatou", Lang::Latin).map(|j| j.lang),
            None
        );
        assert_eq!(
            no_en_ja.judge_word("dkssud", Lang::Latin).map(|j| j.lang),
            Some(Lang::Hangul)
        );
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

    #[test]
    fn sebeolsik_reads_letters_digits_and_units() {
        let on = |korean| {
            Detector::new(
                Lexicon::global(),
                Layouts {
                    korean,
                    ..Layouts::default()
                },
            )
        };
        let text = |d: &Detector, keys: &str, lang| d.judge_word(keys, lang).map(|j| j.text);
        let s390 = crate::KoreanLayout::Sebeolsik390;
        let d = on(s390);
        let k = |text: &str| s390.decompose(text);
        // 봐 typed in Latin mode starts with ; and /.
        assert_eq!(d.judge_prefix(&k("봐"), Lang::Latin), Some(Lang::Hangul));
        // Letters and digits typed in Hangul mode, maybe with a particle.
        assert_eq!(
            text(&d, &format!("mp3{}", k("는")), Lang::Hangul).as_deref(),
            Some("mp3는")
        );
        assert_eq!(
            text(&d, &format!("sns{}", k("에")), Lang::Hangul).as_deref(),
            Some("sns에")
        );
        // AI의: capitals running into a small letter are no English case.
        assert_ne!(text(&d, "AIj8", Lang::Hangul).as_deref(), Some("AIj8"));
        // One capital typed as a final alone, and units after a number.
        assert_eq!(text(&d, "D", Lang::Hangul).as_deref(), Some("D"));
        assert_eq!(text(&d, "Mkm", Lang::Hangul).as_deref(), Some("1km"));
        assert_eq!(
            text(&d, &format!("3{}", k("시에")), Lang::Hangul).as_deref(),
            Some("3시에")
        );
        assert_eq!(text(&d, "Our", Lang::Hangul).as_deref(), Some("Our"));
        assert_eq!(
            d.digits_then_korean(&format!("fcitx5{}", k("용")))
                .map(|j| j.text)
                .as_deref(),
            Some("fcitx5용")
        );
        assert_eq!(
            d.letters_after_dot(&format!("md{}", k("에"))).as_deref(),
            Some("md에")
        );
        assert_eq!(d.letters_after_dot(&k("안녕")), None);
        // On 최종 Shift+L types 3 and Shift+K types 2.
        let d = on(crate::KoreanLayout::SebeolsikFinal);
        assert_eq!(text(&d, "LD", Lang::Hangul).as_deref(), Some("3D"));
        assert_eq!(text(&d, "Kkr", Lang::Hangul), None);
        assert_eq!(text(&d, "KUifs", Lang::Hangul), None);
    }
}
