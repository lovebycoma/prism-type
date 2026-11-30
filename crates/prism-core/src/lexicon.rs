//! Word lists and character models built from bundled frequency lists.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::hangul;

static EN_DATA: &str = include_str!("../../../data/dict/en.txt");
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
}

struct English {
    ranks: HashMap<&'static str, u32>,
    sorted: Vec<&'static str>,
    trigram: Vec<f32>,
    bigram: Vec<f32>,
}

struct Korean {
    ranks: HashMap<&'static str, u32>,
    model: CharModel,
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
        let mut ranks = HashMap::with_capacity(50_000);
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
        sorted.sort_unstable();
        English {
            ranks,
            sorted,
            trigram,
            bigram,
        }
    }
}

impl Korean {
    fn build() -> Self {
        let mut ranks = HashMap::with_capacity(50_000);
        let mut model = CharModel::new(0.1, 11172.0, 0.6);
        for (rank, (word, count)) in parse(KO_DATA).enumerate() {
            ranks.insert(word, rank as u32 + 1);
            model.add(word, weight(count));
        }
        Korean { ranks, model }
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
        sorted.sort_unstable();
        Japanese {
            ranks,
            logp,
            sorted,
            model,
        }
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
        self.ko.get_or_init(Korean::build)
    }

    fn ja(&self) -> &Japanese {
        self.ja.get_or_init(Japanese::build)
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

    /// Frequency rank of a Korean word (1 is most common).
    pub fn ko_rank(&self, word: &str) -> Option<u32> {
        self.ko().ranks.get(word).copied()
    }

    /// Frequency rank of a Japanese reading in hiragana (1 is most common).
    pub fn ja_rank(&self, reading: &str) -> Option<u32> {
        self.ja().ranks.get(reading).copied()
    }

    /// Number of dictionary words that start with `prefix`, capped at `cap`.
    pub fn en_prefix_count(&self, prefix: &str, cap: usize) -> usize {
        prefix_count(&self.en().sorted, prefix, cap)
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
