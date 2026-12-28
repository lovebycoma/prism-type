//! Word lists and character models built from bundled frequency lists.

use std::collections::HashSet;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::OnceLock;

use crate::Lang;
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
// Korean words from two works of the National Institute of Korean Language
// that the lists above lack (`scripts/gen-ko-basic.py`).
static KO_BASIC: &str = include_str!("../../../data/dict/ko-basic.txt");
/// Web words seen fewer times than this are scarce: common English wins.
const KO_SCARCE_COUNT: u32 = 100;
// Hand-kept lists of terms, brands, and slang; Japanese ones are readings.
static EN_TECH: &str = include_str!("../../../data/dict/en-tech.txt");
/// Chat in initial consonants that is typed more often than the letters on
/// its keys (ㄱㅅ over rt; scripts/gen-ko-chat.py).
static KO_CHAT: &str = include_str!("../../../data/dict/ko-chat.txt");
static EN_EXTRA: &str = include_str!("../../../data/dict/en-extra.txt");
static KO_EXTRA: &str = include_str!("../../../data/dict/ko-extra.txt");
// Readings of Japanese words that ja.txt lacks (`scripts/gen-ja-more.py`).
static JA_MORE: &str = include_str!("../../../data/dict/ja-more.txt");
static JA_EXTRA: &str = include_str!("../../../data/dict/ja-extra.txt");
/// Where hand-kept words rank, unless a list ranks them higher.
const EXTRA_RANK: u32 = 5_000;
static KO_DATA: &str = include_str!("../../../data/dict/ko.txt");
static JA_DATA: &str = include_str!("../../../data/dict/ja.txt");

/// The word lists are fixed data, so the maps over them trade the standard
/// hasher's flood resistance for speed: loading and every lookup hash words.
#[derive(Default)]
struct WordHasher(u64);

