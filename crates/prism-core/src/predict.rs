//! Next-word suggestions from word pairs learned while typing.
//!
//! Words are the text between spaces, so Korean pairs are whole eojeol
//! (`밥을` → `먹었어`). A sentence start counts as a word of its own, so the
//! first word of a sentence can be suggested too.

use std::collections::HashMap;

use crate::lexicon::Lexicon;

/// Stands for the start of a sentence in a pair.
const START: &str = "^";
/// Pairs kept before rare ones are dropped.
const MAX_PAIRS: usize = 30_000;
/// A word in no dictionary is suggested only after this many uses, so typos
/// don't come back.
const UNKNOWN_MIN_COUNT: u32 = 2;

/// The text before the cursor, read as a place to suggest the next word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// The previous word, normalized, or `^` at a sentence start.
    prev: String,
    /// The word before it, the same way, for learning the pair that ends here.
    before: Option<String>,
    /// The last word as typed.
    last: String,
}

impl Context {
    /// Reads text that ends with a space after a word. Returns `None` when
    /// there is nothing to suggest after, such as code, numbers, or a line
    /// that is empty so far.
    pub fn parse(before_cursor: &str) -> Option<Context> {
        let line = before_cursor.rsplit('\n').next().unwrap_or("");
        let trimmed = line.strip_suffix(' ')?;
        let mut tokens = trimmed.split_whitespace().rev();
        let last = tokens.next()?;
        let (word, ends) = token(last)?;
        if ends {
            return Some(Context {
                prev: START.into(),
                before: None,
                last: String::new(),
            });
        }
        let before = match tokens.next() {
            None => Some(START.to_string()),
            Some(t) => match token(t) {
                Some((_, true)) => Some(START.to_string()),
                Some((w, false)) => Some(normalize(&w)),
                None => None,
            },
        };
        Some(Context {
            prev: normalize(&word),
            before,
            last: word,
        })
    }

    /// True at the start of a sentence, where English suggestions are capitalized.
    pub fn sentence_start(&self) -> bool {
        self.prev == START
    }
}

/// A word with trailing commas and quotes removed, and whether it ends a sentence.
fn token(raw: &str) -> Option<(String, bool)> {
    let ends = raw.ends_with(['.', '!', '?', '。', '！', '？', '…']);
    let word = raw.trim_matches(|c: char| !c.is_alphabetic() && c != '\'');
    let word = word.trim_matches('\'');
    if word.is_empty() || !word.chars().all(|c| c.is_alphabetic() || c == '\'') {
        return None;
    }
    // Only Latin and Hangul words; other scripts have their own input methods.
    if !word
        .chars()
        .all(|c| c.is_ascii_alphabetic() || c == '\'' || crate::hangul::is_syllable(c))
    {
        return None;
    }
    Some((word.to_string(), ends))
}

fn normalize(word: &str) -> String {
    word.to_lowercase()
}

/// Word pairs with how often the second word followed the first.
#[derive(Debug, Clone, Default)]
pub struct WordPairs {
    next: HashMap<String, HashMap<String, u32>>,
    len: usize,
    changes: usize,
    /// The day each pair was last seen, by `prev\tnext`.
    days: crate::session::Days,
}

