//! Word lists and character models built from bundled frequency lists.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::hangul;

static EN_DATA: &str = include_str!("../../../data/dict/en.txt");
static KO_DATA: &str = include_str!("../../../data/dict/ko.txt");

const LETTERS: usize = 27; // boundary + a..z
const EN_SMOOTHING: f32 = 0.05;
const KO_SMOOTHING: f32 = 0.1;
const HANGUL_SYLLABLES: f32 = 11172.0;
const KO_BIGRAM_WEIGHT: f32 = 0.6;

pub struct Lexicon {
    en: HashMap<&'static str, u32>,
    en_sorted: Vec<&'static str>,
    ko: HashMap<&'static str, u32>,
    en_trigram: Vec<f32>,
    en_bigram: Vec<f32>,
    ko_unigram: HashMap<char, f32>,
    ko_bigram: HashMap<(char, char), f32>,
    ko_total: f32,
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
        let mut ko_unigram: HashMap<char, f32> = HashMap::with_capacity(3000);
        let mut ko_bigram: HashMap<(char, char), f32> = HashMap::with_capacity(60_000);
        let mut ko_total = 0.0;
        for (rank, (word, count)) in parse(KO_DATA).enumerate() {
            ko.insert(word, rank as u32 + 1);
            let w = weight(count);
            let mut prev = ' ';
            for c in word.chars().chain(std::iter::once(' ')) {
                if c != ' ' {
                    *ko_unigram.entry(c).or_default() += w;
                    ko_total += w;
                }
                *ko_bigram.entry((prev, c)).or_default() += w;
                prev = c;
            }
        }
        // Bigram contexts store their total under the (c, '\0') key.
        let contexts: Vec<(char, f32)> = {
            let mut sums: HashMap<char, f32> = HashMap::new();
            for (&(a, _), &n) in &ko_bigram {
                *sums.entry(a).or_default() += n;
            }
            sums.into_iter().collect()
        };
        for (a, n) in contexts {
            ko_bigram.insert((a, '\0'), n);
        }

        Lexicon {
            en,
            en_sorted,
            ko,
            en_trigram,
            en_bigram,
            ko_unigram,
            ko_bigram,
            ko_total,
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

    /// Number of dictionary words that start with `prefix`, capped at `cap`.
    pub fn en_prefix_count(&self, prefix: &str, cap: usize) -> usize {
        let start = self.en_sorted.partition_point(|w| *w < prefix);
        self.en_sorted[start..]
            .iter()
            .take(cap)
            .take_while(|w| w.starts_with(prefix))
            .count()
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
        let mut prev = ' ';
        let mut total = 0.0;
        let mut n = 0;
        let tail = if complete { Some(' ') } else { None };
        for c in text.chars().chain(tail) {
            let uni = if c == ' ' {
                0.05
            } else {
                (self.ko_unigram.get(&c).copied().unwrap_or(0.0) + KO_SMOOTHING)
                    / (self.ko_total + KO_SMOOTHING * HANGUL_SYLLABLES)
            };
            let context = self.ko_bigram.get(&(prev, '\0')).copied().unwrap_or(0.0);
            let bi = if context > 0.0 {
                self.ko_bigram.get(&(prev, c)).copied().unwrap_or(0.0) / context
            } else {
                0.0
            };
            total += (KO_BIGRAM_WEIGHT * bi + (1.0 - KO_BIGRAM_WEIGHT) * uni).log10();
            n += 1;
            prev = c;
        }
        if n == 0 { 0.0 } else { total / n as f32 }
    }

    /// True when every syllable appears somewhere in the Korean word list.
    pub fn ko_known_syllables(&self, text: &str) -> bool {
        text.chars()
            .all(|c| !hangul::is_syllable(c) || self.ko_unigram.contains_key(&c))
    }
}
