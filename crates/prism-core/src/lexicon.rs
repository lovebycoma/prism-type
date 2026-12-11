//! Word lists and character models built from bundled frequency lists.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::hangul;
use crate::layout::KoreanLayout;

static EN_DATA: &str = include_str!("../../../data/dict/en.txt");
// The rest of wordfreq's English list, one word per line, ranked after
// en.txt in this order (`scripts/gen-wordfreq.py`).
static EN_MORE: &str = include_str!("../../../data/dict/en-more.txt");
// Korean words from wordfreq that ko.txt lacks (`scripts/gen-wordfreq.py`).
static KO_MORE: &str = include_str!("../../../data/dict/ko-more.txt");
// Korean words of web and news text that the lists above lack, with their
// counts (`scripts/gen-ko-web.py`).
static KO_WEB: &str = include_str!("../../../data/dict/ko-web.txt");
/// Web words seen fewer times than this are scarce: common English wins.
const KO_SCARCE_COUNT: u32 = 100;
// Hand-kept lists of terms, brands, and slang; Japanese ones are readings.
static EN_EXTRA: &str = include_str!("../../../data/dict/en-extra.txt");
static KO_EXTRA: &str = include_str!("../../../data/dict/ko-extra.txt");
static JA_EXTRA: &str = include_str!("../../../data/dict/ja-extra.txt");
/// Where hand-kept words rank, unless a list ranks them higher.
const EXTRA_RANK: u32 = 5_000;
static KO_DATA: &str = include_str!("../../../data/dict/ko.txt");
static JA_DATA: &str = include_str!("../../../data/dict/ja.txt");

const LETTERS: usize = 27; // boundary + a..z
const EN_SMOOTHING: f32 = 0.05;

/// Interpolated character bigram model over a word list.
struct CharModel {
    unigram: HashMap<char, f32>,
    /// Contexts store their total under the `(c, '\0')` key.
    bigram: HashMap<(char, char), f32>,
    total: f32,
    smoothing: f32,
    alphabet: f32,
    bigram_weight: f32,
}

impl CharModel {
    fn new(smoothing: f32, alphabet: f32, bigram_weight: f32) -> Self {
        CharModel {
            unigram: HashMap::new(),
            bigram: HashMap::new(),
            total: 0.0,
            smoothing,
            alphabet,
            bigram_weight,
        }
    }

    fn add(&mut self, word: &str, w: f32) {
        let mut prev = ' ';
        for c in word.chars().chain(std::iter::once(' ')) {
            if c != ' ' {
                *self.unigram.entry(c).or_default() += w;
                self.total += w;
            }
            *self.bigram.entry((prev, c)).or_default() += w;
            *self.bigram.entry((prev, '\0')).or_default() += w;
            prev = c;
        }
    }

    /// Mean log10 probability per character. `complete` adds the end of word.
    fn score(&self, text: &str, complete: bool) -> f32 {
        let mut prev = ' ';
        let mut total = 0.0;
        let mut n = 0;
        let tail = if complete { Some(' ') } else { None };
        for c in text.chars().chain(tail) {
            let uni = if c == ' ' {
                0.05
            } else {
                (self.unigram.get(&c).copied().unwrap_or(0.0) + self.smoothing)
                    / (self.total + self.smoothing * self.alphabet)
            };
            let context = self.bigram.get(&(prev, '\0')).copied().unwrap_or(0.0);
            let bi = if context > 0.0 {
                self.bigram.get(&(prev, c)).copied().unwrap_or(0.0) / context
            } else {
                0.0
            };
            total += (self.bigram_weight * bi + (1.0 - self.bigram_weight) * uni).log10();
            n += 1;
            prev = c;
        }
        if n == 0 { 0.0 } else { total / n as f32 }
    }

    fn knows(&self, c: char) -> bool {
        self.unigram.contains_key(&c)
    }
}

/// Word lists per language. Each loads on first use, so a language whose
/// input method is not in use never costs memory or startup time.
#[derive(Default)]
pub struct Lexicon {
    en: OnceLock<English>,
    ko: OnceLock<Korean>,
    ja: OnceLock<Japanese>,
    /// Korean words as the keys that type them, one index per layout.
    /// Scarce web words have an index of their own.
    ko_keys: [OnceLock<(KeyIndex, KeyIndex)>; KoreanLayout::ALL.len()],
    /// Use only this many Korean words, to test with words the lists lack.
    ko_limit: Option<usize>,
}

