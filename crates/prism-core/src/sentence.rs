//! A sentence snippet being typed: `;today date yyyymmdd`, ended by
//! Enter. Spaces belong to it, so it keeps its own keys, which the session
//! reads as words at the end.

use crate::Lang;
use crate::layout::Layouts;
use crate::snippet::Word;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    Typed(char, Lang),
    /// A character left on screen whose keys are gone (the rest of a
    /// syllable Backspace broke).
    Text(char),
    /// The Hangul engine committed its syllable here (a Backspace into
    /// committed text), so the keys after it start a new one.
    Break,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sentence {
    /// The prefix that opened it (`;`).
    pub opener: String,
    keys: Vec<Key>,
}

impl Sentence {
    pub fn new(opener: &str) -> Sentence {
        Sentence {
            opener: opener.to_string(),
            keys: Vec::new(),
        }
    }

    pub fn push(&mut self, physical: char, lang: Lang) {
        self.keys.push(Key::Typed(physical, lang));
    }

    /// The text after the opener: what the field holds, and the part of it
    /// still in the Hangul engine's preedit.
    pub fn text(&self, layouts: &Layouts) -> (String, String) {
        let mut out = String::new();
        let mut run = String::new();
        let flush = |run: &mut String, out: &mut String| {
            if !run.is_empty() {
                out.push_str(&layouts.korean.compose(run).text);
                run.clear();
            }
        };
        for key in &self.keys {
            match *key {
                Key::Typed(k, Lang::Hangul) if layouts.korean.is_jamo_key(k) => run.push(k),
                Key::Typed(k, lang) => {
                    flush(&mut run, &mut out);
                    out.push(match lang {
                        Lang::Hangul => layouts.korean.symbol(k),
                        _ => layouts.latin.output(k),
                    });
                }
                Key::Text(c) => {
                    flush(&mut run, &mut out);
                    out.push(c);
                }
                Key::Break => flush(&mut run, &mut out),
            }
        }
        let composing = !run.is_empty();
        flush(&mut run, &mut out);
        let preedit = if composing {
            out.pop().map(String::from).unwrap_or_default()
        } else {
            String::new()
        };
        (out, preedit)
    }

    /// Backspace: in the Hangul engine's preedit it takes back one key,
    /// otherwise one character on screen. False when it went past the
    /// opener, which ends the sentence.
    pub fn backspace(&mut self, lang: Lang, preedit_empty: bool, layouts: &Layouts) -> bool {
        if lang == Lang::Hangul && !preedit_empty {
            while matches!(self.keys.last(), Some(Key::Break)) {
                self.keys.pop();
            }
            return self.keys.pop().is_some();
        }
        let (text, _) = self.text(layouts);
        let Some(target) = text.chars().count().checked_sub(1) else {
            return false;
        };
        while text_len(self, layouts) > target {
            if self.keys.pop().is_none() {
                return false;
            }
        }
        if text_len(self, layouts) < target {
            // A committed syllable lost more than its last key: the rest is
            // on screen as it was, but the engine composes anew after it.
            let (shown, _) = self.text(layouts);
            let missing: String = text
                .chars()
                .skip(shown.chars().count())
                .take(target - shown.chars().count())
                .collect();
            self.keys.extend(missing.chars().map(Key::Text));
        }
        self.keys.push(Key::Break);
        true
    }

    /// The typed words, split at spaces.
    pub fn words(&self, layouts: &Layouts) -> Vec<Word> {
        let mut words = Vec::new();
        let mut current: Vec<Key> = Vec::new();
        for key in self
            .keys
            .iter()
            .chain([Key::Typed(' ', Lang::Latin)].iter())
        {
            match key {
                Key::Typed(k, _) if k.is_whitespace() => {
                    if !current.is_empty() {
                        words.push(word(&current, layouts));
                        current.clear();
                    }
                }
                k => current.push(k.clone()),
            }
        }
        words
    }
}

fn text_len(s: &Sentence, layouts: &Layouts) -> usize {
    let (text, preedit) = s.text(layouts);
    text.chars().count() + preedit.chars().count()
}

fn word(keys: &[Key], layouts: &Layouts) -> Word {
    let physical: String = keys
        .iter()
        .filter_map(|k| match *k {
            Key::Typed(c, _) | Key::Text(c) => Some(c),
            Key::Break => None,
        })
        .collect();
    let s = Sentence {
        opener: String::new(),
        keys: keys.to_vec(),
    };
    let (text, preedit) = s.text(layouts);
    Word {
        latin: layouts.latin.text(&physical),
        hangul: layouts.korean.compose(&physical).text,
        shown: text + &preedit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(s: &mut Sentence, keys: &str, lang: Lang) {
        for k in keys.chars() {
            s.push(k, lang);
        }
    }

    #[test]
    fn reads_words_in_both_modes() {
        let l = Layouts::default();
        let mut s = Sentence::new(";");
        typed(&mut s, "today ", Lang::Latin);
        typed(&mut s, "dkssud ", Lang::Hangul);
        typed(&mut s, "yyyy", Lang::Latin);
        let (text, preedit) = s.text(&l);
        assert_eq!(text, "today 안녕 yyyy");
        assert_eq!(preedit, "");
        let words = s.words(&l);
        assert_eq!(words.len(), 3);
        assert_eq!(words[1].latin, "dkssud");
        assert_eq!(words[1].shown, "안녕");
        assert_eq!(words[0].hangul, l.korean.compose("today").text);
    }

    #[test]
    fn keeps_the_last_syllable_in_the_preedit() {
        let l = Layouts::default();
        let mut s = Sentence::new(";");
        typed(&mut s, "dkssud", Lang::Hangul);
        assert_eq!(s.text(&l), ("안".to_string(), "녕".to_string()));
    }

    #[test]
    fn backspace_takes_back_keys_and_characters() {
        let l = Layouts::default();
        let mut s = Sentence::new(";");
        typed(&mut s, "dkssud", Lang::Hangul);
        assert!(s.backspace(Lang::Hangul, false, &l));
        assert_eq!(s.text(&l), ("안".to_string(), "녀".to_string()));
        let mut s = Sentence::new(";");
        typed(&mut s, "ab ", Lang::Latin);
        assert!(s.backspace(Lang::Latin, true, &l));
        assert_eq!(s.text(&l).0, "ab");
        assert!(s.backspace(Lang::Latin, true, &l));
        assert!(s.backspace(Lang::Latin, true, &l));
        assert!(!s.backspace(Lang::Latin, true, &l));
        // Into a committed syllable: the engine starts anew after it.
        let mut s = Sentence::new(";");
        typed(&mut s, "dkssud ", Lang::Hangul);
        assert!(s.backspace(Lang::Hangul, true, &l));
        assert!(s.backspace(Lang::Hangul, true, &l));
        assert_eq!(s.text(&l).0, "안");
        typed(&mut s, "k", Lang::Hangul);
        assert_eq!(s.text(&l), ("안".to_string(), "ㅏ".to_string()));
    }
}
