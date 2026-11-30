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

pub struct Lexicon {
    en: HashMap<&'static str, u32>,
    en_sorted: Vec<&'static str>,
    ko: HashMap<&'static str, u32>,
    ja: HashMap<&'static str, u32>,
    /// log10 probability of each reading as a morpheme.
    ja_logp: HashMap<&'static str, f32>,
    ja_sorted: Vec<&'static str>,
    en_trigram: Vec<f32>,
    en_bigram: Vec<f32>,
    ko_model: CharModel,
    ja_model: CharModel,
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
        LEXICON.get_or_init(Lexicon::build)
    }

    fn build() -> Self {
        let mut en = HashMap::with_capacity(50_000);
        let mut en_sorted = Vec::with_capacity(50_000);
        let mut en_trigram = vec![0.0f32; LETTERS * LETTERS * LETTERS];
        let mut en_bigram = vec![0.0f32; LETTERS * LETTERS];
        for (rank, (word, count)) in parse(EN_DATA).enumerate() {
            en.insert(word, rank as u32 + 1);
            en_sorted.push(word);
            let w = weight(count);
            let mut a = 0;
            let mut b = 0;
            for c in word.chars().chain(std::iter::once(' ')) {
                let x = letter_index(c);
                en_trigram[(a * LETTERS + b) * LETTERS + x] += w;
                en_bigram[a * LETTERS + b] += w;
                a = b;
                b = x;
            }
        }
        en_sorted.sort_unstable();

        let mut ko = HashMap::with_capacity(50_000);
        let mut ko_model = CharModel::new(0.1, 11172.0, 0.6);
        for (rank, (word, count)) in parse(KO_DATA).enumerate() {
            ko.insert(word, rank as u32 + 1);
            ko_model.add(word, weight(count));
        }

        let mut ja = HashMap::with_capacity(40_000);
        let mut ja_sorted = Vec::with_capacity(40_000);
        let mut ja_model = CharModel::new(0.1, 90.0, 0.7);
        for (rank, (word, count)) in parse(JA_DATA).enumerate() {
            ja.insert(word, rank as u32 + 1);
            ja_sorted.push(word);
            ja_model.add(word, weight(count));
        }
        ja_sorted.sort_unstable();
        let ja_total: f32 = parse(JA_DATA).map(|(_, n)| n as f32).sum();
        let ja_logp = parse(JA_DATA)
            .map(|(w, n)| (w, (n as f32 / ja_total).log10()))
            .collect();

        Lexicon {
            en,
            en_sorted,
            ko,
            ja,
            ja_logp,
            ja_sorted,
            en_trigram,
            en_bigram,
            ko_model,
            ja_model,
        }
    }

    /// Frequency rank of an English word (1 is most common).
    pub fn en_rank(&self, word: &str) -> Option<u32> {
        self.en.get(word).copied()
    }

    /// Frequency rank of a Korean word (1 is most common).
    pub fn ko_rank(&self, word: &str) -> Option<u32> {
        self.ko.get(word).copied()
    }

    /// Frequency rank of a Japanese reading in hiragana (1 is most common).
    pub fn ja_rank(&self, reading: &str) -> Option<u32> {
        self.ja.get(reading).copied()
    }

    /// Number of dictionary words that start with `prefix`, capped at `cap`.
    pub fn en_prefix_count(&self, prefix: &str, cap: usize) -> usize {
        prefix_count(&self.en_sorted, prefix, cap)
    }

    /// Number of Japanese readings that start with `prefix`, capped at `cap`.
    pub fn ja_prefix_count(&self, prefix: &str, cap: usize) -> usize {
        prefix_count(&self.ja_sorted, prefix, cap)
    }

    /// Mean log10 probability per character under a letter trigram model.
    /// `complete` adds the end-of-word transition.
    pub fn en_score(&self, word: &str, complete: bool) -> f32 {
        let mut a = 0;
        let mut b = 0;
        let mut total = 0.0;
        let mut n = 0;
        let tail = if complete { Some(' ') } else { None };
        for c in word.chars().chain(tail) {
            let x = letter_index(c.to_ascii_lowercase());
            let num = self.en_trigram[(a * LETTERS + b) * LETTERS + x] + EN_SMOOTHING;
            let den = self.en_bigram[a * LETTERS + b] + EN_SMOOTHING * LETTERS as f32;
            total += (num / den).log10();
            n += 1;
            a = b;
            b = x;
        }
        if n == 0 { 0.0 } else { total / n as f32 }
    }

    /// Mean log10 probability per syllable under an interpolated bigram model.
    pub fn ko_score(&self, text: &str, complete: bool) -> f32 {
        self.ko_model.score(text, complete)
    }

    /// True when every syllable appears somewhere in the Korean word list.
    pub fn ko_known_syllables(&self, text: &str) -> bool {
        text.chars()
            .all(|c| !hangul::is_syllable(c) || self.ko_model.knows(c))
    }

    /// Mean log10 probability per kana of the best split into known morphemes.
    pub fn ja_segment_score(&self, kana: &str) -> f32 {
        const MAX_LEN: usize = 8;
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
                let p = match self.ja_logp.get(word.as_str()) {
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
        self.ja_model.score(kana, complete)
    }
}