impl WordPairs {
    /// Reads `prev\tnext\tcount` lines.
    pub fn parse(text: &str) -> Self {
        let mut pairs = WordPairs::default();
        for line in text.lines() {
            let mut fields = line.split('\t');
            let (Some(prev), Some(next), Some(count)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let Ok(count) = count.trim().parse::<u32>() else {
                continue;
            };
            if prev.is_empty() || next.is_empty() || count == 0 {
                continue;
            }
            pairs.add(prev, next, count);
            pairs.days.read(&format!("{prev}\t{next}"), fields.next());
        }
        pairs.changes = 0;
        pairs
    }

    pub fn serialize(&self) -> String {
        let mut lines: Vec<(&str, &str, u32)> = self
            .next
            .iter()
            .flat_map(|(p, m)| m.iter().map(move |(n, &c)| (p.as_str(), n.as_str(), c)))
            .collect();
        lines.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(b.0)).then(a.1.cmp(b.1)));
        lines
            .iter()
            .map(|(p, n, c)| {
                let day = self.days.column(&format!("{p}\t{n}"));
                format!("{p}\t{n}\t{c}{day}\n")
            })
            .collect()
    }

    /// Counts as a change to save, for days that were filled in.
    pub fn touched(&mut self) {
        self.changes += 1;
    }

    pub fn set_today(&mut self, day: u32) {
        self.days.set_today(day);
    }

    /// Forgets pairs that went unseen: those seen once after `learning`
    /// days, the others after `learned` days; 0 keeps them. Returns how
    /// many went.
    pub fn forget_unused(&mut self, learning: u32, learned: u32) -> usize {
        let days = &mut self.days;
        let mut gone = 0;
        for (prev, m) in &mut self.next {
            m.retain(|next, count| {
                let key = format!("{prev}\t{next}");
                let old = days.unused(&key, if *count >= 2 { learned } else { learning });
                if old {
                    days.remove(&key);
                    gone += 1;
                }
                !old
            });
        }
        self.next.retain(|_, m| !m.is_empty());
        self.len -= gone;
        self.changes += gone;
        gone
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Changes since the pairs were read or last marked saved.
    pub fn changes(&self) -> usize {
        self.changes
    }

    pub fn saved(&mut self) {
        self.changes = 0;
    }

    fn add(&mut self, prev: &str, next: &str, count: u32) {
        let slot = self
            .next
            .entry(prev.to_string())
            .or_default()
            .entry(next.to_string())
            .or_insert(0);
        if *slot == 0 {
            self.len += 1;
        }
        *slot = slot.saturating_add(count);
        self.changes += 1;
        self.days.touch(&format!("{prev}\t{next}"));
    }

    /// Learns the pair that ends at `context`: the word before the last one
    /// (or a sentence start) followed by the last word.
    pub fn learn(&mut self, context: &Context) {
        let Some(before) = &context.before else {
            return;
        };
        if context.last.is_empty() {
            return;
        }
        let word = stored_form(&context.last, before == START);
        self.add(before, &word, 1);
        if self.len > MAX_PAIRS {
            self.prune();
        }
    }

    /// Drops pairs seen once, and halves the rest when that is not enough,
    /// so old habits fade.
    fn prune(&mut self) {
        while self.len > MAX_PAIRS * 3 / 4 {
            for m in self.next.values_mut() {
                m.retain(|_, c| *c >= 2);
            }
            self.next.retain(|_, m| !m.is_empty());
            self.len = self.next.values().map(HashMap::len).sum();
            if self.len > MAX_PAIRS * 3 / 4 {
                for c in self.next.values_mut().flat_map(|m| m.values_mut()) {
                    *c = (*c / 2).max(1);
                }
            }
        }
        self.changes += 1;
    }

    /// Up to `count` words that often follow `context`, best first.
    pub fn suggest(&self, context: &Context, count: usize, lex: &Lexicon) -> Vec<String> {
        let Some(next) = self.next.get(&context.prev) else {
            return Vec::new();
        };
        let mut words: Vec<(&str, u32, u32)> = next
            .iter()
            .filter_map(|(w, &c)| {
                let rank = dictionary_rank(w, lex);
                (rank.is_some() || c >= UNKNOWN_MIN_COUNT)
                    .then(|| (w.as_str(), c, rank.unwrap_or(u32::MAX)))
            })
            .collect();
        words.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)).then(a.0.cmp(b.0)));
        words
            .into_iter()
            .take(count)
            .map(|(w, _, _)| {
                if context.sentence_start() {
                    capitalize(w)
                } else {
                    w.to_string()
                }
            })
            .collect()
    }

    /// Forgets every pair that suggests `word`.
    pub fn forget(&mut self, word: &str) {
        for m in self.next.values_mut() {
            if m.remove(word).is_some() {
                self.len -= 1;
                self.changes += 1;
            }
        }
        self.next.retain(|_, m| !m.is_empty());
    }
}

fn dictionary_rank(word: &str, lex: &Lexicon) -> Option<u32> {
    if word.chars().all(|c| c.is_ascii_alphabetic() || c == '\'') {
        lex.en_rank(&word.to_ascii_lowercase())
    } else {
        lex.ko_rank(word).filter(|&rank| !lex.ko_chat(rank))
    }
}