impl WordHasher {
    fn mix(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for WordHasher {
    fn write(&mut self, bytes: &[u8]) {
        let (chunks, rest) = bytes.as_chunks::<8>();
        for c in chunks {
            self.mix(u64::from_le_bytes(*c));
        }
        let mut tail = [0u8; 8];
        tail[..rest.len()].copy_from_slice(rest);
        self.mix(u64::from_le_bytes(tail) ^ (rest.len() as u64) << 56);
    }

    fn write_u32(&mut self, x: u32) {
        self.mix(x as u64);
    }

    fn write_u8(&mut self, x: u8) {
        self.mix(x as u64);
    }

    fn finish(&self) -> u64 {
        // The table takes its bucket from the low bits and its tag from the top.
        self.0 ^ self.0 >> 29
    }
}

type HashMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<WordHasher>>;

fn map<K, V>(capacity: usize) -> HashMap<K, V> {
    HashMap::with_capacity_and_hasher(capacity, Default::default())
}

/// Words with their ranks, in the order they were added. A plain map
/// spends 25 bytes a bucket and doubles its buckets at a quarter million
/// words; this keeps 20 bytes a word and 4 a slot.
struct WordTable {
    /// Index + 1 into `words`, 0 for an empty slot; a power of two long.
    slots: Vec<u32>,
    words: Vec<&'static str>,
    ranks: Vec<u32>,
}

impl WordTable {
    fn new(capacity: usize) -> Self {
        WordTable {
            slots: vec![0; (capacity * 3 / 2).next_power_of_two().max(16)],
            words: Vec::with_capacity(capacity),
            ranks: Vec::with_capacity(capacity),
        }
    }

    fn hash(word: &str) -> usize {
        let mut h = WordHasher::default();
        h.write(word.as_bytes());
        h.finish() as usize
    }

    /// The word's index, or the empty slot where it belongs.
    fn find(&self, word: &str) -> Result<usize, usize> {
        let mask = self.slots.len() - 1;
        let mut slot = Self::hash(word) & mask;
        loop {
            match self.slots[slot] {
                0 => return Err(slot),
                i if self.words[i as usize - 1] == word => return Ok(i as usize - 1),
                _ => slot = (slot + 1) & mask,
            }
        }
    }

    fn get(&self, word: &str) -> Option<u32> {
        self.find(word).ok().map(|i| self.ranks[i])
    }

    fn contains(&self, word: &str) -> bool {
        self.find(word).is_ok()
    }

    /// Adds a word the table lacks, or lowers the rank of one it has; false
    /// when the word was there.
    fn add(&mut self, word: &'static str, rank: u32) -> bool {
        match self.find(word) {
            Ok(i) => {
                self.ranks[i] = self.ranks[i].min(rank);
                false
            }
            Err(slot) => {
                self.words.push(word);
                self.ranks.push(rank);
                self.slots[slot] = self.words.len() as u32;
                if self.words.len() * 4 > self.slots.len() * 3 {
                    self.grow();
                }
                true
            }
        }
    }

    fn grow(&mut self) {
        self.slots = vec![0; self.slots.len() * 2];
        let mask = self.slots.len() - 1;
        for (i, word) in self.words.iter().enumerate() {
            let mut slot = Self::hash(word) & mask;
            while self.slots[slot] != 0 {
                slot = (slot + 1) & mask;
            }
            self.slots[slot] = i as u32 + 1;
        }
    }
}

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
            unigram: map(0),
            bigram: map(0),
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
    /// The same for keyboards read from a file, kept for the process's life.
    ko_keys_read: std::sync::Mutex<Vec<(KoreanLayout, &'static KeyIndexes)>>,
    /// Japanese words as the romaji that types them, with their ranks.
    ja_romaji: OnceLock<RomajiIndex>,
    /// Use only this many Korean words, to test with words the lists lack.
    ko_limit: Option<usize>,
}

/// Japanese readings spelled in romaji, sorted and packed into one string.
struct RomajiIndex {
    text: String,
    /// Where each spelling starts, and its word's rank.
    entries: Vec<(u32, u32)>,
}

impl RomajiIndex {
    fn build(ja: &Japanese) -> Self {
        let mut spelled: Vec<(String, u32)> = ja
            .sorted
            .iter()
            .filter_map(|w| Some((crate::romaji::romaji(w), ja.ranks.get(w)?)))
            .filter(|(r, _)| r.is_ascii())
            .collect();
        spelled.sort_unstable();
        let mut text = String::with_capacity(spelled.iter().map(|(r, _)| r.len()).sum());
        let mut entries = Vec::with_capacity(spelled.len() + 1);
        for (r, rank) in &spelled {
            entries.push((text.len() as u32, *rank));
            text.push_str(r);
        }
        entries.push((text.len() as u32, 0));
        RomajiIndex { text, entries }
    }

    fn get(&self, i: usize) -> &str {
        &self.text[self.entries[i].0 as usize..self.entries[i + 1].0 as usize]
    }

    /// The best rank among the words whose spelling starts with `prefix`.
    fn best_rank(&self, prefix: &str) -> Option<u32> {
        let n = self.entries.len() - 1;
        let (mut lo, mut hi) = (0, n);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.get(mid) < prefix {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        (lo..n)
            .take_while(|&i| self.get(i).starts_with(prefix))
            .map(|i| self.entries[i].1)
            .min()
    }
}

/// The common Korean words and the scarce ones, as keys.
type KeyIndexes = (KeyIndex, KeyIndex);

/// Sorted key sequences packed into one string.
struct KeyIndex {
    text: String,
    starts: Vec<u32>,
}

impl KeyIndex {
    fn build(words: &[&'static str], layout: KoreanLayout) -> Self {
        // All keys go into one buffer; sorting moves only their spans.
        let mut all = String::with_capacity(words.iter().map(|w| w.len()).sum());
        let mut spans: Vec<(u32, u32)> = Vec::with_capacity(words.len());
        for w in words {
            let start = all.len() as u32;
            all.push_str(&layout.decompose(w));
            spans.push((start, all.len() as u32));
        }
        let key = |&(a, b): &(u32, u32)| &all.as_bytes()[a as usize..b as usize];
        spans.sort_unstable_by(|a, b| key(a).cmp(key(b)));
        spans.dedup_by(|a, b| key(a) == key(b));
        let mut text = String::with_capacity(all.len());
        let mut starts = Vec::with_capacity(spans.len() + 1);
        for &(a, b) in &spans {
            starts.push(text.len() as u32);
            text.push_str(&all[a as usize..b as usize]);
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
    ranks: WordTable,
    /// Words in en.txt; rarer ones come from en-more.txt.
    main: u32,
    /// Ranks from here on belong to the technical terms of en-tech.txt.
    tech: u32,
    sorted: Vec<&'static str>,
    trigram: Vec<f32>,
    bigram: Vec<f32>,
}

struct Korean {
    ranks: WordTable,
    model: CharModel,
    /// Ranks from here on belong to web words missing from the other lists.
    web: u32,
    /// Ranks from here on belong to scarce web words.
    scarce: u32,
    /// Where those words start in the table.
    scarce_at: usize,
    /// Where the words of ko-basic.txt start in the table. They count once
    /// complete, like the rare English words: a word in progress waits for
    /// none of them.
    uncounted_at: usize,
    /// Ranks of words that only comments supply, ascending.
    chat: Vec<u32>,
}

struct Japanese {
    ranks: WordTable,
    /// Where the words of ja-more.txt start in the table.
    uncounted_at: usize,
    /// log10 probability of each reading as a morpheme.
    logp: HashMap<&'static str, f32>,
    sorted: Vec<&'static str>,
    model: CharModel,
}

impl English {
    fn build() -> Self {
        let mut ranks = WordTable::new(260_000);
        let mut sorted = Vec::with_capacity(50_000);
        let mut trigram = vec![0.0f32; LETTERS * LETTERS * LETTERS];
        let mut bigram = vec![0.0f32; LETTERS * LETTERS];
        for (rank, (word, count)) in parse(EN_DATA).enumerate() {
            ranks.add(word, rank as u32 + 1);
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
            if !ranks.contains(word) {
                ranks.add(word, main + i as u32 + 1);
            }
        }
        // Technical terms rank last and count once complete, like the rare
        // words; unlike those, a Korean particle may follow them (webp로).
        let tech = main + EN_MORE.lines().count() as u32 + 1;
        for (i, word) in EN_TECH.lines().enumerate() {
            if !ranks.contains(word) {
                ranks.add(word, tech + i as u32);
            }
        }
        // Words that are also in en-more.txt aren't in the prefix index yet
        // (gitlab).
        add_more(&mut ranks, "", EN_EXTRA, |word, _, _| {
            sorted.push(word);
        });
        sorted.sort_unstable();
        sorted.dedup();
        English {
            ranks,
            main,
            tech,
            sorted,
            trigram,
            bigram,
        }
    }
}

impl Korean {
    fn build(limit: Option<usize>) -> Self {
        let mut ranks = WordTable::new(270_000);
        let mut model = CharModel::new(0.1, 11172.0, 0.6);
        for (rank, (word, count)) in parse(KO_DATA).take(limit.unwrap_or(usize::MAX)).enumerate() {
            ranks.add(word, rank as u32 + 1);
            model.add(word, weight(count));
        }
        // A limited list stands for a lexicon that has never seen the rest.
        if limit.is_none() {
            add_more(&mut ranks, KO_MORE, ko_extra_words(), |_, _, _| {});
        }
        let mut scarce = u32::MAX;
        let mut scarce_at = usize::MAX;
        let mut web = u32::MAX;
        let mut chat = Vec::new();
        if limit.is_none() {
            web = ranks.words.len() as u32 + 1;
            for line in KO_WEB.lines() {
                let mut fields = line.split(' ');
                let (Some(word), Some(count)) = (fields.next(), fields.next()) else {
                    continue;
                };
                let Ok(count) = count.parse::<u32>() else {
                    continue;
                };
                let at = ranks.words.len();
                let rank = at as u32 + 1;
                if ranks.add(word, u32::MAX) {
                    ranks.ranks[at] = rank;
                    if fields.next() == Some("c") {
                        chat.push(rank);
                    }
                    if count < KO_SCARCE_COUNT && scarce == u32::MAX {
                        scarce = rank;
                        scarce_at = at;
                    }
                }
            }
        }
        let uncounted_at = ranks.words.len();
        if limit.is_none() {
            for word in KO_BASIC.lines() {
                ranks.add(word, ranks.words.len() as u32 + 1);
            }
        }
        let scarce_at = scarce_at.min(uncounted_at);
        Korean {
            ranks,
            model,
            web,
            scarce,
            scarce_at,
            uncounted_at,
            chat,
        }
    }
}

impl Japanese {
    fn build() -> Self {
        let mut ranks = WordTable::new(90_000);
        let mut sorted = Vec::with_capacity(60_000);
        let mut model = CharModel::new(0.1, 90.0, 0.7);
        let entries: Vec<(&'static str, u32)> = parse(JA_DATA).collect();
        let total: f32 = entries.iter().map(|(_, n)| *n as f32).sum();
        let mut logp = map(entries.len());
        for (rank, &(word, count)) in entries.iter().enumerate() {
            ranks.add(word, rank as u32 + 1);
            sorted.push(word);
            model.add(word, weight(count));
            logp.insert(word, (count as f32 / total).log10());
        }
        // Added words score like main-list words of the same rank.
        let logp_at = |rank: u32| {
            let i = (rank as usize).clamp(1, entries.len()) - 1;
            (entries[i].1.max(1) as f32 / total).log10()
        };
        add_more(&mut ranks, "", JA_EXTRA, |word, rank, new| {
            if new {
                sorted.push(word);
            }
            logp.insert(word, logp_at(rank));
        });
        // These count once complete, like the rare English words.
        let uncounted_at = ranks.words.len();
        for word in JA_MORE.lines() {
            ranks.add(word, ranks.words.len() as u32 + 1);
        }
        sorted.sort_unstable();
        Japanese {
            ranks,
            uncounted_at,
            logp,
            sorted,
            model,
        }
    }
}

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

/// Adds words from a `-more` list (`word rank`) and a hand-kept `-extra` list
/// (one word per line) that `ranks` lacks. Hand-kept words also rank at least
/// `EXTRA_RANK`. `added` sees each new or changed word with its rank.
fn add_more(
    ranks: &mut WordTable,
    more: &'static str,
    extra: &'static str,
    mut added: impl FnMut(&'static str, u32, bool),
) {
    for (word, rank) in parse(more) {
        if !ranks.contains(word) {
            ranks.add(word, rank.max(1));
            added(word, rank.max(1), true);
        }
    }
    for word in extra_lines(extra) {
        let new = ranks.add(word, EXTRA_RANK);
        added(word, ranks.get(word).unwrap_or(EXTRA_RANK), new);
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
        // The languages share nothing, so each loads on a thread of its own.
        std::thread::scope(|s| {
            if english {
                s.spawn(|| {
                    self.en();
                });
                s.spawn(|| self.en_more_starts(""));
            }
            if japanese {
                s.spawn(|| {
                    self.ja();
                    crate::romaji::reading("a");
                    self.ja_romaji_best_rank("a");
                });
            }
            for &layout in korean {
                self.ko_keys_alive(layout, "");
            }
            // The context tables only matter when both languages are in use.
            for (on, lang) in [(!korean.is_empty(), Lang::Hangul), (japanese, Lang::Kana)] {
                if english && on {
                    s.spawn(move || crate::context::table(lang));
                }
            }
        });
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
        self.en().ranks.get(word)
    }

    /// Like `en_rank`, without the rare words of en-more.txt, which hold
    /// many names and words of other languages.
    pub fn en_main_rank(&self, word: &str) -> Option<u32> {
        let en = self.en();
        en.ranks.get(word).filter(|&r| r <= en.main)
    }

    /// True for a technical term of en-tech.txt (webp, zstd).
    pub fn en_tech(&self, word: &str) -> bool {
        let en = self.en();
        en.ranks.get(word).is_some_and(|r| r >= en.tech)
    }

    /// True when a rare English word or term (en-more.txt, en-tech.txt)
    /// starts with `prefix`. Only a reason to wait for a word's end, never
    /// one to convert.
    pub fn en_more_starts(&self, prefix: &str) -> bool {
        static SORTED: OnceLock<Vec<&'static str>> = OnceLock::new();
        let sorted = SORTED.get_or_init(|| {
            let mut words: Vec<&str> = EN_MORE.lines().chain(EN_TECH.lines()).collect();
            words.sort_unstable();
            words
        });
        let i = sorted.partition_point(|w| *w < prefix);
        sorted.get(i).is_some_and(|w| w.starts_with(prefix))
    }

    /// Frequency rank of a Korean word (1 is most common).
    pub fn ko_rank(&self, word: &str) -> Option<u32> {
        self.ko().ranks.get(word)
    }

    /// True for chat in initial consonants that people type more often than
    /// the letters on the same keys (ㄱㅅ, not ㅅㅍ, whose keys spell tv).
    pub fn ko_jamo_chat(&self, jamo: &str) -> bool {
        static CHAT: OnceLock<HashSet<&'static str>> = OnceLock::new();
        CHAT.get_or_init(|| {
            KO_CHAT
                .lines()
                .filter_map(|line| line.split(' ').next())
                .collect()
        })
        .contains(jamo)
    }

    /// True for the rank of a Korean word that only comments supply: it
    /// converts like any word, but word suggestions don't count it as one.
    pub fn ko_chat(&self, rank: u32) -> bool {
        self.ko().chat.binary_search(&rank).is_ok()
    }

    /// True for the rank of a Korean word that is common on the web but
    /// missing from the other lists (앱). It ranks low because of the list it
    /// comes from, not because it is rare.
    pub fn ko_web_common(&self, rank: u32) -> bool {
        (self.ko().web..self.ko().scarce).contains(&rank)
    }

    /// True for the rank of a Korean word that web text uses only now and
    /// then (림팩): a common English word typed with the same keys wins.
    pub fn ko_scarce(&self, rank: u32) -> bool {
        rank >= self.ko().scarce
    }

    /// True for the rank of a word of ja-more.txt: nothing says how often
    /// text uses it.
    pub fn ja_uncounted(&self, rank: u32) -> bool {
        rank as usize > self.ja().uncounted_at
    }

    /// True for the rank of a word of ko-basic.txt: nothing says how often
    /// text uses it.
    pub fn ko_uncounted(&self, rank: u32) -> bool {
        rank as usize > self.ko().uncounted_at
    }

    /// Frequency rank of a Japanese reading in hiragana (1 is most common).
    pub fn ja_rank(&self, reading: &str) -> Option<u32> {
        self.ja().ranks.get(reading)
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
            .filter_map(|w| en.ranks.get(w))
            .min()
    }

    /// The best rank among Japanese words whose romaji starts with
    /// `prefix`, spelled the way `romaji::romaji` does.
    pub fn ja_romaji_best_rank(&self, prefix: &str) -> Option<u32> {
        self.ja_romaji
            .get_or_init(|| RomajiIndex::build(self.ja()))
            .best_rank(prefix)
    }

    /// The best rank among Japanese readings that are `kana` and one more
    /// character (まってい for まって): a form the list splits differently.
    pub fn ja_one_longer_rank(&self, kana: &str) -> Option<u32> {
        let ja = self.ja();
        let len = kana.chars().count() + 1;
        let start = ja.sorted.partition_point(|w| *w < kana);
        ja.sorted[start..]
            .iter()
            .take_while(|w| w.starts_with(kana))
            .filter(|w| w.chars().count() == len)
            .filter_map(|w| ja.ranks.get(w))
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
        // Keys are indexed as the keyboard reads them on QWERTY, so a
        // remapped one shares its index.
        let keys = &layout.base_keys(keys);
        let layout = layout.kind();
        let build = || {
            let ko = self.ko();
            let (common, scarce) = ko.ranks.words[..ko.uncounted_at].split_at(ko.scarce_at);
            std::thread::scope(|s| {
                let rest = s.spawn(|| KeyIndex::build(scarce, layout));
                let common = KeyIndex::build(common, layout);
                let rest = rest.join().unwrap_or_else(|_| KeyIndex::build(&[], layout));
                (common, rest)
            })
        };
        let (common, rest) = match KoreanLayout::ALL.iter().position(|&l| l == layout) {
            Some(slot) => self.ko_keys[slot].get_or_init(build),
            // A keyboard read from a file (Semoe) is indexed when first used.
            None => {
                let mut read = self.ko_keys_read.lock().unwrap_or_else(|e| e.into_inner());
                match read.iter().find(|(l, _)| *l == layout) {
                    Some((_, index)) => *index,
                    None => {
                        let index: &'static KeyIndexes = Box::leak(Box::new(build()));
                        read.push((layout, index));
                        index
                    }
                }
            }
        };
        // Normalize alternative keys and a late Shift release.
        let typed = layout.decompose(&layout.compose(keys).text);
        common.has_prefix(&typed) || scarce && rest.has_prefix(&typed)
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

    #[test]
    fn dictionary_words_count_only_when_complete() {
        let lex = Lexicon::default();
        // Words of dictionaries, without a count of their use.
        let ko = lex.ko_rank("문풍지를").unwrap();
        let ja = lex.ja_rank("あけましておめでとう").unwrap();
        assert!(lex.ko_uncounted(ko) && lex.ja_uncounted(ja));
        assert!(!lex.ko_uncounted(lex.ko_rank("안녕").unwrap()));
        assert!(!lex.ja_uncounted(lex.ja_rank("ありがとう").unwrap()));
    }
}