/// Sorted key sequences packed into one string.
struct KeyIndex {
    text: String,
    starts: Vec<u32>,
}

impl KeyIndex {
    fn build(words: impl Iterator<Item = &'static str>, layout: KoreanLayout) -> Self {
        let mut keys: Vec<String> = words.map(|w| layout.decompose(w)).collect();
        keys.sort_unstable();
        keys.dedup();
        let mut text = String::with_capacity(keys.iter().map(String::len).sum());
        let mut starts = Vec::with_capacity(keys.len() + 1);
        for k in &keys {
            starts.push(text.len() as u32);
            text.push_str(k);
        }
        starts.push(text.len() as u32);
        KeyIndex { text, starts }
    }

    fn get(&self, i: usize) -> &str {
        &self.text[self.starts[i] as usize..self.starts[i + 1] as usize]
    }

    fn has_prefix(&self, prefix: &str) -> bool {
        let n = self.starts.len() - 1;
        let (mut lo, mut hi) = (0, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.get(mid) < prefix {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo < n && self.get(lo).starts_with(prefix)
    }
}

struct English {
    ranks: HashMap<&'static str, u32>,
    /// Words in en.txt; rarer ones come from en-more.txt.
    main: u32,
    sorted: Vec<&'static str>,
    trigram: Vec<f32>,
    bigram: Vec<f32>,
}

struct Korean {
    ranks: HashMap<&'static str, u32>,
    words: Vec<&'static str>,
    model: CharModel,
    /// Ranks from here on belong to scarce web words.
    scarce: u32,
}

struct Japanese {
    ranks: HashMap<&'static str, u32>,
    /// log10 probability of each reading as a morpheme.
    logp: HashMap<&'static str, f32>,
    sorted: Vec<&'static str>,
    model: CharModel,
}

impl English {
    fn build() -> Self {
        let mut ranks = HashMap::with_capacity(300_000);
        let mut sorted = Vec::with_capacity(50_000);
        let mut trigram = vec![0.0f32; LETTERS * LETTERS * LETTERS];
        let mut bigram = vec![0.0f32; LETTERS * LETTERS];
        for (rank, (word, count)) in parse(EN_DATA).enumerate() {
            ranks.insert(word, rank as u32 + 1);
            sorted.push(word);
            let w = weight(count);
            let mut a = 0;
            let mut b = 0;
            for c in word.chars().chain(std::iter::once(' ')) {
                let x = letter_index(c);
                trigram[(a * LETTERS + b) * LETTERS + x] += w;
                bigram[a * LETTERS + b] += w;
                a = b;
                b = x;
            }
        }
        // Rare words are known once complete, but no word in progress counts
        // on them: they stay out of the letter model and the prefix index,
        // or half of all Korean and romaji would start some English word.
        let main = sorted.len() as u32;
        for (i, word) in EN_MORE.lines().enumerate() {
            ranks.entry(word).or_insert(main + i as u32 + 1);
        }
        add_more(&mut ranks, &mut sorted, "", EN_EXTRA, |_, _| {});
        sorted.sort_unstable();
        English {
            ranks,
            main,
            sorted,
            trigram,
            bigram,
        }
    }
}

impl Korean {
    fn build(limit: Option<usize>) -> Self {
        let mut ranks = HashMap::with_capacity(240_000);
        let mut words = Vec::with_capacity(240_000);
        let mut model = CharModel::new(0.1, 11172.0, 0.6);
        for (rank, (word, count)) in parse(KO_DATA).take(limit.unwrap_or(usize::MAX)).enumerate() {
            ranks.insert(word, rank as u32 + 1);
            words.push(word);
            model.add(word, weight(count));
        }
        // A limited list stands for a lexicon that has never seen the rest.
        if limit.is_none() {
            add_more(&mut ranks, &mut words, KO_MORE, ko_extra_words(), |_, _| {});
        }
        let mut scarce = u32::MAX;
        if limit.is_none() {
            let mut rank = words.len() as u32;
            for (word, count) in parse(KO_WEB) {
                if !ranks.contains_key(word) {
                    rank += 1;
                    if count < KO_SCARCE_COUNT {
                        scarce = scarce.min(rank);
                    }
                    ranks.insert(word, rank);
                    words.push(word);
                }
            }
        }
        Korean {
            ranks,
            words,
            model,
            scarce,
        }
    }
}

impl Japanese {
    fn build() -> Self {
        let mut ranks = HashMap::with_capacity(40_000);
        let mut sorted = Vec::with_capacity(40_000);
        let mut model = CharModel::new(0.1, 90.0, 0.7);
        let entries: Vec<(&'static str, u32)> = parse(JA_DATA).collect();
        let total: f32 = entries.iter().map(|(_, n)| *n as f32).sum();
        let mut logp = HashMap::with_capacity(entries.len());
        for (rank, &(word, count)) in entries.iter().enumerate() {
            ranks.insert(word, rank as u32 + 1);
            sorted.push(word);
            model.add(word, weight(count));
            logp.insert(word, (count as f32 / total).log10());
        }
        // Added words score like main-list words of the same rank.
        let logp_at = |rank: u32| {
            let i = (rank as usize).clamp(1, entries.len()) - 1;
            (entries[i].1.max(1) as f32 / total).log10()
        };
        add_more(&mut ranks, &mut sorted, "", JA_EXTRA, |word, rank| {
            logp.insert(word, logp_at(rank));
        });
        sorted.sort_unstable();
        Japanese {
            ranks,
            logp,
            sorted,
            model,
        }
    }
}

/// Adds words from a `-more` list (`word rank`) and a hand-kept `-extra` list
/// (one word per line) that `ranks` lacks. Hand-kept words also rank at least
/// `EXTRA_RANK`. `added` sees each new or changed word with its rank.
/// Hand-kept Korean entries made of Hangul syllables only; the others are
/// phrases (see `Lexicon::ko_phrases`).
fn ko_extra_words() -> &'static str {
    static WORDS: OnceLock<String> = OnceLock::new();
    WORDS.get_or_init(|| {
        extra_lines(KO_EXTRA)
            .filter(|w| w.chars().all(crate::hangul::is_syllable))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// Hand-kept Korean entries with letters or jamo (T야, ㄹㅇㅋㅋ), matched
/// whole by the keys that type them.
pub fn ko_phrases() -> &'static [&'static str] {
    static PHRASES: OnceLock<Vec<&'static str>> = OnceLock::new();
    PHRASES.get_or_init(|| {
        extra_lines(KO_EXTRA)
            .filter(|w| !w.chars().all(crate::hangul::is_syllable))
            .collect()
    })
}

fn extra_lines(extra: &'static str) -> impl Iterator<Item = &'static str> {
    extra
        .lines()
        .map(str::trim)
        .filter(|w| !w.is_empty() && !w.starts_with('#'))
}

fn add_more(
    ranks: &mut HashMap<&'static str, u32>,
    words: &mut Vec<&'static str>,
    more: &'static str,
    extra: &'static str,
    mut added: impl FnMut(&'static str, u32),
) {
    for (word, rank) in parse(more) {
        if !ranks.contains_key(word) {
            ranks.insert(word, rank.max(1));
            words.push(word);
            added(word, rank.max(1));
        }
    }
    for word in extra_lines(extra) {
        let rank = ranks.entry(word).or_insert_with(|| {
            words.push(word);
            EXTRA_RANK
        });
        if *rank > EXTRA_RANK {
            *rank = EXTRA_RANK;
        }
        added(word, *rank);
    }
}

fn parse(data: &'static str) -> impl Iterator<Item = (&'static str, u32)> {
    data.lines().filter_map(|line| {
        let (word, count) = line.split_once(' ')?;
        Some((word, count.trim().parse().ok()?))
    })
}

fn letter_index(c: char) -> usize {
    match c {
        'a'..='z' => (c as usize - 'a' as usize) + 1,
        _ => 0,
    }
}

fn weight(count: u32) -> f32 {
    (count as f32).ln_1p()
}

fn prefix_count(sorted: &[&str], prefix: &str, cap: usize) -> usize {
    let start = sorted.partition_point(|w| *w < prefix);
    sorted[start..]
        .iter()
        .take(cap)
        .take_while(|w| w.starts_with(prefix))
        .count()
}

impl Lexicon {
    pub fn global() -> &'static Lexicon {
        static LEXICON: OnceLock<Lexicon> = OnceLock::new();
        LEXICON.get_or_init(Lexicon::default)
    }

    fn en(&self) -> &English {
        self.en.get_or_init(English::build)
    }

    fn ko(&self) -> &Korean {
        self.ko.get_or_init(|| Korean::build(self.ko_limit))
    }

    /// A lexicon with only the `n` most frequent Korean words, so tests can
    /// type the rest as words it has never seen.
    #[doc(hidden)]
    pub fn with_korean_limit(n: usize) -> Lexicon {
        Lexicon {
            ko_limit: Some(n),
            ..Lexicon::default()
        }
    }

    fn ja(&self) -> &Japanese {
        self.ja.get_or_init(Japanese::build)
    }

    /// Builds now what typing in these languages loads on first use, so the
    /// first words after the input method starts don't wait for it. Meant
    /// for a background thread; languages not asked for stay unloaded.
    pub fn warm(&self, english: bool, korean: &[KoreanLayout], japanese: bool) {
        if english {
            self.en();
            self.en_more_starts("");
        }
        for &layout in korean {
            self.ko_keys_alive(layout, "");
        }
        if japanese {
            self.ja();
            crate::romaji::reading("a");
        }
    }

    /// Which word lists are loaded, as (English, Korean, Japanese).
    pub fn loaded(&self) -> (bool, bool, bool) {
        (
            self.en.get().is_some(),
            self.ko.get().is_some(),
            self.ja.get().is_some(),
        )
    }

    /// Frequency rank of an English word (1 is most common).
    pub fn en_rank(&self, word: &str) -> Option<u32> {
        self.en().ranks.get(word).copied()
    }

    /// Like `en_rank`, without the rare words of en-more.txt, which hold
    /// many names and words of other languages.
    pub fn en_main_rank(&self, word: &str) -> Option<u32> {
        let en = self.en();
        en.ranks.get(word).copied().filter(|&r| r <= en.main)
    }

    /// True when a rare English word (en-more.txt) starts with `prefix`.
    /// Only a reason to wait for a word's end, never one to convert.
    pub fn en_more_starts(&self, prefix: &str) -> bool {
        static SORTED: OnceLock<Vec<&'static str>> = OnceLock::new();
        let sorted = SORTED.get_or_init(|| {
            let mut words: Vec<&str> = EN_MORE.lines().collect();
            words.sort_unstable();
            words
        });
        let i = sorted.partition_point(|w| *w < prefix);
        sorted.get(i).is_some_and(|w| w.starts_with(prefix))
    }

    /// Frequency rank of a Korean word (1 is most common).
    pub fn ko_rank(&self, word: &str) -> Option<u32> {
        self.ko().ranks.get(word).copied()
    }

    /// True for the rank of a Korean word that web text uses only now and
    /// then (림팩): a common English word typed with the same keys wins.
    pub fn ko_scarce(&self, rank: u32) -> bool {
        rank >= self.ko().scarce
    }

    /// Frequency rank of a Japanese reading in hiragana (1 is most common).
    pub fn ja_rank(&self, reading: &str) -> Option<u32> {
        self.ja().ranks.get(reading).copied()
    }

    /// Number of dictionary words that start with `prefix`, capped at `cap`.
    pub fn en_prefix_count(&self, prefix: &str, cap: usize) -> usize {
        prefix_count(&self.en().sorted, prefix, cap)
    }

    /// The best rank among English words that start with `prefix`.
    pub fn en_prefix_best_rank(&self, prefix: &str) -> Option<u32> {
        let en = self.en();
        let start = en.sorted.partition_point(|w| *w < prefix);
        en.sorted[start..]
            .iter()
            .take_while(|w| w.starts_with(prefix))
            .filter_map(|w| en.ranks.get(w).copied())
            .min()
    }

    /// Number of Japanese readings that start with `prefix`, capped at `cap`.
    pub fn ja_prefix_count(&self, prefix: &str, cap: usize) -> usize {
        prefix_count(&self.ja().sorted, prefix, cap)
    }

    /// Mean log10 probability per character under a letter trigram model.
    /// `complete` adds the end-of-word transition.
    pub fn en_score(&self, word: &str, complete: bool) -> f32 {
        let en = self.en();
        let mut a = 0;
        let mut b = 0;
        let mut total = 0.0;
        let mut n = 0;
        let tail = if complete { Some(' ') } else { None };
        for c in word.chars().chain(tail) {
            let x = letter_index(c.to_ascii_lowercase());
            let num = en.trigram[(a * LETTERS + b) * LETTERS + x] + EN_SMOOTHING;
            let den = en.bigram[a * LETTERS + b] + EN_SMOOTHING * LETTERS as f32;
            total += (num / den).log10();
            n += 1;
            a = b;
            b = x;
        }
        if n == 0 { 0.0 } else { total / n as f32 }
    }

    /// Mean log10 probability per syllable under an interpolated bigram model.
    pub fn ko_score(&self, text: &str, complete: bool) -> f32 {
        self.ko().model.score(text, complete)
    }

    /// True when every syllable appears somewhere in the Korean word list.
    /// True when some Korean word starts with these physical keys, so they
    /// may still become Korean. A final consonant may still move to the next
    /// syllable: `the` (솓) can become 소다.
    pub fn ko_keys_alive(&self, layout: KoreanLayout, keys: &str) -> bool {
        self.ko_keys_alive_in(layout, keys, true)
    }

    /// The same without the words web text uses only now and then: a common
    /// English word doesn't wait for those (torn, not 새구장).
    pub fn ko_keys_alive_common(&self, layout: KoreanLayout, keys: &str) -> bool {
        self.ko_keys_alive_in(layout, keys, false)
    }

    fn ko_keys_alive_in(&self, layout: KoreanLayout, keys: &str, scarce: bool) -> bool {
        let slot = KoreanLayout::ALL
            .iter()
            .position(|&l| l == layout)
            .unwrap_or(0);
        let (common, rest) = self.ko_keys[slot].get_or_init(|| {
            let ko = self.ko();
            let part = |scarce: bool| {
                let words = ko.words.iter().copied();
                KeyIndex::build(
                    words.filter(|w| (ko.ranks[w] >= ko.scarce) == scarce),
                    layout,
                )
            };
            (part(false), part(true))
        });
        // Normalize alternative keys and a late Shift release.
        let typed = layout.decompose(&layout.compose(keys).text);
        common.has_prefix(&typed) || scarce && rest.has_prefix(&typed)
    }

    pub fn ko_known_syllables(&self, text: &str) -> bool {
        let ko = self.ko();
        text.chars()
            .all(|c| !hangul::is_syllable(c) || ko.model.knows(c))
    }

    /// Mean log10 probability per kana of the best split into known morphemes.
    pub fn ja_segment_score(&self, kana: &str) -> f32 {
        const MAX_LEN: usize = 8;
        let logp = &self.ja().logp;
        const UNKNOWN: f32 = -8.0;
        let chars: Vec<char> = kana.chars().collect();
        let n = chars.len();
        if n == 0 {
            return 0.0;
        }
        let mut best = vec![f32::NEG_INFINITY; n + 1];
        best[0] = 0.0;
        let mut word = String::new();
        for end in 1..=n {
            for start in end.saturating_sub(MAX_LEN)..end {
                if best[start] == f32::NEG_INFINITY {
                    continue;
                }
                word.clear();
                word.extend(&chars[start..end]);
                let p = match logp.get(word.as_str()) {
                    Some(&p) => p,
                    None if end - start == 1 => UNKNOWN,
                    None => continue,
                };
                best[end] = best[end].max(best[start] + p);
            }
        }
        best[n] / n as f32
    }

    /// Mean log10 probability per kana under an interpolated bigram model.
    pub fn ja_score(&self, kana: &str, complete: bool) -> f32 {
        self.ja().model.score(kana, complete)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_languages_on_demand() {
        let lex = Lexicon::default();
        assert_eq!(lex.loaded(), (false, false, false));
        assert!(lex.en_rank("the").is_some());
        assert_eq!(lex.loaded(), (true, false, false));
    }
}