/// The word as it is stored: a capital that only marks a sentence start goes.
fn stored_form(word: &str, sentence_start: bool) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let rest = chars.as_str();
    if sentence_start
        && first.is_ascii_uppercase()
        && !rest.chars().any(|c| c.is_ascii_uppercase())
        && word != "I"
    {
        format!("{}{rest}", first.to_ascii_lowercase())
    } else {
        word.to_string()
    }
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn learn(pairs: &mut WordPairs, text: &str) {
        let mut typed = String::new();
        for word in text.split(' ') {
            typed.push_str(word);
            typed.push(' ');
            if let Some(c) = Context::parse(&typed) {
                pairs.learn(&c);
            }
        }
    }

    #[test]
    fn reads_the_context() {
        let c = Context::parse("I love ").unwrap();
        assert_eq!((c.prev.as_str(), c.before.as_deref()), ("love", Some("i")));
        assert!(Context::parse("Done. ").unwrap().sentence_start());
        assert_eq!(Context::parse("Hello").map(|c| c.prev), None);
        assert_eq!(Context::parse("x = 3 "), None);
        assert_eq!(Context::parse("first\n "), None);
        let c = Context::parse("오늘은, ").unwrap();
        assert_eq!(
            (c.prev.as_str(), c.before.as_deref()),
            ("오늘은", Some("^"))
        );
    }

    #[test]
    fn suggests_words_that_followed() {
        let lex = Lexicon::global();
        let mut pairs = WordPairs::default();
        learn(
            &mut pairs,
            "Thank you very much. Thank you so much. Thank you very much.",
        );
        let after = |p: &WordPairs, text: &str| p.suggest(&Context::parse(text).unwrap(), 3, lex);
        assert_eq!(after(&pairs, "you "), vec!["very", "so"]);
        assert_eq!(after(&pairs, "Ok. "), vec!["Thank"]);
        assert!(after(&pairs, "nothing ").is_empty());

        learn(&mut pairs, "밥을 먹었어 밥을 먹었어 밥을 했어");
        assert_eq!(after(&pairs, "밥을 "), vec!["먹었어", "했어"]);
    }

    #[test]
    fn hides_unknown_words_seen_once() {
        let lex = Lexicon::global();
        let mut pairs = WordPairs::default();
        learn(&mut pairs, "see zzq");
        let c = Context::parse("see ").unwrap();
        assert!(pairs.suggest(&c, 3, lex).is_empty());
        learn(&mut pairs, "see zzq");
        assert_eq!(pairs.suggest(&c, 3, lex), vec!["zzq"]);
        pairs.forget("zzq");
        assert!(pairs.suggest(&c, 3, lex).is_empty());
    }

    #[test]
    fn round_trips() {
        let mut pairs = WordPairs::default();
        learn(&mut pairs, "good morning good night good morning");
        let back = WordPairs::parse(&pairs.serialize());
        assert_eq!(back.serialize(), pairs.serialize());
        assert_eq!(back.changes(), 0);
    }

    #[test]
    fn stays_small() {
        let mut pairs = WordPairs::default();
        for i in 0..MAX_PAIRS + 10 {
            pairs.add("a", &format!("w{i}"), 1);
            if pairs.len > MAX_PAIRS {
                pairs.prune();
            }
        }
        assert!(pairs.len <= MAX_PAIRS);
    }

    #[test]
    fn words_only_comments_supply_are_no_dictionary_words_here() {
        let lex = Lexicon::global();
        // Slang the comments added: it converts, but is not suggested early.
        let rank = lex.ko_rank("가즈아").expect("listed");
        assert!(lex.ko_chat(rank));
        assert_eq!(dictionary_rank("가즈아", lex), None);
        assert!(dictionary_rank("밝혔다", lex).is_some());
    }
    #[test]
    fn pairs_unseen_for_long_are_forgotten() {
        let mut pairs = WordPairs::parse("a\tb\t1\t10\na\tc\t5\t10\nx\ty\t1\n");
        pairs.set_today(50);
        // Seen once: after 30 days. The pair without a day starts today.
        assert_eq!(pairs.forget_unused(30, 0), 1);
        assert_eq!(pairs.len, 2);
        assert_eq!(pairs.serialize(), "a\tc\t5\t10\nx\ty\t1\t50\n");
        pairs.set_today(200);
        assert_eq!(pairs.forget_unused(30, 100), 2);
        assert_eq!(pairs.len, 0);
    }
}
