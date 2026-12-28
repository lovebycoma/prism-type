//! Per-input-field typing state. The input method frontend reports keys and
//! commits; the session answers with actions to apply.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::detect::{Detector, Judgement, Lang, Langs, Pairs};
use crate::layout::Layouts;
use crate::lexicon::Lexicon;
use crate::romaji;
use crate::sentence::Sentence;
use crate::snippet::{self, LocalTime};
use crate::trail::{Token, Trail};

/// The snippets one character opens: names as typed after it, with the
/// text they type or the command they run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snippets {
    /// Names, typed in either mode, and their text with variables.
    pub text: HashMap<String, String>,
    /// Names and the commands they run.
    pub commands: HashMap<String, snippet::Command>,
    /// Names of one word, from either map, that expand as soon as they are
    /// typed in full instead of at Space or Enter.
    pub instant: HashSet<String>,
}

impl Snippets {
    fn names(&self) -> impl Iterator<Item = &String> + Clone {
        self.text.keys().chain(self.commands.keys())
    }
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub enabled: bool,
    pub layouts: Layouts,
    /// Languages whose input methods are in the active fcitx5 group.
    pub langs: Langs,
    /// Language pairs conversion may switch between.
    pub pairs: Pairs,
    pub midword: bool,
    pub midword_min_keys: usize,
    pub convert_on_enter: bool,
    pub protect_code: bool,
    /// The first letter typed after the user's switch key (한/영) is taken
    /// as meant: that word never converts as a whole, though a Korean
    /// particle after English still does (Code를).
    pub lock_after_switch: bool,
    /// Only the first word after focus comes in converts, where the mode is
    /// unknown; after that the user's switch key rules.
    pub first_word_only: bool,
    pub learn_after_reverts: u32,
    pub never_convert: HashSet<String>,
    /// Words with the language they should end up in, written in that language.
    pub words: HashMap<String, Lang>,
    /// Words learned from typing (see `TypedWords`), counted as dictionary words.
    pub user_words: HashMap<String, Lang>,
    /// Snippets by the character that opens them (`;` in `;sig`). A letter,
    /// digit, or space can't open one: such keys are ignored. Snippets work
    /// even when conversion is off.
    pub snippets: HashMap<char, Snippets>,
    /// Why command snippets may not run (a config file others could have
    /// written), shown instead of running one.
    pub commands_blocked: Option<String>,
    /// No conversion while a sentence snippet is typed: its words stay as
    /// typed.
    pub sentence_pauses_conversion: bool,
    /// The time snippet variables use.
    pub clock: fn() -> LocalTime,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: true,
            layouts: Layouts::default(),
            langs: Langs::default(),
            pairs: Pairs::ALL,
            midword: true,
            midword_min_keys: 3,
            convert_on_enter: true,
            protect_code: true,
            lock_after_switch: true,
            first_word_only: false,
            learn_after_reverts: 3,
            never_convert: HashSet::new(),
            words: HashMap::new(),
            user_words: HashMap::new(),
            snippets: HashMap::new(),
            commands_blocked: None,
            sentence_pauses_conversion: true,
            clock: LocalTime::utc_now,
        }
    }
}

/// The day each entry of a learned file was last used (days since 1970),
/// so that what goes unused can be forgotten. The addon says what day it
/// is; a file written before days were kept starts counting when read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Days {
    today: u32,
    last: HashMap<String, u32>,
}

impl Days {
    pub(crate) fn set_today(&mut self, day: u32) {
        self.today = day;
    }

    /// Marks a use. True when the day kept for the entry changed.
    pub(crate) fn touch(&mut self, key: &str) -> bool {
        self.today != 0 && self.last.insert(key.to_string(), self.today) != Some(self.today)
    }

    pub(crate) fn read(&mut self, key: &str, day: Option<&str>) {
        if let Some(day) = day
            .and_then(|d| d.trim().parse::<u32>().ok())
            .filter(|&d| d != 0)
        {
            self.last.insert(key.to_string(), day);
        }
    }

    pub(crate) fn remove(&mut self, key: &str) {
        self.last.remove(key);
    }

    pub(crate) fn clear(&mut self) {
        self.last.clear();
    }

    /// The column a file keeps for the entry.
    pub(crate) fn column(&self, key: &str) -> String {
        self.last
            .get(key)
            .map_or(String::new(), |d| format!("\t{d}"))
    }

    /// True when the entry went unused for more than `limit` days (0:
    /// never). An entry without a day gets today's.
    pub(crate) fn unused(&mut self, key: &str, limit: u32) -> bool {
        if self.today == 0 {
            return false;
        }
        let last = *self.last.entry(key.to_string()).or_insert(self.today);
        limit != 0 && self.today.saturating_sub(last) > limit
    }
}

/// Words the user reverted, with how many times.
#[derive(Debug, Clone, Default)]
pub struct Learned {
    counts: HashMap<String, u32>,
    days: Days,
}

impl Learned {
    pub fn parse(text: &str) -> Self {
        let mut learned = Learned::default();
        for line in text.lines() {
            let mut fields = line.split('\t');
            let (Some(keys), Some(n)) = (fields.next(), fields.next()) else {
                continue;
            };
            let Ok(n) = n.trim().parse() else {
                continue;
            };
            learned.counts.insert(keys.to_string(), n);
            learned.days.read(keys, fields.next());
        }
        learned
    }

    pub fn serialize(&self) -> String {
        let mut entries: Vec<_> = self.counts.iter().collect();
        entries.sort();
        entries
            .iter()
            .map(|(k, n)| format!("{k}\t{n}{}\n", self.days.column(k)))
            .collect()
    }

    pub fn record(&mut self, keys: &str) {
        *self.counts.entry(keys.to_string()).or_default() += 1;
        self.days.touch(keys);
    }

    /// True when a word that starts with `keys` was taken back before.
    fn any_from(&self, keys: &str) -> bool {
        self.counts.keys().any(|k| k.starts_with(keys))
    }

    pub fn set_today(&mut self, day: u32) {
        self.days.set_today(day);
    }

    /// Marks a learned revert as used: the word was typed and left alone
    /// because of it. True when that is new for today.
    pub fn touch(&mut self, keys: &str) -> bool {
        self.counts.contains_key(keys) && self.days.touch(keys)
    }

    /// Forgets what went unused: entries still being learned (under
    /// `known` reverts) after `learning` days, learned ones after `learned`
    /// days; 0 keeps them. Returns how many went.
    pub fn forget_unused(&mut self, learning: u32, learned: u32, known: u32) -> usize {
        let before = self.counts.len();
        let days = &mut self.days;
        self.counts
            .retain(|k, n| !days.unused(k, if *n >= known { learned } else { learning }));
        let counts = &self.counts;
        days.last.retain(|k, _| counts.contains_key(k));
        before - self.counts.len()
    }

    pub fn count(&self, keys: &str) -> u32 {
        self.counts.get(keys).copied().unwrap_or(0)
    }

    pub fn remove(&mut self, keys: &str) {
        self.counts.remove(keys);
        self.days.remove(keys);
    }

    /// Takes back one `record`, for an undo the user took back.
    pub fn unrecord(&mut self, keys: &str) {
        if let Some(n) = self.counts.get_mut(keys) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                self.counts.remove(keys);
                self.days.remove(keys);
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, u32)> {
        self.counts.iter().map(|(k, &n)| (k.as_str(), n))
    }
}

/// Words in no dictionary that were kept as typed, such as names and jargon,
/// with their language and how often. Known ones count as dictionary words.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TypedWords {
    counts: HashMap<String, (Lang, u32)>,
    /// Words the user chose over another language's reading of the same
    /// keys (see `Session::take_chosen_word`); they act like
    /// `Settings::words`.
    chosen: HashSet<String>,
    days: Days,
}

impl TypedWords {
    /// Uses before a word counts as known, unless the settings say otherwise.
    pub const KNOWN_AFTER: u32 = 2;
    /// The count a word added by hand gets: known whatever the setting.
    pub const ADDED: u32 = 1_000_000;
    const MAX: usize = 2_000;

    pub fn parse(text: &str) -> Self {
        let mut typed = TypedWords::default();
        for line in text.lines() {
            let mut parts = line.split('\t').map(str::trim);
            let (Some(word), Some(code), Some(n)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let lang = match code {
                "en" => Lang::Latin,
                "ko" => Lang::Hangul,
                _ => continue,
            };
            let Ok(n) = n.parse() else {
                continue;
            };
            if word.is_empty() {
                continue;
            }
            typed.counts.insert(word.to_string(), (lang, n));
            // `chosen`, then the day of the last use; both may be missing.
            let mut next = parts.next();
            if next == Some("chosen") {
                typed.chosen.insert(word.to_string());
                next = parts.next();
            }
            typed.days.read(word, next);
        }
        typed
    }

    pub fn serialize(&self) -> String {
        let mut entries: Vec<_> = self.counts.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        entries
            .iter()
            .map(|(w, (lang, n))| {
                let code = if *lang == Lang::Hangul { "ko" } else { "en" };
                let chosen = if self.chosen.contains(*w) {
                    "\tchosen"
                } else {
                    ""
                };
                format!("{w}\t{code}\t{n}{chosen}{}\n", self.days.column(w))
            })
            .collect()
    }

    /// Counts a use. Returns true when the word just became known, after
    /// `after` uses.
    pub fn record(&mut self, word: &str, lang: Lang, after: u32) -> bool {
        if !self.counts.contains_key(word) && self.counts.len() >= Self::MAX {
            // Drop the least-used word to make room.
            if let Some(rare) = self
                .counts
                .iter()
                .filter(|(w, (_, n))| *n < after && !self.chosen.contains(*w))
                .min_by_key(|(_, (_, n))| *n)
                .map(|(w, _)| w.clone())
            {
                self.counts.remove(&rare);
            } else {
                return false;
            }
        }
        let entry = self.counts.entry(word.to_string()).or_insert((lang, 0));
        if entry.0 != lang {
            *entry = (lang, 0);
            self.chosen.remove(word);
        }
        entry.1 = entry.1.saturating_add(1);
        let known = entry.1 == after.max(1);
        self.days.touch(word);
        known
    }

    pub fn set_today(&mut self, day: u32) {
        self.days.set_today(day);
    }

    /// Marks a known word as used again. True when that is new for today.
    pub fn touch(&mut self, word: &str, lang: Lang) -> bool {
        self.counts.get(word).is_some_and(|(l, _)| *l == lang) && self.days.touch(word)
    }

    /// Forgets what went unused: words still being learned (under `known`
    /// uses, and not chosen) after `learning` days, known ones after
    /// `learned` days; 0 keeps them. Words added by hand stay. Returns how
    /// many went.
    pub fn forget_unused(&mut self, learning: u32, learned: u32, known: u32) -> usize {
        let before = self.counts.len();
        let (days, chosen) = (&mut self.days, &self.chosen);
        self.counts.retain(|w, (_, n)| {
            let limit = if *n >= known.max(1) || chosen.contains(w) {
                learned
            } else {
                learning
            };
            *n >= Self::ADDED || !days.unused(w, limit)
        });
        let counts = &self.counts;
        self.chosen.retain(|w| counts.contains_key(w));
        days.last.retain(|w, _| counts.contains_key(w));
        before - self.counts.len()
    }

    /// Marks a word the user chose over another reading of its keys.
    pub fn choose(&mut self, word: &str, lang: Lang) {
        // An explicit choice outranks a word seen only a few times.
        self.record(word, lang, Self::ADDED);
        if self.counts.get(word).is_some_and(|(l, _)| *l == lang) {
            self.chosen.insert(word.to_string());
        }
    }

    /// Forgets a choice the user took back. Returns whether there was one.
    pub fn unchoose(&mut self, word: &str) -> bool {
        self.days.remove(word);
        self.chosen.remove(word) && self.counts.remove(word).is_some()
    }

    pub fn is_chosen(&self, word: &str) -> bool {
        self.chosen.contains(word)
    }

    /// The chosen words with their language.
    pub fn chosen(&self) -> HashMap<String, Lang> {
        self.chosen
            .iter()
            .filter_map(|w| Some((w.clone(), self.counts.get(w)?.0)))
            .collect()
    }

    /// How many times `word` was typed and kept.
    pub fn count(&self, word: &str) -> u32 {
        self.counts.get(word).map_or(0, |(_, n)| *n)
    }

    /// Adds a word by hand; it is known at once.
    pub fn add(&mut self, word: &str, lang: Lang) {
        let word = word.trim();
        if !word.is_empty() {
            self.counts.insert(word.to_string(), (lang, Self::ADDED));
        }
    }

    /// Words used at least `after` times, or added by hand.
    pub fn known(&self, after: u32) -> HashMap<String, Lang> {
        self.counts
            .iter()
            .filter(|(_, (_, n))| *n >= after.max(1))
            .map(|(w, (lang, _))| (w.clone(), *lang))
            .collect()
    }

    pub fn remove(&mut self, word: &str) {
        self.counts.remove(word);
        self.chosen.remove(word);
        self.days.remove(word);
    }

    pub fn clear(&mut self) {
        self.counts.clear();
        self.chosen.clear();
        self.days.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    /// Words with their language and count, most used first.
    pub fn sorted(&self) -> Vec<(&str, Lang, u32)> {
        let mut out: Vec<_> = self
            .counts
            .iter()
            .map(|(w, (lang, n))| (w.as_str(), *lang, *n))
            .collect();
        out.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(b.0)));
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    /// Let the key through untouched.
    None,
    /// Switch to `lang`, delete `delete` chars (or the whole word), commit `text`.
    Commit,
    /// Switch to `lang`, delete the whole word, and feed `text` to the engine
    /// as keys: physical keys for Hangul, typed characters for Kana.
    Replay,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub kind: ActionKind,
    pub lang: Lang,
    pub text: String,
    /// Chars to delete before the cursor. `None` means the whole current word,
    /// counted after the mode switch so flushed preedit is included.
    pub delete: Option<usize>,
    /// Whether the triggering key should continue to the input method.
    pub pass_key: bool,
    /// Word length to report via `set_on_screen` after applying, when the
    /// committed text stays part of the current word.
    pub on_screen_after: Option<usize>,
    /// The text the deletion removes. Wayland needs it to count bytes.
    pub expect: String,
    /// Apply only when the field's report doesn't contradict `expect`: the
    /// text spans several words, so a wrong count would delete other text.
    pub strict: bool,
    /// Text committed as is before `text` (Kitchen before から replayed into a
    /// romaji engine).
    pub prefix: String,
}

impl Action {
    fn none() -> Self {
        Action {
            kind: ActionKind::None,
            lang: Lang::Latin,
            text: String::new(),
            delete: None,
            pass_key: true,
            on_screen_after: None,
            expect: String::new(),
            strict: false,
            prefix: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
struct LastConversion {
    keys: String,
    original_text: String,
    original_lang: Lang,
    /// Text to delete when undoing, trailing key included.
    screen: String,
    trailing: String,
    midword: bool,
    /// `before → after`, shown while the conversion can be undone.
    hint: String,
}

/// Held words a mid-word conversion flipped with the word, trailing keys
/// included.
#[derive(Debug, Clone)]
struct Flipped {
    /// On screen after the flip.
    screen: String,
    /// As typed.
    original: String,
    /// The Hangul engine retypes these words and commits them before the
    /// current one.
    replayed: bool,
}

/// What the switch key does when it undoes nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum Switch {
    /// It switches, as without Prism Type.
    Pass,
    /// Nothing: the mode is already the one it asks for.
    Stay,
    /// Types the word being typed again in the other mode.
    Act(Action),
}

/// A conversion the language key just undid. The key may have been meant
/// for the text to come, so pressing it again brings the conversion back.
#[derive(Debug, Clone)]
struct Undone {
    keys: String,
    /// The converted text, trailing key included.
    converted: String,
    /// What the undo put in its place.
    restored: String,
    lang: Lang,
    /// The word typed after it, as the undo typed it again.
    word: Option<String>,
    /// Taking it back unlearns a revert; not after a conversion the key
    /// made itself.
    unlearn: bool,
}

/// A word left as typed, which the language key right after it may still
/// convert.
#[derive(Debug, Clone)]
struct Missed {
    keys: String,
    lang: Lang,
    /// Its text on screen, trailing key included.
    screen: String,
    trailing: char,
    /// What the text before it said when it was typed, for the word after
    /// it to add to (`fix_by_following`).
    features: Vec<String>,
    after_english: bool,
}

/// How many words left as typed in a row the language key converts at once.
const MAX_MISSED: usize = 6;

#[derive(Debug, Clone)]
struct Kept {
    word: String,
    lang: Lang,
    held: bool,
}

/// A word left as typed although another language reads it as a common
/// word too. The next word decides which one was meant.
#[derive(Debug, Clone)]
struct Held {
    lang: Lang,
    /// The word as shown, for undo.
    shown_text: String,
    alt: Judgement,
    trailing: char,
    /// Text on screen for the word and its trailing key.
    screen: String,
    /// The word still sits in a romaji engine; `screen` is known once it commits.
    kana_pending: bool,
    /// Ambiguous words in a row held together (so vhs, 내 폰).
    words: usize,
    /// English words after the held words that stay as typed while they wait
    /// (so github 에서 → 내 github 에서; sk Chat GPT 등을 → 나 Chat GPT 등을).
    /// Only words that Korean sentences borrow wait; common English such as
    /// `the` or `is` shows an English sentence.
    bridged: u8,
    /// No held word reads as English that starts a noun phrase with the next
    /// word, so English nouns after them don't decide them: `so github` and
    /// `sk Chat GPT` are no English, so they wait for the word after (내
    /// github 에서), while `en extra` may be English, so held 두 flips and
    /// held en stays. Never for rare syllables that letters explain better
    /// (버 for qj).
    before_nouns: bool,
    /// The word ended in punctuation that still belongs to the token being
    /// typed (dud, before the space): when the token converts as a whole,
    /// it converts this word too.
    in_token: bool,
    /// The held words that came before that token.
    before_token: Option<Box<Held>>,
    /// The cursor sits right after the last bridged word, which the user
    /// skipped with End or pasted: its trailing space is not on screen yet.
    open: bool,
    /// The held words before the last bridged word, so BackSpace can take
    /// that word back (`erase`).
    unbridged: Option<Box<Held>>,
    /// Characters of the last bridged word BackSpace deleted.
    cut: usize,
    /// Digits and punctuation typed alone are held too (1/ for 1. typed in
    /// Hangul mode on Gallium); only a word that converts flips them, since
    /// one typed in its own mode says nothing about the keys before it.
    symbols: bool,
}

/// At most this many English words may sit between held words and the word
/// that decides them (github, gitlab 에서).
const MAX_BRIDGED: u8 = 8;

/// Held words wait past pasted text of at most this many characters.
const MAX_PASTED: usize = 200;

/// At most this many ambiguous words in a row wait for a clear word.
const MAX_HELD_WORDS: usize = 6;

impl Held {
    /// Keeps waiting past `word`, an English word typed after held English
    /// that may be Korean. When the held words flip, it flips to `korean` if
    /// that is a Korean word too (vhs, 폰), or stays as typed (github).
    fn bridge(self, word: &str, korean: Option<String>, trailing: char) -> Held {
        let alt_word = korean.unwrap_or_else(|| word.to_string());
        let unbridged = Some(Box::new(self.clone()));
        let in_token = trailing != ' ';
        let before_token = self.clone().chain_before_token(in_token);
        Held {
            unbridged,
            in_token,
            before_token,
            cut: 0,
            shown_text: format!("{}{}{word}", self.shown_text, self.trailing),
            alt: Judgement {
                text: format!("{}{}{alt_word}", self.alt.text, self.trailing),
                lang: self.alt.lang,
            },
            screen: format!("{}{word}{trailing}", self.screen),
            trailing,
            bridged: self.bridged + 1,
            ..self
        }
    }

    /// BackSpace into the text after the held words: the space after the
    /// last bridged word, then its letters. Once they are all gone, the
    /// held words wait as before that word, so typing it again (or another)
    /// still decides them. False when the deletion reaches the held words
    /// themselves, or the text on screen is not known.
    fn erase(&mut self) -> bool {
        let Some(before) = self.unbridged.as_deref() else {
            return false;
        };
        if self.kana_pending || !self.screen.starts_with(&before.screen) {
            return false;
        }
        if !self.open {
            if self.cut > 0 || self.trailing != ' ' || !self.screen.ends_with(' ') {
                return false;
            }
            self.screen.pop();
            self.open = true;
            return true;
        }
        self.screen.pop();
        self.cut += 1;
        if self.screen.len() <= before.screen.len() {
            *self = before.clone();
        }
        true
    }

    /// Keeps waiting past a key typed between words, such as the space after
    /// a comma (github, gitlab 에서).
    fn extend(&mut self, ch: char) {
        self.shown_text.push(self.trailing);
        self.alt.text.push(self.trailing);
        self.trailing = ch;
        self.screen.push(ch);
        if ch == ' ' {
            self.in_token = false;
            self.before_token = None;
        }
    }

    /// The `before_token` value after adding a word to these. `in_token` says
    /// whether the new word belongs to the token being typed.
    fn chain_before_token(self, in_token: bool) -> Option<Box<Held>> {
        let before = in_token.then(|| self.without_token())?;
        before.map(Box::new)
    }

    /// The held words, minus any that belong to the token being typed.
    fn without_token(self) -> Option<Held> {
        if self.in_token {
            self.before_token.map(|before| *before)
        } else {
            Some(self)
        }
    }

    /// True for words left in Hangul whose English reading is a function
    /// word (내 for so): English the user meant would go on as a sentence.
    fn awaits_english(&self) -> bool {
        self.lang == Lang::Hangul
            && self.alt.lang == Lang::Latin
            && !self.kana_pending
            && self.before_nouns
    }

    /// The held words followed by `next`, when both wait for the same language.
    fn then(self, next: Held) -> Held {
        let joinable = self.lang == next.lang
            && self.alt.lang == next.alt.lang
            && !self.kana_pending
            && !next.kana_pending
            // Symbols typed in Latin mode wait with the words after them
            // (---P 이 for ---> 이 on 세벌식 390), never after words.
            && (self.symbols == next.symbols
                || self.symbols
                    && self.lang == Lang::Latin
                    && next.alt.text.chars().all(crate::hangul::is_syllable))
            && self.words < MAX_HELD_WORDS;
        if !joinable {
            return next;
        }
        let before_token = self.clone().chain_before_token(next.in_token);
        Held {
            lang: next.lang,
            shown_text: format!("{}{}{}", self.shown_text, self.trailing, next.shown_text),
            alt: Judgement {
                text: format!("{}{}{}", self.alt.text, self.trailing, next.alt.text),
                lang: next.alt.lang,
            },
            trailing: next.trailing,
            screen: format!("{}{}", self.screen, next.screen),
            kana_pending: false,
            words: self.words + 1,
            bridged: self.bridged.max(next.bridged),
            before_nouns: self.before_nouns && next.before_nouns,
            open: false,
            in_token: next.in_token,
            before_token,
            unbridged: None,
            cut: 0,
            symbols: next.symbols,
        }
    }
}

#[derive(Debug, Clone)]
enum Pending {
    Boundary {
        last: LastConversion,
    },
    Midword {
        last: LastConversion,
        /// The key that triggered the conversion, if any (none after a pause).
        key: Option<char>,
        lang: Lang,
        /// Visible text of the word after the conversion.
        screen: String,
        stem: usize,
        /// Held words that flipped with the word.
        flipped: Option<Flipped>,
    },
    Undo {
        keys: String,
        /// The mode the word was typed in.
        lang: Lang,
        redo: Option<Undone>,
    },
    /// The previous word was restored and the current word typed again in
    /// `lang`.
    LateUndo {
        keys: String,
        lang: Lang,
        screen: String,
        redo: Option<Undone>,
    },
    /// The language key again: the conversion it undid is back.
    Redo {
        keys: String,
        late: bool,
        unlearn: bool,
    },
    /// Words left as typed, converted by the language key.
    Missed {
        redo: Undone,
        lang: Lang,
    },
    /// A fix of an earlier word that can't be undone.
    Retro,
}

/// How common the other reading must be for a pause to convert keys that
/// still start a word of their own mode.
const PAUSE_COMMON_RANK: u32 = 2000;

#[derive(Debug, Default, Clone)]
pub struct Session {
    /// Every key since the last space, digits and punctuation included, for
    /// phrases that span them (G-스팟, 몰?루).
    token: String,
    /// The token a space just ended, for digits and punctuation typed alone
    /// that the next word may show were meant in the other mode.
    ended_token: String,
    /// Something in the token already converted, so the field no longer
    /// shows it as typed.
    token_converted: bool,
    /// Where in `token` the current word began.
    word_at: usize,
    /// Where in `token` a word began that switched from Hangul to English
    /// mid-word, the token's only conversion: from there on the screen
    /// shows the keys as English, as if typed that way.
    token_latin_from: Option<usize>,
    /// A romaji engine's wide space sits right before the word being typed.
    wide_space: bool,
    /// Letters typed in Hangul mode became English before a dot (AGENTS.,
    /// llama.): what joins the dot is a file name's ending or an address,
    /// not code to leave alone.
    latin_dot: bool,
    /// The current word follows such a dot, so it converts only to text
    /// that starts with letters (md, md에).
    after_latin_dot: bool,
    /// The key just typed joined an address that turned into letters
    /// (ghcr.io/): the next part is the address's too.
    address_joined: bool,
    /// What the field shows for the words of the token before the current
    /// one, from the engine's commits: its composition can differ from ours
    /// (fcitx5-hangul's AutoReorder makes 뭎 from ㅜㅁㅍ).
    token_screen: String,
    /// Keys typed since the last word of the token, such as `.`, which
    /// follow anything the engine still flushes for that word.
    token_tail: String,
    /// True once a word ended since the last reset, so the session knows its
    /// own context; until then the text before the cursor stands in.
    context_known: bool,
    /// The language most recent words before the cursor are in (lines above
    /// included), for words the previous word can't decide (CLI 모드).
    doc_lang: Option<Lang>,
    /// The English words among the last words before the cursor, when
    /// Korean words are among them too: jamo chat follows such text.
    doc_english: Option<Vec<String>>,
    /// The text before the cursor. When a word is valid in two languages, the
    /// reading already used in this text wins.
    doc_text: DocText,
    /// What `context::features` reads from that text.
    doc_features: Vec<String>,
    /// The previous word was an acronym, which says nothing about language.
    after_acronym: bool,
    /// The next word starts inside a word already on screen (typing into
    /// 단만), with the language of the letters next to the cursor.
    inside_word: Option<Option<Lang>>,
    /// The language of the letters on screen right before the current word
    /// (Kitchen|kara, の|kara), which it joins.
    joined: Option<Lang>,
    /// The letters on screen right before the cursor, when the next word
    /// joins them (Magisk in Magisk|는).
    joined_word: String,
    /// Typed in Hangul mode right after English on screen: may still be a
    /// particle (Magisk|ㄴ), so the switch to English waits until it can't.
    joined_wait: bool,
    /// The user switched the input method by hand before this word, so the
    /// letters it joins don't overrule the mode.
    manual: bool,
    /// That switch came from a key (한/영), not from a program.
    keyed: bool,
    /// The word started right after a manual switch with `lock_after_switch`:
    /// its first letter is in that mode for sure, so the word never converts
    /// as a whole; a Korean particle after English still does (Code를).
    fixed: bool,
    /// Text follows the cursor, so the word being typed is inserted into a
    /// sentence and no space may end it.
    inserting: bool,
    /// Text follows the cursor on its line, so no space may end the word.
    midline: bool,
    /// The rest of the line after the cursor when the word started.
    following: String,
    /// The text before the cursor when the user pasted while words were
    /// held; the next report shows what the paste added.
    paste_before: Option<String>,
    keys: String,
    start_lang: Option<Lang>,
    /// Text of the current word that is visible in the application.
    screen: String,
    /// Digits typed in Hangul mode: the engine first commits the syllable it
    /// composes, so they land after that commit (ㄴㄴ2, not ㄴ2ㄴ) and join
    /// `screen` at the next key.
    screen_after: String,
    code: bool,
    dirty: bool,
    locked: bool,
    attached: bool,
    snippet: bool,
    /// The character that opened the snippet, while `snippet`.
    opener: Option<char>,
    /// Mode the word started in, when it was converted mid-word.
    midword_from: Option<Lang>,
    /// Held words that flipped with the word converted mid-word, which its
    /// undo restores too.
    midword_flipped: Option<Flipped>,
    /// Keys at the start of the word that stay English before a Korean
    /// particle (`keyboard` in keyboard가).
    stem: usize,
    /// A romaji input method may still hold earlier text in its preedit.
    kana_composing: bool,
    /// The Hangul engine was composing a syllable when a key arrived, even
    /// though the session had no current word.
    hangul_composing: bool,
    held: Option<Held>,
    /// Held words set aside when a hyphen splits the token (rm T-), until the
    /// space shows whether the token is Korean (그 T-스팟).
    token_held: Option<Held>,
    /// The field asks for no conversion, such as an email address field.
    conversion_off: bool,
    /// Language of the previous word, when it was clear.
    prev_lang: Option<Lang>,
    /// The language of the last clear word typed in this field, whatever
    /// came since: the first word of a new line or message mostly goes on
    /// in it. It only weighs a typo against rare English.
    wrote: Option<Lang>,
    /// A pause turned capitals typed in Hangul mode into letters (AS), and
    /// the capitals right after them go on spelling them (ASDF). How many
    /// have.
    acronym_open: Option<usize>,
    /// The key of the last of them, once small letters follow it: they are
    /// letters too when both spell a word (the Pay of QUICPay).
    acronym_tail: Option<char>,
    /// The word's keys follow an acronym that already became letters.
    acronym_led: bool,
    /// The language of the last word on the line, acronyms and unknown
    /// words included: digits and punctuation after a word of their own
    /// mode were meant as typed (Lesson 1.1.1:, LESSON 1.1).
    word_before: Option<Lang>,
    last: Option<LastConversion>,
    /// The conversion at the end of the previous word, still undoable while
    /// the next word is typed: the hint flashes by, and the user notices a
    /// word late.
    late: Option<LastConversion>,
    /// The conversion the language key undid, until the next key.
    undone: Option<Undone>,
    /// Keys of an undo that was taken back, for the caller to unlearn.
    unlearned: Option<String>,
    pending: Option<Pending>,
    /// `before → after` for the pending conversion.
    pending_hint: Option<String>,
    /// `before → after` for the conversion just applied, until taken.
    hint: Option<String>,
    /// A word in no dictionary kept as typed; it counts once the next word
    /// starts, or, when it is held for context, once the next word ends
    /// without flipping it.
    kept: Option<Kept>,
    /// Words started since focus came in, for `first_word_only`. A click
    /// doesn't reset it.
    words_since_focus: u32,
    /// Words left as typed since the last conversion, for the language key.
    missed: Vec<Missed>,
    /// See `take_chosen_word`.
    chosen: Option<(String, Lang)>,
    /// A kept word the user moved on from, until taken.
    typed: Option<(String, Lang)>,
    /// The mode the last undo brought its word back to.
    reverted_in: Option<Lang>,
    /// See `take_used`.
    used: Option<Used>,
    /// A sentence snippet being typed.
    sentence: Option<Sentence>,
    /// The text before the cursor and the preedit, for a sentence snippet
    /// typed while conversion goes on.
    field_text: Option<(String, String)>,
    /// The line before the cursor when a snippet's prefix was typed.
    line_before: Option<String>,
    /// See `take_run`.
    run: Option<snippet::Run>,
    /// See `take_notice`.
    notice: Option<String>,
    /// The word follows a `-` or `--` that starts its token: a command
    /// line option (`ls -al`, `rm -rf`).
    option: bool,
    /// The word follows a digit in its token: a unit (1km, 3kg).
    after_number: bool,
    /// The layouts, while the Korean one commits everything it types
    /// (`KoreanLayout::commits_all`): the engine's commits are then all
    /// that is known to be on screen in Hangul mode.
    engine: Option<Layouts>,
    /// The keys typed lately as a chord keyboard's engine reads them, and
    /// whether each was pressed while the chord before it was open
    /// (`semoe::set_stream`).
    chords: Vec<(char, bool)>,
    /// The next key was pressed while a chord was open.
    join_next: bool,
    /// The key being handled joined the open chord.
    in_chord: bool,
    /// Space joined a chord and ended its word: keys that still join that
    /// chord belong to the word before.
    chord_ended: bool,
    /// The engine's symbol stage (`KoreanLayout::stage_step`).
    stage: i32,
    /// Keys a chord keyboard got one by one, which a later word may show
    /// were meant in English.
    trail: Trail,
    /// What the engine still commits for the word that just ended, by the
    /// keys; when it commits something else, nothing is known about the
    /// text before the cursor.
    expected: Option<String>,
    /// What the engine commits for the words a replay types before the
    /// current one (held words that flipped with it): not this word's.
    replayed_before: String,
    /// Hangul from held words that the engine is about to retype before the
    /// current word. Those commits must not count toward the current word.
    flipped_before: String,
    /// The full text of a replayed word that contains punctuation (ㄷ-ㅡ), since
    /// the engine only reports commits for the Hangul.
    replayed_word: String,
    /// The key being handled.
    pressed: char,
}

/// How many keys back a chord keyboard's key record goes.
const CHORD_RECORD: usize = 240;

/// Learned data a word just typed made use of, so it counts as used today.
#[derive(Debug, Clone, PartialEq)]
pub enum Used {
    /// A learned revert kept these keys from converting.
    Revert(String),
    /// A learned word was typed again and kept.
    Word(String, Lang),
}

/// Punctuation that ends a word in a sentence; an ambiguous word before
/// it waits for the next word like one before a space.
const SENTENCE_PUNCTUATION: &str = ".,!?";

const CODE_PUNCTUATION: &str = "./_-:@#~\\=";

enum KeyClass {
    Word,
    Digit,
    Other(char),
}

fn classify(physical: char, lang: Lang, layouts: &Layouts) -> KeyClass {
    let latin = layouts.latin.output(physical);
    let jamo = layouts.korean.is_jamo_key(physical);
    let typed = match lang {
        Lang::Latin => latin,
        Lang::Hangul if jamo => return KeyClass::Word,
        Lang::Hangul => layouts.korean.symbol(physical),
        // The prolonged sound mark ー.
        Lang::Kana if latin == '-' => return KeyClass::Word,
        Lang::Kana => latin,
    };
    if physical == ' ' || physical == '\n' || physical == '\t' {
        KeyClass::Other(physical)
    } else if latin.is_ascii_alphabetic() || jamo {
        KeyClass::Word
    } else if typed.is_ascii_digit() {
        KeyClass::Digit
    } else {
        KeyClass::Other(typed)
    }
}

/// The character a key types in `lang`, for keys that bypass composition.
fn typed(physical: char, lang: Lang, layouts: &Layouts) -> char {
    match lang {
        Lang::Hangul => layouts.korean.symbol(physical),
        _ => layouts.latin.output(physical),
    }
}

/// The words of a snippet sentence and the text on screen that expanding
/// it deletes. What the field shows after the opener counts over the keys
/// when the line still starts as it did (an editor's brackets and
/// completions, words converted on the way, the cursor moved), unless it
/// lags behind them; without it, the keys, while they still tell.
fn sentence_words(
    s: &Sentence,
    field: Option<&(String, String)>,
    settings: &Settings,
) -> Option<(Vec<snippet::Word>, String)> {
    let l = &settings.layouts;
    let (typed, composing) = s.text(l);
    let shown = field.and_then(|(before, preedit)| {
        let line = before.rsplit('\n').next().unwrap_or("");
        let rest = match &s.line {
            Some(start) => added(start, line)?.strip_prefix(&s.opener)?,
            None => &line[line.rfind(&s.opener)? + s.opener.len()..],
        };
        Some((rest.to_string(), preedit.clone()))
    });
    let lags = |(rest, preedit): &(String, String)| {
        let keyed = format!("{typed}{composing}");
        let field = format!("{rest}{preedit}");
        field.len() < keyed.len() && keyed.starts_with(&field)
    };
    let keys_tell = !s.moved && settings.sentence_pauses_conversion;
    let (rest, preedit) = match shown {
        Some(shown) if !(keys_tell && lags(&shown)) => shown,
        _ if keys_tell => {
            let words = s.words(l);
            return (!words.is_empty()).then(|| (words, format!("{}{typed}", s.opener)));
        }
        _ => return None,
    };
    let mut words = s.words(l);
    let text = format!("{rest}{preedit}");
    let parts: Vec<&str> = text.split_whitespace().collect();
    if parts.len() == words.len() && !s.moved {
        for (w, p) in words.iter_mut().zip(&parts) {
            w.shown = p.to_string();
        }
    } else {
        words = parts
            .iter()
            .map(|p| snippet::Word {
                latin: p.to_string(),
                hangul: p.to_string(),
                shown: p.to_string(),
            })
            .collect();
    }
    if words.is_empty() {
        return None;
    }
    Some((words, format!("{}{rest}", s.opener)))
}

/// The text `now` adds to `old`, both being text before the cursor. For long
/// text we only see a sliding window near the cursor, so when `old` isn't a
/// prefix, its last characters are used to find the place.
fn added<'a>(old: &str, now: &'a str) -> Option<&'a str> {
    const PLACE: usize = 64;
    now.strip_prefix(old).or_else(|| {
        let (at, _) = old.char_indices().rev().nth(PLACE - 1)?;
        let place = &old[at..];
        Some(&now[now.rfind(place)? + place.len()..])
    })
}

/// The snippets of the character that opened the sentence.
fn sentence_snippets<'a>(s: &Sentence, settings: &'a Settings) -> Option<&'a Snippets> {
    settings.snippets.get(&s.opener.chars().next()?)
}

/// The entry whose name the keys type, in Latin or in Hangul mode.
fn named<'a, T>(names: &'a HashMap<String, T>, keys: &str, l: &Layouts) -> Option<&'a T> {
    names
        .get(&l.latin.text(keys))
        .or_else(|| names.get(&l.korean.compose(keys).text))
}

/// A one-word snippet's command to run, or why commands may not run.
fn checked_run(command: &snippet::Command, settings: &Settings) -> Result<snippet::Run, String> {
    match &settings.commands_blocked {
        Some(why) if command.is_shell() => Err(why.clone()),
        _ => Ok(command_run(command, &[], &(settings.clock)())),
    }
}

fn command_run(
    command: &snippet::Command,
    values: &[(String, String)],
    now: &LocalTime,
) -> snippet::Run {
    if !command.is_shell() {
        return snippet::Run {
            preset: Some(command.preset.clone()),
            values: values.to_vec(),
            ..Default::default()
        };
    }
    let (script, args) = snippet::command_script(
        &command.command,
        &command.shell,
        values,
        now,
        &mut snippet::system_random,
    );
    snippet::Run {
        script,
        shell: command.shell.clone(),
        args,
        printed: command.printed,
        root: command.root,
        timeout: command.timeout,
        preset: None,
        values: Vec::new(),
    }
}

fn detector(settings: &Settings) -> Detector<'_> {
    Detector::new(Lexicon::global(), settings.layouts)
        .with_langs(settings.langs)
        .with_pairs(settings.pairs)
        .with_user_words(&settings.user_words)
}

/// Keys since the last space as `lang` shows them: runs of letters through
/// its layout, digits and punctuation as that mode types them.
fn token_text(token: &str, lang: Lang, layouts: &Layouts) -> String {
    let mut out = String::new();
    let mut run = String::new();
    for k in token.chars() {
        if matches!(classify(k, lang, layouts), KeyClass::Word) {
            run.push(k);
        } else {
            out.push_str(&layouts.text(&run, lang));
            run.clear();
            out.push(typed(k, lang, layouts));
        }
    }
    out.push_str(&layouts.text(&run, lang));
    out
}

/// Capitals typed in Hangul mode that are enough to tell an acronym while it
/// is typed. A late release of Shift explains one or two.
const SURE_ACRONYM_KEYS: usize = 3;

/// True for an acronym such as CLI or API: two or more capitals.
fn is_acronym(word: &str) -> bool {
    word.chars().count() >= 2 && word.chars().all(|c| c.is_ascii_uppercase())
}

/// An acronym, digits after its first letter included (Y2K, MP3).
fn is_code_name(word: &str) -> bool {
    word.chars().count() >= 2
        && word.starts_with(|c: char| c.is_ascii_uppercase())
        && word
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// The language most of the last words of `text` are in, when one clearly
/// leads. Acronyms and code don't count.
fn text_majority(text: &str) -> Option<Lang> {
    const WORDS: usize = 40;
    let (mut ko, mut en) = (0u32, 0u32);
    for word in text.split_whitespace().rev().take(WORDS) {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        if is_acronym(word) {
            continue;
        }
        match text_lang(word) {
            Some(Lang::Hangul) => ko += 1,
            Some(Lang::Latin) => en += 1,
            _ => {}
        }
    }
    // Two to one, from at least two words.
    if ko + en < 2 {
        None
    } else if ko >= 2 * en {
        Some(Lang::Hangul)
    } else if en >= 2 * ko {
        Some(Lang::Latin)
    } else {
        None
    }
}

/// The English words among the last words of a text that has Korean words
/// there too, in small letters.
fn english_in_korean(text: &str) -> Option<Vec<String>> {
    const WORDS: usize = 40;
    let mut korean = false;
    let mut english = Vec::new();
    for word in text.split_whitespace().rev().take(WORDS) {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        match text_lang(word) {
            Some(Lang::Hangul) => korean = true,
            Some(Lang::Latin) => english.push(word.to_lowercase()),
            _ => {}
        }
    }
    korean.then_some(english)
}

/// The language a word on screen is written in, when its script says so.
fn text_lang(word: &str) -> Option<Lang> {
    if word.is_empty() {
        None
    } else if word.chars().any(crate::hangul::is_syllable) {
        Some(Lang::Hangul)
    } else if word
        .chars()
        .any(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}'))
    {
        Some(Lang::Kana)
    } else if word.chars().all(|c| c.is_ascii_alphabetic()) {
        Some(Lang::Latin)
    } else {
        None
    }
}

/// The odds, in quarters of a log unit, at which the text before the cursor
/// keeps a word in the mode it was typed in, moves it to another language
/// from English mode, and turns it into English in its own mode, which
/// must be surest: words typed in their own mode come first.
const CONTEXT_STAY: i32 = 2;
const CONTEXT_FROM_ENGLISH: i32 = 4;
const CONTEXT_TO_ENGLISH: i32 = 6;
/// English this much more common than the other word needs no evidence.
const CONTEXT_COMMON: i32 = 20;

/// A reading more common than this is not given up for one choice.
const CHOICE_RANK: u32 = 5000;

/// True while the letters typed in English mode start a rare English word
/// (dismantlem, watersp): switching away mid-word would be a guess, and the
/// word's end still converts what is no English.
fn rare_english_ahead(keys: &str, settings: &Settings) -> bool {
    let latin = settings.layouts.latin.text(keys);
    latin.len() >= 4
        && latin.bytes().all(|b| b.is_ascii_alphabetic())
        && Lexicon::global().en_more_starts(&latin.to_lowercase())
}

/// How many characters before the cursor `DocText` keeps.
const DOC_CHARS: usize = 3000;

/// The text before the cursor, shared by copies of the session.
#[derive(Debug, Clone, Default)]
struct DocText(Arc<str>);

impl DocText {
    fn of(before: &str) -> Self {
        let start = before.char_indices().rev().nth(DOC_CHARS - 1);
        DocText(before[start.map_or(0, |(i, _)| i)..].into())
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether the text contains `word`, which is in Latin letters, ignoring
    /// case. Letters attached to Hangul count as a word (AWS에서).
    fn has_word(&self, word: &str) -> bool {
        let (text, word) = (self.0.as_bytes(), word.as_bytes());
        let Some(first) = word.first() else {
            return false;
        };
        let letter = |i: Option<usize>| {
            i.and_then(|i| text.get(i))
                .is_some_and(u8::is_ascii_alphanumeric)
        };
        text.windows(word.len()).enumerate().any(|(i, w)| {
            w[0].eq_ignore_ascii_case(first)
                && w.eq_ignore_ascii_case(word)
                && !letter(i.checked_sub(1))
                && !letter(Some(i + word.len()))
        })
    }

    fn contains(&self, hangul: &str) -> bool {
        self.0.contains(hangul)
    }
}

/// True when a space typed in a romaji engine with nothing to convert should
/// be a plain space rather than the engine's ideographic one (　), because
/// the sentence being written is mostly Korean or English (彼女 라고).
/// Earlier sentences, then lines above, count only while what is counted is
/// too short to tell. Japanese runs without spaces, so this counts
/// characters, an English letter as a third of a syllable.
pub fn half_width_space(before: &str) -> bool {
    const CHARS: usize = 60;
    // About four syllables: enough to go by.
    const ENOUGH: u32 = 12;
    let (mut ja, mut other) = (0u32, 0u32);
    let mut counted = 0;
    // The character after the current one, as the text runs.
    let mut next: Option<char> = None;
    for c in before.chars().rev() {
        // A sentence ends at 。！？ or at .!?… before a space (not 1.5 or a.com).
        let sentence_end = matches!(c, '。' | '！' | '？')
            || matches!(c, '.' | '!' | '?' | '…') && next.is_none_or(char::is_whitespace);
        if (c == '\n' || sentence_end) && ja + other >= ENOUGH {
            break;
        }
        next = Some(c);
        if c.is_whitespace() {
            continue;
        }
        if matches!(c, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}') {
            ja += 3;
        } else if crate::hangul::is_syllable(c) {
            other += 3;
        } else if c.is_ascii_alphabetic() {
            other += 1;
        }
        counted += 1;
        if counted == CHARS {
            break;
        }
    }
    other > ja
}

/// Japanese counterparts of ASCII punctuation, as a romaji engine types them.
const JA_PUNCTUATION: &[(char, char)] = &[
    ('.', '。'),
    (',', '、'),
    ('!', '！'),
    ('?', '？'),
    ('(', '（'),
    (')', '）'),
    ('[', '「'),
    (']', '」'),
    ('~', '〜'),
    (':', '：'),
    (';', '；'),
];

/// True for kana, kanji, and Japanese punctuation.
fn japanese_char(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff01}'..='\u{ff5e}')
}

/// The punctuation to type instead of `typed` when it doesn't fit the text
/// right before the cursor: Japanese punctuation right after Japanese typed
/// in Latin or Hangul mode (から.  → から。), and plain punctuation right
/// after Korean or English typed in a romaji engine with nothing to convert
/// (안녕。 → 안녕.). Only the character before the cursor counts, so a.com
/// or Kitchen. in Japanese text keeps its dot.
pub fn fitting_punctuation(before: &str, typed: char, lang: Lang) -> Option<char> {
    let prev = before.chars().next_back()?;
    let japanese = JA_PUNCTUATION.iter().find(|(a, _)| *a == typed)?.1;
    match lang {
        Lang::Kana => {
            (crate::hangul::is_syllable(prev) || prev.is_ascii_alphanumeric()).then_some(typed)
        }
        _ => japanese_char(prev).then_some(japanese),
    }
}

/// What an action's `text` should be to produce `keys` in `lang`.
fn replay_text(keys: &str, lang: Lang, layouts: &Layouts) -> String {
    match lang {
        Lang::Kana => layouts.romaji(keys),
        _ => keys.to_string(),
    }
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn keys(&self) -> &str {
        &self.keys
    }

    /// Chars of the current word that are visible in the application.
    pub fn on_screen(&self) -> usize {
        self.screen.chars().count() + self.screen_after.chars().count()
    }

    /// Accepts the token typed so far exactly as it appears on screen.
    fn settle_token(&mut self) {
        if !self.token.is_empty() {
            self.token_converted = true;
            self.token_latin_from = None;
        }
    }

    fn settle_screen(&mut self) {
        let after = std::mem::take(&mut self.screen_after);
        self.screen.push_str(&after);
    }

    /// The visible text of the current word.
    pub fn screen(&self) -> &str {
        &self.screen
    }

    /// State that blocks or guides conversion, for the debug log.
    pub fn debug_state(&self) -> String {
        let flags = [
            (self.dirty, "dirty"),
            (self.code, "code"),
            (self.locked, "locked"),
            (self.snippet, "snippet"),
            (self.conversion_off, "off"),
            (
                self.held.as_ref().is_some_and(|h| h.words > 1),
                "held-chain",
            ),
            (self.held.is_some(), "held"),
            (self.last.is_some(), "undoable"),
        ];
        let mut out = format!("start={:?} prev={:?}", self.start_lang, self.prev_lang);
        for (on, name) in flags {
            if on {
                out.push(' ');
                out.push_str(name);
            }
        }
        out
    }

    fn end_word(&mut self) {
        self.keys.clear();
        self.start_lang = None;
        self.screen.clear();
        self.screen_after.clear();
        self.code = false;
        self.after_latin_dot = false;
        self.dirty = false;
        self.locked = false;
        self.snippet = false;
        self.opener = None;
        self.midword_from = None;
        self.midword_flipped = None;
        self.stem = 0;
        self.replayed_word.clear();
        self.joined = None;
        self.joined_word.clear();
        self.joined_wait = false;
        self.manual = false;
        self.keyed = false;
        self.fixed = false;
        self.option = false;
        self.after_number = false;
        self.following.clear();
    }

    /// What was typed so far converted at a pause: the rest of the token is
    /// judged without it.
    fn forget_token(&mut self) {
        self.token.clear();
        self.token_screen.clear();
        self.token_tail.clear();
        self.token_converted = false;
        self.token_latin_from = None;
    }

    /// Forgets everything, e.g. after a click, focus change, or cursor key.
    pub fn reset(&mut self) {
        self.sentence = None;
        self.field_text = None;
        self.line_before = None;
        self.end_word();
        self.wide_space = false;
        self.attached = false;
        self.kana_composing = false;
        self.hangul_composing = false;
        self.held = None;
        self.token_held = None;
        self.prev_lang = None;
        self.close_acronym();
        self.word_before = None;
        self.token.clear();
        self.token_screen.clear();
        self.token_tail.clear();
        self.after_acronym = false;
        self.context_known = false;
        self.last = None;
        self.undone = None;
        self.late = None;
        self.pending = None;
        self.kept = None;
        self.missed.clear();
        self.paste_before = None;
        self.chords.clear();
        self.join_next = false;
        self.chord_ended = false;
        self.stage = 0;
        self.trail = Trail::default();
        self.expected = None;
        self.replayed_before.clear();
        self.flipped_before.clear();
        self.replayed_word.clear();
    }

    /// Forgets the words before the current one: what the screen shows for
    /// them is no longer known, so nothing may replace them.
    fn forget_before(&mut self) {
        self.held = None;
        self.token_held = None;
        self.missed.clear();
        self.last = None;
        self.late = None;
        self.undone = None;
        self.kept = None;
    }

    /// Ends the word without judging it: the engine's own way of typing
    /// showed it was meant in Hangul (a space pressed inside a chord, an
    /// abbreviation that ends in a space).
    fn end_unjudged(&mut self) {
        self.end_word();
        self.forget_before();
        self.pending = None;
        self.token.clear();
        self.token_screen.clear();
        self.token_tail.clear();
        self.attached = false;
        self.after_acronym = false;
        self.wide_space = false;
        self.context_known = true;
        self.prev_lang = Some(Lang::Hangul);
        self.word_before = Some(Lang::Hangul);
    }

    /// Tells the layout how the keys typed lately were pressed.
    fn show_chords(&self) {
        if self.engine.is_some_and(|l| l.korean.chorded()) {
            crate::semoe::set_stream(&self.chords);
        }
    }

    /// The word typed in Hangul mode as the keys say the engine shows it.
    fn engine_text(&self, layouts: &Layouts) -> String {
        format!(
            "{}{}",
            self.opener
                .filter(|_| self.snippet)
                .map_or_else(String::new, String::from),
            self.shown(Lang::Hangul, layouts)
        )
    }

    /// The next key is pressed while the chord before it is open (a chord
    /// keyboard's engine then adds it to that chord's syllable).
    pub fn join_next(&mut self, joined: bool) {
        self.join_next = joined;
    }

    /// The user pasted (Ctrl+V) after held words, with `before` the text
    /// before the cursor then. The held words wait past what the paste adds
    /// (Claude Code fh, a pasted command, then 이거 → 로), which the next
    /// report of the text before the cursor shows (`seed_context`).
    pub fn paste(&mut self, before: &str) {
        let held = self.held.take().filter(|h| {
            self.keys.is_empty() && !h.open && !h.kana_pending && before.ends_with(&h.screen)
        });
        self.reset();
        if held.is_some() {
            self.held = held;
            self.paste_before = Some(before.to_string());
        }
    }

    /// Held words wait past `pasted`, text right after them that the user
    /// pasted: one line of at most `MAX_PASTED` characters. The text stays
    /// as it is when they flip.
    fn wait_past_paste(&mut self, pasted: &str) {
        let Some(h) = self.held.take() else {
            return;
        };
        let (body, closed) = match pasted.strip_suffix(' ') {
            Some(body) => (body, true),
            None => (pasted, false),
        };
        if body.is_empty()
            || body.contains('\n')
            || body.ends_with(char::is_whitespace)
            || body.chars().count() > MAX_PASTED
            || h.bridged >= MAX_BRIDGED
        {
            return;
        }
        let mut h = h.bridge(body, None, ' ');
        if !closed {
            h.open = true;
            h.screen.pop();
        }
        self.held = Some(h);
    }

    /// The cursor went to the end of the line (End) past `skipped`. Held
    /// words keep waiting when every skipped word is one they may wait
    /// past (English that Korean sentences borrow, or a word in no list),
    /// so the next word typed still decides them (도| doop, then 이렇게).
    /// Anything else ends the context like any other move.
    pub fn end_of_line(&mut self, skipped: &str, settings: &Settings) {
        let held = self
            .held
            .take()
            .filter(|h| !h.open && h.screen.ends_with(' '));
        self.reset();
        let Some(mut h) = held else {
            return;
        };
        // What the held text says is on screen must stay exact: words
        // joined by single spaces, maybe one after the last.
        let words = skipped.strip_suffix(' ').unwrap_or(skipped);
        if words.split(' ').any(str::is_empty) && !words.is_empty() {
            return;
        }
        let d = detector(settings);
        for word in words.split(' ').filter(|w| !w.is_empty()) {
            if h.kana_pending
                || h.bridged >= MAX_BRIDGED
                || !word.chars().all(|c| c.is_ascii_alphabetic())
            {
                return;
            }
            let keys = settings.layouts.latin.keys_for(word);
            // A word in no list says nothing about either language.
            let unknown = Lang::ALL.iter().all(|&l| !d.is_word(&keys, l));
            let waits = h.lang == Lang::Latin && h.alt.lang == Lang::Hangul && h.before_nouns
                || h.awaits_english();
            if !unknown && (!waits || d.sentence_english(&keys)) {
                return;
            }
            let korean = (h.lang == Lang::Latin)
                .then(|| d.bridge_reading(&keys))
                .flatten();
            h = h.bridge(word, korean, ' ');
        }
        if !words.is_empty() && words.len() == skipped.len() {
            h.open = true;
            h.screen.pop();
        }
        self.held = Some(h);
    }

    /// The session as if the letters left of a bridged word that BackSpace
    /// went into were typed again, the held words waiting before it. `None`
    /// when they are not plain letters typed in Latin mode, or typing them
    /// would convert something.
    fn resume_bridged(
        &self,
        physical: char,
        lang: Lang,
        settings: &Settings,
        learned: &Learned,
    ) -> Option<Session> {
        let h = self.held.as_ref()?;
        let before = h.unbridged.as_deref()?;
        let rest = h.screen.get(before.screen.len()..)?;
        if h.cut == 0
            || physical == ' '
            || lang != Lang::Latin
            || !self.keys.is_empty()
            || rest.is_empty()
            || !rest.chars().all(|c| c.is_ascii_alphabetic())
        {
            return None;
        }
        let mut s = self.clone();
        s.held = Some(before.clone());
        for key in settings.layouts.latin.keys_for(rest).chars() {
            if s.key(key, lang, settings, learned).kind != ActionKind::None {
                return None;
            }
        }
        Some(s)
    }

    /// Takes the language of the word before the cursor as the previous
    /// word's, when the session has no context of its own, e.g. after a click
    /// into an existing sentence. `before` and `after` are the text around
    /// the cursor; `after` only decides words that read well in two
    /// languages, since text after the cursor is more often stale or a
    /// hidden buffer's (VS Code). Typing right after a letter edits that
    /// word, so it takes the letter's language.
    pub fn seed_context(&mut self, before: &str, after: &str) {
        if let Some(old) = self.paste_before.take() {
            match added(&old, before) {
                Some(pasted) => self.wait_past_paste(pasted),
                None => self.held = None,
            }
        }
        if self.keys.is_empty() && !self.snippet {
            self.line_before = Some(before.rsplit('\n').next().unwrap_or("").to_string());
        }
        if self.keys.is_empty() {
            self.doc_lang = text_majority(before);
            self.doc_english = english_in_korean(before);
            self.doc_text = DocText::of(before);
            self.doc_features = crate::context::features(before);
            self.inserting = after.chars().next().is_some_and(|c| !c.is_whitespace());
            self.midline = after
                .lines()
                .next()
                .is_some_and(|line| !line.trim().is_empty());
            self.following = after
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(200)
                .collect();
        }
        if self.context_known || !self.keys.is_empty() || self.held.is_some() {
            self.inside_word = None;
            return;
        }
        let neighbor = before.chars().next_back().filter(|c| c.is_alphanumeric());
        self.inside_word = neighbor.map(|c| text_lang(&c.to_string()));
        let start = before
            .rfind(|c: char| !c.is_ascii_alphabetic())
            .map_or(0, |i| {
                i + before[i..].chars().next().map_or(1, char::len_utf8)
            });
        self.joined_word = before[start..].to_string();
        // Only between words; a word under the cursor is not known here.
        if !before.ends_with(char::is_whitespace) {
            return;
        }
        let word = before
            .split_whitespace()
            .next_back()
            .unwrap_or("")
            .trim_matches(|c: char| !c.is_alphanumeric());
        self.prev_lang = text_lang(word);
    }

    /// True when the undo just applied, of a conversion of `keys`, says that
    /// they are a word to leave alone.
    pub fn learns_revert(&self, keys: &str, settings: &Settings) -> bool {
        self.reverted_in
            .is_none_or(|typed| !detector(settings).meant_elsewhere(keys, typed))
    }

    /// A word in no dictionary that was typed and kept, once.
    pub fn take_typed_word(&mut self) -> Option<(String, Lang)> {
        self.typed.take()
    }

    /// What the last word used of the learned data, once.
    pub fn take_used(&mut self) -> Option<Used> {
        self.used.take()
    }

    /// A word the user switched input modes for although its keys read as
    /// a word in the other mode too (cmd over 층), once: that reading is the
    /// one they mean from now on.
    pub fn take_chosen_word(&mut self) -> Option<(String, Lang)> {
        self.chosen.take()
    }

    /// `before → after` for the conversion just applied, once.
    pub fn take_hint(&mut self) -> Option<String> {
        self.hint.take()
    }

    /// Turns conversion off for the focused field. Snippets still expand.
    pub fn set_conversion_off(&mut self, off: bool) {
        if off != self.conversion_off {
            self.reset();
            self.conversion_off = off;
        }
    }

    fn converting(&self, settings: &Settings) -> bool {
        settings.enabled && !self.conversion_off && !self.past_first_word(settings)
    }

    /// With `first_word_only`, a word after the first one since focus came
    /// in. The second one may still decide a held first word, and converts
    /// only together with it.
    fn past_first_word(&self, settings: &Settings) -> bool {
        settings.first_word_only
            && (self.words_since_focus > 2 || self.words_since_focus == 2 && self.held.is_none())
    }

    /// Focus came into a field: everything is forgotten, and with
    /// `first_word_only` the next word may convert again.
    pub fn focus_in(&mut self) {
        self.reset();
        self.words_since_focus = 0;
    }

    /// Keeps the first `chars` of the visible text, after the frontend
    /// committed text that stays part of the word.
    pub fn set_on_screen(&mut self, chars: usize) {
        if chars != self.on_screen() {
            self.screen = self.screen.chars().take(chars).collect();
        }
    }

    /// Call before the first key of a word with whether the Hangul engine is
    /// already composing a syllable. If it is, the session was reset
    /// mid-syllable and only sees the remaining keys (변 leaves us), so the
    /// word is left alone.
    pub fn set_hangul_composing(&mut self, composing: bool) {
        self.hangul_composing = composing;
    }

    /// Whether `before`, the text before the cursor, still ends with the word
    /// being typed. If so, a reported cursor move didn't leave the word. The
    /// last syllable may still be in the engine's `preedit`.
    pub fn in_place(&self, before: &str, preedit: &str) -> bool {
        !self.keys.is_empty()
            && !(self.screen.is_empty() && preedit.is_empty())
            && before
                .strip_suffix(preedit)
                .unwrap_or(before)
                .strip_suffix(&self.screen_after)
                .is_some_and(|before| before.ends_with(&self.screen))
    }

    /// Reports text the input method committed for this field.
    pub fn committed(&mut self, text: &str) {
        if let Some(h) = self.held.as_mut().filter(|h| h.kana_pending) {
            h.screen = text.to_string();
            h.shown_text = text.to_string();
            h.kana_pending = false;
            return;
        }
        if let Some(layouts) = self.engine {
            return self.engine_committed(text, &layouts);
        }
        // Only Hangul is composed by the engine; Latin letters are counted from
        // the keys, and a romaji engine commits earlier text, never this word.
        // Some frontends also deliver unused keys such as Space as late commits,
        // which belong to no word.
        // An opener typed right after a word flushed that word's last
        // syllable, which is before the opener on screen.
        let opened = self.snippet && self.keys.is_empty();
        if self.start_lang == Some(Lang::Hangul) && !opened {
            for c in text.chars().filter(|&c| crate::hangul::is_composed(c)) {
                if self.flipped_before.starts_with(c) {
                    self.flipped_before.drain(..c.len_utf8());
                } else {
                    self.flipped_before.clear();
                    self.screen.push(c);
                    self.show_replayed_marks();
                }
            }
        } else if self.keys.is_empty() && !self.token.is_empty() {
            // The rest of a word the engine flushed at punctuation (www.).
            self.token_screen
                .extend(text.chars().filter(|&c| crate::hangul::is_composed(c)));
        }
    }

    /// Adds any punctuation that comes next in the replayed word to `screen`.
    fn show_replayed_marks(&mut self) {
        let Some(rest) = self.replayed_word.strip_prefix(&self.screen) else {
            return self.replayed_word.clear();
        };
        let marks = rest.chars().take_while(|&c| !crate::hangul::is_composed(c));
        self.screen.extend(marks);
    }

    /// A commit of an engine that commits everything it types: the word's
    /// text on screen is what it committed, and it must be what the keys
    /// say, or the word is left alone.
    fn engine_committed(&mut self, text: &str, layouts: &Layouts) {
        self.show_chords();
        self.trail.commit(text);
        let mut text = text;
        while let Some(want) = self.replayed_before.chars().next() {
            let Some(got) = text.chars().next() else {
                return;
            };
            if got != want {
                self.replayed_before.clear();
                self.forget_before();
                self.dirty = true;
                return;
            }
            self.replayed_before.drain(..want.len_utf8());
            text = &text[got.len_utf8()..];
        }
        // Some frontends deliver a key nobody used, such as Space, as a
        // late commit, which belongs to no word.
        if text.trim().is_empty() {
            return;
        }
        if self.start_lang == Some(Lang::Hangul) && !self.keys.is_empty() {
            // The word is over on screen (an abbreviation such as 기는 ).
            if text.contains(char::is_whitespace) {
                // Signs typed one by one become words with a space too (the
                // TE of TEST is 지. on Gallium): the token's end tells.
                if self.trail.lone() {
                    self.dirty = true;
                } else {
                    self.end_unjudged();
                }
                return;
            }
            self.screen.push_str(text);
            if !self.engine_text(layouts).starts_with(&self.screen) {
                self.dirty = true;
            }
        } else if self.expected.take().is_some_and(|rest| rest != text) {
            self.forget_before();
        }
    }

    /// What a romaji engine's preedit holds before the current word, which a
    /// switch away must commit rather than drop: earlier Japanese not yet
    /// confirmed (世界のKitchenから before 를). The word shows as its romaji
    /// reading; engines may show letters full-width. When the preedit doesn't
    /// end with the word, all of it is kept if it holds earlier text (losing
    /// text is worse), and none if it holds only this word.
    pub fn preedit_before_word(&self, preedit: &str, layouts: &Layouts) -> String {
        // After Space, the undo covers the whole preedit: the previous mode
        // was a different one, so nothing before the word can be in it.
        if self.keys.is_empty()
            && matches!(&self.pending, Some(Pending::Undo { lang, .. }) if *lang != Lang::Kana)
        {
            return String::new();
        }
        let r = romaji::reading(&layouts.romaji(&self.keys));
        let word: Vec<char> = format!("{}{}", r.kana, r.pending).chars().collect();
        let shown: Vec<char> = preedit.chars().collect();
        let narrow = |c: char| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            _ => c,
        };
        let ends = shown.len() >= word.len()
            && shown[shown.len() - word.len()..]
                .iter()
                .zip(&word)
                .all(|(&a, &b)| narrow(a).eq_ignore_ascii_case(&narrow(b)));
        let keep = if ends {
            shown.len() - word.len()
        } else if self.kana_composing {
            shown.len()
        } else {
            0
        };
        shown[..keep].iter().collect()
    }

    /// Reports an input method switch the addon didn't make: `by_key` for
    /// the user's switch key, false for a program (fcitx5-remote, the tray).
    pub fn mode_switched(&mut self, by_key: bool) {
        self.close_acronym();
        // A snippet name reads the same in any mode, so it still expands.
        if !self.keys.is_empty() && !self.snippet {
            self.dirty = true;
        }
        self.last = None;
        self.undone = None;
        self.late = None;
        if self.keys.is_empty() {
            self.manual = true;
            self.keyed = by_key;
        }
        // Between words, held words still wait: 한/영 then a clear word may
        // decide them (so github, 한/영, 에서).
        if !self.keys.is_empty() {
            self.held = None;
        }
        // The part of the token typed in the previous mode was meant as shown
        // (S26U, then 를).
        self.settle_token();
        self.prev_lang = None;
        self.kept = None;
        self.missed.clear();
        self.stage = 0;
        self.chord_ended = false;
        // What comes next was meant in the mode the user chose.
        self.trail = Trail::after(true, true);
    }

    /// Reports Backspace. `preedit_empty` tells whether the engine had no preedit.
    pub fn backspace(&mut self, lang: Lang, preedit_empty: bool, layouts: &Layouts) {
        if let Some(s) = self.sentence.as_mut()
            && !s.moved
            && !s.backspace(lang, preedit_empty, layouts)
        {
            self.sentence = None;
        }
        let before = self.keys.len();
        self.close_acronym();
        self.wide_space = false;
        self.token_latin_from = None;
        self.engine = layouts.korean.commits_all().then_some(*layouts);
        self.stage = 0;
        self.chord_ended = false;
        self.trail.erase(preedit_empty);
        if self.expected.take().is_some_and(|rest| !rest.is_empty()) {
            self.forget_before();
        }
        self.show_chords();
        self.backspace_keys(lang, preedit_empty, layouts);
        let gone = before - self.keys.len().min(before);
        // The record loses the keys that went, or what is typed next
        // would not follow the word's keys in it.
        let kept = self
            .chords
            .len()
            .saturating_sub(gone.max(usize::from(before == 0)));
        self.chords.truncate(kept);
        if self.dirty || before == 0 {
            self.chords.clear();
        }
        self.show_chords();
        // The token loses the same keys, so a later phrase or part check
        // doesn't bring back deleted text.
        if gone > 0
            && self.token.len() >= gone
            && self.token.is_char_boundary(self.token.len() - gone)
        {
            self.token.truncate(self.token.len() - gone);
        } else if before == 0 || self.dirty {
            self.token.clear();
            self.token_screen.clear();
            self.token_tail.clear();
            self.token_held = None;
        }
        // A word switched mid-word and then corrected was often switched by
        // the typo: the keys left are judged again (rkatk with a typo).
        if gone > 0
            && lang != Lang::Kana
            && self.locked
            && self.stem == 0
            && self.midword_from.is_some_and(|l| l != Lang::Kana)
        {
            self.locked = false;
            self.midword_from = None;
            self.midword_flipped = None;
        }
    }

    fn backspace_keys(&mut self, lang: Lang, preedit_empty: bool, layouts: &Layouts) {
        self.settle_screen();
        self.last = None;
        self.undone = None;
        self.late = None;
        if self.keys.is_empty() {
            // The snippet's opener was deleted.
            if self.snippet {
                self.end_word();
            }
            self.missed.clear();
            self.attached = false;
            self.kept = None;
            // Back into English that held words wait past: they keep
            // waiting, so text typed again still decides them (flatpak dp
            // local translate, BackSpace, translate 깔아놨는데).
            if let Some(h) = self.held.as_mut()
                && h.erase()
            {
                self.prev_lang = Some(if h.bridged > 0 { Lang::Latin } else { h.lang });
                return;
            }
            self.held = None;
            // Back into earlier text: the next word reads its context, and the
            // letters it joins, from the field again.
            self.context_known = false;
            self.prev_lang = None;
            return;
        }
        if lang == Lang::Hangul && preedit_empty {
            // A committed syllable went: drop the keys that typed it, so a
            // corrected word still converts. The engine may have composed
            // otherwise (AutoReorder), and then the keys are unknown.
            let Some(syllable) = self.screen.pop() else {
                self.dirty = true;
                return;
            };
            let typed = layouts.korean.decompose(&syllable.to_string());
            if !self.dirty && self.stem == 0 && self.keys.ends_with(&typed) {
                self.keys.truncate(self.keys.len() - typed.len());
            } else {
                self.dirty = true;
            }
            if self.keys.is_empty() && !self.dirty {
                self.end_word();
            }
            return;
        }
        // Backspace removes a whole kana (or one pending letter): drop the
        // keys that typed it.
        if lang == Lang::Kana {
            let shown = |keys: &str| {
                let r = romaji::reading(&layouts.romaji(keys));
                r.kana.chars().count() + r.pending.chars().count()
            };
            let target = shown(&self.keys).saturating_sub(1);
            while !self.keys.is_empty() && shown(&self.keys) > target {
                self.keys.pop();
            }
            if shown(&self.keys) != target {
                self.dirty = true;
            }
            if self.keys.is_empty() {
                self.end_word();
            }
            return;
        }
        self.keys.pop();
        if lang == Lang::Latin {
            self.screen.pop();
        }
        if self.keys.is_empty() {
            self.end_word();
        }
    }

    /// Reports a printable key before the input method sees it. `physical`
    /// names the key by what it types on US QWERTY; `\n` and `\t` stand for
    /// Return and Tab.
    pub fn key(
        &mut self,
        physical: char,
        lang: Lang,
        settings: &Settings,
        learned: &Learned,
    ) -> Action {
        // Tests and benchmarks mark a key pressed in the chord before it.
        if physical == crate::semoe::JOIN {
            self.join_next = true;
            return Action::none();
        }
        self.in_chord = std::mem::take(&mut self.join_next);
        let korean = settings.layouts.korean;
        if !korean.commits_all() {
            self.engine = None;
            return self.key_typed(physical, lang, settings, learned);
        }
        self.engine = Some(settings.layouts);
        if korean.chorded() {
            if self.chords.len() >= CHORD_RECORD {
                self.chords.drain(..CHORD_RECORD / 2);
            }
            self.chords
                .push((korean.engine_key(physical), self.in_chord));
        }
        self.show_chords();
        let lone = lang == Lang::Hangul && korean.chorded();
        if lone {
            let mut trail = std::mem::take(&mut self.trail);
            trail.press(
                physical,
                self.in_chord,
                || self.korean_line(),
                |token| detector(settings).may_be_letters(&token.text()),
            );
            self.trail = trail;
        } else {
            self.trail = Trail::default();
        }
        if lang != Lang::Hangul {
            self.stage = 0;
            self.chord_ended = false;
        } else {
            // The symbol extension types text the keys don't tell.
            let (extension, stage) = korean.stage_step(self.stage, physical);
            if extension {
                let trail = std::mem::take(&mut self.trail);
                let chords = std::mem::take(&mut self.chords);
                self.reset();
                self.trail = trail;
                self.chords = chords;
                self.stage = stage;
                return Action::none();
            }
            self.stage = stage;
            if std::mem::take(&mut self.chord_ended) && self.in_chord {
                self.chord_ended = true;
                self.trail = Trail::after(true, true);
                return Action::none();
            }
            // A space pressed inside a chord is the engine's own way to
            // end a word: it types the syllable and then the space.
            if physical == ' ' && self.in_chord && korean.chorded() {
                self.end_unjudged();
                self.trail = Trail::after(true, false);
                self.chord_ended = true;
                return Action::none();
            }
        }
        // What the engine was to commit for the word before never came.
        if self.expected.take().is_some_and(|rest| !rest.is_empty()) {
            self.forget_before();
        }
        if !std::mem::take(&mut self.replayed_before).is_empty() {
            self.forget_before();
            self.dirty = true;
        }
        let word = (lang == Lang::Hangul
            && self.start_lang == Some(Lang::Hangul)
            && !self.keys.is_empty())
        .then(|| (self.engine_text(&settings.layouts), self.screen.clone()));
        let mut action = self.key_typed(physical, lang, settings, learned);
        if lone {
            action = self.with_trail(action, physical, settings, learned);
        }
        if lang == Lang::Hangul && action.kind == ActionKind::None && self.keys.is_empty() {
            // The word ended as typed: the engine commits the rest of it.
            if let Some((text, screen)) = word {
                match text.strip_prefix(screen.as_str()) {
                    Some(rest) => self.expected = Some(rest.to_string()),
                    None => self.forget_before(),
                }
            }
            // A symbol may wait in the engine or turn into a word there.
            if !matches!(physical, ' ' | '\n' | '\t') {
                self.forget_before();
            }
        }
        let action = self.replayed(action, settings);
        if !lone && action.kind != ActionKind::None && action.lang == Lang::Hangul {
            self.trail = if physical.is_whitespace() {
                Trail::ended(true)
            } else if action.kind == ActionKind::Replay {
                Trail::replayed(&action.text)
            } else {
                Trail::after(true, true)
            };
        }
        action
    }

    /// True when the text before the cursor on its line is Korean.
    fn korean_line(&self) -> bool {
        self.prev_lang == Some(Lang::Hangul)
            || self
                .line_before
                .as_ref()
                .is_some_and(|line| line.chars().any(crate::hangul::is_syllable))
    }

    /// `action`, or at a token's end one of its own, with the keys pressed
    /// one by one before it that it shows were meant in English.
    fn with_trail(
        &mut self,
        action: Action,
        physical: char,
        settings: &Settings,
        learned: &Learned,
    ) -> Action {
        let end = physical.is_whitespace();
        // An acronym the session found may be the end of a longer one, but
        // it knows more than the keys once some went down together.
        let own = if end
            && (action.kind == ActionKind::None
                || action.kind == ActionKind::Commit
                    && action.lang == Lang::Hangul
                    && self.trail.token.lone())
        {
            self.lone_token(physical, settings, learned)
        } else {
            None
        };
        let kept = own.as_ref().is_some_and(|a| a.lang == Lang::Hangul);
        let mut action = own.unwrap_or(action);
        // An acronym a pause turned into letters goes on.
        if !end && self.trail.name > 0 && self.name_so_far(&action, settings) {
            return action;
        }
        if action.kind != ActionKind::None {
            // The part of the deletion that belongs to this token, not
            // counting earlier marks and tokens added by the trail.
            let (gone, new) = (action.expect.clone(), action.text.clone());
            action = self.take_trail(action, !end, settings);
            if kept {
                // Marks that follow letters are typed as after letters.
                self.trail.korean &= !self.trail.token.lone();
                self.trail.token.read = true;
                let shown = &mut self.trail.token.shown;
                match shown.strip_suffix(gone.as_str()).map(str::len) {
                    Some(stays) => {
                        shown.truncate(stays);
                        shown.push_str(&new);
                    }
                    None => self.trail.lost = true,
                }
            }
            if action.lang != Lang::Hangul {
                self.trail = Trail::default();
            } else if !kept && end {
                self.trail = Trail::ended(self.trail.korean);
            } else if !kept {
                self.trail = Trail::after(self.trail.korean, true);
            }
        }
        // A line of its own begins.
        if matches!(physical, '\n' | '\t') {
            self.trail = Trail::after(false, false);
        }
        action
    }

    /// A token whose keys, or some of them, went down one by one and are
    /// letters (NOTE:, Hold, GS리테일).
    fn lone_token(&mut self, ch: char, settings: &Settings, learned: &Learned) -> Option<Action> {
        let Layouts { latin, korean, .. } = settings.layouts;
        let d = detector(settings);
        let token = &self.trail.token;
        let keys = &token.keys;
        let text = |keys: &[(char, bool)]| keys.iter().map(|&(k, _)| k).collect::<String>();
        // What a pause already turned into letters shows them.
        let name = self.trail.name;
        let whole = latin.text(&text(&keys[..name])) + &korean.pressed(&keys[name..]);
        if self.trail.lost
            || !self.converting(settings)
            || !whole.starts_with(&token.shown)
            || is_excluded(&text(keys), Lang::Hangul, settings, learned)
            || (whole.chars().next()).is_some_and(|c| settings.snippets.contains_key(&c))
        {
            return None;
        }
        let letter = |&(k, _): &(char, bool)| latin.output(k).is_ascii_alphabetic();
        let (from, new, target) = if token.lone() {
            // After Korean the marks before the letters are what they show.
            let from = if self.trail.korean && name == 0 {
                let typed = text(keys);
                let at = d.letters_start(&typed)?;
                typed[..at].chars().count()
            } else {
                0
            };
            let letters = text(&keys[from..]);
            (from, latin.text(&letters), d.lone_letters(&letters)?)
        } else {
            let mut new = String::new();
            let mut i = 0;
            while i < keys.len() {
                let lone = |i: usize| !keys[i].1 && keys.get(i + 1).is_none_or(|k| !k.1);
                let run = lone(i);
                let end = (i + 1..keys.len())
                    .find(|&j| lone(j) != run)
                    .unwrap_or(keys.len());
                let part = &keys[i..end];
                let shown = korean.pressed(part);
                match part.iter().position(letter) {
                    Some(a)
                        if run
                            && latin.output(part[a].0).is_ascii_uppercase()
                            && d.lone_letters(&text(&part[a..])).is_some() =>
                    {
                        new.push_str(&korean.pressed(&part[..a]));
                        new.push_str(&latin.text(&text(&part[a..])));
                    }
                    _ => new.push_str(&shown),
                }
                i = end;
            }
            (0, new, Lang::Hangul)
        };
        let before = korean.pressed(&keys[..from]);
        let original = whole.strip_prefix(before.as_str())?.to_string();
        if original == new {
            return None;
        }
        let expect = token.shown.strip_prefix(before.as_str())?.to_string();
        let acronym = token.lone() && target == Lang::Hangul;
        let last = LastConversion {
            keys: text(&keys[from..]),
            original_text: korean.pressed(&keys[from..]),
            original_lang: Lang::Hangul,
            screen: format!("{new}{ch}"),
            trailing: ch.to_string(),
            midword: false,
            hint: String::new(),
        };
        self.pending_hint = Some(format!("{original} → {new}"));
        self.pending = Some(Pending::Boundary { last });
        self.forget_before();
        self.attached = false;
        self.after_acronym = acronym;
        self.prev_lang = (!acronym).then_some(target);
        self.word_before = Some(target);
        self.context_known = true;
        Some(Action {
            kind: ActionKind::Commit,
            lang: target,
            text: new,
            delete: Some(expect.chars().count()),
            strict: expect.chars().count() > 3,
            expect,
            prefix: String::new(),
            pass_key: true,
            on_screen_after: None,
        })
    }

    /// `action`, which turned the word into English, with the keys before
    /// the word pressed one by one: its first letters (the capital
    /// of Hold opens Semoe's symbol extension), and on a line without Korean
    /// the marks and tokens before it (`1/ ` is `1. `). `key`: the token
    /// ends in the key being typed.
    fn take_trail(&mut self, mut action: Action, key: bool, settings: &Settings) -> Action {
        let Layouts { latin, korean, .. } = settings.layouts;
        let trail = &self.trail;
        if action.kind != ActionKind::Commit
            || !action.prefix.is_empty()
            || trail.lost
            || trail.name > 0
            || !trail.token.lone()
            || action
                .delete
                .is_some_and(|n| n != action.expect.chars().count())
        {
            return action;
        }
        let mut keys = trail.token.text();
        if key && action.pass_key {
            keys.pop();
        }
        // Whole tokens before this one that the action covers.
        let mut before: Vec<&Token> = trail.before.iter().collect();
        while keys.len() < action.text.len() {
            let Some(token) = before.pop() else {
                return action;
            };
            keys.insert(0, ' ');
            keys.insert_str(0, &token.text());
        }
        let at = keys.len() - action.text.len();
        if !keys.is_char_boundary(at) || latin.text(&keys[at..]) != action.text {
            return action;
        }
        let from = if trail.korean {
            detector(settings)
                .letters_start(&keys)
                .map_or(at, |i| i.min(at))
        } else {
            0
        };
        let lead: Vec<(char, bool)> = keys[from..at].chars().map(|k| (k, false)).collect();
        let (mut shown, mut text) = (String::new(), String::new());
        if !trail.korean {
            for token in before {
                shown.push_str(&token.shown);
                shown.push(' ');
                if token.read {
                    text.push_str(&token.shown);
                } else {
                    text.push_str(&latin.text(&token.text()));
                }
                text.push(' ');
            }
        }
        shown.push_str(&korean.pressed(&lead));
        text.push_str(&latin.text(&keys[from..at]));
        let same: usize = shown
            .chars()
            .zip(text.chars())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum();
        let (shown, text) = (&shown[same..], &text[same..]);
        // The screen must hold what the keys say.
        let mut screen = String::new();
        for token in &trail.before {
            screen.push_str(&token.shown);
            screen.push(' ');
        }
        screen.push_str(&trail.token.shown);
        if shown == text
            || !screen
                .strip_suffix(action.expect.as_str())
                .is_some_and(|s| s.ends_with(shown))
        {
            return action;
        }
        match &mut self.pending {
            Some(Pending::Midword { flipped, .. }) if flipped.is_none() => {
                *flipped = Some(Flipped {
                    screen: text.to_string(),
                    original: shown.to_string(),
                    replayed: false,
                });
            }
            Some(Pending::Boundary { last }) => {
                last.original_text.insert_str(0, shown);
                last.screen.insert_str(0, text);
            }
            _ => return action,
        }
        if let Some(hint) = &mut self.pending_hint
            && let Some((was, is)) = hint.split_once(" → ")
        {
            *hint = format!("{shown}{was} → {text}{is}");
        }
        action.text.insert_str(0, text);
        action.expect.insert_str(0, shown);
        action.delete = Some(action.expect.chars().count());
        action
    }

    /// An action as the addon gets it: keys replayed into a chord keyboard
    /// say which of them to press together.
    fn replayed(&mut self, mut action: Action, settings: &Settings) -> Action {
        if action.kind == ActionKind::Replay && action.lang == Lang::Hangul {
            let korean = settings.layouts.korean;
            if korean.chorded() {
                action.text = korean.replay_keys(&action.text);
            }
            if korean.commits_all()
                && let Some(at) = action.text.rfind(' ')
            {
                self.replayed_before = korean.compose(&action.text[..=at]).text;
            }
        }
        action
    }

    fn key_typed(
        &mut self,
        physical: char,
        lang: Lang,
        settings: &Settings,
        learned: &Learned,
    ) -> Action {
        if let Some(action) = self.sentence_key(physical, lang, settings) {
            return action;
        }
        if self.sentence.is_some() {
            // Conversion goes on inside the sentence; nothing in it ends
            // the sentence.
            let sentence = self.sentence.take();
            let action = self.key_word(physical, lang, settings, learned);
            self.sentence = sentence;
            return action;
        }
        self.key_word(physical, lang, settings, learned)
    }

    fn key_word(
        &mut self,
        physical: char,
        lang: Lang,
        settings: &Settings,
        learned: &Learned,
    ) -> Action {
        self.pressed = physical;
        self.undone = None;
        // A paste no report showed: what is on screen is not known.
        if self.paste_before.take().is_some() {
            self.held = None;
        }
        // Typing on after BackSpace went into a word the held words wait
        // past: the letters left of it start the word again (loc|, then al).
        if self
            .held
            .as_ref()
            .is_some_and(|h| h.open && (physical != ' ' || h.cut > 0))
        {
            match self.resume_bridged(physical, lang, settings, learned) {
                Some(resumed) => *self = resumed,
                None => self.held = None,
            }
        }
        let (at, started) = (self.token.len(), self.keys.is_empty());
        // A word that switched from Hangul to English mid-word (llama of
        // llama.cpp).
        let switched_word = lang == Lang::Latin
            && self.locked
            && self.midword_from == Some(Lang::Hangul)
            && !self.dirty
            && !self.keys.is_empty();
        // An acronym that a pause already turned into letters (BY of BY-SA).
        let paused_acronym = self.keys.is_empty() && self.acronym_open.is_some();
        let action = self.key_inner(physical, lang, settings, learned);
        if started && !self.keys.is_empty() {
            self.word_at = at.min(self.token.len());
        }
        if action.kind != ActionKind::None {
            let switched = !self.token_converted
                && lang == Lang::Hangul
                && action.lang == Lang::Latin
                && matches!(self.pending, Some(Pending::Midword { .. }));
            self.token_latin_from = switched.then_some(self.word_at);
            self.token_converted = true;
            self.late = None;
        }
        // A dot, or the hyphen that joins capitals (BY-SA).
        let dot = !settings.layouts.korean.is_jamo_key(physical)
            && matches!(settings.layouts.latin.output(physical), '.' | '-');
        let address_joined = std::mem::take(&mut self.address_joined);
        if dot || matches!(physical, ' ' | '\n' | '\t') {
            self.latin_dot = dot
                && (address_joined
                    || paused_acronym
                    || switched_word && action.kind == ActionKind::None
                    // A word typed in Hangul mode that the dot turned
                    // English (llama of llama.cpp on 세벌식 390, where no
                    // key switched it before).
                    || lang == Lang::Hangul
                        && action.kind == ActionKind::Commit
                        && action.lang == Lang::Latin
                    || lang == Lang::Hangul
                        && action.kind == ActionKind::Commit
                        && action.lang == Lang::Hangul
                        && is_acronym(&action.text));
        }
        if matches!(physical, ' ' | '\n' | '\t') {
            self.token_converted = false;
            self.token_latin_from = None;
        }
        let action = self.narrow_space(lang, action);
        if self.keys.is_empty() {
            self.wide_space = false;
        }
        action
    }

    /// A romaji engine just typed its wide space (　) for a Space with
    /// nothing to convert, right before the cursor.
    pub fn after_wide_space(&mut self) {
        self.wide_space = true;
    }

    /// Between Japanese and another language a plain space fits: when the
    /// word after a romaji engine's wide space leaves Kana, the space is
    /// typed again as a plain one.
    fn narrow_space(&mut self, lang: Lang, mut action: Action) -> Action {
        if !self.wide_space || action.kind == ActionKind::None {
            return action;
        }
        self.wide_space = false;
        if lang == Lang::Kana
            && action.lang != Lang::Kana
            && action.delete.is_none_or(|n| n == 0)
            && action.expect.is_empty()
            && self.on_screen() == 0
        {
            action.delete = Some(1);
            action.expect = "\u{3000}".to_string();
            action.prefix.insert(0, ' ');
        }
        action
    }

    fn key_inner(
        &mut self,
        physical: char,
        lang: Lang,
        settings: &Settings,
        learned: &Learned,
    ) -> Action {
        self.pending = None;
        self.pending_hint = None;
        self.hint = None;
        self.settle_screen();
        if !self.converting(settings) && settings.snippets.is_empty() {
            self.reset();
            return Action::none();
        }
        let mut rejoin = None;
        // A name with more words after this one (today date {format})
        // goes on as a sentence snippet.
        if physical == ' '
            && self.snippet
            && let Some(s) = self.sentence_from_word(lang, settings)
        {
            self.reset();
            self.sentence = Some(s);
            return Action::none();
        }
        if matches!(physical, ' ' | '\n')
            && self.snippet
            && !self.keys.is_empty()
            && let Some(run) = self.snippet_command(settings)
            && let Ok(run) = run.inspect_err(|why| self.notice = Some(why.clone()))
        {
            return self.hand_over(run, lang);
        }
        if matches!(physical, ' ' | '\n' | '\t') {
            if let Some(action) = self.finish_token(physical, lang, settings) {
                return action;
            }
            rejoin = self.hyphenated_bridge(physical, lang, settings);
            self.ended_token = std::mem::take(&mut self.token);
            self.token_screen.clear();
            self.token_tail.clear();
            self.token_held = None;
        } else {
            if let Some(action) = self.address_at_join(physical, lang, settings) {
                return action;
            }
            self.token.push(physical);
        }
        if let Some(action) = self.mark_after_acronym(physical, lang, settings) {
            return action;
        }
        let mut class = classify(physical, lang, &settings.layouts);
        if matches!(class, KeyClass::Digit) && self.latin_mark_meant(physical, lang, settings) {
            class = KeyClass::Other(settings.layouts.latin.output(physical));
        }
        if matches!(class, KeyClass::Word) && self.hangul_symbol_meant(physical, lang, settings) {
            let symbol = settings.layouts.korean.symbol(physical);
            class = if symbol.is_ascii_digit() {
                KeyClass::Digit
            } else {
                KeyClass::Other(symbol)
            };
        }
        if self.digits_as_jamo(physical, lang, settings) {
            class = KeyClass::Word;
        }
        if self.snippet
            && matches!(class, KeyClass::Word | KeyClass::Digit)
            && let Some(action) = self.expand_at_once(physical, lang, settings)
        {
            return action;
        }
        let ch = match class {
            KeyClass::Word => return self.letter(physical, lang, settings, learned),
            KeyClass::Digit => physical,
            KeyClass::Other(typed) if self.long_vowel_mark(typed, lang, settings) => {
                return self.letter(physical, lang, settings, learned);
            }
            KeyClass::Other(typed) => typed,
        };
        if matches!(class, KeyClass::Digit) {
            self.last = None;
            self.undone = None;
            self.late = None;
            // A digit in a snippet name (;rd4) is part of the name.
            self.leave_snippet(physical, settings);
            if self.snippet {
                self.keys.push(physical);
                if lang == Lang::Hangul {
                    if !settings.layouts.korean.commits_all() {
                        self.screen_after
                            .push(typed(physical, lang, &settings.layouts));
                    }
                } else if lang != Lang::Kana {
                    self.screen.push(typed(physical, lang, &settings.layouts));
                }
                return Action::none();
            }
            // A number before a word (100마리, 3時) stands apart, so the word
            // after it is judged alone.
            if self.keys.is_empty() && !self.snippet && !self.code && !self.dirty {
                // The digit is on screen along with the marks before it ($5k).
                if !(self.token_tail.is_empty() && self.token_screen.is_empty()) {
                    self.token_tail
                        .push(typed(physical, lang, &settings.layouts));
                }
                self.missed.clear();
                // Like punctuation, a digit doesn't use up the switch key
                // (4th).
                let switched = (self.manual, self.keyed);
                self.end_word();
                (self.manual, self.keyed) = switched;
                self.hold_past_digit(physical, lang, settings);
                self.attached = false;
                return Action::none();
            }
            if self.start_lang.is_none() {
                self.start_lang = Some(lang);
                self.attached = false;
            }
            self.code = true;
            if lang == Lang::Hangul {
                if !settings.layouts.korean.commits_all() {
                    self.screen_after
                        .push(typed(physical, lang, &settings.layouts));
                }
            } else if lang != Lang::Kana {
                self.screen.push(typed(physical, lang, &settings.layouts));
            }
            return Action::none();
        }
        // A romaji engine would compose the prefix and name itself.
        if self.keys.is_empty()
            && !self.code
            && lang != Lang::Kana
            && !ch.is_alphanumeric()
            && !ch.is_whitespace()
            && settings.snippets.contains_key(&ch)
        {
            self.last = None;
            self.undone = None;
            self.late = None;
            // Converting earlier words now would have to replace the opener
            // too.
            self.held = None;
            self.missed.clear();
            // The opener is on screen before the word, which matters if this
            // turns out not to be a snippet ('70s).
            let tail = std::mem::replace(&mut self.token_tail, ch.to_string());
            self.token_screen.push_str(&tail);
            self.start_lang = Some(lang);
            self.snippet = true;
            self.opener = Some(ch);
            self.screen = ch.to_string();
            return Action::none();
        }
        if !matches!(physical, ' ' | '\n' | '\t') {
            let tail = std::mem::take(&mut self.token_tail);
            self.token_screen.push_str(&tail);
            // A snippet's opener is already in the tail.
            let opener = self.opener.filter(|_| self.snippet);
            let shown = opener.and_then(|c| self.screen.strip_prefix(c));
            self.token_screen.push_str(shown.unwrap_or(&self.screen));
            self.token_tail.push(ch);
        }
        // Punctuation that leads a word doesn't use up the switch key: the
        // letters after it are still meant in that mode ("cmd에).
        // Nor does it end the sentence so far: the word after it still
        // follows the word before (Use :wq to save).
        let switched = (self.keys.is_empty() && !ch.is_whitespace() && !ch.is_alphanumeric())
            .then_some((self.manual, self.keyed, self.prev_lang));
        let action = self.boundary(ch, lang, settings, learned);
        if let Some((manual, keyed, prev_lang)) = switched {
            self.manual = manual;
            self.keyed = keyed;
            if action.kind == ActionKind::None {
                self.prev_lang = prev_lang;
            }
        }
        if let Some(held) = rejoin
            && action.kind == ActionKind::None
            && self.held.is_none()
        {
            self.held = Some(held);
        }
        // An opener right after a word ends that word and opens a snippet
        // like one typed alone (prism!email).
        if self.keys.is_empty()
            && !self.code
            && !self.snippet
            && lang != Lang::Kana
            && !ch.is_alphanumeric()
            && !ch.is_whitespace()
            && action.kind == ActionKind::None
            && settings.snippets.contains_key(&ch)
        {
            self.start_lang = Some(lang);
            self.snippet = true;
            self.opener = Some(ch);
            self.screen = ch.to_string();
        }
        action
    }

    /// Held words set aside at a hyphen, waiting past the token when it is
    /// English joined by hyphens (그 e-mail 주소).
    fn hyphenated_bridge(&mut self, ch: char, lang: Lang, settings: &Settings) -> Option<Held> {
        let h = self.token_held.take()?;
        let waits = (h.lang == Lang::Latin
            && h.alt.lang == Lang::Hangul
            && h.before_nouns
            && !h.kana_pending)
            || h.awaits_english();
        if ch != ' '
            || lang != Lang::Latin
            || !waits
            || h.trailing != ' '
            || h.bridged >= MAX_BRIDGED
        {
            return None;
        }
        let (text, last, korean) = detector(settings).token_parts(&self.token, lang)?;
        (last == Lang::Latin && !korean).then(|| h.bridge(&text, None, ch))
    }

    /// True when `-` typed outside Kana mode is the long vowel mark of
    /// romaji (ko-hi- for コーヒー), so it stays part of the word.
    fn long_vowel_mark(&self, typed: char, lang: Lang, settings: &Settings) -> bool {
        if typed != '-'
            || lang == Lang::Kana
            || !settings.langs.has(Lang::Kana)
            || !settings.pairs.allows(lang, Lang::Kana)
            || !self.converting(settings)
            || self.keys.is_empty()
            || self.dirty
            || self.code
            || self.snippet
        {
            return false;
        }
        let r = romaji::reading(&settings.layouts.romaji(&self.keys));
        r.invalid == 0 && r.pending.is_empty() && !r.kana.is_empty()
    }

    fn letter(&mut self, ch: char, lang: Lang, settings: &Settings, learned: &Learned) -> Action {
        let counts_now = match lang {
            Lang::Latin => true,
            Lang::Hangul => {
                !settings.layouts.korean.commits_all() && !settings.layouts.korean.composes(ch)
            }
            Lang::Kana => false,
        };
        self.leave_snippet(ch, settings);
        if let Some(action) = self.acronym_goes_on(ch, lang, settings) {
            return action;
        }
        if self.keys.is_empty() {
            self.late = self.last.take().filter(|l| !l.midword);
            self.words_since_focus = self.words_since_focus.saturating_add(1);
        }
        self.last = None;
        self.undone = None;
        if self.keys.is_empty() && !self.snippet {
            if let Some(k) = self.kept.take_if(|k| !k.held) {
                self.typed = Some((k.word, k.lang));
            }
            if self.start_lang.is_none() {
                self.screen.clear();
            }
            self.start_lang = Some(lang);
            self.option = {
                // By what the key types: 세벌식 최종 types `-` on another key.
                let mut dashes = self.token.chars().rev().skip(1);
                let n = self.token.chars().count();
                (2..=3).contains(&n)
                    && dashes.all(|k| match classify(k, lang, &settings.layouts) {
                        KeyClass::Other(c) => c == '-',
                        _ => false,
                    })
            };
            self.after_number =
                self.token.chars().rev().nth(1).is_some_and(|k| {
                    matches!(classify(k, lang, &settings.layouts), KeyClass::Digit)
                });
            // Typing into a word already on screen: its letters say the
            // language (어 into 단만 from Latin mode is Korean).
            let neighbor = self.inside_word.take();
            self.joined = neighbor.flatten();
            // A Korean particle often joins an English word (Magisk|는), so
            // Hangul mode after English waits while the keys may be one,
            // unless letters follow (te|s|t).
            self.joined_wait = self.joined == Some(Lang::Latin)
                && lang == Lang::Hangul
                && !self.manual
                && !self
                    .following
                    .starts_with(|c: char| c.is_ascii_alphabetic())
                && detector(settings).joined_particle_alive(&ch.to_string());
            if let Some(Some(target)) = neighbor
                && !self.manual
                && !self.joined_wait
                && target != lang
                && target != Lang::Kana
                && lang != Lang::Kana
                && self.converting(settings)
                && settings.langs.has(target)
                && settings.pairs.allows(lang, target)
            {
                return self.midword(Some(ch), lang, target, settings);
            }
            self.after_latin_dot = self.attached && std::mem::take(&mut self.latin_dot);
            self.code |= self.attached && settings.protect_code && !self.after_latin_dot;
            self.attached = false;
            // Converting would also discard what the preedit holds before this word.
            self.dirty |= lang == Lang::Kana && self.kana_composing
                || lang == Lang::Hangul && self.hangul_composing;
            if self.manual && self.keyed && settings.lock_after_switch {
                self.fixed = true;
                self.held = None;
            }
        }
        if self.start_lang != Some(lang) {
            self.dirty = true;
        }
        let mut candidate = self.keys.clone();
        candidate.push(ch);
        // A word switched to romaji mid-word that stops reading as romaji
        // (nodej, then s) was never Japanese: it goes where its keys read best.
        if let Some(from) = self.midword_from
            && lang == Lang::Kana
            && from != Lang::Kana
            && self.locked
            && !self.dirty
            && self.converting(settings)
            && romaji::reading(&settings.layouts.romaji(&candidate)).invalid > 0
        {
            let target = detector(settings)
                .judge_word(&candidate, Lang::Kana)
                .map_or(from, |j| j.lang);
            if target != Lang::Kana {
                return self.midword(Some(ch), lang, target, settings);
            }
        }
        // A word switched to English mid-word that starts no English word
        // any more but reads as romaji (abo, then kado) was Japanese.
        if let Some(from) = self.midword_from
            && lang == Lang::Latin
            && from != Lang::Latin
            && self.locked
            && self.stem == 0
            && !self.dirty
            && self.converting(settings)
            && detector(settings).left_english_for_romaji(&candidate, from)
        {
            return self.midword(Some(ch), lang, Lang::Kana, settings);
        }
        // On a chord keyboard the keys of a chord come in any order, so
        // only whole chords are judged: when a key opens the next one.
        let chords = lang == Lang::Hangul && settings.layouts.korean.chorded();
        if chords && (self.in_chord || self.keys.is_empty()) {
            self.keys.push(ch);
            return Action::none();
        }
        let whole = candidate;
        let candidate = if chords { self.keys.clone() } else { whole };
        let blocked = self.dirty
            // The second word may decide a held first one only at its end.
            || settings.first_word_only && self.words_since_focus >= 2
            || self.code
            || self.locked
            || self.fixed
            || self.snippet
            || !self.converting(settings)
            || self.phrase_ahead(settings)
            // The end of an English word typed after its start (cer|tain).
            || lang == Lang::Latin && self.continues_english(&candidate, settings, false);
        if settings.midword && !blocked && candidate.len() >= settings.midword_min_keys {
            let learned_here = settings
                .words
                .get(&detector(settings).reading(&candidate, lang))
                == Some(&lang);
            // English plus a Japanese particle (kitchenkara) waits for the
            // word's end, where only the particle goes to kana.
            let ja_particle = || detector(settings).ja_particle_stem(&candidate).is_some();
            if !learned_here
                && !is_excluded(&candidate, lang, settings, learned)
                && let Some(target) =
                    self.detector(settings)
                        .judge_prefix(&candidate, lang)
                        .or_else(|| {
                            let prev = self.prev_lang?;
                            detector(settings).context_prefix(&candidate, lang, prev)
                        })
                && !(target == Lang::Kana && ja_particle())
                // After Japanese, letters that read as romaji wait for the
                // word's end however common the English they start.
                // Korean read from Latin letters (Romaja) waits too.
                && !(matches!(target, Lang::Latin | Lang::Hangul)
                    && lang != Lang::Kana
                    && self.romaji_after_japanese(&candidate, settings))
                // In an English sentence romaji waits for the word's end.
                && !(target == Lang::Kana && self.after_english(lang))
                // After a name and a dot only letters follow (llama.cpp),
                // maybe a particle at the end.
                && !(self.after_latin_dot && target != Lang::Latin)
                && !(lang == Lang::Latin && rare_english_ahead(&candidate, settings))
                && !(target == Lang::Hangul && self.known_stem_alive(&candidate, settings))
                && !(lang == Lang::Latin && self.context_alive(&candidate, target, settings))
            {
                return self.midword(Some(ch), lang, target, settings);
            }
        }
        // Typed in Hangul mode right before English on screen (c|ode): keys
        // that complete an English word with it are English letters.
        if lang == Lang::Hangul
            && self.inserting
            && self.joined.is_none()
            && !self.manual
            && self.converting(settings)
            && !(self.dirty || self.code || self.snippet || self.locked)
            && !is_excluded(&candidate, lang, settings, learned)
            && detector(settings).joins_following(&candidate, &self.following)
        {
            return self.midword(Some(ch), lang, Lang::Latin, settings);
        }
        // Typed right after English on screen (Magisk|sms): a complete
        // particle goes to Hangul, and Hangul keys that can no longer be one
        // were meant as English letters.
        if self.joined == Some(Lang::Latin)
            && !self.manual
            && settings.midword
            && self.converting(settings)
            && !self.phrase_ahead(settings)
            && self.stem == 0
            && !(self.dirty || self.code || self.snippet || self.locked)
            && !is_excluded(&candidate, lang, settings, learned)
        {
            let d = detector(settings);
            if lang == Lang::Latin && d.joined_particle(&self.joined_word, &candidate) {
                return self.midword(Some(ch), lang, Lang::Hangul, settings);
            }
            if self.joined_wait && lang == Lang::Hangul && !d.joined_particle_alive(&candidate) {
                self.joined_wait = false;
                if settings.pairs.allows(lang, Lang::Latin) {
                    return self.midword(Some(ch), lang, Lang::Latin, settings);
                }
            }
        }
        // A Korean particle after an English word switches as soon as it is
        // complete, even after the word already switched to English.
        if settings.midword
            && self.converting(settings)
            && !self.phrase_ahead(settings)
            && lang == Lang::Latin
            && self.stem == 0
            && !(self.dirty || self.code || self.snippet)
            && !is_excluded(&candidate, lang, settings, learned)
            && let Some(stem) = detector(settings).particle_prefix(&candidate)
            && (!self.after_english(lang) || self.sure_stem(&candidate[..stem], settings))
            && !rare_english_ahead(&candidate, settings)
            // After Japanese, romaji (nashini) waits for the word's end.
            && !self.romaji_after_japanese(&candidate, settings)
        {
            return self.particle(ch, stem, settings);
        }
        self.keys.push(ch);
        if let Some(action) = self.sure_acronym(lang, settings, learned) {
            return action;
        }
        if counts_now {
            let shown = typed(ch, lang, &settings.layouts);
            // It lands after the syllable that this key makes the engine
            // commit.
            match lang {
                Lang::Hangul => self.screen_after.push(shown),
                _ => self.screen.push(shown),
            }
        }
        Action::none()
    }

    /// The third capital or a later one of an acronym typed in Hangul mode
    /// (PRISM) that Hangul would not be typed with: the letters at once, as
    /// a pause would make them. The key itself is swallowed.
    fn sure_acronym(
        &mut self,
        lang: Lang,
        settings: &Settings,
        learned: &Learned,
    ) -> Option<Action> {
        if lang != Lang::Hangul
            || !settings.midword
            || self.keys.chars().count() < SURE_ACRONYM_KEYS
            || self.keys != self.token
            || settings.layouts.korean.commits_all()
            || !detector(settings).acronym(&self.keys)
            || detector(settings).late_shift_alive(&self.keys)
            // A mark in Hangul mode may stand before the letters (the W of
            // WESC> on Dvorak is <).
            || self.keys.chars().next().is_some_and(|k| {
                let korean = settings.layouts.korean;
                !korean.is_jamo_key(k) && korean.symbol(k).is_ascii_punctuation()
            })
            || self.phrase_ahead(settings)
            // The whole may be one the user took back.
            || learned.any_from(&self.keys)
        {
            return None;
        }
        let before = self.clone();
        let action = self.pause_typed(lang, settings, learned);
        let letters = settings.layouts.latin.text(&before.keys);
        if !action
            .as_ref()
            .is_some_and(|a| a.text == letters && !a.pass_key)
        {
            *self = before;
            return None;
        }
        // Three capitals say more than a pause after two: what follows goes
        // on spelling it.
        if self.acronym_open.is_some() {
            self.acronym_open = Some(1);
        }
        action
    }

    /// A capital typed in Hangul mode right after an acronym that a pause
    /// already turned into letters: a letter at once, so the acronym doesn't
    /// change piece by piece. One that Hangul needs Shift for (the Q of 뿐)
    /// waits for the next key or the word's end.
    fn acronym_goes_on(&mut self, ch: char, lang: Lang, settings: &Settings) -> Option<Action> {
        let went_on = self.acronym_open?;
        let layouts = &settings.layouts;
        let digits = self.digits_as_jamo(ch, lang, settings);
        if lang != Lang::Hangul
            || !(digits || layouts.latin.output(ch).is_ascii_uppercase())
            || self.dirty
            || self.code
            || self.snippet
            || !self.converting(settings)
        {
            let tail = self.last.as_ref().and_then(|l| l.keys.chars().next_back());
            self.close_acronym();
            self.acronym_led = true;
            self.acronym_tail = tail.filter(|_| went_on > 0 && lang == Lang::Hangul);
            return None;
        }
        let keys = format!("{}{ch}", self.keys);
        let d = detector(settings);
        // After more capitals, one that types a digit or a mark in Hangul
        // mode is a letter too (ANSI, whose I is 8 on 세벌식 390).
        let mark = |k| !layouts.korean.composes(k);
        if !(digits || d.more_capitals(&keys) || went_on > 0 && keys.chars().all(mark)) {
            return None;
        }
        self.acronym_open = Some(went_on + 1);
        let text = layouts.latin.text(&keys);
        // Undo takes the whole acronym back, not its last letter.
        let whole = self.last.take().filter(|l| {
            self.keys.is_empty() && !l.midword && l.trailing.is_empty() && is_code_name(&l.screen)
        });
        let (before, shown) = whole.map_or_else(Default::default, |l| (l.keys, l.screen));
        let all = format!("{before}{keys}");
        let last = LastConversion {
            original_text: layouts.text(&all, lang),
            keys: all,
            original_lang: lang,
            screen: format!("{shown}{text}"),
            trailing: String::new(),
            midword: false,
            hint: String::new(),
        };
        self.pending_hint = Some(format!("{} → {}", last.original_text, last.screen));
        self.pending = Some(Pending::Boundary { last });
        Some(Action {
            kind: ActionKind::Commit,
            lang,
            text,
            delete: None,
            expect: self.screen.clone(),
            strict: false,
            prefix: String::new(),
            pass_key: false,
            on_screen_after: None,
        })
    }

    /// True for a capital or a digit that goes on a name a pause turned into
    /// letters, whose digits were typed on jamo keys (S26, then U, on
    /// 세벌식): they show that the typist reads the keys in Latin.
    fn digits_as_jamo(&self, ch: char, lang: Lang, settings: &Settings) -> bool {
        let Layouts { latin, korean, .. } = settings.layouts;
        let output = latin.output(ch);
        lang == Lang::Hangul
            && self.acronym_open.is_some()
            && self.keys.is_empty()
            && (output.is_ascii_uppercase() || output.is_ascii_digit())
            && self.last.as_ref().is_some_and(|l| {
                is_code_name(&l.screen)
                    && (l.keys.chars())
                        .any(|k| latin.output(k).is_ascii_digit() && korean.is_jamo_key(k))
            })
    }

    fn close_acronym(&mut self) {
        self.acronym_open = None;
        self.acronym_tail = None;
        self.acronym_led = false;
    }

    /// True when an English word before one typed in Hangul mode doesn't mean
    /// the new word is English too. A single English word before chat (OK ㄱㅅ)
    /// or a particle (main 도) doesn't make the text English, nor does one
    /// borrowed in a Korean line.
    fn borrowed_before(&self, settings: &Settings) -> bool {
        let d = detector(settings);
        let line = self.line_before.as_deref().and_then(text_majority);
        line == Some(Lang::Hangul)
            || self.doc_lang != Some(Lang::Latin)
                && (d.known_chat(&self.keys) || d.particle_keys(&self.keys))
    }

    /// True for the last keys of a word that went on in letters after a
    /// pause (the E of ASDE, the ay of QUICPay).
    fn acronym_ends(&self, lang: Lang, settings: &Settings) -> bool {
        let d = detector(settings);
        lang == Lang::Hangul
            && !self.keys.is_empty()
            && (self.acronym_open.is_some_and(|went_on| went_on > 0)
                && d.capitals_as_jamo(&self.keys)
                || self
                    .acronym_tail
                    .is_some_and(|tail| d.ends_in_jamo(tail, &self.keys)))
    }

    /// The detector with what the word before says.
    fn detector<'a>(&self, settings: &'a Settings) -> Detector<'a> {
        // After a number letters are a unit or a version (1.0a), not a slip.
        // Nor are letters after a mark: a command, an ending, or a name's
        // spelling (:set, -ova, 솔(sol)). Only quotes say nothing.
        let marked = self
            .token
            .get(..self.word_at)
            .and_then(|before| before.chars().next_back())
            .is_some_and(|k| {
                let layouts = &settings.layouts;
                [layouts.latin.output(k), layouts.korean.symbol(k)]
                    .iter()
                    .any(|c| c.is_ascii_punctuation() && !matches!(c, '"' | '\''))
            });
        let before = self.prev_lang.or(self.doc_lang).or(self.wrote);
        let d = detector(settings).after(before.filter(|_| !self.after_number && !marked));
        // Letters right before the cursor go on in letters (mi|ght).
        if self.joined == Some(Lang::Latin) {
            d.mid_english()
        } else {
            d
        }
    }

    /// A mid-word switch to English is a guess the whole word may take
    /// back: a word that is no English word at its end goes where its first
    /// mode would have sent it, to Japanese (moshi) or back to the Korean
    /// it was typed as (a typo of 미리 that began like `all`).
    fn midword_retake(&self, settings: &Settings) -> Option<(String, Lang)> {
        let from = self.midword_from.filter(|&l| l != Lang::Latin)?;
        // English is no slip, which takes longest to tell.
        let english = detector(settings).is_word(&self.keys, Lang::Latin);
        let d = if english {
            detector(settings)
        } else {
            self.detector(settings)
        };
        match d.judge_word(&self.keys, from) {
            Some(j) => (j.lang == Lang::Kana).then_some((j.text, j.lang)),
            None => (from == Lang::Hangul
                && !english
                // The end of a word on screen (Ky|oto).
                && !self.continues_english(&self.keys, settings, true)
                && (d.is_word(&self.keys, from)
                    // A name in no list (Aspakta) is no slip of the mode.
                    || !(d.name_case(&self.keys) && !d.korean_shift(&self.keys))
                        && d.looks_like_korean_typo(&self.keys)))
            .then(|| (d.displayed_hangul(&self.keys), from)),
        }
    }

    /// Converts the word so far plus `ch`. The key itself is swallowed and
    /// included in the action, because its keysym belongs to the old layout.
    fn midword(
        &mut self,
        ch: Option<char>,
        lang: Lang,
        target: Lang,
        settings: &Settings,
    ) -> Action {
        let layouts = settings.layouts;
        let mut keys = self.keys.clone();
        keys.extend(ch);
        let last = LastConversion {
            keys: self.keys.clone(),
            original_text: layouts.text(&self.keys, lang),
            original_lang: lang,
            screen: String::new(),
            trailing: String::new(),
            midword: true,
            hint: String::new(),
        };
        let before = layouts.text(&keys, lang);
        let (mut action, hint) = match target {
            Lang::Hangul | Lang::Kana => (
                Action {
                    kind: ActionKind::Replay,
                    lang: target,
                    text: replay_text(&keys, target, &layouts),
                    delete: None,
                    pass_key: false,
                    on_screen_after: None,
                    expect: self.screen.clone(),
                    strict: false,
                    prefix: String::new(),
                },
                format!("{before} → {}", layouts.text(&keys, target)),
            ),
            Lang::Latin => {
                let text = layouts.latin.text(&keys);
                let on_screen_after = Some(text.chars().count());
                // Held words wait for the word to end: a Korean particle
                // (github에서) would show they were meant in Korean.
                (
                    Action {
                        kind: ActionKind::Commit,
                        lang: target,
                        text: text.clone(),
                        delete: None,
                        pass_key: false,
                        on_screen_after,
                        expect: self.screen.clone(),
                        strict: false,
                        prefix: String::new(),
                    },
                    format!("{before} → {text}"),
                )
            }
        };
        // The word is clearly Korean now, so held words meant in Korean flip
        // with it at once instead of when it ends (rm tkf → 그 살). English
        // bridged between them can't go through the Hangul engine, so they
        // are committed before the replay (main dp merge gkwk → main 에
        // merge 하자).
        let mut flipped = None;
        if target == Lang::Hangul
            && lang == Lang::Latin
            && let Some(h) = self.held.take_if(|h| {
                h.lang == Lang::Latin
                    && h.alt.lang == Lang::Hangul
                    && !h.kana_pending
                    && !h.screen.is_empty()
            })
        {
            // English, marks, and digits may type jamo through the engine
            // (1 on 세벌식).
            let types = layouts
                .korean
                .compose(&layouts.korean.decompose(&h.alt.text))
                .text
                == h.alt.text;
            let replayed = action.kind == ActionKind::Replay && h.bridged == 0 && types;
            if !replayed {
                action.prefix = format!("{}{}", h.alt.text, h.trailing);
            } else {
                action.text = format!(
                    "{}{}{}",
                    layouts.korean.decompose(&h.alt.text),
                    h.trailing,
                    action.text
                );
            }
            action.expect = format!("{}{}", h.screen, self.screen);
            action.delete = Some(action.expect.chars().count());
            flipped = Some(Flipped {
                screen: format!("{}{}", h.alt.text, h.trailing),
                original: format!("{}{}", h.shown_text, h.trailing),
                replayed,
            });
        }
        // Marks typed right before the word that type digits in Hangul mode
        // were the number, since the word shows Hangul mode was meant (>시에
        // for 3시에 on 세벌식 390, where Shift+. is 3).
        if target == Lang::Hangul
            && lang == Lang::Latin
            && flipped.is_none()
            && action.kind == ActionKind::Replay
            && let Some(lead) = self.token.get(..self.word_at).filter(|lead| {
                !lead.is_empty()
                    && lead.chars().all(|k| {
                        !layouts.korean.is_jamo_key(k)
                            && layouts.korean.symbol(k).is_ascii_digit()
                            && !layouts.latin.output(k).is_ascii_alphanumeric()
                    })
            })
        {
            let digits: String = lead.chars().map(|k| layouts.korean.symbol(k)).collect();
            let shown = layouts.latin.text(lead);
            action.expect = format!("{shown}{}", self.screen);
            action.delete = Some(action.expect.chars().count());
            action.prefix = digits.clone();
            flipped = Some(Flipped {
                screen: digits,
                original: shown,
                replayed: false,
            });
        }
        self.pending_hint = Some(hint);
        self.replayed_word = if target == Lang::Hangul
            && !layouts.korean.commits_all()
            && !keys.chars().all(|k| layouts.korean.composes(k))
        {
            layouts.korean.compose(&keys).text
        } else {
            String::new()
        };
        // A Latin commit stays on screen as part of the word; engines commit their own.
        let screen = if action.kind == ActionKind::Commit {
            layouts.latin.text(&keys)
        } else {
            String::new()
        };
        self.pending = Some(Pending::Midword {
            last,
            key: ch,
            lang: target,
            screen,
            stem: 0,
            flipped,
        });
        action
    }

    /// Typing paused in the middle of a word: judges the word as if Space
    /// ended it and converts it the way a mid-word switch does, so typing can
    /// go on in the new mode.
    pub fn pause(&mut self, lang: Lang, settings: &Settings, learned: &Learned) -> Option<Action> {
        self.engine = settings
            .layouts
            .korean
            .commits_all()
            .then_some(settings.layouts);
        self.show_chords();
        let chorded = lang == Lang::Hangul && settings.layouts.korean.chorded();
        // The trail knows more than the word: two of one sign may start more
        // (○○고등학교), unless text that follows makes the pause the end.
        if chorded && !self.trail.lost && self.trail.token.lone() {
            let name = settings.layouts.latin.text(&self.trail.token.text());
            if is_code_name(&name) {
                let action = self.lone_acronym(settings, learned);
                if action.is_some() || !self.midline {
                    return action;
                }
            }
        }
        let mut action = self.pause_typed(lang, settings, learned)?;
        if chorded {
            action = self.take_trail(action, false, settings);
        }
        if !(chorded && self.name_so_far(&action, settings)) {
            self.trail = Trail::after(action.lang == Lang::Hangul, true);
        }
        Some(self.replayed(action, settings))
    }

    /// `action` turned the token so far, capitals pressed one by one, into
    /// letters: the trail keeps it, since more of them may follow (KT, X).
    fn name_so_far(&mut self, action: &Action, settings: &Settings) -> bool {
        let token = &mut self.trail.token;
        let name = settings.layouts.latin.text(&token.text());
        let kept = action.kind == ActionKind::Commit
            && action.lang == Lang::Hangul
            && !self.trail.lost
            && token.lone()
            && is_code_name(&name)
            && name.ends_with(&action.text);
        if kept {
            self.trail.name = token.keys.len();
            token.shown = name;
        }
        kept
    }

    /// At a pause, a token of capitals pressed one by one on a chorded
    /// keyboard (KTX, Y2K), as Space would turn it into letters.
    fn lone_acronym(&mut self, settings: &Settings, learned: &Learned) -> Option<Action> {
        if self.pending.is_some()
            || self.fixed
            || self.snippet
            || self.sentence.is_some() && settings.sentence_pauses_conversion
        {
            return None;
        }
        let before = self.clone();
        match self.lone_token(' ', settings, learned) {
            Some(action) if action.lang == Lang::Hangul && is_code_name(&action.text) => {
                self.name_so_far(&action, settings);
                let action = self.without_space(action);
                Some(self.replayed(action, settings))
            }
            _ => {
                *self = before;
                None
            }
        }
    }

    fn pause_typed(
        &mut self,
        lang: Lang,
        settings: &Settings,
        learned: &Learned,
    ) -> Option<Action> {
        if self.sentence.is_some() && settings.sentence_pauses_conversion {
            return None;
        }
        self.settle_screen();
        if let Some(action) = self.address_at_pause(lang, settings) {
            return Some(action);
        }
        let action = self.word_end(lang, settings, learned, false)?;
        Some(self.narrow_space(lang, action))
    }

    /// The cursor is about to leave the word (a movement key): the word has
    /// ended for sure, so it is judged as Space would judge it.
    pub fn leave(&mut self, lang: Lang, settings: &Settings, learned: &Learned) -> Option<Action> {
        self.engine = settings
            .layouts
            .korean
            .commits_all()
            .then_some(settings.layouts);
        self.show_chords();
        let action = self.word_end(lang, settings, learned, true)?;
        let action = self.narrow_space(lang, action);
        Some(self.replayed(action, settings))
    }

    fn word_end(
        &mut self,
        lang: Lang,
        settings: &Settings,
        learned: &Learned,
        sure: bool,
    ) -> Option<Action> {
        self.settle_screen();
        // Romaji after Japanese on screen that is still unfinished (|iteir
        // on the way to いている) waits.
        if !sure && self.joined == Some(Lang::Kana) && {
            let latin = settings.layouts.romaji(&self.keys);
            let r = romaji::reading(&latin);
            latin.chars().all(|c| c.is_ascii_lowercase()) && r.invalid == 0 && !r.pending.is_empty()
        } {
            return None;
        }
        if let Some(action) = self.code_name_at_pause(lang, settings, learned) {
            return Some(action);
        }
        // A single lowercase letter could be the start of a particle (the ㄷ of
        // S26U도).
        let ends = self.acronym_ends(lang, settings)
            && (sure || self.acronym_open.is_some() || self.keys.chars().count() > 1);
        let before = self.clone();
        let action = match self.pause_midword(lang, settings, learned) {
            None if sure || self.midline || ends || self.acronym_typed(lang, settings) => {
                self.pause_end(lang, settings, learned)
            }
            action => action,
        }?;
        // A pause may come in the middle of a word: keys that still start a
        // word of their own mode wait unless the other reading is common.
        if !sure && !ends && before.may_go_on(lang, action.lang, settings) {
            *self = before;
            return None;
        }
        Some(action)
    }

    /// Capitals and digits typed in Hangul mode (Y2K, MP3, S26U) as the
    /// letters Space would make them: typing stays in Hangul, so a pause has
    /// no mode to switch to and ends the word instead.
    fn code_name_at_pause(
        &mut self,
        lang: Lang,
        settings: &Settings,
        learned: &Learned,
    ) -> Option<Action> {
        let Layouts { latin, korean, .. } = settings.layouts;
        let name = latin.text(&self.token);
        if lang != Lang::Hangul
            || !is_code_name(&name)
            || is_acronym(&name)
            || self.token_converted
            || self.dirty
            || self.locked
            || self.fixed
            || self.pending.is_some()
            || is_excluded(&self.token, lang, settings, learned)
        {
            return None;
        }
        // A capital Hangul needs Shift for may start a Korean word after the
        // digits (the R of MP3까지), and so may jamo after digits typed with
        // Shift (6ㅆ on 세벌식 390).
        let mut last = self.token.chars().rev();
        let shown = token_text(&self.token, lang, &settings.layouts);
        let after_digits = shown.trim_start_matches(|c: char| c.is_ascii_digit());
        if last
            .next()
            .is_some_and(|k| latin.output(k).is_ascii_uppercase() && korean.shift_matters(k))
            && last
                .next()
                .is_some_and(|k| latin.output(k).is_ascii_digit())
            || after_digits.len() < shown.len() && after_digits.chars().all(crate::hangul::is_jamo)
        {
            return None;
        }
        let before = self.clone();
        match self.finish_token(' ', lang, settings) {
            Some(action) if action.lang == lang && name.ends_with(&action.text) => {
                Some(self.without_space(action))
            }
            _ => {
                // Where digits are jamo keys (세벌식) the name is one word.
                *self = before.clone();
                let action = self.pause_end(lang, settings, learned);
                if !action.as_ref().is_some_and(|a| a.text == name) {
                    *self = before;
                    return None;
                }
                action
            }
        }
    }

    /// `action`, a conversion to capitals judged as if Space ended the word,
    /// for a pause: no space follows, and more capitals may.
    fn without_space(&mut self, mut action: Action) -> Action {
        if let Some(Pending::Boundary { last }) = self.pending.as_mut() {
            if last.screen.ends_with(' ') {
                last.screen.pop();
            }
            last.trailing.clear();
        }
        self.acronym_open = Some(0);
        self.forget_token();
        action.pass_key = false;
        action
    }

    /// True for capitals typed in Hangul mode that are an acronym (UI, KTX):
    /// the letters replace the jamo and typing stays in Hangul, so a pause
    /// has no mode to switch to and ends the word instead.
    fn acronym_typed(&self, lang: Lang, settings: &Settings) -> bool {
        lang == Lang::Hangul
            && self.keys.chars().count() >= 2
            // Digits typed with Shift (26 as KU on 세벌식 최종).
            && !detector(settings).hangul_digits(&self.keys)
            && detector(settings)
                .judge_word(&self.keys, lang)
                .is_some_and(|j| j.lang == lang && is_acronym(&j.text))
    }

    /// True when a pause should not convert yet: the keys still start a
    /// word of the language around them, or of their own mode while the
    /// other reading is no common word.
    fn may_go_on(&self, lang: Lang, target: Lang, settings: &Settings) -> bool {
        let d = detector(settings);
        let after = self
            .following
            .chars()
            .next()
            .filter(|_| self.inserting)
            .and_then(|c| text_lang(&c.to_string()));
        // One key says too little to leave for a romaji engine, which
        // would keep what follows, or to be a capital standing alone (U on
        // the way to URL).
        if (target == Lang::Kana || target == lang) && self.keys.chars().count() < 2 {
            return true;
        }
        // Letters of the target language on either side decide.
        if self.joined == Some(target) || after == Some(target) {
            return false;
        }
        let around = self.joined.or(after).or(self.prev_lang);
        if let Some(around) = around.filter(|&a| a != target && a != lang)
            && d.starts_word(&self.keys, around)
        {
            return true;
        }
        // One letter among marks that type jamo says nothing (;/k on the way
        // to 보고 on 세벌식).
        let typed = settings.layouts.latin.text(&self.keys);
        let letters = typed.chars().filter(char::is_ascii_alphabetic).count();
        let common = match target {
            Lang::Kana => d.is_word(&self.keys, target),
            _ if letters < 2 && letters < typed.chars().count() => false,
            _ => d
                .word_rank(&self.keys, target)
                .is_some_and(|rank| rank <= PAUSE_COMMON_RANK),
        };
        // Unless text follows the cursor, a pause rarely means the word is
        // finished.
        if !self.midline && d.starts_more_common(&self.keys, lang, target) {
            return true;
        }
        // The words after the cursor may say what the word before can't.
        let follows = || {
            self.following_alternative(lang, settings)
                .is_some_and(|alt| alt.lang == target)
        };
        d.starts_word(&self.keys, lang) && !(common && around != Some(lang) || follows())
    }

    /// A pause before text that follows on the line is the word's end: the
    /// word is judged with everything a space would use (the text around
    /// it, particles, acronyms) and converted without the space.
    fn pause_end(&mut self, lang: Lang, settings: &Settings, learned: &Learned) -> Option<Action> {
        if self.keys.is_empty() || self.pending.is_some() || self.start_lang != Some(lang) {
            return None;
        }
        if let Some(target) = self.joins_after(lang, settings)
            && !(self.dirty || self.code || self.snippet || self.locked || self.fixed)
            && self.converting(settings)
            && !is_excluded(&self.keys, lang, settings, learned)
        {
            return Some(self.midword(None, lang, target, settings));
        }
        let before = self.clone();
        let mut action = self.boundary(' ', lang, settings, learned);
        // The whole word in another language: typing may go on there.
        if matches!(self.pending, Some(Pending::Boundary { .. }))
            && action.lang != lang
            && action.kind == ActionKind::Commit
            && action.text == before.text_in(action.lang, settings)
        {
            *self = before;
            return Some(self.midword(None, lang, action.lang, settings));
        }
        match self.pending.as_mut() {
            Some(Pending::Boundary { last }) if action.pass_key => {
                if last.screen.ends_with(' ') {
                    last.screen.pop();
                }
                last.trailing.clear();
                self.acronym_open =
                    (lang == Lang::Hangul && action.lang == lang && is_code_name(&action.text))
                        .then_some(0);
                self.forget_token();
                action.pass_key = false;
                Some(action)
            }
            // Nothing to convert, or held words in play: the word goes on.
            _ => {
                *self = before;
                None
            }
        }
    }

    fn pause_midword(
        &mut self,
        lang: Lang,
        settings: &Settings,
        learned: &Learned,
    ) -> Option<Action> {
        // A pause ends a word like Space, so it takes back an English guess
        // made mid-word the same way.
        if self.locked
            && lang == Lang::Latin
            && self.stem == 0
            && self.pending.is_none()
            && !(self.dirty || self.code || self.fixed || self.snippet)
            && self.converting(settings)
            && let Some((_, target)) = self.midword_retake(settings)
        {
            return Some(self.midword(None, lang, target, settings));
        }
        if self.keys.chars().count() < 2
            || self.pending.is_some()
            || self.dirty
            || self.code
            || self.locked
            || self.fixed
            || self.snippet
            || self.start_lang != Some(lang)
            || !self.converting(settings)
            || is_excluded(&self.keys, lang, settings, learned)
        {
            return None;
        }
        if self.joins_japanese(lang, settings) {
            return Some(self.midword(None, lang, Lang::Kana, settings));
        }
        if self.kana_after_japanese(lang, settings) {
            return None;
        }
        if let Some(action) = self.ja_particle(None, lang, settings) {
            return Some(action);
        }
        let target = match self
            .user_word(settings)
            .filter(|&t| settings.pairs.allows(lang, t))
        {
            Some(target) => target,
            None => {
                let Some(j) = self.detector(settings).judge_word(&self.keys, lang) else {
                    let alt = self.following_alternative(lang, settings)?;
                    return Some(self.midword(None, lang, alt.lang, settings));
                };
                // An English stem with a Korean particle (github에) waits for Space.
                let whole = j.lang != Lang::Hangul
                    || j.text == settings.layouts.korean.compose(&self.keys).text;
                if !whole || settings.never_convert.contains(&j.text) {
                    return None;
                }
                j.lang
            }
        };
        (target != lang).then(|| self.midword(None, lang, target, settings))
    }

    /// Switches to Hangul for the particle that ends the word so far plus
    /// `ch`, replaying only the particle's keys.
    /// True when a key that types no jamo in Hangul mode but a letter in
    /// Latin mode (Dvorak's `,` for w, Shift+M for 1 in 세벌식 390) was
    /// meant as what Hangul mode types after a Korean word that the
    /// letters don't turn into English or romaji (변환,). At a word's start
    /// it is a letter, since punctuation rarely starts a word, and so is a
    /// capital, which after Korean starts an acronym (캐시OS).
    /// True in Latin mode when the token's keys right before the word type
    /// digits in Hangul mode but not here (세벌식's Shift+, for 2).
    fn number_before_word(&self, lang: Lang, settings: &Settings) -> bool {
        let (latin, korean) = (settings.layouts.latin, settings.layouts.korean);
        lang == Lang::Latin
            && !self.keys.is_empty()
            && self
                .token
                .rfind(self.keys.as_str())
                .and_then(|at| self.token[..at].chars().last())
                .is_some_and(|k| {
                    !korean.is_jamo_key(k)
                        && korean.symbol(k).is_ascii_digit()
                        && latin.output(k) != korean.symbol(k)
                })
    }

    /// True for a key that types a digit in Hangul mode and punctuation in
    /// Latin mode (`:` as 4 on 세벌식 최종) right after letters typed in
    /// Hangul mode that are Latin letters as a whole (NOTE:): the
    /// punctuation ends the word.
    fn latin_mark_meant(&self, physical: char, lang: Lang, settings: &Settings) -> bool {
        let layouts = &settings.layouts;
        let mark = layouts.latin.output(physical);
        lang == Lang::Hangul
            && !self.keys.is_empty()
            && !self.snippet
            && mark.is_ascii_punctuation()
            && self.converting(settings)
            && detector(settings)
                .judge_word(&self.keys, lang)
                .is_some_and(|j| j.text == layouts.latin.text(&self.keys))
            && layouts
                .latin
                .text(&self.keys)
                .chars()
                .all(|c| c.is_ascii_alphabetic())
    }

    /// The same right after an acronym that became letters while it was
    /// typed: the mark, since the key itself would type another one.
    fn mark_after_acronym(
        &mut self,
        physical: char,
        lang: Lang,
        settings: &Settings,
    ) -> Option<Action> {
        let Layouts { latin, korean, .. } = settings.layouts;
        let mark = latin.output(physical);
        if lang != Lang::Hangul
            || !self.keys.is_empty()
            || self.acronym_open.is_none_or(|went_on| went_on == 0)
            || self.snippet
            || !self.converting(settings)
            || !mark.is_ascii_punctuation()
            || korean.is_jamo_key(physical)
            || korean.symbol(physical) == mark
        {
            return None;
        }
        self.last = None;
        self.undone = None;
        self.late = None;
        self.close_acronym();
        self.forget_token();
        Some(Action {
            kind: ActionKind::Commit,
            lang,
            text: mark.to_string(),
            delete: None,
            expect: String::new(),
            strict: false,
            prefix: String::new(),
            pass_key: false,
            on_screen_after: None,
        })
    }

    fn hangul_symbol_meant(&self, physical: char, lang: Lang, settings: &Settings) -> bool {
        let korean = settings.layouts.korean;
        // A digit right after a digit is a number (26 on 세벌식 390 is
        // Shift+, and Shift+L), not a capital.
        let digit = |k: char| !korean.is_jamo_key(k) && korean.symbol(k).is_ascii_digit();
        if lang == Lang::Hangul
            && digit(physical)
            && self.keys.is_empty()
            // The capitals of an acronym typed so far were letters.
            && self.acronym_open.is_none_or(|went_on| went_on == 0)
            // The token already holds this key: look at the one before.
            && self.token.chars().rev().nth(1).is_some_and(digit)
        {
            return true;
        }
        if lang != Lang::Hangul
            || korean.is_jamo_key(physical)
            || self.keys.is_empty()
            || settings.layouts.latin.output(physical).is_ascii_uppercase()
        {
            return false;
        }
        let d = detector(settings);
        let mut keys = self.keys.clone();
        keys.push(physical);
        d.is_word(&self.keys, Lang::Hangul)
            && !d.starts_word(&keys, Lang::Latin)
            && !d.starts_word(&keys, Lang::Kana)
            // Romaji after Japanese (合|wanai, i on Gallium's ; key).
            && !self.romaji_after_japanese(&keys, settings)
    }

    fn particle(&mut self, ch: char, stem: usize, settings: &Settings) -> Action {
        let layouts = settings.layouts;
        let typed_tail = self.keys.len() - stem;
        let mut tail = self.keys[stem..].to_string();
        tail.push(ch);
        let expect: String = self
            .screen
            .chars()
            .skip(self.on_screen().saturating_sub(typed_tail))
            .collect();
        let last = LastConversion {
            keys: self.keys.clone(),
            original_text: layouts.latin.text(&self.keys),
            original_lang: Lang::Latin,
            screen: String::new(),
            trailing: String::new(),
            midword: true,
            hint: String::new(),
        };
        self.pending_hint = Some(format!(
            "{}{} → {}{}",
            layouts.latin.text(&self.keys),
            layouts.latin.output(ch),
            layouts.latin.text(&self.keys[..stem]),
            layouts.korean.compose(&tail).text
        ));
        self.pending = Some(Pending::Midword {
            last,
            key: Some(ch),
            lang: Lang::Hangul,
            screen: layouts.latin.text(&self.keys[..stem]),
            stem,
            flipped: None,
        });
        Action {
            kind: ActionKind::Replay,
            lang: Lang::Hangul,
            text: tail,
            delete: Some(expect.chars().count()),
            pass_key: false,
            on_screen_after: None,
            expect,
            strict: false,
            prefix: String::new(),
        }
    }

    /// What the current key, which typed `ch` in `lang`, would type in
    /// `target`. Some layouts put punctuation on different keys in each mode.
    fn key_in(&self, ch: char, lang: Lang, target: Lang, layouts: &Layouts) -> char {
        if ch.is_ascii_punctuation() && typed(self.pressed, lang, layouts) == ch {
            typed(self.pressed, target, layouts)
        } else {
            ch
        }
    }

    /// The undo of a word converted mid-word, from its start: `end` is the
    /// key that ended the word, or `None` while the word goes on.
    fn midword_undo(
        &self,
        lang: Lang,
        end: Option<char>,
        settings: &Settings,
    ) -> Option<LastConversion> {
        let from = self.midword_from?;
        // `keys` doesn't include digits (python3).
        if self.dirty || self.code || self.keys.is_empty() {
            return None;
        }
        let layouts = &settings.layouts;
        let (screen_before, original_before) = self
            .midword_flipped
            .as_ref()
            .map_or(("", ""), |f| (f.screen.as_str(), f.original.as_str()));
        let original_text = format!("{original_before}{}", layouts.text(&self.keys, from));
        let shown = format!("{screen_before}{}", self.shown(lang, layouts));
        Some(LastConversion {
            keys: self.keys.clone(),
            hint: format!("{original_text} → {shown}"),
            original_text,
            original_lang: from,
            screen: end.map_or_else(String::new, |ch| shown_after(&shown, lang, ch)),
            trailing: end
                .map(|ch| self.key_in(ch, lang, from, layouts))
                .map_or_else(String::new, String::from),
            midword: end.is_none(),
        })
    }

    /// The current word as it appears in `lang`, keeping an English stem.
    fn shown(&self, lang: Lang, layouts: &Layouts) -> String {
        let (stem, rest) = self.keys.split_at(self.stem);
        format!("{}{}", layouts.latin.text(stem), layouts.text(rest, lang))
    }

    /// Held words wait past a number (rm 3 rodnjf → 그 3 개월), as long as
    /// the key types the same digit in both modes, so that a fix knows the
    /// text between them. Common English that goes before a noun (of 10)
    /// was meant.
    fn hold_past_digit(&mut self, key: char, lang: Lang, settings: &Settings) {
        let Layouts { latin, korean, .. } = settings.layouts;
        let digit = latin.output(key);
        let english = |shown: &str| {
            let last = shown.rsplit(' ').next().unwrap_or(shown);
            detector(settings).sentence_english(&latin.keys_for(last))
        };
        let waits = lang != Lang::Kana
            && !korean.is_jamo_key(key)
            && digit.is_ascii_digit()
            && korean.symbol(key) == digit;
        self.held = self.held.take().filter(|h| {
            waits
                // English with a number is a name of its own (of Hales, 1185).
                && h.bridged == 0
                && (h.before_nouns || h.lang != Lang::Latin || !english(&h.shown_text))
                && h.alt.lang != Lang::Kana
                && !(h.kana_pending || h.symbols || h.in_token || h.open)
                && (h.trailing == ' '
                    || h.trailing.is_ascii_digit()
                    || matches!(h.trailing, '.' | ','))
        });
        if let Some(h) = &mut self.held {
            h.extend(digit);
            h.unbridged = None;
        }
    }

    fn boundary(&mut self, ch: char, lang: Lang, settings: &Settings, learned: &Learned) -> Action {
        // BackSpace can leave text that doesn't match the keys (에서 becomes 에ㅅ,
        // but its keys spell 엣), so we no longer know what is on screen.
        if lang == Lang::Hangul
            && self.start_lang == Some(Lang::Hangul)
            && !settings.layouts.korean.commits_all()
            && self.midword_from.is_none()
            && !self.snippet
            && self
                .keys
                .chars()
                .all(|k| settings.layouts.korean.is_jamo_key(k))
        {
            let korean = settings.layouts.korean;
            self.dirty |= !korean.compose(&self.keys).text.starts_with(&self.screen)
                && !(korean.compose_reordered(&self.keys).text).starts_with(&self.screen);
        }
        self.last = None;
        self.undone = None;
        self.late = None;
        // Inside what may be a phrase with punctuation (몰?루), nothing
        // converts and held words keep waiting for the space.
        if !matches!(ch, ' ' | '\n' | '\t') && self.phrase_ahead(settings) {
            self.end_word();
            return Action::none();
        }
        // The space after words skipped with End (도| doop → 도 doop ).
        if self.keys.is_empty()
            && ch == ' '
            && let Some(h) = self.held.as_mut().filter(|h| h.open)
        {
            h.open = false;
            h.screen.push(' ');
            return Action::none();
        }
        // Held words wait across punctuation that ends them and the space
        // after it (github, gitlab 에서; 내... what → so... what).
        if self.keys.is_empty()
            && (ch == ' ' || lang != Lang::Kana && SENTENCE_PUNCTUATION.contains(ch))
            && let Some(h) = self.held.as_mut().filter(|h| {
                SENTENCE_PUNCTUATION.contains(h.trailing) || h.trailing.is_ascii_digit()
            })
        {
            h.extend(ch);
            // The punctuation also opened a snippet (so! sig).
            if self.snippet {
                self.end_word();
            }
            self.attached = false;
            return Action::none();
        }
        // A hyphen inside the token: the space decides (그 T-스팟).
        if ch == '-' && !self.keys.is_empty() && self.token_held.is_none() {
            self.token_held = self.held.take().and_then(Held::without_token);
        }
        if !self.keys.is_empty() {
            self.context_known = true;
        }
        // Space converts and Enter commits; other keys join the preedit.
        let composing = lang == Lang::Kana && !matches!(ch, ' ' | '\n' | '\t');
        // `&` joins words (AT&T, Q&A): the token decides at the space.
        let convertible = !self.keys.is_empty()
            && (self.snippet || self.converting(settings))
            && (ch != '&' || self.snippet)
            && !self.dirty
            && !self.code
            && !self.locked
            && !self.fixed
            && (ch != '\n' || settings.convert_on_enter);
        // English typed after the switch key that takes a particle (cmd에).
        let fixed_stem = (self.fixed && lang == Lang::Latin && !self.dirty && !self.code)
            .then(|| self.fixed_stem(settings))
            .flatten();
        if self.fixed && ch == ' ' && !self.dirty && !self.code && !self.snippet {
            self.chosen = self.choice(&self.keys, lang, settings).or_else(|| {
                let (_, stem) = fixed_stem.as_ref()?;
                self.choice(&self.keys[..*stem], lang, settings)
            });
        }
        // The last capitals of an acronym that a pause already turned into
        // letters (the E of ASE).
        let acronym_end = convertible
            && (self.acronym_ends(lang, settings)
                || self.acronym_open.is_some()
                    && lang == Lang::Hangul
                    && detector(settings).capitals_as_jamo(&self.keys));
        let after_acronym = self.acronym_open.is_some() || self.acronym_led;
        let acronym_rest = (convertible && lang == Lang::Hangul && after_acronym)
            .then(|| detector(settings).acronym_rest(&self.keys))
            .flatten();
        self.close_acronym();
        let mut user = None;
        // The text already decided the word: the next word adds nothing.
        let mut by_context = false;
        // A hand-kept phrase with letters or jamo (T야) wins as a whole, even
        // after a mid-word switch.
        let phrase = (!self.keys.is_empty()
            && !self.dirty
            && !self.code
            && !self.snippet
            && self.converting(settings)
            && (ch != '\n' || settings.convert_on_enter))
            .then(|| detector(settings).phrase(&self.keys))
            .flatten();
        let mut judgement = if let Some(p) = phrase {
            // Already shown as the phrase (ㅗㅜㅑ typed in Hangul mode): keep it.
            (p != self.shown(lang, &settings.layouts)).then(|| (p.to_string(), Lang::Hangul))
        } else if self.number_before_word(lang, settings) {
            // The token reads as a number and a word at its end (<Lifs as
            // 26만 on 세벌식): judging the word alone would leave the < behind.
            None
        } else if !convertible {
            // A word that switched to English mid-word, or started in English
            // by a manual switch, may still end in a Korean particle
            // (mac에서는).
            let clean = self.stem == 0
                && !self.dirty
                && !self.code
                && !self.snippet
                && self.converting(settings)
                && (ch != '\n' || settings.convert_on_enter);
            let midword = self.locked && self.midword_from.is_some();
            if clean && (midword || self.fixed) && lang == Lang::Latin {
                self.detector(settings)
                    .particle_split(&self.keys)
                    .or_else(|| detector(settings).digits_then_korean(&self.keys))
                    .map(|j| (j.text, j.lang))
                    .or_else(|| fixed_stem.map(|(text, _)| (text, Lang::Hangul)))
                    .or_else(|| self.midword_retake(settings))
            } else if clean && midword && lang == Lang::Hangul {
                // Switched to Korean mid-word, then an acronym (캐시OS), or
                // no Korean after all.
                let d = detector(settings);
                d.korean_then_acronym(&self.keys)
                    .or_else(|| d.left_korean_for_romaji(&self.keys))
                    .map(|j| (j.text, j.lang))
            } else {
                None
            }
        } else if self.snippet {
            self.snippet_text(settings).map(|text| (text, lang))
        } else if acronym_end {
            Some((self.text_in(Lang::Latin, settings), lang))
        } else if let Some(text) = acronym_rest {
            Some((text, lang))
        } else if let Some(text) = self.dashed_option(lang, settings) {
            user = Some(Lang::Latin);
            by_context = true;
            Some((text, Lang::Latin))
        } else if self.option_letters(settings) {
            // A command line option (rm -rf, ls -al) is letters, and the
            // next word can't change that.
            user = Some(Lang::Latin);
            by_context = true;
            (lang != Lang::Latin).then(|| (self.text_in(Lang::Latin, settings), Lang::Latin))
        } else if let Some(target) = self
            .user_word(settings)
            .filter(|&t| settings.pairs.allows(lang, t))
        {
            user = Some(target);
            (target != lang).then(|| (self.text_in(target, settings), target))
        } else if let Some(text) = self.user_stem(lang, settings) {
            Some((text, Lang::Hangul))
        } else if self.doc_word(lang, settings) {
            user = Some(Lang::Latin);
            by_context = true;
            (lang != Lang::Latin).then(|| (self.text_in(Lang::Latin, settings), Lang::Latin))
        } else if self.continues_english(&self.keys, settings, true)
            && (lang == Lang::Latin || settings.pairs.allows(lang, Lang::Latin))
        {
            // T|he is The, whatever else `he` reads as.
            user = Some(Lang::Latin);
            by_context = true;
            (lang != Lang::Latin).then(|| (self.text_in(Lang::Latin, settings), Lang::Latin))
        } else if let Some(target) = self.context_lang(&self.keys, lang, settings) {
            user = Some(target);
            by_context = true;
            (target != lang).then(|| (self.text_in(target, settings), target))
        } else if is_excluded(&self.keys, lang, settings, learned) {
            if learned.count(&self.keys) >= settings.learn_after_reverts {
                self.used = Some(Used::Revert(self.keys.clone()));
            }
            None
        } else {
            self.detector(settings)
                .judge_word(&self.keys, lang)
                .filter(|j| !settings.never_convert.contains(&j.text))
                .map(|j| (j.text, j.lang))
        };
        // In an English sentence a word leaves English only when it must: an
        // ending of another language needs a sure stem (Code를, not Sau야
        // for Saudi), and romaji must be no English word or name (bonsai).
        if self.after_english(lang)
            && user.is_none()
            && let Some((text, to)) = &judgement
        {
            let stem = text.chars().take_while(char::is_ascii_alphabetic).count();
            let latin = settings.layouts.latin.text(&self.keys);
            let stays = match to {
                // Letters as jamo chat belong to Korean sentences.
                Lang::Hangul if !text.chars().any(crate::hangul::is_syllable) => true,
                Lang::Hangul => {
                    stem > 0
                        && stem < self.keys.len()
                        && !self.sure_stem(&self.keys[..stem], settings)
                }
                Lang::Kana => {
                    detector(settings).is_word(&self.keys, Lang::Latin)
                        || latin.chars().any(|c| c.is_ascii_uppercase())
                }
                Lang::Latin => false,
            };
            if stays {
                judgement = None;
            }
        }
        // A command after a colon that starts the token (:wq typed in
        // Hangul mode as :ㅈㅂ).
        if judgement.is_none()
            && user.is_none()
            && phrase.is_none()
            && lang == Lang::Hangul
            && !self.dirty
            && !self.code
            && !self.snippet
            && self.converting(settings)
            && {
                let token = if self.token.is_empty() {
                    &self.ended_token
                } else {
                    &self.token
                };
                let mut chars = token.chars();
                chars.next().is_some_and(|k| {
                    settings.layouts.latin.output(k) == ':'
                        && !settings.layouts.korean.is_jamo_key(k)
                        && settings.layouts.korean.symbol(k) == ':'
                }) && chars.as_str().starts_with(self.keys.as_str())
            }
            && let Some(text) = detector(settings).colon_command(&self.keys)
        {
            judgement = Some((text, Lang::Latin));
        }
        // A mark typed by its Hangul-mode key before English (<ESC as WESC
        // on Dvorak with us for Hangul), in Hangul mode or right after Korean.
        if user.is_none()
            && phrase.is_none()
            && !self.dirty
            && !self.code
            && !self.snippet
            && self.converting(settings)
            && match &judgement {
                Some((text, Lang::Latin)) => {
                    lang == Lang::Hangul && *text == settings.layouts.latin.text(&self.keys)
                }
                None => lang == Lang::Latin && self.prev_lang == Some(Lang::Hangul),
                _ => false,
            }
            && let Some(text) = detector(settings).mark_then_english(&self.keys)
        {
            judgement = Some((text, Lang::Latin));
        }
        if user.is_none() && phrase.is_none() && self.kana_after_japanese(lang, settings) {
            judgement = None;
        }
        if self.after_latin_dot
            && judgement
                .as_ref()
                .is_some_and(|(text, _)| !text.starts_with(|c: char| c.is_ascii_alphabetic()))
        {
            judgement = None;
        }
        if self.after_latin_dot
            && judgement.is_none()
            && user.is_none()
            && phrase.is_none()
            && lang == Lang::Hangul
            && !self.dirty
            && let Some(text) = detector(settings).letters_after_dot(&self.keys)
        {
            judgement = Some((text, Lang::Hangul));
        }
        // An acronym keeps typing in Hangul (KTX 탔음), except in an
        // English sentence (open the CLI so).
        if let Some((text, to)) = &mut judgement
            && lang == Lang::Hangul
            && *to == Lang::Hangul
            && self.prev_lang == Some(Lang::Latin)
            && *text == settings.layouts.latin.text(&self.keys)
        {
            *to = Lang::Latin;
        }
        // A word that reads well in two languages follows the previous word.
        if judgement.is_none()
            && phrase.is_none()
            && user.is_none()
            && convertible
            && !self.snippet
            && !is_excluded(&self.keys, lang, settings, learned)
            && let Some(prev) = self
                .prev_lang
                .or(self.doc_lang.filter(|_| self.after_acronym))
            && prev != lang
            && prev != Lang::Kana
            && !(lang == Lang::Hangul && self.borrowed_before(settings))
            && let Some(alt) = detector(settings).alternative(&self.keys, lang)
            && alt.lang == prev
        {
            judgement = Some((alt.text, alt.lang));
        }
        // Jamo chat right after a number was a unit (1km).
        if judgement.is_none()
            && phrase.is_none()
            && user.is_none()
            && convertible
            && !self.snippet
            && lang == Lang::Hangul
            && self.after_number
            && !is_excluded(&self.keys, lang, settings, learned)
            && let Some(text) = detector(settings).unit_after_number(&self.keys)
        {
            judgement = Some((text, Lang::Hangul));
        }
        // Jamo chat typed in Latin mode follows a Korean text, whose English
        // words are borrowed ones (release ㄱㄱ).
        if judgement.is_none()
            && phrase.is_none()
            && user.is_none()
            && convertible
            && !self.snippet
            && lang == Lang::Latin
            && !is_excluded(&self.keys, lang, settings, learned)
            && detector(settings).chat_from_latin(&self.keys)
            && self.doc_english.as_ref().is_some_and(|words| {
                words
                    .iter()
                    .all(|word| !detector(settings).sentence_word(word))
            })
        {
            judgement = Some((self.text_in(Lang::Hangul, settings), Lang::Hangul));
        }
        // Keys after English on screen that never became a particle were
        // English letters (cod|ㄷ).
        if judgement.is_none()
            && phrase.is_none()
            && user.is_none()
            && convertible
            && self.joined_wait
            && lang == Lang::Hangul
            && settings.pairs.allows(lang, Lang::Latin)
            && !is_excluded(&self.keys, lang, settings, learned)
            && !detector(settings).joined_particle_complete(&self.keys)
        {
            judgement = Some((self.text_in(Lang::Latin, settings), Lang::Latin));
        }
        // A word inserted into a sentence follows the words after it.
        if judgement.is_none()
            && phrase.is_none()
            && user.is_none()
            && convertible
            && !self.snippet
            && matches!(ch, ' ' | ',')
            && !is_excluded(&self.keys, lang, settings, learned)
            && let Some(alt) = self.following_alternative(lang, settings)
        {
            judgement = Some((alt.text, alt.lang));
        }
        let decided =
            phrase.is_some() || user.is_some() || matches!(judgement, Some((_, Lang::Hangul)));
        // Letters joined to Japanese on screen that read as romaji (の|kara).
        if !decided
            && phrase.is_none()
            && (ch == ' ' || ch == '\n' && settings.convert_on_enter)
            && !self.dirty
            && !self.code
            && !self.snippet
            && !self.locked
            && !self.fixed
            && self.converting(settings)
            && self.joins_japanese(lang, settings)
        {
            let mut action = self.midword(None, lang, Lang::Kana, settings);
            action.pass_key = true;
            if let Some(Pending::Midword { last, .. }) = self.pending.take() {
                self.pending = Some(Pending::Boundary { last });
            }
            return action;
        }
        if !decided && let Some(action) = self.ja_particle(Some(ch), lang, settings) {
            return action;
        }
        // Punctuation joins code (a.b, x_y) only after something; at the start
        // of a token it leads a word (#태그, @민수, ~요, -안녕).
        let attached = CODE_PUNCTUATION.contains(ch)
            && self
                .token
                .chars()
                .rev()
                .skip(1)
                .any(|k| settings.layouts.latin.output(k).is_ascii_alphanumeric());
        // A word converted mid-word is locked but can still decide the held word.
        let fixable = !self.keys.is_empty()
            && !self.dirty
            && !self.code
            && !self.snippet
            && self.converting(settings);
        let prior = self.kept.take();
        if fixable
            && (ch != '\n' || settings.convert_on_enter)
            && let Some(action) = self.fix_held(ch, lang, judgement.as_ref(), settings)
        {
            self.attached = attached;
            // The word that decided the held words is the context now, not
            // the word before them.
            self.prev_lang = (ch == ' ').then_some(action.lang);
            return action;
        }
        let later = settings.first_word_only && self.words_since_focus >= 2;
        if fixable
            && !later
            && judgement.is_none()
            && user.is_none()
            && let Some(action) = self.fix_by_following(ch, lang, settings)
        {
            self.attached = attached;
            self.prev_lang = Some(lang);
            return action;
        }
        // With `first_word_only` the second word converts only together with
        // a held first word, and is held by nothing.
        if later && !self.snippet {
            judgement = None;
            self.held = None;
        }
        // A held word that the word after it left alone was meant as typed.
        if let Some(k) = prior.filter(|k| k.held) {
            self.typed = Some((k.word, k.lang));
        }
        let final_lang = judgement.as_ref().map_or(lang, |(_, target)| *target);
        // A word that ends its token (not M of M.) is the word before what
        // comes next.
        if ch == '\n' {
            self.word_before = None;
        } else if ch == ' ' && !self.keys.is_empty() {
            self.word_before = Some(final_lang);
        }
        let confident = user.is_some()
            || judgement.is_some()
            || (convertible && detector(settings).is_confident(&self.keys, lang));
        // An acronym (CLI, API) is as common in Korean text as in English,
        // so it says nothing about the next word.
        let acronym =
            final_lang == Lang::Latin && is_acronym(&settings.layouts.latin.text(&self.keys));
        if confident && !acronym && !self.snippet {
            self.wrote = Some(final_lang);
        }
        // A word left as typed that no list knows (thhe, a name) doesn't end
        // the sentence it is in: the word before it still counts.
        let hangul_composing = ch == ' '
            && judgement.is_none()
            && !acronym
            && !self.dirty
            && self.prev_lang == Some(lang)
            && detector(settings).alternative(&self.keys, lang).is_none();
        let prev_lang =
            (ch == ' ' && (confident || hangul_composing) && !acronym).then_some(final_lang);
        let after_acronym = ch == ' ' && acronym;
        let held = match user {
            // A learned word can still be flipped by the next word.
            Some(_) if by_context => None,
            // Typed in the mode it was learned for, it is no easier to flip
            // than before it was learned (a learned 에 is not dp).
            Some(_) if ch == ' ' && judgement.is_none() => (convertible && !later)
                .then(|| self.hold(ch, lang, settings))
                .flatten(),
            Some(_) if ch == ' ' => self.hold_user_word(final_lang, judgement.as_ref(), settings),
            _ if convertible
                && !later
                && !self.snippet
                && judgement.is_none()
                && (ch == ' ' || lang != Lang::Kana && SENTENCE_PUNCTUATION.contains(ch)) =>
            {
                self.hold(ch, lang, settings).or_else(|| {
                    // A letter that ends marks (---P for ---> on 세벌식 390).
                    (ch == ' ' && self.keys.chars().count() == 1)
                        .then(|| self.hold_symbols(lang, true, settings))
                        .flatten()
                })
            }
            // Letters that became jamo chat with no Korean around them may
            // have been letters: English after them says so (yy yanks).
            _ if ch == ' '
                && lang == Lang::Latin
                && convertible
                && !later
                && !self.snippet
                && self.prev_lang != Some(Lang::Hangul)
                && self.doc_lang != Some(Lang::Hangul) =>
            {
                judgement
                    .as_ref()
                    .filter(|(text, to)| {
                        *to == Lang::Hangul && text.chars().all(crate::hangul::is_jamo)
                    })
                    .map(|(text, _)| Held {
                        lang: Lang::Hangul,
                        screen: format!("{text} "),
                        shown_text: text.clone(),
                        alt: Judgement {
                            text: settings.layouts.latin.text(&self.keys),
                            lang: Lang::Latin,
                        },
                        trailing: ' ',
                        in_token: false,
                        before_token: None,
                        unbridged: None,
                        cut: 0,
                        kana_pending: false,
                        words: 1,
                        bridged: 0,
                        before_nouns: false,
                        open: false,
                        symbols: false,
                    })
            }
            _ if ch == ' ' && self.keys.is_empty() => self.hold_symbols(lang, false, settings),
            _ => None,
        };
        let plain = judgement.is_none()
            && user.is_none()
            && convertible
            && !self.snippet
            && matches!(ch, ' ' | '\n');
        if plain && let Some(word) = self.learned_word(lang, settings) {
            self.used = Some(Used::Word(word, lang));
        }
        let kept = plain
            .then(|| self.unknown_word(lang, settings))
            .flatten()
            .map(|(word, lang)| Kept {
                word,
                lang,
                held: held.is_some(),
            });
        let Some((text, target)) = judgement else {
            // A word converted mid-word stays undoable until the next key.
            let undo = self.midword_undo(lang, Some(ch), settings);
            // English that Korean sentences borrow may sit between held
            // words and the word that decides them (내 github, gitlab 에서).
            let bridge = self.borrowed_english(ch, lang, settings).map(|typed| {
                let korean = detector(settings).bridge_reading(&self.keys);
                (typed, korean)
            });
            self.note_missed(ch, lang, settings);
            self.end_word();
            self.last = undo;
            self.kept = kept;
            // Ambiguous words in a row wait together for a clear word.
            self.held = match (self.held.take(), held) {
                (Some(prior), Some(next)) => Some(prior.then(next)),
                (Some(prior), None)
                    if prior.lang == Lang::Latin
                        && prior.alt.lang == Lang::Hangul
                        && prior.before_nouns
                        && prior.bridged < MAX_BRIDGED
                        && !prior.kana_pending =>
                {
                    bridge.map(|(word, korean)| prior.bridge(&word, korean, ch))
                }
                // Korean held words wait the same way for English that
                // shows an English sentence (내 github 에서 typed in Hangul mode).
                (Some(prior), None) if prior.awaits_english() && prior.bridged < MAX_BRIDGED => {
                    bridge.map(|(word, _)| prior.bridge(&word, None, ch))
                }
                (_, next) => next,
            };
            self.prev_lang = prev_lang;
            self.after_acronym = after_acronym;
            self.attached = attached;
            self.kana_composing = composing;
            return Action::none();
        };
        // English converted from Hangul mode that Korean sentences borrow
        // doesn't decide held Korean words either.
        self.held = match self.held.take() {
            Some(prior)
                if target == Lang::Latin
                    && matches!(ch, ' ' | ',')
                    && prior.awaits_english()
                    && prior.bridged < MAX_BRIDGED
                    && !self.snippet
                    && text.chars().all(|c| c.is_ascii_alphabetic())
                    && !detector(settings).sentence_english(&self.keys) =>
            {
                Some(prior.bridge(&text, None, ch))
            }
            _ => held,
        };
        self.prev_lang = prev_lang;
        self.after_acronym = after_acronym;
        let original_text = if self.snippet {
            format!(
                "{}{}",
                self.opener.unwrap_or_default(),
                settings.layouts.text(&self.keys, lang)
            )
        } else {
            settings.layouts.text(&self.keys, lang)
        };
        // Letters typed in Hangul mode that stay there (an acronym, NOTE:)
        // take the punctuation their key types in Latin mode, where the
        // typist thought they were (> or 4 on that key in Hangul mode).
        let layouts = &settings.layouts;
        let mark = (lang == Lang::Hangul
            && target == Lang::Hangul
            && !matches!(ch, ' ' | '\n' | '\t')
            && text == layouts.latin.text(&self.keys)
            && text.chars().all(|c| c.is_ascii_alphabetic()))
        .then(|| self.token.chars().next_back())
        .flatten()
        .filter(|&k| {
            !layouts.korean.is_jamo_key(k)
                && layouts.latin.output(k).is_ascii_punctuation()
                && layouts.korean.symbol(k) != layouts.latin.output(k)
        });
        let mut text = text;
        let mut trailing = ch;
        if let Some(k) = mark {
            text.push(layouts.latin.output(k));
            trailing = layouts.korean.symbol(k);
        }
        let shown = match target {
            Lang::Kana => romaji::reading(&text).complete().unwrap_or_default(),
            _ => text.clone(),
        };
        self.pending_hint = (!self.snippet).then(|| format!("{original_text} → {shown}"));
        let last = LastConversion {
            keys: self.keys.clone(),
            original_text,
            original_lang: lang,
            screen: match mark {
                Some(_) => shown.clone(),
                None => shown_after(&shown, target, self.key_in(ch, lang, target, layouts)),
            },
            trailing: trailing.to_string(),
            midword: false,
            hint: String::new(),
        };
        self.pending = Some(Pending::Boundary { last });
        self.attached = attached;
        self.kana_composing = target == Lang::Kana && !matches!(ch, ' ' | '\n' | '\t');
        Action {
            kind: if target == Lang::Kana && !self.snippet {
                ActionKind::Replay
            } else {
                ActionKind::Commit
            },
            lang: target,
            text,
            delete: None,
            pass_key: mark.is_none(),
            on_screen_after: None,
            expect: self.screen.clone(),
            strict: false,
            prefix: String::new(),
        }
    }

    /// At a word's end, an English word followed by a Japanese particle in
    /// romaji keeps the English and replays the particle into the romaji
    /// engine: kitchenkara → kitchenから, also when the particle was typed
    /// right after English on screen (Kitchen|kara), or when a romaji engine
    /// holds both as letters after a capital (Kitchenkara).
    fn ja_particle(&mut self, ch: Option<char>, lang: Lang, settings: &Settings) -> Option<Action> {
        let ends = match ch {
            Some(ch) => ch == ' ' || ch == '\n' && settings.convert_on_enter,
            None => true,
        };
        if !ends
            || self.keys.is_empty()
            || self.dirty
            || self.code
            || self.snippet
            || self.stem != 0
            || !self.converting(settings)
            || !settings.pairs.allows(lang, Lang::Kana) && lang != Lang::Kana
        {
            return None;
        }
        // T|he is The, not T and へ.
        if self.continues_english(&self.keys, settings, true) {
            return None;
        }
        let d = detector(settings);
        let layouts = &settings.layouts;
        let latin = &layouts.latin;
        let (prefix, tail, expect) = match lang {
            Lang::Latin => {
                let stem = if self.joined == Some(Lang::Latin) && d.ja_particle(&self.keys) {
                    0
                } else {
                    d.ja_particle_stem(&self.keys)?
                };
                if stem > 0
                    && self.after_english(lang)
                    && !self.sure_stem(&self.keys[..stem], settings)
                {
                    return None;
                }
                let tail = &self.keys[stem..];
                (String::new(), layouts.romaji(tail), layouts.romaji(tail))
            }
            // Everything sits in the engine's preedit, dropped before applying.
            Lang::Kana => {
                let stem = d.ja_particle_stem(&self.keys)?;
                let english = latin.text(&self.keys[..stem]);
                if !english.chars().any(|c| c.is_ascii_uppercase()) {
                    return None;
                }
                (english, layouts.romaji(&self.keys[stem..]), String::new())
            }
            // Typed in Hangul mode: the English comes back as letters too.
            Lang::Hangul => {
                if !settings.pairs.allows(Lang::Hangul, Lang::Latin) {
                    return None;
                }
                let stem = d.ja_particle_stem(&self.keys)?;
                (
                    latin.text(&self.keys[..stem]),
                    layouts.romaji(&self.keys[stem..]),
                    self.screen.clone(),
                )
            }
        };
        self.pending_hint = Some(format!(
            "{prefix}{tail} → {prefix}{}",
            romaji::reading(&tail).kana
        ));
        self.pending = Some(Pending::Retro);
        self.held = None;
        self.prev_lang = Some(Lang::Kana);
        self.kana_composing = false;
        Some(Action {
            kind: ActionKind::Replay,
            lang: Lang::Kana,
            text: tail,
            delete: Some(expect.chars().count()),
            pass_key: ch.is_some(),
            on_screen_after: None,
            expect,
            strict: false,
            prefix,
        })
    }

    /// True while the word is inserted into a sentence (text follows the
    /// cursor), where no space ends it, so a pause has to.
    pub fn inserting(&self) -> bool {
        self.midline && !self.keys.is_empty()
    }

    /// True when the keys, read as letters, go on from the English letters
    /// right before them on screen to an English word (`whole`), or to the
    /// start of one.
    fn continues_english(&self, keys: &str, settings: &Settings, whole: bool) -> bool {
        if self.joined != Some(Lang::Latin) || self.joined_word.is_empty() || keys.is_empty() {
            return false;
        }
        let latin = &settings.layouts.latin;
        let word = format!("{}{}", self.joined_word, latin.text(keys));
        if !word.chars().all(|c| c.is_ascii_alphabetic()) {
            return false;
        }
        let d = detector(settings);
        let keys = latin.keys_for(&word);
        if whole {
            d.is_word(&keys, Lang::Latin)
        } else {
            d.starts_word(&keys, Lang::Latin)
        }
    }

    /// The language of the letters right after the cursor when the keys so
    /// far are the start of that word: 사|회적 typed in Latin mode, Bo|ston
    /// in Hangul or Kana mode, and romaji right before kana or kanji.
    fn joins_after(&self, lang: Lang, settings: &Settings) -> Option<Lang> {
        if !self.inserting || self.joined.is_some() || self.stem != 0 {
            return None;
        }
        let rest: String = self
            .following
            .chars()
            .take_while(|c| c.is_alphanumeric())
            .collect();
        let target = text_lang(&rest.chars().next()?.to_string())?;
        if target == lang || !settings.langs.has(target) || !settings.pairs.allows(lang, target) {
            return None;
        }
        let d = detector(settings);
        let layouts = &settings.layouts;
        let fits = match target {
            Lang::Latin => {
                let word = format!("{}{rest}", layouts.latin.text(&self.keys));
                word.chars().all(|c| c.is_ascii_alphabetic())
                    && d.is_word(&layouts.latin.keys_for(&word), Lang::Latin)
            }
            Lang::Hangul => {
                let start = layouts.korean.compose(&self.keys).text;
                let tail: String = rest
                    .chars()
                    .take_while(|&c| crate::hangul::is_syllable(c))
                    .collect();
                start.chars().all(crate::hangul::is_syllable)
                    && d.is_word(
                        &format!("{}{}", self.keys, layouts.korean.decompose(&tail)),
                        Lang::Hangul,
                    )
            }
            Lang::Kana => self.reads_as_romaji(settings),
        };
        fits.then_some(target)
    }

    /// Letters typed in Latin or Hangul mode right after kana or kanji that
    /// read as complete romaji are Japanese (の|kara → のから).
    fn joins_japanese(&self, lang: Lang, settings: &Settings) -> bool {
        if self.joined != Some(Lang::Kana)
            || lang == Lang::Kana
            || !settings.langs.has(Lang::Kana)
            || !settings.pairs.allows(lang, Lang::Kana)
        {
            return false;
        }
        self.reads_as_romaji(settings)
    }

    /// True for romaji in small letters typed in Kana mode right after
    /// Japanese on screen (続|けて): Japanese, whatever else the letters
    /// read as.
    fn kana_after_japanese(&self, lang: Lang, settings: &Settings) -> bool {
        let latin = settings.layouts.romaji(&self.keys);
        lang == Lang::Kana
            && self.joined == Some(Lang::Kana)
            && latin.chars().all(|c| c.is_ascii_lowercase())
            && romaji::reading(&latin).invalid == 0
    }

    /// True when `keys` may be romaji and the text right before them is
    /// Japanese: the letters on screen they join, or the word before.
    fn romaji_after_japanese(&self, keys: &str, settings: &Settings) -> bool {
        (self.joined == Some(Lang::Kana) || self.prev_lang == Some(Lang::Kana))
            && settings.langs.has(Lang::Kana)
            && romaji::reading(&settings.layouts.romaji(keys)).invalid == 0
    }

    /// True when the keys are complete romaji in small letters. English
    /// words were tried as an exception and lost: the rare list has deno,
    /// woo, and noo.
    fn reads_as_romaji(&self, settings: &Settings) -> bool {
        let latin = settings.layouts.romaji(&self.keys);
        let r = romaji::reading(&latin);
        latin.chars().all(|c| c.is_ascii_lowercase())
            && r.invalid == 0
            && r.pending.is_empty()
            && !r.kana.is_empty()
    }

    /// The current word when it is one of the learned words of `lang`.
    fn learned_word(&self, lang: Lang, settings: &Settings) -> Option<String> {
        if settings.user_words.is_empty() {
            return None;
        }
        let text = settings.layouts.text(&self.keys, lang);
        let word = match lang {
            Lang::Latin => text.to_ascii_lowercase(),
            _ => text,
        };
        (settings.user_words.get(&word) == Some(&lang)).then_some(word)
    }

    /// The current word in `lang` when it is in no dictionary and reads as
    /// a clean word there, so it can be learned.
    fn unknown_word(&self, lang: Lang, settings: &Settings) -> Option<(String, Lang)> {
        let text = settings.layouts.text(&self.keys, lang);
        let clean = match lang {
            Lang::Latin => text.len() >= 2 && text.chars().all(|c| c.is_ascii_alphabetic()),
            Lang::Hangul => text.chars().all(crate::hangul::is_syllable),
            Lang::Kana => false,
        };
        let word = match lang {
            Lang::Latin => text.to_ascii_lowercase(),
            _ => text,
        };
        let d = detector(settings);
        (clean && !d.is_word(&self.keys, lang) && !d.meant_elsewhere(&self.keys, lang))
            .then_some((word, lang))
    }

    /// The snippets of the character that opened the word.
    fn opened<'a>(&self, settings: &'a Settings) -> Option<&'a Snippets> {
        settings.snippets.get(&self.opener?)
    }

    /// Ends snippet mode when no snippet name starts with the keys so far
    /// and `key`: the word is an ordinary one after punctuation (!rand32),
    /// judged like any other.
    fn leave_snippet(&mut self, key: char, settings: &Settings) {
        if !self.snippet {
            return;
        }
        let l = settings.layouts;
        let mut keys = self.keys.clone();
        keys.push(key);
        let latin = l.latin.text(&keys);
        let alive = self.opened(settings).is_some_and(|s| {
            s.names()
                .any(|n| n.starts_with(&latin) || l.korean.decompose(n).starts_with(&keys))
        });
        if alive {
            return;
        }
        self.snippet = false;
        if self
            .opener
            .take()
            .is_some_and(|c| self.screen.starts_with(c))
        {
            self.screen.remove(0);
        }
    }

    /// Why a snippet typed just now didn't expand, for a note at the cursor.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    /// A command a snippet started, for the addon to run once the typed
    /// snippet is deleted.
    pub fn take_run(&mut self) -> Option<snippet::Run> {
        self.run.take()
    }

    /// A key moved the cursor within the line (`right` for Right) with
    /// `after` following it. True when a snippet sentence goes on: Right
    /// over a bracket or quote the program closed after one typed in it
    /// keeps its keys true to the field; any other move leaves the field's
    /// text to end it.
    pub fn sentence_move(&mut self, right: bool, after: &str, settings: &Settings) -> bool {
        let Some(s) = self.sentence.as_mut() else {
            return false;
        };
        let stepped = right
            && !s.moved
            && after
                .chars()
                .next()
                .is_some_and(|c| s.step_over(c, &settings.layouts));
        if !stepped {
            s.moved = true;
        }
        true
    }

    /// Whether a sentence snippet is being typed, so the addon should report
    /// the field's text before each key.
    pub fn wants_field_text(&self) -> bool {
        self.sentence.is_some()
    }

    /// The text before the cursor and the preedit, for `wants_field_text`.
    pub fn field_text(&mut self, before: &str, preedit: &str) {
        self.field_text = Some((before.to_string(), preedit.to_string()));
    }

    /// Opens, follows, and ends sentence snippets. `Some` when the key is
    /// theirs alone.
    fn sentence_key(&mut self, physical: char, lang: Lang, settings: &Settings) -> Option<Action> {
        let mut s = self.sentence.take()?;
        if lang == Lang::Kana {
            return None;
        }
        let snippets = sentence_snippets(&s, settings)?;
        if physical == '\n' {
            return self.expand_sentence(&s, snippets, lang, settings, false);
        }
        // Space expands a name typed in full that no longer name could
        // still continue.
        if physical == ' ' && self.sentence_complete(&s, snippets, settings) {
            if let Some(action) = self.expand_sentence(&s, snippets, lang, settings, true) {
                return Some(action);
            }
            self.notice = None;
        }
        s.push(physical, lang);
        self.sentence = Some(s);
        settings.sentence_pauses_conversion.then(Action::none)
    }

    /// The action that replaces a finished sentence snippet with its text,
    /// or deletes it and leaves a command to `take_run`. `None` leaves it as
    /// typed, and the key goes on as usual.
    fn expand_sentence(
        &mut self,
        s: &Sentence,
        snippets: &Snippets,
        lang: Lang,
        settings: &Settings,
        space: bool,
    ) -> Option<Action> {
        let field = self.field_text.take();
        let (words, expect) = sentence_words(s, field.as_ref(), settings)?;
        let names = (snippets.text.keys().map(|n| (n, false)))
            .chain(snippets.commands.keys().map(|n| (n, true)));
        let found = snippet::best_match(names, &words);
        if found.is_none() && !space {
            self.notice = snippet::near_miss(snippets.names(), &words);
        }
        let (name, values) = match found? {
            Ok(found) => found,
            Err(why) => {
                self.notice = Some(why);
                return None;
            }
        };
        let now = (settings.clock)();
        let (text, command) = match snippets.text.get(name) {
            Some(template) => (
                snippet::render(&snippet::fill(template, &values), &now),
                false,
            ),
            None => {
                let command = snippets.commands.get(name)?;
                if let Some(why) = settings
                    .commands_blocked
                    .as_ref()
                    .filter(|_| command.is_shell())
                {
                    self.notice = Some(why.clone());
                    return None;
                }
                self.run = Some(command_run(command, &values, &now));
                (String::new(), true)
            }
        };
        self.reset();
        Some(Action {
            kind: ActionKind::Commit,
            lang,
            text,
            delete: Some(expect.chars().count()),
            // Space stays after text, as after a one-word snippet; Enter
            // and the Space after a command are used up.
            pass_key: space && !command,
            on_screen_after: None,
            expect,
            strict: false,
            prefix: String::new(),
        })
    }

    /// Whether the word is a command line option that is letters: after
    /// an English word (ls -al), or whatever came before when its Hangul is
    /// no Korean word (rm -rf, not -ㄱㄹ). A listed Korean word after a
    /// hyphen stays (-안녕 in a list), and so does one jamo repeated (-ㅋㅋ).
    /// A command line option typed in Hangul mode where `-` is on a letter
    /// key, so the dashes are part of the word (-rf as Nrf on 세벌식 최종,
    /// where Shift+N types `-`). Returns the option.
    fn dashed_option(&self, lang: Lang, settings: &Settings) -> Option<String> {
        let korean = settings.layouts.korean;
        let dash = |k: char| !korean.is_jamo_key(k) && korean.symbol(k) == '-';
        let lead = self.keys.chars().take_while(|&k| dash(k)).count();
        let rest = &self.keys[lead..];
        if lang != Lang::Hangul
            || !(1..=2).contains(&lead)
            || rest.is_empty()
            || rest.len() > 12
            || self.dirty
            || self.code
            || self.word_at != 0
            || !rest.chars().all(|k| korean.is_jamo_key(k) && k.is_ascii_alphabetic())
            || !settings.pairs.allows(Lang::Hangul, Lang::Latin)
            // An English word (No, where Shift+N types `-`) is no option.
            || detector(settings).is_word(&self.keys, Lang::Latin)
        {
            return None;
        }
        let hangul = korean.compose(rest).text;
        let first = hangul.chars().next();
        let repeated = hangul.chars().all(|c| Some(c) == first) && hangul.chars().count() > 1;
        (self.prev_lang == Some(Lang::Latin)
            || !repeated && !detector(settings).is_word(rest, Lang::Hangul))
        .then(|| "-".repeat(lead) + &settings.layouts.latin.text(rest))
    }

    fn option_letters(&self, settings: &Settings) -> bool {
        if !self.option
            || self.dirty
            || self.code
            || !self.keys.chars().all(|k| k.is_ascii_alphabetic())
            || self.keys.len() > 12
            || !settings.langs.has(Lang::Hangul)
        {
            return false;
        }
        if self.prev_lang == Some(Lang::Latin) {
            return true;
        }
        let hangul = settings.layouts.korean.compose(&self.keys).text;
        let first = hangul.chars().next();
        let repeated = hangul.chars().all(|c| Some(c) == first) && hangul.chars().count() > 1;
        !repeated && !detector(settings).is_word(&self.keys, Lang::Hangul)
    }

    /// A sentence snippet that goes on from the `;name` word typed so far,
    /// when a name of more words starts with it.
    fn sentence_from_word(&self, lang: Lang, settings: &Settings) -> Option<Sentence> {
        let snippets = self.opened(settings)?;
        if self.keys.is_empty() || lang == Lang::Kana {
            return None;
        }
        let mut s = Sentence::new(&self.opener?.to_string());
        for key in self.keys.chars() {
            s.push(key, lang);
        }
        let words = s.words(&settings.layouts);
        let mut names = snippets.names();
        names.any(|n| snippet::may_continue(n, &words)).then(|| {
            s.push(' ', lang);
            s.line = self.line_before.clone();
            s
        })
    }

    /// Whether the sentence typed so far is a name in full that no longer
    /// name could still continue.
    fn sentence_complete(&self, s: &Sentence, snippets: &Snippets, settings: &Settings) -> bool {
        let Some((words, _)) = sentence_words(s, self.field_text.as_ref(), settings) else {
            return false;
        };
        let mut names = snippets.names();
        !words.is_empty()
            && !names.clone().any(|n| snippet::may_continue(n, &words))
            && names.any(|n| snippet::match_name(n, &words, false).is_some())
    }

    /// A command snippet named by the keys of a `;name` word, or why
    /// commands may not run.
    fn snippet_command(&self, settings: &Settings) -> Option<Result<snippet::Run, String>> {
        let commands = &self.opened(settings)?.commands;
        let command = named(commands, &self.keys, &settings.layouts)?;
        Some(checked_run(command, settings))
    }

    /// Deletes the typed snippet and leaves its command to `take_run`.
    fn hand_over(&mut self, run: snippet::Run, lang: Lang) -> Action {
        let action = Action {
            kind: ActionKind::Commit,
            lang,
            text: String::new(),
            delete: Some(self.on_screen()),
            pass_key: false,
            on_screen_after: None,
            expect: format!("{}{}", self.screen, self.screen_after),
            strict: false,
            prefix: String::new(),
        };
        // What the command types lands here later, so nothing before it can
        // change any more. The field may still report the deleted name.
        self.reset();
        self.context_known = true;
        self.run = Some(run);
        action
    }

    /// The key that completes a name of `Snippets::instant` expands it: the
    /// key is used up, nothing follows the text, and the mode stays. A
    /// longer name that starts the same (`!bkk` next to `!bk`) can't be
    /// typed any more, which is what choosing "at once" means.
    fn expand_at_once(&mut self, key: char, lang: Lang, settings: &Settings) -> Option<Action> {
        let snippets = self.opened(settings)?;
        if snippets.instant.is_empty()
            || self.dirty
            || self.code
            || self.start_lang != Some(lang)
            || lang == Lang::Kana
        {
            return None;
        }
        let l = &settings.layouts;
        let mut keys = self.keys.clone();
        keys.push(key);
        // The name Space would take, which may not be one that hurries.
        let name = [l.latin.text(&keys), l.korean.compose(&keys).text]
            .into_iter()
            .find(|n| snippets.text.contains_key(n) || snippets.commands.contains_key(n))
            .filter(|n| snippets.instant.contains(n))?;
        if let Some(command) = snippets.commands.get(&name) {
            return match checked_run(command, settings) {
                Ok(run) => Some(self.hand_over(run, lang)),
                Err(why) => {
                    self.notice = Some(why);
                    None
                }
            };
        }
        let text = snippet::render(snippets.text.get(&name)?, &(settings.clock)());
        let last = LastConversion {
            original_text: format!("{}{}", self.opener?, l.text(&keys, lang)),
            keys,
            original_lang: lang,
            screen: text.clone(),
            trailing: String::new(),
            midword: false,
            hint: String::new(),
        };
        self.pending = Some(Pending::Boundary { last });
        self.token.clear();
        self.token_screen.clear();
        self.token_tail.clear();
        self.token_held = None;
        self.held = None;
        self.kept = None;
        self.attached = false;
        self.after_acronym = false;
        self.context_known = true;
        self.prev_lang = Some(lang);
        Some(Action {
            kind: ActionKind::Commit,
            lang,
            text,
            // The key is on screen nowhere, and the addon drops the syllable
            // the Hangul engine composes, so only what was committed goes.
            delete: None,
            pass_key: false,
            on_screen_after: None,
            expect: self.screen.clone(),
            strict: false,
            prefix: String::new(),
        })
    }

    /// The expansion of the snippet name typed so far, with its variables
    /// filled. Names match as typed in Latin or Hangul mode.
    fn snippet_text(&self, settings: &Settings) -> Option<String> {
        let texts = &self.opened(settings)?.text;
        let template = named(texts, &self.keys, &settings.layouts)?;
        Some(snippet::render(template, &(settings.clock)()))
    }

    /// A word the user registered as English, or an English word the text
    /// before the cursor uses while it has no word with the Hangul the same
    /// keys type, followed by a Korean particle (cmd에, even though
    /// 층에 is Korean): the letters and the particle.
    fn user_stem(&self, lang: Lang, settings: &Settings) -> Option<String> {
        if (settings.words.is_empty() && self.doc_text.is_empty())
            || lang == Lang::Kana
            || !self.keys.is_ascii()
            || !(lang == Lang::Hangul || settings.pairs.allows(lang, Lang::Hangul))
        {
            return None;
        }
        let d = detector(settings);
        // A particle typed alone (집 으로) is no stem with a particle (dm로).
        if d.particle_keys(&self.keys) {
            return None;
        }
        (2..=self.keys.len().saturating_sub(2)).rev().find_map(|i| {
            let particle = d.particle_text(&self.keys[i..])?;
            self.known_stem(&self.keys[..i], lang, settings)
                .then(|| format!("{}{particle}", settings.layouts.latin.text(&self.keys[..i])))
        })
    }

    /// English the user switched to and a Korean particle after it, when the
    /// keys type a Korean word too (cmd에 for 층에): the switch key said which
    /// one was meant. The text and the length of the stem.
    fn fixed_stem(&self, settings: &Settings) -> Option<(String, usize)> {
        let d = detector(settings);
        if !self.keys.is_ascii()
            || !settings.pairs.allows(Lang::Latin, Lang::Hangul)
            || d.is_word(&self.keys, Lang::Latin)
        {
            return None;
        }
        (3..=self.keys.len().saturating_sub(2)).rev().find_map(|i| {
            let particle = d.particle_text(&self.keys[i..])?;
            let latin = settings.layouts.latin.text(&self.keys[..i]);
            (latin.chars().all(|c| c.is_ascii_alphabetic())
                && d.is_word(&self.keys[..i], Lang::Latin))
            .then(|| (format!("{latin}{particle}"), i))
        })
    }

    /// Keys typed in `lang` of a word the user registered as English, or of an
    /// English word the text before the cursor uses while no word there has
    /// their Hangul.
    fn known_stem(&self, stem: &str, lang: Lang, settings: &Settings) -> bool {
        let latin = settings.layouts.latin.text(stem);
        let small = latin.to_lowercase();
        if settings.words.get(&latin) == Some(&Lang::Latin)
            || settings.words.get(&small) == Some(&Lang::Latin)
        {
            return true;
        }
        if detector(settings).common_own_word(stem, lang) {
            return false;
        }
        let hangul = settings.layouts.korean.compose(stem).text;
        // Two letters only when they type jamo alone, which is no word (tv
        // as ㅅㅍ, not rm as 그).
        let jamo = hangul.chars().all(crate::hangul::is_jamo);
        // The word itself on the page says more than the words around it.
        (stem.len() >= 3 || stem.len() == 2 && jamo)
            && detector(settings).is_word(stem, Lang::Latin)
            && self.doc_text.has_word(&small)
            && !self.doc_text.contains(&hangul)
            || self.context_lang(stem, Lang::Hangul, settings) == Some(Lang::Latin)
    }

    /// Such a word, alone or followed by the start of a particle (cmdd on
    /// the way to cmd에), waits for the word's end instead of switching to
    /// Hangul.
    fn known_stem_alive(&self, keys: &str, settings: &Settings) -> bool {
        if (settings.words.is_empty() && self.doc_text.is_empty()) || !keys.is_ascii() {
            return false;
        }
        let d = detector(settings);
        (2..=keys.len()).any(|i| {
            d.particle_starts(&keys[i..]) && self.known_stem(&keys[..i], Lang::Latin, settings)
        })
    }

    /// True for a word typed in English mode after an English word: the
    /// sentence is English, so names and rare words are too. Not for the
    /// part after an address or file name typed in Hangul mode
    /// (www.naver.com에서): Korean text goes on around it.
    fn after_english(&self, lang: Lang) -> bool {
        lang == Lang::Latin && self.prev_lang == Some(Lang::Latin) && !self.after_latin_dot
    }

    /// Keys of a stem sure enough to take an ending of another language in
    /// an English sentence: a listed word of four letters or more, or an
    /// acronym.
    fn sure_stem(&self, stem: &str, settings: &Settings) -> bool {
        let latin = settings.layouts.latin.text(stem);
        let acronym = latin.len() >= 2 && latin.chars().all(|c| c.is_ascii_uppercase());
        acronym
            || latin.len() >= 4
                && Lexicon::global()
                    .en_main_rank(&latin.to_lowercase())
                    .is_some()
    }

    /// The language the text before the cursor points to for keys that are
    /// an English word and a word of another language too (`context`): sns
    /// after 블로그, 눈 after 겨울. Leaving the mode the keys were typed in
    /// takes more than staying in it.
    fn context_lang(&self, keys: &str, lang: Lang, settings: &Settings) -> Option<Lang> {
        if !keys.is_ascii() {
            return None;
        }
        let latin = settings.layouts.latin.text(keys);
        if latin.len() < 2 || !latin.bytes().all(|b| b.is_ascii_lowercase()) {
            return None;
        }
        let d = detector(settings);
        if d.common_own_word(keys, lang) {
            return None;
        }
        let at = |to: Lang| match to {
            _ if to == lang => CONTEXT_STAY,
            Lang::Latin => CONTEXT_TO_ENGLISH,
            _ => CONTEXT_FROM_ENGLISH,
        };
        [Lang::Hangul, Lang::Kana]
            .into_iter()
            .filter(|&other| {
                settings.langs.has(other)
                    && settings.langs.has(Lang::Latin)
                    && settings.pairs.allows(Lang::Latin, other)
                    && (lang == Lang::Latin || lang == other)
                    && self.text_in_language(other)
            })
            .find_map(|other| {
                let native = d.reading(keys, other);
                let (prior, evidence) =
                    crate::context::table(other)?.odds(&latin, &native, &self.doc_features)?;
                let score = prior + evidence;
                // How often a word is used is no reason alone to leave the
                // mode it was typed in (흐 is rarer than GM, but it was typed).
                let said = |to: Lang| {
                    to != Lang::Latin
                        || to == lang
                        || evidence >= CONTEXT_STAY
                        || prior >= CONTEXT_COMMON
                };
                if score >= at(Lang::Latin) && said(Lang::Latin) {
                    Some(Lang::Latin)
                } else if score <= -at(other) && said(other) {
                    Some(other)
                } else {
                    None
                }
            })
    }

    /// The tables describe English inside Korean or Japanese text, so they
    /// only count there: most of what was read is in `lang`, and the word
    /// before is not English.
    fn text_in_language(&self, lang: Lang) -> bool {
        let of = |f: &&String| match f.chars().next() {
            Some('가'..='힣') => lang == Lang::Hangul,
            Some(c) if !c.is_ascii() => lang == Lang::Kana,
            _ => false,
        };
        let own = self.doc_features.iter().filter(of).count();
        self.prev_lang != Some(Lang::Latin) && own >= 1 && own * 2 > self.doc_features.len()
    }

    /// True while the keys start an English word the text points to, so a
    /// switch to `target` mid-word waits (nod on the way to node).
    fn context_alive(&self, keys: &str, target: Lang, settings: &Settings) -> bool {
        if !keys.is_ascii() || target == Lang::Latin || !self.text_in_language(target) {
            return false;
        }
        let latin = settings.layouts.latin.text(keys);
        let Some(table) = crate::context::table(target) else {
            return false;
        };
        table.starting(&latin).any(|(english, native)| {
            table
                .score(english, native, &self.doc_features)
                .is_some_and(|score| score >= CONTEXT_STAY)
        })
    }

    /// An English word the text before the cursor already uses, while it has
    /// no word with the Hangul the same keys type (cmd again, not 층).
    /// Only against the Korean reading: romaji is not its business.
    fn doc_word(&self, lang: Lang, settings: &Settings) -> bool {
        !self.doc_text.is_empty()
            && self.keys.is_ascii()
            && self.known_stem(&self.keys, lang, settings)
            && match lang {
                Lang::Hangul => {
                    settings.pairs.allows(lang, Lang::Latin)
                        && !detector(settings).known_chat(&self.keys)
                }
                Lang::Latin => detector(settings)
                    .judge_word(&self.keys, lang)
                    .is_none_or(|j| j.lang == Lang::Hangul),
                Lang::Kana => false,
            }
    }

    /// The word typed after the switch key, when its keys are a word in the
    /// other mode too and that word is not a common one (rm is no reason to
    /// lose 그).
    fn choice(&self, keys: &str, lang: Lang, settings: &Settings) -> Option<(String, Lang)> {
        let other = match lang {
            Lang::Latin => Lang::Hangul,
            Lang::Hangul => Lang::Latin,
            Lang::Kana => return None,
        };
        let text = settings.layouts.text(keys, lang);
        let clean = match lang {
            Lang::Latin => text.len() >= 2 && text.chars().all(|c| c.is_ascii_alphabetic()),
            _ => text.chars().all(crate::hangul::is_syllable),
        };
        let d = detector(settings);
        (clean
            && self.converting(settings)
            && settings.pairs.allows(other, lang)
            && d.is_word(keys, lang)
            && d.word_rank(keys, other)
                .is_some_and(|rank| rank >= CHOICE_RANK))
        .then(|| (text.to_lowercase(), lang))
    }

    /// A learned English word whose Korean reading is no common word: Korean
    /// around it says nothing, since sentences borrow English (터미널에서
    /// cmd), while 해 around `go` still does.
    fn borrowed(&self, wanted: Lang, settings: &Settings) -> bool {
        wanted == Lang::Latin
            && detector(settings)
                .word_rank(&self.keys, Lang::Hangul)
                .is_none_or(|rank| rank >= CHOICE_RANK)
    }

    /// The language a learned word asks for, unless the previous word clearly
    /// belongs to another language this word also exists in.
    fn user_word(&self, settings: &Settings) -> Option<Lang> {
        if settings.words.is_empty() {
            return None;
        }
        let d = detector(settings);
        let wanted = Lang::ALL
            .into_iter()
            .filter(|l| settings.langs.has(*l))
            .find(|&l| {
                let reading = d.reading(&self.keys, l);
                let typed = settings.layouts.latin.text(&self.keys);
                settings.words.get(&reading) == Some(&l)
                    || (l == Lang::Latin && settings.words.get(&reading.to_lowercase()) == Some(&l))
                    || (l == Lang::Kana && settings.words.get(&typed) == Some(&l))
            })?;
        match self.prev_lang {
            Some(prev)
                if prev != wanted
                    && d.is_word(&self.keys, prev)
                    && !self.borrowed(wanted, settings) =>
            {
                Some(prev)
            }
            _ => Some(wanted),
        }
    }

    /// True when the keys since the last space, typed in Hangul mode, are
    /// already an address (ghcr.io, www.naver): it turns into letters
    /// without waiting for the space (`Detector::latin_address`).
    fn address_typed(&self, lang: Lang, settings: &Settings) -> bool {
        lang == Lang::Hangul
            && !self.token_converted
            && !self.snippet
            && self.converting(settings)
            && settings.pairs.allows(Lang::Hangul, Lang::Latin)
            && detector(settings).latin_address(&self.token)
    }

    /// A key that joins the parts of an address (`.`, `/`, `:`, `@`) after
    /// keys that already are one: they turn into letters, and the rest of
    /// the address is typed in English (ghcr.io/ → ghcr.io/).
    fn address_at_join(
        &mut self,
        physical: char,
        lang: Lang,
        settings: &Settings,
    ) -> Option<Action> {
        let layouts = &settings.layouts;
        if lang == Lang::Hangul && layouts.korean.commits_all() {
            return None;
        }
        let typed = layouts.latin.output(physical);
        if layouts.korean.is_jamo_key(physical)
            || !matches!(typed, '.' | '/' | ':' | '@')
            || !self.address_typed(lang, settings)
        {
            return None;
        }
        let before = self.clone();
        match self.finish_token(typed, lang, settings) {
            Some(action) if action.lang == Lang::Latin => {
                self.attached = true;
                self.latin_dot = true;
                self.address_joined = true;
                Some(action)
            }
            _ => {
                *self = before;
                None
            }
        }
    }

    /// A pause after keys that already are an address (naver.co|): they
    /// turn into letters, and typing goes on in English.
    fn address_at_pause(&mut self, lang: Lang, settings: &Settings) -> Option<Action> {
        if self.keys.is_empty() || !self.address_typed(lang, settings) {
            return None;
        }
        let before = self.clone();
        let mut action = self.finish_token(' ', lang, settings)?;
        match self.pending.as_mut() {
            Some(Pending::Boundary { last }) if action.lang == Lang::Latin => {
                last.screen.pop();
                last.trailing.clear();
                action.pass_key = false;
                Some(action)
            }
            _ => {
                *self = before;
                None
            }
        }
    }

    /// True while the keys since the last space start a phrase with digits or
    /// punctuation, so nothing in them converts yet.
    fn phrase_ahead(&self, settings: &Settings) -> bool {
        self.converting(settings) && detector(settings).token_phrase_prefix(&self.token)
    }

    /// At a space or Enter, turns the keys since the last space into a phrase
    /// with digits or punctuation (G-스팟) when they type one. Nothing in them
    /// converted, so the field shows them as typed in `lang`, except Hangul's
    /// last syllable, which sits in the preedit.
    fn finish_token(&mut self, ch: char, lang: Lang, settings: &Settings) -> Option<Action> {
        // A command line option is one word after its dashes, judged as such.
        if lang == Lang::Kana
            || !self.converting(settings)
            || self.snippet
            || self.option_letters(settings)
            // Marks typed there may wait in the engine or change later.
            || lang == Lang::Hangul && settings.layouts.korean.commits_all()
        {
            return None;
        }
        let layouts = &settings.layouts;
        let d = detector(settings);
        // English joined by hyphens (en-extra as 두-ㄷㅌㅅㄱㅁ) or an address
        // (ㅈㅈㅈ.해해디.채ㅡ) typed in Hangul mode: code protection kept each
        // part as typed.
        let latin_token = lang == Lang::Hangul
            && !self.token_converted
            && settings.pairs.allows(Lang::Hangul, Lang::Latin)
            && (d.hyphenated_english(&self.token) || d.latin_address(&self.token));
        // Parts the code protection kept whole, each judged on its own (K-팝,
        // ㅖ-스팟 → P-스팟, ㄴㄴ26임, S26U). A `-` inside the word is romaji's
        // long vowel mark (ko-hi-), not a join.
        // A token whose only conversion was a word switching to English
        // mid-word is on screen, from that word on, as if typed in English,
        // so those keys are judged by parts all the same (fcitx5rk →
        // fcitx5가, 불러오기(fcitx5rk). What came before the word stays.
        let from = self
            .token_latin_from
            .filter(|&at| lang == Lang::Latin && self.token.is_char_boundary(at));
        let tail = &self.token[from.unwrap_or(0)..];
        // Typing began in Hangul mode there, so keys after the digits that
        // type a whole particle are the particle, though they spell an
        // English word too (fcitx5sms is fcitx5는).
        // In Latin mode only Korean text says so: the word before, or
        // most of the text before the cursor.
        let korean_text = lang == Lang::Latin
            && !self.token_converted
            && settings.pairs.allows(Lang::Latin, Lang::Hangul)
            && (self.prev_lang == Some(Lang::Hangul) || self.doc_lang == Some(Lang::Hangul));
        // The particle's keys may type digits too (용 as j4a on 세벌식 390),
        // so each digit may end the stem, the last first.
        let particle = (from.is_some() || korean_text)
            .then(|| {
                tail.char_indices()
                    .rev()
                    .filter(|&(_, k)| k.is_ascii_digit())
                    .map(|(digit, _)| tail.split_at(digit + 1))
                    .find(|(stem, end)| {
                        (from.is_some() || stem.starts_with(|k: char| k.is_ascii_alphabetic()))
                            && d.particle_keys(end)
                    })
            })
            .flatten()
            .map(|(stem, end)| {
                let text = format!(
                    "{}{}",
                    layouts.latin.text(stem),
                    layouts.korean.compose(end).text
                );
                (text, Lang::Hangul, true)
            });
        let hyphen = |k: char| match lang {
            Lang::Hangul => layouts.korean.symbol(k) == '-',
            _ => layouts.latin.output(k) == '-',
        };
        let parts = ((!self.token_converted || from.is_some()) && !self.keys.chars().any(hyphen))
            .then(|| particle.or_else(|| d.token_parts_after(tail, lang, self.word_before)))
            .flatten();
        let decimal = (lang == Lang::Hangul)
            .then(|| d.hangul_decimal_token(&self.token))
            .flatten();
        let number = decimal.is_some();
        let (phrase, target, korean) = match d.token_phrase(&self.token) {
            Some(p) => (p.to_string(), Lang::Hangul, true),
            None if latin_token => (layouts.latin.text(&self.token), Lang::Latin, false),
            None => match decimal {
                Some(text) => (text, Lang::Hangul, false),
                None => parts?,
            },
        };
        let mut phrase = phrase;
        let mut shown = token_text(tail, lang, layouts);
        // What the engine committed; the preedit is dropped before deleting.
        let mut on_screen = format!("{}{}{}", self.token_screen, self.token_tail, self.screen);
        // A number typed on jamo keys (4.0 typed as ㅛ.ㅋ on 세벌식 390),
        // whose first digits may have turned at the point already: one key
        // is one character in it, so what the screen holds is its end.
        if number {
            // The engine's preedit: the word's text past what it committed.
            let current: String = layouts
                .text(&self.keys, lang)
                .chars()
                .skip(self.screen.chars().count())
                .collect();
            let count = on_screen.chars().count() + current.chars().count();
            let skip = phrase.chars().count().checked_sub(count)?;
            phrase = phrase.chars().skip(skip).collect();
            shown = format!("{on_screen}{current}");
        }
        let mut phrase = phrase.as_str();
        let mut shown = shown.as_str();
        if shown == phrase {
            return None;
        }
        if from.is_some() {
            if !on_screen.ends_with(shown) {
                return None;
            }
            on_screen = shown.to_string();
        }
        // Punctuation and digits typed before the word began (;rand32, 3D,
        // 18-year-old) are not counted on screen, so they stay where they
        // are: all of the unchanged start that the screen doesn't hold.
        let same: usize = shown
            .chars()
            .zip(phrase.chars())
            .take_while(|(a, b)| a == b && !a.is_alphabetic())
            .map(|(a, _)| a.len_utf8())
            .sum();
        let lead = shown[..same]
            .char_indices()
            .map(|(i, _)| i)
            .chain([same])
            .find(|&i| on_screen.starts_with(&shown[i..same]))
            .unwrap_or(0);
        phrase = &phrase[lead..];
        shown = &shown[lead..];
        // The phrase is clearly Korean, so a held word meant in Korean flips
        // with it (그 G-스팟).
        let token_held = self.token_held.take();
        // A word of this token that waited at its punctuation (dud,) is
        // part of the phrase.
        self.held = self.held.take().and_then(Held::without_token);
        let held = if korean {
            self.take_held(Lang::Hangul).or_else(|| {
                token_held.filter(|h| {
                    h.alt.lang == Lang::Hangul && !h.kana_pending && !h.screen.is_empty()
                })
            })
        } else {
            None
        };
        let (before, before_shown) = match held {
            Some(h) => (
                format!("{}{}", h.alt.text, h.trailing),
                (h.screen, format!("{}{}", h.shown_text, h.trailing)),
            ),
            None => (String::new(), (String::new(), String::new())),
        };
        let (held_screen, held_text) = before_shown;
        let text = format!("{before}{phrase}");
        let original = format!("{held_text}{shown}");
        on_screen = format!("{held_screen}{on_screen}");
        let last = LastConversion {
            keys: std::mem::take(&mut self.token),
            original_text: original.clone(),
            original_lang: lang,
            screen: format!("{text}{ch}"),
            trailing: ch.to_string(),
            midword: false,
            hint: String::new(),
        };
        self.pending_hint = Some(format!("{original} → {text}"));
        self.pending = Some(Pending::Boundary { last });
        self.token_screen.clear();
        self.token_tail.clear();
        self.attached = false;
        self.held = None;
        self.prev_lang = Some(target);
        self.context_known = true;
        // What stays the same at the start stays on screen (fcitx5 of
        // fcitx5rk): less to delete, and less to find in the field first.
        let same: usize = text
            .chars()
            .zip(on_screen.chars())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum();
        let (text, on_screen) = (text[same..].to_string(), on_screen[same..].to_string());
        Some(Action {
            kind: ActionKind::Commit,
            lang: target,
            text,
            delete: Some(on_screen.chars().count()),
            // A report may lag by as much as a short token is long.
            strict: on_screen.chars().count() > 3,
            expect: on_screen,
            prefix: String::new(),
            pass_key: true,
            on_screen_after: None,
        })
    }

    /// The current word, ended by `ch`, when it is English that Korean
    /// sentences borrow (github, not the), so held words may wait past it.
    fn borrowed_english(&self, ch: char, lang: Lang, settings: &Settings) -> Option<String> {
        let typed = settings.layouts.latin.text(&self.keys);
        (matches!(ch, ' ' | ',')
            && lang == Lang::Latin
            && !self.keys.is_empty()
            && !self.dirty
            && !self.code
            && !self.snippet
            && self.converting(settings)
            && typed
                .split('-')
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphabetic()))
            && !detector(settings).sentence_english(&self.keys))
        .then_some(typed)
    }

    /// The other reading of the current word, when it reads well in two
    /// languages and the text after the cursor shows the other one: the
    /// first word there that isn't English Korean sentences borrow decides
    /// (Rust 및| Unreal Engine 서버를).
    fn following_alternative(&self, lang: Lang, settings: &Settings) -> Option<Judgement> {
        let d = detector(settings);
        let mut next = None;
        for word in self
            .following
            .split_whitespace()
            .take(MAX_BRIDGED as usize + 1)
        {
            let word = word.trim_matches(|c: char| !c.is_alphanumeric());
            match text_lang(word) {
                Some(Lang::Latin)
                    if !d.sentence_english(
                        &settings.layouts.latin.keys_for(&word.to_lowercase()),
                    ) =>
                {
                    continue;
                }
                found => {
                    next = found;
                    break;
                }
            }
        }
        let next = next.filter(|&l| l != lang && l != Lang::Kana)?;
        d.alternative(&self.keys, lang)
            .filter(|alt| alt.lang == next)
    }

    /// The current word as it would read in `lang`, as an action's text.
    fn text_in(&self, lang: Lang, settings: &Settings) -> String {
        match lang {
            Lang::Kana => replay_text(&self.keys, Lang::Kana, &settings.layouts),
            _ => detector(settings).reading(&self.keys, lang),
        }
    }

    /// Holds a learned word with its reading in another language that is also
    /// a word, so the next word can flip it.
    fn hold_user_word(
        &self,
        shown_lang: Lang,
        judgement: Option<&(String, Lang)>,
        settings: &Settings,
    ) -> Option<Held> {
        if shown_lang == Lang::Kana || self.borrowed(shown_lang, settings) {
            return None;
        }
        let d = detector(settings);
        let alt_lang = [Lang::Latin, Lang::Hangul].into_iter().find(|&l| {
            l != shown_lang && settings.pairs.allows(shown_lang, l) && d.is_word(&self.keys, l)
        })?;
        let shown_text = match judgement {
            Some((text, _)) => text.clone(),
            None => settings.layouts.text(&self.keys, shown_lang),
        };
        Some(Held {
            lang: shown_lang,
            screen: format!("{shown_text} "),
            shown_text,
            alt: Judgement {
                text: d.reading(&self.keys, alt_lang),
                lang: alt_lang,
            },
            trailing: ' ',
            in_token: false,
            before_token: None,
            unbridged: None,
            cut: 0,
            kana_pending: false,
            words: 1,
            bridged: 0,
            before_nouns: (!d.phrase_english(&self.keys) || d.sentence_korean(&self.keys))
                && !(shown_lang == Lang::Hangul && d.rare_reading(&self.keys)),
            open: false,
            symbols: false,
        })
    }

    /// The held word, when the current word shows it was meant in `lang`.
    fn take_held(&mut self, lang: Lang) -> Option<Held> {
        match &self.held {
            Some(h) if h.alt.lang == lang && !h.kana_pending && !h.screen.is_empty() => {
                self.held.take()
            }
            _ => None,
        }
    }

    /// Digits and punctuation typed alone whose keys type other symbols in
    /// the other mode (1/ typed in Hangul mode with Gallium's . key, ---?
    /// for --->, M. for 1. on 세벌식 390): held, so a word after them that
    /// converts takes them along.
    /// `capital`: the token ends in the word just ended, one letter.
    fn hold_symbols(&self, lang: Lang, capital: bool, settings: &Settings) -> Option<Held> {
        let other = match lang {
            Lang::Latin => Lang::Hangul,
            Lang::Hangul => Lang::Latin,
            Lang::Kana => return None,
        };
        if lang == Lang::Hangul && settings.layouts.korean.commits_all() {
            return None;
        }
        // After a word of this mode they were meant as typed (Lesson 1.1.1:).
        if !self.converting(settings)
            || !settings.pairs.allows(lang, other)
            || self.prev_lang == Some(lang)
            || self.token_converted
            || !capital && self.word_before == Some(lang)
        {
            return None;
        }
        let layouts = &settings.layouts;
        let symbol = |k: char, l: Lang| {
            let c = match l {
                // A digit no key types in Hangul mode (세벌식 옛글) is one in
                // what keys typed in Latin mode meant there.
                Lang::Hangul
                    if lang == Lang::Latin
                        && layouts.korean.is_jamo_key(k)
                        && layouts.latin.output(k).is_ascii_digit()
                        && !(' '..='~').any(|p| {
                            !layouts.korean.is_jamo_key(p)
                                && layouts.korean.symbol(p) == layouts.latin.output(k)
                        }) =>
                {
                    layouts.latin.output(k)
                }
                Lang::Hangul if layouts.korean.is_jamo_key(k) => return None,
                Lang::Hangul => layouts.korean.symbol(k),
                _ => layouts.latin.output(k),
            };
            // 세벌식 최종 types quotes and middle dots (” for *).
            let mark = c.is_ascii_punctuation()
                || l == Lang::Hangul && !c.is_ascii() && !c.is_alphanumeric() && !c.is_whitespace();
            (mark || c.is_ascii_digit()).then_some(c)
        };
        let token = &self.ended_token;
        // The letter ends the marks (---P, 2v for 2. on Dvorak with us for
        // Hangul), not a key name (<F1>).
        if capital
            && !token
                .chars()
                .last()
                .is_some_and(|k| layouts.latin.output(k).is_ascii_alphabetic())
        {
            return None;
        }
        let last = token.chars().count().saturating_sub(1);
        let alt: String = token
            .chars()
            .map(|k| symbol(k, other))
            .collect::<Option<_>>()?;
        // A capital typed in Latin mode on a key that types a digit in
        // Hangul mode is that digit (M. for 1. on 세벌식 390), and one that
        // types a mark there is that mark among other marks (---P for --->).
        let marks = token.chars().filter(|&k| symbol(k, lang).is_some()).count();
        let shown: String = token
            .chars()
            .zip(alt.chars())
            .enumerate()
            .map(|(i, (k, a))| {
                symbol(k, lang).or_else(|| {
                    let c = layouts.latin.output(k);
                    let ends = capital
                        && (i == last || c.is_ascii_uppercase())
                        && a.is_ascii_punctuation()
                        && marks > 0;
                    (lang == Lang::Latin
                        && (c.is_ascii_uppercase() && a.is_ascii_digit()
                            || c.is_ascii_alphabetic() && ends))
                        .then_some(c)
                })
            })
            .collect::<Option<_>>()?;
        if shown == alt || !alt.is_ascii() || !alt.chars().any(|c| c.is_ascii_punctuation()) {
            return None;
        }
        // A small letter that ends a numbered item (2v for 2.), and is the
        // only key that reads otherwise: 2w stays a command, not 2, on
        // Dvorak or *, on Programmer Dvorak.
        if shown.ends_with(|c: char| c.is_ascii_lowercase())
            && (!alt.ends_with(['.', ')'])
                || shown
                    .chars()
                    .zip(alt.chars())
                    .take(last)
                    .any(|(a, b)| a != b))
        {
            return None;
        }
        Some(Held {
            lang,
            screen: format!("{shown} "),
            shown_text: shown,
            alt: Judgement {
                text: alt,
                lang: other,
            },
            trailing: ' ',
            in_token: false,
            before_token: None,
            unbridged: None,
            cut: 0,
            kana_pending: false,
            words: 1,
            bridged: 0,
            before_nouns: false,
            open: false,
            symbols: true,
        })
    }

    /// Holds the current word when another language reads it as a common word too.
    fn hold(&self, end: char, lang: Lang, settings: &Settings) -> Option<Held> {
        let d = detector(settings);
        let alt = d.alternative(&self.keys, lang).or_else(|| {
            (lang == Lang::Latin && !self.after_latin_dot)
                .then(|| d.korean_or_typo(&self.keys))
                .flatten()
        })?;
        let shown_text = settings.layouts.text(&self.keys, lang);
        let kana = lang == Lang::Kana;
        Some(Held {
            lang,
            screen: if kana {
                String::new()
            } else {
                format!("{shown_text}{end}")
            },
            shown_text,
            alt,
            trailing: end,
            in_token: end != ' ',
            before_token: None,
            unbridged: None,
            cut: 0,
            kana_pending: kana,
            words: 1,
            bridged: 0,
            before_nouns: (!detector(settings).phrase_english(&self.keys)
                || lang == Lang::Hangul && detector(settings).known_chat(&self.keys)
                || lang != Lang::Kana && detector(settings).sentence_korean(&self.keys))
                && !(lang == Lang::Hangul && detector(settings).rare_reading(&self.keys))
                // Jamo with no Korean before them (ㅁㄴㅇㄹ hello): any
                // English word shows they were letters.
                && !(lang == Lang::Hangul
                    && self.prev_lang != Some(Lang::Hangul)
                    && self.doc_lang != Some(Lang::Hangul)
                    && (detector(settings).mashed_jamo(&self.keys)
                        || detector(settings).jamo_marks(&self.keys))),
            open: false,
            symbols: false,
        })
    }

    /// Fixes the held word together with the current one when the current
    /// word clearly belongs to the held word's other language.
    fn fix_held(
        &mut self,
        ch: char,
        lang: Lang,
        judgement: Option<&(String, Lang)>,
        settings: &Settings,
    ) -> Option<Action> {
        let layouts = &settings.layouts;
        let (current_text, target) = match judgement {
            Some((text, target)) => (text.clone(), *target),
            None if self.midword_from.is_some()
                || detector(settings).is_confident(&self.keys, lang) =>
            {
                (self.shown(lang, layouts), lang)
            }
            None => return None,
        };
        if target == Lang::Kana || lang == Lang::Kana && judgement.is_none() {
            return None;
        }
        // One capital that is a common English word (I, A) goes on as an
        // English sentence, though alone it would keep typing in Hangul.
        let target = if target == lang
            && lang == Lang::Hangul
            && self.keys.chars().count() == 1
            && self.held.as_ref().is_some_and(Held::awaits_english)
            && detector(settings).sentence_english(&self.keys)
        {
            Lang::Latin
        } else {
            target
        };
        // Korean sentences borrow English nouns (내 github), so only English
        // that shows an English sentence flips held Korean words.
        if target == Lang::Latin
            && self.held.as_ref().is_some_and(Held::awaits_english)
            && !detector(settings).sentence_english(&self.keys)
        {
            return None;
        }
        // Digits and punctuation flip only with a word that converts as a
        // whole into a word (not 가 of Shift가, nor jamo chat).
        let whole_word = match target {
            Lang::Hangul => {
                current_text.chars().any(crate::hangul::is_syllable)
                    && !current_text.chars().any(|c| c.is_ascii_alphabetic())
            }
            _ => !current_text.chars().any(crate::hangul::is_hangul),
        };
        // A number typed on jamo keys (1 as ㅎ on 세벌식 390) is read as
        // Latin mode reads its keys, and so are the symbols before it
        // (---3 1) → ---> 1)), though typing stays in Hangul.
        let number = judgement.is_some()
            && target == Lang::Hangul
            && lang == Lang::Hangul
            && current_text
                .chars()
                .all(|c| c.is_ascii_digit() || c.is_ascii_punctuation())
            && current_text.chars().any(|c| c.is_ascii_digit())
            && current_text != self.shown(lang, layouts);
        if self.held.as_ref().is_some_and(|h| h.symbols)
            && !number
            && (judgement.is_none() && self.midword_from.is_none() || !whole_word)
        {
            return None;
        }
        let h = if number {
            self.held
                .take_if(|h| h.symbols && h.alt.lang == Lang::Latin)?
        } else {
            self.take_held(target)?
        };
        let text = format!("{}{}{current_text}", h.alt.text, h.trailing);
        let expect = format!("{}{}", h.screen, self.screen);
        // Undo restores both words; words from a romaji engine can't be restored.
        let last = (h.lang != Lang::Kana && lang != Lang::Kana).then(|| LastConversion {
            keys: self.keys.clone(),
            original_text: format!(
                "{}{}{}",
                h.shown_text,
                h.trailing,
                layouts.text(&self.keys, self.midword_from.unwrap_or(lang))
            ),
            original_lang: self.midword_from.unwrap_or(lang),
            screen: shown_after(&text, target, self.key_in(ch, lang, target, layouts)),
            trailing: ch.to_string(),
            midword: false,
            hint: String::new(),
        });
        self.pending_hint = last
            .as_ref()
            .map(|last| format!("{} → {text}", last.original_text));
        self.pending = Some(match last {
            Some(last) => Pending::Boundary { last },
            None => Pending::Retro,
        });
        Some(Action {
            kind: ActionKind::Commit,
            lang: target,
            text,
            delete: Some(expect.chars().count()),
            expect,
            strict: false,
            prefix: String::new(),
            pass_key: true,
            on_screen_after: None,
        })
    }

    /// True when the switch key could undo a conversion that is hardly
    /// wrong: what was typed is no word, and what it became is one (`dkssud`
    /// → 안녕). The key then means the mode, and only pressed twice the undo.
    pub fn sure(&self, settings: &Settings) -> bool {
        if self.undone.is_some() {
            return false;
        }
        let d = detector(settings);
        let others = |from: Lang| {
            let langs = &settings.langs;
            Lang::ALL
                .into_iter()
                .filter(move |&to| to != from && langs.has(to))
        };
        if let (Some(from), Some(lang)) = (self.midword_from, self.start_lang) {
            return !self.keys.is_empty()
                && !self.dirty
                && self.midword_flipped.is_none()
                && from != lang
                && !d.is_word(&self.keys, from)
                && !d.starts_word(&self.keys, from)
                && (d.is_word(&self.keys, lang) || d.starts_word(&self.keys, lang));
        }
        let Some(last) = self.last.as_ref().or(self.late.as_ref()) else {
            return false;
        };
        let from = last.original_lang;
        let text = last.original_text.as_str();
        // Words held before it were words both ways, and a typed trigger
        // was no slip.
        let plain = !text.contains(' ')
            && !(text.chars().next()).is_some_and(|c| settings.snippets.contains_key(&c));
        plain
            && !d.is_word(&last.keys, from)
            && !(from == Lang::Hangul && d.ko_word_with_particle(text))
            && (d.particle_split(&last.keys).is_some()
                || others(from).any(|to| d.is_word(&last.keys, to)))
    }

    /// What the switch key does after a sure conversion when it wasn't
    /// pressed twice.
    pub fn switch_after_sure(&mut self, lang: Lang, settings: &Settings) -> Switch {
        let d = detector(settings);
        if self.midword_from.is_some() {
            // Pressed while the word goes on, it asked for the mode the
            // conversion has already brought.
            let just_now = self.last.as_ref().is_some_and(|l| l.midword);
            return if just_now || !d.is_word(&self.keys, lang) {
                Switch::Stay
            } else {
                Switch::Pass
            };
        }
        // The word being typed after it, when it was meant in the mode the
        // conversion took away, is typed again there.
        let from = self.late.as_ref().map(|l| l.original_lang);
        let clean = !self.keys.is_empty()
            && self.token == self.keys
            && !self.dirty
            && !self.code
            && !self.snippet
            && !self.locked
            && self.stem == 0;
        match from {
            Some(from)
                if clean
                    && from != lang
                    && from != Lang::Kana
                    && lang != Lang::Kana
                    && !d.is_word(&self.keys, lang)
                    && !d.starts_word(&self.keys, lang) =>
            {
                self.settle_screen();
                let action = self.midword(None, lang, from, settings);
                Switch::Act(self.replayed(action, settings))
            }
            _ => Switch::Pass,
        }
    }

    /// Reports the language toggle key. Returns an action that reverts the
    /// conversion that just happened, if any.
    pub fn undo(&mut self, settings: &Settings) -> Option<Action> {
        self.engine = settings
            .layouts
            .korean
            .commits_all()
            .then_some(settings.layouts);
        self.show_chords();
        self.stage = 0;
        self.chord_ended = false;
        let action = self.undo_typed(settings)?;
        Some(self.replayed(action, settings))
    }

    fn undo_typed(&mut self, settings: &Settings) -> Option<Action> {
        self.settle_screen();
        if let Some(undone) = self.undone.take() {
            return Some(self.redo(undone));
        }
        // A word converted mid-word stays undoable while it goes on (qus|ghks).
        let last = self
            .last
            .take()
            .or_else(|| self.midword_undo(self.start_lang?, None, settings));
        let Some(last) = last else {
            return self
                .late_undo(settings)
                .or_else(|| self.convert_missed(settings));
        };
        // An undo says the words around it are not a guide.
        self.prev_lang = None;
        self.held = None;
        let restored = format!("{}{}", last.original_text, last.trailing);
        // A snippet that expanded at once ended with no key after it, so
        // letters typed now go on from its name and are no word of their own.
        self.attached |= !last.midword
            && last.trailing.is_empty()
            && (last.original_text.chars().next())
                .is_some_and(|c| settings.snippets.contains_key(&c));
        // A romaji engine holds its text in a preedit, which can't be put back.
        let kana = |c: char| ('\u{3040}'..='\u{30ff}').contains(&c);
        let redo = (!last.midword
            && last.original_lang != Lang::Kana
            && !last.screen.is_empty()
            && !last.screen.chars().any(kana))
        .then(|| Undone {
            keys: last.keys.clone(),
            converted: last.screen.clone(),
            restored,
            lang: last.original_lang,
            word: None,
            unlearn: true,
        });
        self.pending = Some(Pending::Undo {
            keys: last.keys.clone(),
            lang: last.original_lang,
            redo,
        });
        let layouts = &settings.layouts;
        let to_kana = last.original_lang == Lang::Kana;
        let kind = if to_kana {
            ActionKind::Replay
        } else {
            ActionKind::Commit
        };
        if last.midword {
            let text = if to_kana {
                replay_text(&self.keys, Lang::Kana, layouts)
            } else {
                layouts.text(&self.keys, last.original_lang)
            };
            // Held words that flipped with the word come back with it.
            if let Some(f) = self.midword_flipped.take() {
                let expect = format!("{}{}", f.screen, self.screen);
                return Some(Action {
                    kind,
                    lang: last.original_lang,
                    text: format!("{}{text}", f.original),
                    delete: Some(expect.chars().count()),
                    pass_key: false,
                    on_screen_after: None,
                    expect,
                    strict: false,
                    prefix: String::new(),
                });
            }
            return Some(Action {
                kind,
                lang: last.original_lang,
                text,
                delete: None,
                pass_key: false,
                on_screen_after: None,
                expect: self.screen.clone(),
                strict: false,
                prefix: String::new(),
            });
        }
        let text = if to_kana {
            format!("{}{}", layouts.latin.text(&last.keys), last.trailing)
        } else {
            format!("{}{}", last.original_text, last.trailing)
        };
        Some(Action {
            kind,
            lang: last.original_lang,
            text,
            delete: Some(last.screen.chars().count()),
            expect: last.screen.clone(),
            strict: false,
            prefix: String::new(),
            pass_key: false,
            on_screen_after: None,
        })
    }

    /// Undoes the conversion at the end of the previous word while the next
    /// one is typed: restores that word and types the current one again in
    /// the original mode, which the conversion took away from it too.
    fn late_undo(&mut self, settings: &Settings) -> Option<Action> {
        self.settle_screen();
        let clean = !self.keys.is_empty()
            && self.token == self.keys
            && !self.dirty
            && !self.code
            && !self.snippet
            && !self.locked
            && self.midword_from.is_none()
            && self.stem == 0;
        let last = self.late.take().filter(|_| clean)?;
        let current = self.start_lang?;
        if last.original_lang == Lang::Kana || current == Lang::Kana {
            return None;
        }
        self.prev_lang = None;
        self.held = None;
        let layouts = &settings.layouts;
        let expect = format!("{}{}", last.screen, self.screen);
        let restored = format!("{}{}", last.original_text, last.trailing);
        let (kind, text, prefix, screen) = match last.original_lang {
            Lang::Latin => {
                let word = layouts.latin.text(&self.keys);
                (
                    ActionKind::Commit,
                    format!("{restored}{word}"),
                    String::new(),
                    word,
                )
            }
            _ => (
                ActionKind::Replay,
                self.keys.clone(),
                restored.clone(),
                String::new(),
            ),
        };
        let kana = |c: char| ('\u{3040}'..='\u{30ff}').contains(&c);
        // The word typed again goes through the Hangul engine, whose text
        // on screen isn't known afterwards.
        let redo =
            (last.original_lang == Lang::Latin && !last.screen.chars().any(kana)).then(|| Undone {
                keys: last.keys.clone(),
                converted: last.screen.clone(),
                restored: restored.clone(),
                lang: last.original_lang,
                word: Some(screen.clone()),
                unlearn: true,
            });
        self.pending = Some(Pending::LateUndo {
            keys: last.keys,
            lang: last.original_lang,
            screen,
            redo,
        });
        Some(Action {
            kind,
            lang: last.original_lang,
            text,
            delete: Some(expect.chars().count()),
            pass_key: false,
            on_screen_after: None,
            expect,
            strict: false,
            prefix,
        })
    }

    /// Remembers a word that ended left as typed, for the language key.
    fn note_missed(&mut self, ch: char, lang: Lang, settings: &Settings) {
        let clean = ch == ' '
            && !self.keys.is_empty()
            && !self.dirty
            && !self.code
            && !self.snippet
            && !self.fixed
            && self.midword_from.is_none()
            && self.stem == 0
            && lang != Lang::Kana
            && self.converting(settings);
        if !clean {
            self.missed.clear();
            return;
        }
        if self.missed.len() == MAX_MISSED {
            self.missed.remove(0);
        }
        let shown = self.shown(lang, &settings.layouts);
        self.missed.push(Missed {
            keys: self.keys.clone(),
            lang,
            screen: shown_after(&shown, lang, ch),
            trailing: ch,
            features: self.doc_features.clone(),
            after_english: self.prev_lang == Some(Lang::Latin),
        });
    }

    /// The word before, left as typed, read again with the word just typed
    /// as context: what follows a word says as much as what comes before it
    /// (움에 유전자를 → dna에 유전자를). Only a word the context tables know,
    /// alone or before a particle, and only when the word after it is
    /// clearly of the mode both were typed in.
    fn fix_by_following(&mut self, ch: char, lang: Lang, settings: &Settings) -> Option<Action> {
        let other = match lang {
            Lang::Latin => Lang::Hangul,
            Lang::Hangul => Lang::Latin,
            Lang::Kana => return None,
        };
        let before = self
            .missed
            .last()
            .filter(|m| m.lang == lang && m.trailing == ' ')?;
        let d = detector(settings);
        if let Some(letters) = self.letters_before_particle(ch, lang, before, settings) {
            return self.turn_before(letters, ch, lang, settings);
        }
        if ch != ' '
            || self.held.is_some()
            || !before.keys.is_ascii()
            || d.particle_keys(&before.keys)
            || !settings.langs.has(other)
            || !settings.pairs.allows(lang, other)
            || !d.is_confident(&self.keys, lang)
        {
            return None;
        }
        let current = self.shown(lang, &settings.layouts);
        let mut features = before.features.clone();
        features.extend(crate::context::features(&current));
        let korean = features
            .iter()
            .filter(|f| matches!(f.chars().next(), Some('가'..='힣')))
            .count();
        if before.after_english || korean * 2 <= features.len() {
            return None;
        }
        let table = crate::context::table(Lang::Hangul)?;
        let latin = &settings.layouts.latin;
        // The whole word, or a stem before a particle (snsdp for sns에).
        let stems = std::iter::once(before.keys.len())
            .chain((2..before.keys.len()).filter(|&i| d.particle_keys(&before.keys[i..])));
        let text = stems.into_iter().find_map(|i| {
            let (stem, tail) = before.keys.split_at(i);
            let english = latin.text(stem);
            if !english.bytes().all(|b| b.is_ascii_lowercase()) || d.common_own_word(stem, lang) {
                return None;
            }
            let native = d.reading(stem, Lang::Hangul);
            let was = table.score(&english, &native, &before.features)?;
            let (prior, evidence) = table.odds(&english, &native, &features)?;
            let score = prior + evidence;
            // The word after must add to it: the word alone was left as typed.
            let turned = match other {
                Lang::Latin => {
                    score >= CONTEXT_TO_ENGLISH && evidence >= CONTEXT_STAY && score > was
                }
                _ => score <= -CONTEXT_FROM_ENGLISH && score < was,
            };
            let particle = d.reading(tail, Lang::Hangul);
            turned.then(|| match other {
                Lang::Latin => format!("{english}{particle}"),
                _ => format!("{native}{particle}"),
            })
        })?;
        self.turn_before(text, ch, lang, settings)
    }

    /// One or two jamo standing alone before a particle typed alone were
    /// letters (ㅌ 를 → x 를, ㅇㅈ 라고 → dw 라고): Korean joins a particle to
    /// its word, and jamo chat takes none. Only particles that are no words
    /// of their own.
    fn letters_before_particle(
        &self,
        ch: char,
        lang: Lang,
        before: &Missed,
        settings: &Settings,
    ) -> Option<String> {
        const ALONE: [&str; 9] = [
            "를",
            "을",
            "는",
            "은",
            "라고",
            "이라고",
            "라는",
            "이라는",
            "으로",
        ];
        if ch != ' '
            || lang != Lang::Hangul
            || self.held.as_ref().is_some_and(|h| h.words > 1)
            || !detector(settings).can(Lang::Hangul, Lang::Latin)
            || !before.keys.bytes().all(|b| b.is_ascii_alphabetic())
            || before.keys.len() > 2
        {
            return None;
        }
        let korean = &settings.layouts.korean;
        let jamo = korean.compose(&before.keys);
        let particle = korean.compose(&self.keys);
        (jamo.syllables == 0 && ALONE.contains(&particle.text.as_str()))
            .then(|| settings.layouts.latin.text(&before.keys))
    }

    /// Replaces the word before, left as typed, with `text`; the word just
    /// typed stays.
    fn turn_before(
        &mut self,
        text: String,
        ch: char,
        lang: Lang,
        settings: &Settings,
    ) -> Option<Action> {
        let current = self.shown(lang, &settings.layouts);
        let before = self.missed.pop()?;
        self.missed.clear();
        self.held = None;
        let text = format!("{text}{}{current}", before.trailing);
        let expect = format!("{}{}", before.screen, self.screen);
        let original = format!(
            "{}{}{current}",
            settings.layouts.text(&before.keys, lang),
            before.trailing
        );
        self.pending_hint = Some(format!("{original} → {text}"));
        self.pending = Some(Pending::Boundary {
            last: LastConversion {
                keys: self.keys.clone(),
                original_text: original,
                original_lang: lang,
                screen: shown_after(&text, lang, ch),
                trailing: ch.to_string(),
                midword: false,
                hint: String::new(),
            },
        });
        Some(Action {
            kind: ActionKind::Commit,
            lang,
            text,
            delete: Some(expect.chars().count()),
            expect,
            strict: false,
            prefix: String::new(),
            pass_key: true,
            on_screen_after: None,
        })
    }

    /// The language key right after words left as typed that are no word
    /// there but words of the other mode (a sentence started in the wrong
    /// mode): converts them, the mirror of an undo. A word as typed that is
    /// a word too stops the run, so the key still just switches after it.
    fn convert_missed(&mut self, settings: &Settings) -> Option<Action> {
        if !self.keys.is_empty() || self.token_held.is_some() {
            return None;
        }
        let detector = detector(settings);
        let target = |lang: Lang| match lang {
            Lang::Latin => Lang::Hangul,
            _ => Lang::Latin,
        };
        let fits = |m: &Missed| {
            let to = target(m.lang);
            settings.pairs.allows(m.lang, to)
                && settings.langs.has(to)
                && !detector.is_word(&m.keys, m.lang)
                && detector.is_word(&m.keys, to)
        };
        // A particle typed alone is meant, though no list has it (에 is
        // not dp): it stays, and jamo before it may be letters (ㅇ 에).
        let stays = |m: &Missed| m.lang == Lang::Hangul && detector.particle_keys(&m.keys);
        let lang = self.missed.last()?.lang;
        let run = self
            .missed
            .iter()
            .rev()
            .take_while(|m| m.lang == lang && (stays(m) || fits(m)))
            .count();
        let words = &self.missed[self.missed.len() - run..];
        // From the first word that changes on.
        let words = &words[words.iter().position(|m| !stays(m)).unwrap_or(run)..];
        let run = words.len();
        if run == 0 {
            return None;
        }
        let to = target(lang);
        let expect: String = words.iter().map(|m| m.screen.as_str()).collect();
        let text: String = words
            .iter()
            .map(|m| {
                if stays(m) {
                    m.screen.clone()
                } else {
                    format!("{}{}", detector.reading(&m.keys, to), m.trailing)
                }
            })
            .collect();
        let keys = words.last().map(|m| m.keys.clone()).unwrap_or_default();
        self.pending = Some(Pending::Missed {
            redo: Undone {
                keys,
                converted: expect.clone(),
                restored: text.clone(),
                lang: to,
                word: None,
                unlearn: false,
            },
            lang: to,
        });
        Some(Action {
            kind: ActionKind::Commit,
            lang: to,
            text,
            delete: Some(expect.chars().count()),
            expect,
            strict: run > 1,
            prefix: String::new(),
            pass_key: false,
            on_screen_after: None,
        })
    }

    /// The language key pressed again right after an undo: the key was meant
    /// for the text to come, so the conversion comes back and typing goes on
    /// in the mode the undo left.
    fn redo(&mut self, undone: Undone) -> Action {
        let word = undone.word.as_deref().unwrap_or("");
        let expect = format!("{}{word}", undone.restored);
        self.pending = Some(Pending::Redo {
            keys: undone.keys,
            late: undone.word.is_some(),
            unlearn: undone.unlearn,
        });
        Action {
            kind: ActionKind::Commit,
            lang: undone.lang,
            text: format!("{}{word}", undone.converted),
            delete: Some(expect.chars().count()),
            expect,
            strict: false,
            prefix: String::new(),
            pass_key: false,
            on_screen_after: None,
        }
    }

    /// The converted text the language key brings back when pressed again,
    /// for a note at the cursor right after an undo.
    pub fn redo_hint(&self) -> Option<&str> {
        self.undone.as_ref().map(|u| u.converted.trim_end())
    }

    /// Keys of an undo the user took back: they were recorded as reverted.
    pub fn take_unlearned(&mut self) -> Option<String> {
        self.unlearned.take()
    }

    /// Whether words left as typed still wait for a later word to decide them.
    pub fn holding(&self) -> bool {
        self.held.is_some() || self.token_held.is_some()
    }

    /// `before → after` for a conversion the language key can still undo,
    /// to keep the note at the cursor while the next word is typed.
    pub fn undo_hint(&self) -> Option<&str> {
        self.late
            .as_ref()
            .map(|l| l.hint.as_str())
            .filter(|h| !h.is_empty() && !self.keys.is_empty())
    }

    /// Confirms that the frontend applied the last action. Returns keys that
    /// were reverted, so the caller can update and persist `Learned`.
    pub fn applied(&mut self) -> Option<String> {
        let hint = self.pending_hint.take();
        let pending = self.pending.take()?;
        if !matches!(pending, Pending::Boundary { .. } | Pending::Midword { .. }) {
            self.trail = Trail::after(true, true);
        }
        match pending {
            Pending::Boundary { mut last } => {
                self.missed.clear();
                last.hint = hint.clone().unwrap_or_default();
                self.hint = hint;
                self.end_word();
                self.last = Some(last);
                None
            }
            Pending::Midword {
                last,
                key,
                lang,
                screen,
                stem,
                flipped,
            } => {
                self.hint = hint;
                self.keys.extend(key);
                self.stem = stem;
                self.midword_from = Some(last.original_lang);
                if let Some(f) = flipped.as_ref().filter(|f| f.replayed) {
                    self.flipped_before = f.screen.clone();
                    self.flipped_before.retain(crate::hangul::is_composed);
                }
                self.midword_flipped = flipped;
                self.start_lang = Some(lang);
                self.locked = true;
                self.screen = screen;
                self.show_replayed_marks();
                self.last = Some(last);
                None
            }
            Pending::Retro => {
                self.end_word();
                None
            }
            Pending::LateUndo {
                keys,
                lang,
                screen,
                redo,
            } => {
                self.reverted_in = Some(lang);
                self.start_lang = Some(lang);
                self.screen = screen;
                self.dirty = true;
                self.settle_token();
                self.undone = redo;
                Some(keys)
            }
            Pending::Undo { keys, lang, redo } => {
                self.reverted_in = Some(lang);
                self.settle_token();
                if self.keys.is_empty() {
                    self.end_word();
                } else {
                    self.dirty = true;
                    self.screen.clear();
                }
                self.undone = redo;
                Some(keys)
            }
            Pending::Redo {
                keys,
                late,
                unlearn,
            } => {
                if !late {
                    self.end_word();
                }
                self.undone = None;
                self.unlearned = unlearn.then_some(keys);
                None
            }
            Pending::Missed { redo, lang } => {
                self.missed.clear();
                self.held = None;
                // A word in no dictionary typed in the wrong mode is no name
                // to learn.
                self.kept = None;
                self.prev_lang = Some(lang);
                self.undone = Some(redo);
                None
            }
        }
    }
}

/// Chars left on screen after typing `text` in `lang` and then `key`. A romaji
/// input method keeps text in its preedit until Enter commits it.
fn shown_after(text: &str, lang: Lang, key: char) -> String {
    match lang {
        Lang::Kana if key == '\n' => text.to_string(),
        Lang::Kana => String::new(),
        _ => format!("{text}{key}"),
    }
}

fn is_excluded(keys: &str, typed: Lang, settings: &Settings, learned: &Learned) -> bool {
    if learned.count(keys) >= settings.learn_after_reverts
        && !detector(settings).meant_elsewhere(keys, typed)
    {
        return true;
    }
    if settings.never_convert.is_empty() {
        return false;
    }
    let l = settings.layouts;
    settings.never_convert.contains(&l.latin.text(keys))
        || settings
            .never_convert
            .contains(&l.korean.compose(keys).text)
        || romaji::reading(&l.romaji(keys))
            .complete()
            .is_some_and(|kana| settings.never_convert.contains(&kana))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hangul;

    pub(super) struct Field {
        pub(super) session: Session,
        pub(super) settings: Settings,
        pub(super) learned: Learned,
        pub(super) text: String,
        pub(super) lang: Lang,
    }

    impl Field {
        pub(super) fn new(lang: Lang) -> Self {
            Field {
                session: Session::new(),
                settings: Settings::default(),
                learned: Learned::default(),
                text: String::new(),
                lang,
            }
        }

        pub(super) fn apply(&mut self, action: Action) {
            self.lang = action.lang;
            let delete = action.delete.unwrap_or(self.session.on_screen());
            for _ in 0..delete {
                self.text.pop();
            }
            self.text.push_str(&action.prefix);
            match action.kind {
                ActionKind::Commit => self.text.push_str(&action.text),
                ActionKind::Replay => self.text.push_str(&hangul::compose(&action.text).text),
                ActionKind::None => {}
            }
            if let Some(keys) = self.session.applied() {
                self.learned.record(&keys);
            }
        }

        // Simulates a Latin field. Hangul output is committed whole at
        // boundaries. ⌫ is BackSpace.
        pub(super) fn type_latin(&mut self, input: &str) {
            for ch in input.chars() {
                if ch == '⌫' {
                    self.text.pop();
                    self.session
                        .backspace(self.lang, true, &self.settings.layouts);
                    continue;
                }
                let action = self
                    .session
                    .key(ch, self.lang, &self.settings, &self.learned);
                let pass = action.pass_key;
                if action.kind != ActionKind::None {
                    self.apply(action);
                }
                if pass {
                    self.text.push(ch);
                }
            }
        }
    }

    #[test]
    fn english_that_reads_as_romaji_switches_before_the_words_end() {
        // 믐ㅋ can't become Korean, and amazing is far more common than 甘酒.
        let a = actions("amazing ", Lang::Hangul);
        assert_eq!(a[0].0, ActionKind::Commit);
        assert_eq!(a[0].1, "amaz");
        assert_eq!(actions("about ", Lang::Hangul)[0].1, "abo");
    }

    #[test]
    fn an_early_english_guess_goes_on_to_japanese() {
        // abo starts about; abok starts no English word but アボカド.
        let a = actions("abokado ", Lang::Hangul);
        assert_eq!(a[0].1, "abo");
        assert_eq!(a.len(), 2);
        assert_eq!((a[1].0, a[1].1.as_str()), (ActionKind::Replay, "abokado"));
        // mos starts most; the word's end takes the guess back.
        let a = actions("moshi ", Lang::Hangul);
        assert_eq!(
            a.last().map(|a| (a.0, a.1.as_str())),
            Some((ActionKind::Replay, "moshi"))
        );
        // The long vowel mark is no English letter.
        let a = actions("ha-su ", Lang::Hangul);
        assert_eq!(a.len(), 1);
        assert_eq!((a[0].0, a[0].1.as_str()), (ActionKind::Replay, "ha-su"));
    }

    #[test]
    fn learned_data_unused_for_long_is_forgotten() {
        // Files from before days were kept start counting when read.
        let mut learned = Learned::parse("old\t1\nkept\t3\n");
        learned.set_today(100);
        assert_eq!(learned.forget_unused(30, 90, 3), 0);
        assert_eq!(learned.serialize(), "kept\t3\t100\nold\t1\t100\n");
        // Still being learned goes after 30 days, learned after 90.
        let mut learned = Learned::parse(&learned.serialize());
        learned.set_today(140);
        assert_eq!(learned.forget_unused(30, 90, 3), 1);
        assert_eq!(learned.count("old"), 0);
        // A use on the way keeps it.
        assert!(learned.touch("kept"));
        assert!(!learned.touch("kept"));
        learned.set_today(220);
        assert_eq!(learned.forget_unused(30, 90, 3), 0);
        learned.set_today(231);
        assert_eq!(learned.forget_unused(30, 90, 3), 1);
        // 0 keeps everything.
        let mut learned = Learned::parse("old\t1\t5\n");
        learned.set_today(9000);
        assert_eq!(learned.forget_unused(0, 0, 3), 0);

        let mut typed =
            TypedWords::parse("kubectl\ten\t2\t10\nonce\ten\t1\t10\ncmd\ten\t1\tchosen\t10\n");
        typed.add("mine", Lang::Latin);
        typed.set_today(50);
        assert_eq!(typed.forget_unused(30, 0, 2), 1);
        assert_eq!(typed.count("once"), 0);
        assert!(typed.is_chosen("cmd"));
        assert!(typed.touch("kubectl", Lang::Latin));
        assert!(typed.serialize().contains("kubectl\ten\t2\t50\n"));
        assert!(typed.serialize().contains("cmd\ten\t1\tchosen\t10\n"));
        typed.set_today(500);
        // Words added by hand stay whatever the days say.
        assert_eq!(typed.forget_unused(30, 60, 2), 2);
        assert_eq!(typed.count("mine"), TypedWords::ADDED);
    }

    #[test]
    fn a_word_reports_the_learned_data_it_used() {
        let mut f = Field::new(Lang::Hangul);
        f.learned = Learned::parse("gksrmf\t3\n");
        f.type_latin("gksrmf ");
        assert_eq!(f.session.take_used(), Some(Used::Revert("gksrmf".into())));
        let mut f = Field::new(Lang::Latin);
        f.settings.user_words.insert("kubectl".into(), Lang::Latin);
        f.type_latin("kubectl ");
        assert_eq!(
            f.session.take_used(),
            Some(Used::Word("kubectl".into(), Lang::Latin))
        );
        f.type_latin("hello ");
        assert_eq!(f.session.take_used(), None);
    }

    /// Types `input` from `lang` with all languages on and returns the
    /// actions taken.
    fn actions(input: &str, lang: Lang) -> Vec<(ActionKind, String, Option<usize>)> {
        let settings = Settings {
            langs: Langs::of(&Lang::ALL),
            ..Settings::default()
        };
        let learned = Learned::default();
        let mut s = Session::new();
        let mut mode = lang;
        let mut out = Vec::new();
        for ch in input.chars() {
            let a = s.key(ch, mode, &settings, &learned);
            if a.kind != ActionKind::None {
                mode = a.lang;
                out.push((a.kind, a.text.clone(), a.delete));
                s.applied();
            }
        }
        out
    }

    #[test]
    fn a_clear_word_fixes_ambiguous_words_before_it() {
        assert_eq!(
            actions("rm so ehs ", Lang::Latin),
            [(ActionKind::Commit, "그 내 돈".into(), Some(9))]
        );
        assert_eq!(
            actions("rm dork ehs ", Lang::Latin),
            // Rare English, dork decides 그 itself, and 돈 is typed in Hangul.
            [(ActionKind::Commit, "그 애가".into(), Some(7))]
        );
        assert_eq!(
            actions("so do go to the end ", Lang::Hangul),
            [(ActionKind::Commit, "so do go to the".into(), Some(8))]
        );
        // A capital I is a letter, and decides at once.
        assert_eq!(
            actions("so I did go to the end ", Lang::Hangul),
            [(ActionKind::Commit, "so I".into(), Some(2))]
        );
        // Typed in their own mode, they stay.
        assert!(actions("so I did go to the end ", Lang::Latin).is_empty());
        assert!(actions("rm so ehs dufdj ", Lang::Hangul).is_empty());
    }

    #[test]
    fn a_pause_ends_the_word_like_space() {
        let settings = Settings::default();
        let learned = Learned::default();
        let mut s = Session::new();
        for ch in "rk".chars() {
            s.key(ch, Lang::Latin, &settings, &learned);
        }
        let a = s.pause(Lang::Latin, &settings, &learned).expect("converts");
        assert_eq!(
            (a.kind, a.lang, a.text.as_str()),
            (ActionKind::Replay, Lang::Hangul, "rk")
        );
        s.applied();
        assert_eq!(s.keys(), "rk");
        // The word goes on in the new mode, and undo still restores it.
        assert!(s.pause(Lang::Hangul, &settings, &learned).is_none());
        assert_eq!(s.undo(&settings).map(|u| u.lang), Some(Lang::Latin));
        // A word typed in its own mode stays.
        let mut s = Session::new();
        for ch in "hello".chars() {
            s.key(ch, Lang::Latin, &settings, &learned);
        }
        assert!(s.pause(Lang::Latin, &settings, &learned).is_none());
    }

    #[test]
    fn typing_inside_a_word_leaves_it_alone() {
        // 어 typed between 단 and 만 from Latin mode switches to Hangul at once.
        let settings = Settings::default();
        let learned = Learned::default();
        let mut s = Session::new();
        s.seed_context("단", "만");
        let a = s.key('d', Lang::Latin, &settings, &learned);
        assert_eq!(
            (a.kind, a.lang, a.text.as_str()),
            (ActionKind::Replay, Lang::Hangul, "d")
        );
        s.applied();
        // Next to English letters, Hangul mode switches to Latin.
        let mut s = Session::new();
        s.seed_context("git", "");
        let a = s.key('h', Lang::Hangul, &settings, &learned);
        assert_eq!((a.kind, a.lang), (ActionKind::Commit, Lang::Latin));
        // Between words, nothing changes.
        let mut s = Session::new();
        s.seed_context("단 ", "만");
        assert_eq!(
            s.key('d', Lang::Latin, &settings, &learned).kind,
            ActionKind::None
        );
    }

    #[test]
    fn edits_inside_text_read_the_text_around() {
        let settings = Settings {
            langs: Langs::of(&Lang::ALL),
            ..Settings::default()
        };
        let learned = Learned::default();
        let typed = |before: &str, after: &str, keys: &str, lang: Lang| {
            let mut s = Session::new();
            s.seed_context(before, after);
            for ch in keys.chars() {
                let a = s.key(ch, lang, &settings, &learned);
                assert_eq!(a.kind, ActionKind::None, "{before}|{keys}|{after}");
                if lang == Lang::Hangul {
                    let text = settings.layouts.korean.compose(s.keys()).text;
                    let done: String = text.chars().take(text.chars().count() - 1).collect();
                    s.set_on_screen(done.chars().count());
                }
            }
            s
        };
        let pause = |before: &str, after: &str, keys: &str, lang: Lang| {
            let mut s = typed(before, after, keys, lang);
            let a = s.pause(lang, &settings, &learned);
            a.map(|a| (a.kind, a.lang, a.text, a.pass_key))
        };
        // A pause before text that follows a space is the word's end, with
        // everything a space would see: the particle stays Korean.
        assert_eq!(
            pause("요즘 ", " 많이 한다", "SNSfmf", Lang::Hangul),
            Some((ActionKind::Commit, Lang::Hangul, "SNS를".into(), false))
        );
        // Keys that still start a word of their own mode wait (경ㅎ for 경향).
        assert_eq!(pause("그런 ", " 있다", "rudg", Lang::Hangul), None);
        // The start of a word typed in front of its end follows the end.
        assert_eq!(
            pause("", "회적 문제", "tk", Lang::Latin).map(|a| (a.0, a.1)),
            Some((ActionKind::Replay, Lang::Hangul))
        );
        assert_eq!(
            pause("今日", "東京", "kara", Lang::Latin).map(|a| (a.0, a.1)),
            Some((ActionKind::Replay, Lang::Kana))
        );
        // The end of an English word typed after its start stays English.
        let mut s = typed("T", " end", "he", Lang::Latin);
        assert_eq!(
            s.key(' ', Lang::Latin, &settings, &learned).kind,
            ActionKind::None
        );
        let mut s = typed("T", " end", "he", Lang::Kana);
        let a = s.key(' ', Lang::Kana, &settings, &learned);
        assert_eq!(
            (a.kind, a.lang, a.text.as_str()),
            (ActionKind::Commit, Lang::Latin, "he")
        );
        // A capital typed in Hangul mode in front of English letters is
        // a letter at once (Z|en 브라우저).
        let mut s = Session::new();
        s.seed_context("있음.\n", "en 브라우저");
        let a = s.key('Z', Lang::Hangul, &settings, &learned);
        assert_eq!(
            (a.kind, a.lang, a.text.as_str()),
            (ActionKind::Commit, Lang::Latin, "Z")
        );
        // A small letter there waits for the pause or a movement key.
        let mut s = typed("있음.\n", "en 브라우저", "z", Lang::Hangul);
        assert_eq!(
            s.leave(Lang::Hangul, &settings, &learned)
                .map(|a| (a.kind, a.lang)),
            Some((ActionKind::Commit, Lang::Latin))
        );
        // A movement key ends the word for sure, a pause at a line's end
        // does not.
        let mut s = typed("I want ", "", "to", Lang::Hangul);
        assert_eq!(
            s.pause(Lang::Hangul, &settings, &learned).map(|a| a.lang),
            None
        );
        assert_eq!(
            s.leave(Lang::Hangul, &settings, &learned).map(|a| a.lang),
            Some(Lang::Latin)
        );
    }

    #[test]
    fn an_inserted_word_follows_the_text_after_it() {
        let settings = Settings::default();
        let learned = Learned::default();
        let before = "내 개인 Desktop 에서 Rust ";
        let typed = |after: &str, end: char| {
            let mut s = Session::new();
            s.seed_context(before, after);
            for ch in "alc".chars() {
                s.key(ch, Lang::Latin, &settings, &learned);
            }
            let a = if end == ' ' {
                s.key(' ', Lang::Latin, &settings, &learned)
            } else {
                s.pause(Lang::Latin, &settings, &learned)
                    .unwrap_or_else(Action::none)
            };
            (a.kind, a.lang)
        };
        // Borrowed English after the cursor waits for the Korean word.
        let korean = "Unreal Engine 서버를 열고 있는데";
        assert_eq!(typed(korean, ' '), (ActionKind::Commit, Lang::Hangul));
        assert_eq!(typed(korean, '|'), (ActionKind::Replay, Lang::Hangul));
        assert_eq!(typed("Unreal Engine server is up", ' ').0, ActionKind::None);
        assert_eq!(typed("Unreal Engine", ' ').0, ActionKind::None);
        assert_eq!(typed("\n서버를", ' ').0, ActionKind::None);
    }

    #[test]
    fn particle_typed_after_english_on_screen() {
        let settings = Settings::default();
        let learned = Learned::default();
        // From Latin mode, the particle goes to Hangul once it is complete.
        let mut s = Session::new();
        s.seed_context("Magisk", " 항상");
        assert_eq!(
            s.key('s', Lang::Latin, &settings, &learned).kind,
            ActionKind::None
        );
        assert_eq!(
            s.key('m', Lang::Latin, &settings, &learned).kind,
            ActionKind::None
        );
        let a = s.key('s', Lang::Latin, &settings, &learned);
        assert_eq!(
            (a.kind, a.lang, a.text.as_str(), a.expect.as_str()),
            (ActionKind::Replay, Lang::Hangul, "sms", "sm")
        );
        // Letters that finish an English word stay (ta|sk).
        let mut s = Session::new();
        s.seed_context("ta", "");
        for ch in "sk".chars() {
            assert_eq!(
                s.key(ch, Lang::Latin, &settings, &learned).kind,
                ActionKind::None
            );
        }
        // From Hangul mode, ㄴ may become 는, so it stays Korean.
        let mut s = Session::new();
        s.seed_context("Magisk", "");
        for ch in "sms".chars() {
            assert_eq!(
                s.key(ch, Lang::Hangul, &settings, &learned).kind,
                ActionKind::None
            );
        }
        // Keys that can't be a particle go to English after all.
        let mut s = Session::new();
        s.seed_context("Magis", "");
        assert_eq!(
            s.key('s', Lang::Hangul, &settings, &learned).kind,
            ActionKind::None
        );
        let a = s.key('x', Lang::Hangul, &settings, &learned);
        assert_eq!(
            (a.kind, a.lang, a.text.as_str()),
            (ActionKind::Commit, Lang::Latin, "sx")
        );
    }

    #[test]
    fn manual_switch_beats_the_letters_next_to_the_cursor() {
        let settings = Settings::default();
        let learned = Learned::default();
        let mut s = Session::new();
        s.mode_switched(true);
        s.seed_context("git", "");
        assert_eq!(
            s.key('h', Lang::Hangul, &settings, &learned).kind,
            ActionKind::None
        );
    }

    #[test]
    fn a_word_after_a_switch_key_stays() {
        let settings = Settings::default();
        let learned = Learned::default();
        // A switch by a program (fcitx5-remote) or with the option off
        // leaves the word to the detector.
        let off = Settings {
            lock_after_switch: false,
            ..Settings::default()
        };
        for (by_key, settings) in [(false, &settings), (true, &off)] {
            let mut s = Session::new();
            s.mode_switched(by_key);
            let converted = "wlsWk "
                .chars()
                .any(|ch| s.key(ch, Lang::Latin, settings, &learned).kind != ActionKind::None);
            assert!(converted, "by_key {by_key}");
        }
        let mut s = Session::new();
        s.mode_switched(true);
        for ch in "dkssud ".chars() {
            let a = s.key(ch, Lang::Latin, &settings, &learned);
            assert_eq!(a.kind, ActionKind::None, "{ch}");
        }
        // The next word is checked again.
        let converted = "dkssud "
            .chars()
            .any(|ch| s.key(ch, Lang::Latin, &settings, &learned).kind != ActionKind::None);
        assert!(converted);

        // The first letter is English for sure; a particle after the word
        // still turns Korean (Code를), mid-word or at the space.
        for midword in [true, false] {
            let mut f = Field::new(Lang::Latin);
            f.settings.lock_after_switch = true;
            f.settings.midword = midword;
            f.session.mode_switched(true);
            f.type_latin("Codefmf ");
            assert_eq!(f.text, "Code를 ", "midword {midword}");
        }
    }

    #[test]
    fn letters_before_english_on_screen_are_english() {
        let settings = Settings::default();
        let learned = Learned::default();
        let mut s = Session::new();
        s.seed_context("", "ode 는 전설이다");
        let a = s.key('c', Lang::Hangul, &settings, &learned);
        assert_eq!(
            (a.kind, a.lang, a.text.as_str()),
            (ActionKind::Commit, Lang::Latin, "c")
        );
        // Inside an English word, even keys that could start a particle.
        for (before, key, after) in [("c", 'o', "de"), ("co", 'd', "e"), ("te", 's', "t")] {
            let mut s = Session::new();
            s.seed_context(before, after);
            let a = s.key(key, Lang::Hangul, &settings, &learned);
            assert_eq!(
                (a.kind, a.lang, a.text),
                (ActionKind::Commit, Lang::Latin, key.to_string()),
                "{before}|{key}|{after}"
            );
        }
        // At the end of one, a particle may follow.
        let mut s = Session::new();
        s.seed_context("Magisk", "");
        let a = s.key('s', Lang::Hangul, &settings, &learned);
        assert_eq!(a.kind, ActionKind::None);
        // One that never came was a letter.
        let mut s = Session::new();
        s.seed_context("cod", "");
        s.key('e', Lang::Hangul, &settings, &learned);
        s.committed("ㄷ");
        let a = s.key(' ', Lang::Hangul, &settings, &learned);
        assert_eq!(
            (a.lang, a.text.as_str(), a.expect.as_str()),
            (Lang::Latin, "e", "ㄷ")
        );
        // A Korean word typed before English stays.
        let mut s = Session::new();
        s.seed_context("", "me too");
        for ch in "so".chars() {
            let a = s.key(ch, Lang::Hangul, &settings, &learned);
            assert_eq!(a.kind, ActionKind::None, "{ch}");
        }
        let mut s = Session::new();
        s.seed_context("그리고 ", "GitHub 는");
        for ch in "so".chars() {
            let a = s.key(ch, Lang::Hangul, &settings, &learned);
            assert_eq!(a.kind, ActionKind::None, "{ch}");
        }
    }

    #[test]
    fn backspace_drops_deleted_keys_from_the_token() {
        let settings = Settings::default();
        let learned = Learned::default();
        let mut s = Session::new();
        for ch in "abc".chars() {
            s.key(ch, Lang::Latin, &settings, &learned);
        }
        for _ in 0..3 {
            s.backspace(Lang::Latin, true, &settings.layouts);
        }
        s.key('x', Lang::Latin, &settings, &learned);
        assert_eq!(s.token, "x");
    }

    #[test]
    fn corrected_typo_after_a_midword_switch_is_judged_again() {
        let mut f = Field::new(Lang::Hangul);
        f.session.midword_from = Some(Lang::Hangul);
        f.session.locked = true;
        f.session.start_lang = Some(Lang::Latin);
        f.session.keys = "rkq".into();
        f.session.backspace(Lang::Latin, true, &f.settings.layouts);
        assert!(!f.session.locked);
        assert_eq!(f.session.keys, "rk");
    }

    #[test]
    fn converts_at_word_boundary() {
        let mut f = Field::new(Lang::Latin);
        f.settings.midword = false;
        f.type_latin("dkssud ");
        assert_eq!(f.text, "안녕 ");
        assert_eq!(f.lang, Lang::Hangul);
    }

    #[test]
    fn undo_restores_original_and_learns() {
        let mut f = Field::new(Lang::Latin);
        f.settings.midword = false;
        f.settings.learn_after_reverts = 1;
        f.type_latin("gksrnr ");
        let undo = f.session.undo(&f.settings).expect("undo");
        f.apply(undo);
        assert_eq!(f.text, "gksrnr ");
        assert_eq!(f.lang, Lang::Latin);
        f.type_latin("gksrnr ");
        assert_eq!(f.text, "gksrnr gksrnr ");
    }

    #[test]
    fn the_language_key_again_takes_the_undo_back() {
        let mut f = Field::new(Lang::Latin);
        f.settings.midword = false;
        f.type_latin("dkssud ");
        assert_eq!(f.text, "안녕 ");
        let undo = f.session.undo(&f.settings).expect("undo");
        f.apply(undo);
        assert_eq!(f.text, "dkssud ");
        assert_eq!(f.session.redo_hint(), Some("안녕"));
        let redo = f.session.undo(&f.settings).expect("redo");
        f.apply(redo);
        // The conversion is back, in the mode the key was pressed for.
        assert_eq!((f.text.as_str(), f.lang), ("안녕 ", Lang::Latin));
        assert_eq!(f.session.take_unlearned().as_deref(), Some("dkssud"));
        assert!(f.session.undo(&f.settings).is_none());
        f.type_latin("hello ");
        assert_eq!(f.text, "안녕 hello ");

        // Any key in between ends the chance.
        let mut f = Field::new(Lang::Latin);
        f.settings.midword = false;
        f.type_latin("dkssud ");
        let undo = f.session.undo(&f.settings).expect("undo");
        f.apply(undo);
        f.type_latin("a");
        assert!(f.session.undo(&f.settings).is_none());
    }

    #[test]
    fn protects_code() {
        let mut f = Field::new(Lang::Latin);
        f.type_latin("build.sh v2 ");
        assert_eq!(f.text, "build.sh v2 ");
    }

    #[test]
    fn expands_snippets() {
        let mut f = Field::new(Lang::Latin);
        f.settings
            .snippets
            .entry(';')
            .or_default()
            .text
            .insert("sig".into(), "Best regards".into());
        f.type_latin(";sig ");
        assert_eq!(f.text, "Best regards ");
    }

    #[test]
    fn each_opener_has_its_own_snippets() {
        let mut f = Field::new(Lang::Latin);
        let semicolon = f.settings.snippets.entry(';').or_default();
        semicolon.text.insert("sig".into(), "Best regards".into());
        let bang = f.settings.snippets.entry('!').or_default();
        bang.text.insert("now".into(), "at once".into());
        f.type_latin(";sig !now ");
        assert_eq!(f.text, "Best regards at once ");
        f.text.clear();
        f.type_latin("!sig ;now ");
        assert_eq!(f.text, "!sig ;now ");

        // An undo brings back the opener that was typed.
        let mut f = Field::new(Lang::Latin);
        let bang = f.settings.snippets.entry('!').or_default();
        bang.text.insert("now".into(), "at once".into());
        f.settings.snippets.entry(';').or_default();
        f.type_latin("!now ");
        let undo = f.session.undo(&f.settings).expect("undo");
        assert_eq!(undo.text, "!now ");
    }

    #[test]
    fn an_opener_right_after_a_word_opens_a_snippet() {
        let mut settings = Settings::default();
        let bang = settings.snippets.entry('!').or_default();
        bang.text.insert("email".into(), "me@example.com".into());
        for (lang, word, ok) in [
            (Lang::Latin, "prism", "ok"),
            (Lang::Hangul, "rkwk", "dkssud"),
        ] {
            let live = |keys: &str| typed_live(keys, lang, &settings).0;
            let plain = |keys: &str| typed_live(keys, lang, &Settings::default()).0;
            assert_eq!(
                live(&format!("{word}!email ")),
                format!("{}me@example.com ", live(word)),
                "{lang:?}"
            );
            // A word that is no name stays as typed.
            let other = format!("{word}!{ok} {word}! ");
            assert_eq!(live(&other), plain(&other), "{lang:?}");
        }
    }

    #[test]
    fn each_opener_has_its_own_commands() {
        let learned = Learned::default();
        let mut settings = Settings::default();
        for (opener, command) in [(';', "uptime"), ('!', "date")] {
            settings
                .snippets
                .entry(opener)
                .or_default()
                .commands
                .insert(
                    "up".into(),
                    snippet::Command {
                        command: command.into(),
                        ..Default::default()
                    },
                );
        }
        for (keys, command) in [(";up ", "uptime"), ("!up ", "date")] {
            let mut s = Session::new();
            for ch in keys.chars() {
                s.key(ch, Lang::Latin, &settings, &learned);
            }
            assert_eq!(s.take_run().expect("a command").script, command);
        }
    }

    /// Types keys one by one as the addon would, with the Hangul engine's
    /// last syllable in its preedit. Returns the text on screen, the actions
    /// taken, and the session.
    fn typed_live(keys: &str, lang: Lang, settings: &Settings) -> (String, Vec<Action>, Session) {
        let learned = Learned::default();
        let mut s = Session::new();
        let (mut text, mut composing) = (String::new(), String::new());
        let mut actions = Vec::new();
        let korean = settings.layouts.korean;
        for key in keys.chars() {
            let a = s.key(key, lang, settings, &learned);
            let pass = a.pass_key;
            if a.kind != ActionKind::None {
                assert_eq!(a.lang, lang, "{keys}");
                composing.clear();
                let delete = a.delete.unwrap_or(s.on_screen());
                assert_eq!(delete, a.expect.chars().count(), "{keys}");
                text.truncate(text.len() - a.expect.len());
                text.push_str(&a.text);
                s.applied();
                actions.push(a);
            }
            if !pass {
                continue;
            }
            if lang == Lang::Hangul && korean.is_jamo_key(key) {
                composing.push(key);
                let shown = korean.compose(&composing).text;
                let done: String = shown.chars().take(shown.chars().count() - 1).collect();
                if !done.is_empty() {
                    s.committed(&done);
                    text.push_str(&done);
                    composing = korean
                        .decompose(&shown.chars().next_back().unwrap().to_string())
                        .to_string();
                }
            } else {
                let flushed = korean.compose(&std::mem::take(&mut composing)).text;
                s.committed(&flushed);
                text.push_str(&flushed);
                text.push(typed(key, lang, &settings.layouts));
            }
        }
        text.push_str(&korean.compose(&composing).text);
        (text, actions, s)
    }

    /// Settings with `!bk` and `!이메일` at once, and names that wait.
    fn at_once_settings(korean: crate::layout::KoreanLayout) -> Settings {
        let mut settings = Settings::default();
        settings.layouts.korean = korean;
        let bang = settings.snippets.entry('!').or_default();
        for (name, text) in [
            ("bk", "backend"),
            ("bkk", "never"),
            ("b", "waits"),
            ("r2", "digits"),
            ("이메일", "me@example.com"),
        ] {
            bang.text.insert(name.into(), text.into());
        }
        for name in ["bk", "r2", "이메일", "up", "ai"] {
            bang.instant.insert(name.into());
        }
        bang.commands.insert(
            "up".into(),
            snippet::Command {
                command: "uptime".into(),
                ..Default::default()
            },
        );
        bang.commands.insert(
            "ai".into(),
            snippet::Command {
                preset: "Instruction".into(),
                ..Default::default()
            },
        );
        settings
    }

    #[test]
    fn names_at_once_expand_at_their_last_key() {
        use crate::layout::KoreanLayout;
        for korean in [KoreanLayout::Dubeolsik, KoreanLayout::Sebeolsik390] {
            let mut settings = at_once_settings(korean);
            // The ! key types a letter on 세벌식 390, so it opens nothing.
            let bang = settings.snippets.remove(&'!').unwrap();
            settings.snippets.insert('@', bang);
            for lang in [Lang::Latin, Lang::Hangul] {
                let live = |keys: &str| typed_live(&keys.replace('!', "@"), lang, &settings);
                let (text, actions, _) = live("!bk");
                assert_eq!(text, "backend", "{korean:?} {lang:?}");
                assert!(!actions[0].pass_key);
                // Nothing waits: Space is an ordinary one, and the longer
                // name loses to the one that hurries.
                assert_eq!(live("!bk ").0, "backend ");
                assert!(live("!bkk").0.starts_with("backend"));
                assert_eq!(live("!r2").0, "digits", "{korean:?} {lang:?}");
                // A name that starts it still waits for Space.
                assert!(live("!b").1.is_empty());
                assert_eq!(live("!b ").0, "waits ");
                let email = format!("!{}", korean.decompose("이메일"));
                if email[1..].chars().all(|c| c.is_ascii_alphabetic()) {
                    assert_eq!(live(&email).0, "me@example.com");
                }
                // Text before the opener stays.
                assert_eq!(live("a !bk").0, format!("{}backend", live("a ").0));
            }
        }
    }

    #[test]
    fn names_at_once_start_commands_and_automations() {
        for lang in [Lang::Latin, Lang::Hangul] {
            let mut settings = at_once_settings(Settings::default().layouts.korean);
            let (text, actions, mut s) = typed_live("!up", lang, &settings);
            assert_eq!((text.as_str(), actions.len()), ("", 1));
            assert_eq!(s.take_run().expect("a command").script, "uptime");
            let (text, _, mut s) = typed_live("!ai", lang, &settings);
            assert_eq!(text, "");
            let run = s.take_run().expect("an automation");
            assert_eq!(run.preset.as_deref(), Some("Instruction"));
            // A blocked command stays as typed and says why.
            settings.commands_blocked = Some("blocked".into());
            let (_, actions, mut s) = typed_live("!up", lang, &settings);
            assert!(actions.is_empty() && s.take_run().is_none());
            assert_eq!(s.take_notice().as_deref(), Some("blocked"));
        }
    }

    #[test]
    fn an_undo_brings_back_a_name_that_expanded_at_once() {
        let settings = at_once_settings(Settings::default().layouts.korean);
        for (lang, name) in [(Lang::Latin, "!bk"), (Lang::Hangul, "!ㅠㅏ")] {
            let (_, _, mut s) = typed_live("!bk", lang, &settings);
            let undo = s.undo(&settings).expect("undo");
            assert_eq!(
                (undo.text.as_str(), undo.lang, undo.expect.as_str()),
                (name, lang, "backend")
            );
            s.applied();
            // The key again brings the text back.
            let mut again = s.clone();
            let redo = again.undo(&settings).expect("redo");
            assert_eq!(
                (redo.text.as_str(), redo.expect.as_str()),
                ("backend", name)
            );
            // Letters typed after an undo go on from the name (!bkrk).
            for key in "rk ".chars() {
                let a = s.key(key, lang, &settings, &Learned::default());
                assert_eq!(a.kind, ActionKind::None, "{lang:?} {key}");
            }
        }
    }

    #[test]
    fn a_word_after_a_name_at_once_is_judged_alone() {
        let mut settings = at_once_settings(Settings::default().layouts.korean);
        settings.midword = false;
        // Typed in its own mode it stays; in the wrong one it converts, and
        // only the word is replaced.
        assert_eq!(
            typed_live("!bktjqj ", Lang::Hangul, &settings).0,
            "backend서버 "
        );
        let mut f = Field::new(Lang::Latin);
        f.settings = settings;
        f.type_latin("!bk dkssud ");
        assert_eq!(f.text, "backend 안녕 ");
    }

    #[test]
    fn without_names_at_once_every_name_waits() {
        let mut settings = at_once_settings(Settings::default().layouts.korean);
        settings.snippets.get_mut(&'!').unwrap().instant.clear();
        for lang in [Lang::Latin, Lang::Hangul] {
            assert!(typed_live("!bk", lang, &settings).1.is_empty());
            assert_eq!(typed_live("!bk ", lang, &settings).0, "backend ");
            assert_eq!(typed_live("!bkk ", lang, &settings).0, "never ");
        }
        // Names the session can't type in one word never fire.
        let bang = settings.snippets.entry('!').or_default();
        bang.text.insert("due {n}".into(), "due".into());
        bang.instant
            .extend(["due {n}", "", "gone"].map(String::from));
        assert!(typed_live("!due", Lang::Latin, &settings).1.is_empty());
        assert!(typed_live("!gone", Lang::Latin, &settings).1.is_empty());
    }

    #[test]
    fn a_command_leaves_no_words_waiting_before_it() {
        // What the command types lands between rm and the next word, so rm
        // must not turn with it.
        for (keys, at_once) in [("rm !up tkfka ", false), ("rm !uptkfka ", true)] {
            let mut settings = at_once_settings(Settings::default().layouts.korean);
            if !at_once {
                settings.snippets.get_mut(&'!').unwrap().instant.clear();
            }
            let mut s = Session::new();
            let mut lang = Lang::Latin;
            for key in keys.chars() {
                let a = s.key(key, lang, &settings, &Learned::default());
                assert!(!a.expect.contains("rm"), "{keys}: {a:?}");
                if a.kind != ActionKind::None {
                    lang = a.lang;
                    s.applied();
                }
            }
        }
    }

    #[test]
    fn a_sentence_sees_only_the_names_of_its_opener() {
        let mut f = Field::new(Lang::Latin);
        let semicolon = f.settings.snippets.entry(';').or_default();
        semicolon
            .text
            .insert("greet {name}".into(), "Hello, {name}!".into());
        let bang = f.settings.snippets.entry('!').or_default();
        bang.text.insert("greet {name} now".into(), "Hey!".into());
        bang.text.insert("bye {name}".into(), "Bye, {name}!".into());
        // The longer name under `!` doesn't keep `;greet` waiting.
        f.type_latin(";greet Ann ");
        assert_eq!(f.text, "Hello, Ann! ");
        f.text.clear();
        f.type_latin("!greet Ann now ");
        assert_eq!(f.text, "Hey! ");
        f.text.clear();
        f.type_latin("!greet Ann\n");
        assert_eq!(f.text, "!greet Ann\n");
        f.text.clear();
        f.type_latin(";bye Ann\n");
        assert_eq!(f.text, ";bye Ann\n");
    }

    #[test]
    fn a_character_that_opens_nothing_is_ordinary() {
        let mut f = Field::new(Lang::Latin);
        f.settings.midword = false;
        // Letters, digits, and spaces can't open snippets.
        for opener in ['!', 'd', '1', ' '] {
            let snippets = f.settings.snippets.entry(opener).or_default();
            snippets.text.insert("kssud".into(), "wrong".into());
        }
        f.type_latin(";dkssud ");
        assert_eq!(f.text, ";안녕 ");
        let mut plain = Field::new(Lang::Latin);
        plain.settings.midword = false;
        plain.settings.snippets = f.settings.snippets.clone();
        plain.type_latin("dkssud ");
        assert_eq!(plain.text, "안녕 ");
        let mut digit = Field::new(Lang::Latin);
        digit.settings.midword = false;
        digit.settings.snippets = f.settings.snippets.clone();
        digit.type_latin("1kssud ");
        assert_ne!(digit.text, "wrong ");
    }

    #[test]
    fn a_registered_english_word_takes_a_particle() {
        let learned = Learned::default();
        let mut settings = Settings::default();
        settings.words.insert("cmd".into(), Lang::Latin);
        for (keys, text) in [
            ("cmddp ", "cmd에"),
            ("cmddptj ", "cmd에서"),
            ("cmddmf ", "cmd을"),
        ] {
            for lang in [Lang::Hangul, Lang::Latin] {
                let mut s = Session::new();
                s.seed_context("창을 열고 ", "");
                let mut action = Action::none();
                for ch in keys.chars() {
                    action = s.key(ch, lang, &settings, &learned);
                }
                assert_eq!((action.text.as_str(), action.lang), (text, Lang::Hangul));
            }
        }
        // Without the word, 층에 is Korean.
        let mut s = Session::new();
        let plain = Settings::default();
        for ch in "cmddp ".chars() {
            assert_eq!(
                s.key(ch, Lang::Hangul, &plain, &learned).kind,
                ActionKind::None
            );
        }
    }

    #[test]
    fn a_word_the_text_uses_decides_a_stem_with_a_particle() {
        let learned = Learned::default();
        let settings = Settings::default();
        let typed = |before: &str, lang| {
            let mut s = Session::new();
            s.seed_context(before, "");
            let mut action = Action::none();
            for ch in "cmddp ".chars() {
                let next = s.key(ch, lang, &settings, &learned);
                if next.kind != ActionKind::None || ch != ' ' {
                    action = next;
                }
            }
            action
        };
        for lang in [Lang::Hangul, Lang::Latin] {
            let action = typed("터미널에서 cmd 창을 열고 ", lang);
            assert_eq!((action.text.as_str(), action.lang), ("cmd에", Lang::Hangul));
        }
        // The word alone follows the text too.
        let mut s = Session::new();
        s.seed_context("cmd 창을 열고 ", "");
        let mut action = Action::none();
        for ch in "cmd ".chars() {
            action = s.key(ch, Lang::Hangul, &settings, &learned);
        }
        assert_eq!((action.text.as_str(), action.lang), ("cmd", Lang::Latin));
        let mut s = Session::new();
        s.seed_context("cmd 창을 열고 ", "");
        for ch in "cmd ".chars() {
            assert_eq!(
                s.key(ch, Lang::Latin, &settings, &learned).kind,
                ActionKind::None
            );
        }
        // The Korean word is in the text too, or the English one is not.
        for before in ["cmd 창은 3층 사무실 ", "엘리베이터를 타고 "] {
            assert_eq!(typed(before, Lang::Hangul).kind, ActionKind::None);
            // Latin mode switches to Hangul mid-word and types the keys again.
            let action = typed(before, Lang::Latin);
            assert_eq!(
                (action.kind, action.lang),
                (ActionKind::Replay, Lang::Hangul)
            );
        }
    }

    #[test]
    fn the_text_before_decides_a_word_of_two_languages() {
        let learned = Learned::default();
        let typed = |before: &str, keys: &str, lang, langs: &[Lang]| {
            let settings = Settings {
                langs: Langs::of(langs),
                ..Settings::default()
            };
            let mut s = Session::new();
            s.seed_context(before, "");
            let mut out = None;
            for ch in keys.chars() {
                let action = s.key(ch, lang, &settings, &learned);
                if action.kind != ActionKind::None {
                    out = Some((action.text, action.lang));
                }
            }
            out
        };
        let ko = [Lang::Latin, Lang::Hangul];
        let ja = [Lang::Latin, Lang::Kana];
        // Korean text: dna after 단백질, sns after 블로그, 눈 after 겨울.
        assert_eq!(
            typed("단백질과 유전자의 ", "dna ", Lang::Hangul, &ko),
            Some(("dna".into(), Lang::Latin))
        );
        let social = "블로그와 인스타그램 같은 ";
        assert_eq!(typed(social, "sns ", Lang::Latin, &ko), None);
        let snow = "겨울 아침에 내린 ";
        assert_eq!(typed(snow, "sns ", Lang::Hangul, &ko), None);
        assert_eq!(
            typed(snow, "sns ", Lang::Latin, &ko).map(|a| a.1),
            Some(Lang::Hangul)
        );
        // Japanese text: ai after 人工知能, あい after 映画.
        let tech = "人工知能の技術を活用した";
        assert_eq!(typed(tech, "ai ", Lang::Latin, &ja), None);
        let film = "映画の舞台で主演の俳優が";
        assert_eq!(typed(film, "ai ", Lang::Kana, &ja), None);
        assert_eq!(
            typed(film, "ai ", Lang::Latin, &ja).map(|a| a.1),
            Some(Lang::Kana)
        );
        // English text says nothing: the tables are about Korean and Japanese.
        assert_eq!(typed("so we went ", "to ", Lang::Latin, &ko), None);
    }

    #[test]
    fn common_words_stay_in_their_own_mode() {
        let learned = Learned::default();
        let changed = |before: &str, keys: &str, lang| {
            let settings = Settings {
                langs: Langs::of(&[Lang::Latin, lang]),
                ..Settings::default()
            };
            let mut s = Session::new();
            s.seed_context(before, "");
            keys.chars()
                .any(|ch| s.key(ch, lang, &settings, &learned).kind != ActionKind::None)
        };
        // 눈, 눈이, 눈에, and 문 on pages about sns and ans.
        for before in ["", "sns에 올렸다. 오늘은 ", "블로그 계정에 생일 사진 "] {
            for keys in ["sns ", "snsdl ", "snsdp ", "snssk "] {
                assert!(!changed(before, keys, Lang::Hangul), "{before}{keys}");
            }
        }
        assert!(!changed("ans 파일을 열고 ", "ans ", Lang::Hangul));
        // What follows says no more than what comes before (눈에 사진을).
        assert!(!changed("공식 계정 ", "snsdp tkwlsdmf ", Lang::Hangul));
        // あい in a text about AI.
        assert!(!changed("人工知能の技術を活用した", "ai ", Lang::Kana));
        // A particle's form still shows letters (sns를), and rare words
        // still follow the page (cmd, not 층).
        assert!(changed("", "snsfmf ", Lang::Hangul));
        assert!(changed("cmd 창을 열고 ", "cmd ", Lang::Hangul));
    }

    #[test]
    fn a_word_after_the_prefix_that_is_no_snippet_converts() {
        let learned = Learned::default();
        let mut settings = Settings::default();
        settings
            .snippets
            .entry('!')
            .or_default()
            .text
            .insert("rd4".into(), "four".into());
        let mut s = Session::new();
        // r may start rd4; ra can't, so the word is judged again.
        for ch in "!ra".chars() {
            assert_eq!(
                s.key(ch, Lang::Hangul, &settings, &learned).kind,
                ActionKind::None
            );
        }
        s.committed("ㄱ");
        let a = s.key('n', Lang::Hangul, &settings, &learned);
        assert_eq!(
            (a.lang, a.text.as_str(), a.expect.as_str()),
            (Lang::Latin, "ran", "ㄱ")
        );
    }

    #[test]
    fn snippet_names_can_hold_digits() {
        let learned = Learned::default();
        let mut settings = Settings::default();
        settings
            .snippets
            .entry('!')
            .or_default()
            .text
            .insert("rd4".into(), "four".into());
        for (lang, end) in [
            (Lang::Latin, ' '),
            (Lang::Latin, '\n'),
            (Lang::Hangul, ' '),
            (Lang::Hangul, '\n'),
        ] {
            let mut s = Session::new();
            let mut action = Action::none();
            for ch in ['!', 'r', 'd', '4', end] {
                // fcitx5-hangul commits ㄱ at d, and ㅇ before the digit.
                if lang == Lang::Hangul && matches!(ch, 'd' | '4') {
                    s.committed(if ch == 'd' { "ㄱ" } else { "ㅇ" });
                }
                action = s.key(ch, lang, &settings, &learned);
            }
            assert_eq!(
                (
                    action.kind,
                    action.text.as_str(),
                    action.expect.chars().count()
                ),
                (ActionKind::Commit, "four", 4),
                "{lang:?} {end:?}: {action:?}"
            );
        }
    }

    #[test]
    fn snippets_fill_variables_and_work_without_conversion() {
        let mut f = Field::new(Lang::Latin);
        f.settings.enabled = false;
        f.settings.clock = || crate::snippet::LocalTime::from_unix(1_709_647_629);
        f.settings
            .snippets
            .entry(';')
            .or_default()
            .text
            .insert("today".into(), "{date:yyyy mm dd}".into());
        f.type_latin(";today dkssud ");
        assert_eq!(f.text, "2024 03 05 dkssud ");
    }

    #[test]
    fn snippet_names_can_be_korean() {
        let mut s = Session::new();
        let mut settings = Settings::default();
        settings
            .snippets
            .entry(';')
            .or_default()
            .text
            .insert("서명".into(), "Best regards".into());
        let learned = Learned::default();
        let mut last = None;
        for ch in ";tjaud ".chars() {
            let a = s.key(ch, Lang::Hangul, &settings, &learned);
            if a.kind != ActionKind::None {
                last = Some(a);
                s.applied();
            }
        }
        let a = last.expect("expansion");
        assert_eq!(
            (a.kind, a.text.as_str()),
            (ActionKind::Commit, "Best regards")
        );
        let undo = s.undo(&settings).expect("undo");
        assert_eq!(undo.text, ";서명 ");
    }

    #[test]
    fn korean_snippet_names_expand_in_any_mode() {
        let learned = Learned::default();
        for langs in [Langs::default(), Langs::of(&Lang::ALL)] {
            for (keys, lang) in [("!dlapdlf ", Lang::Latin), ("!dlapdlf ", Lang::Hangul)] {
                let mut s = Session::new();
                let mut settings = Settings {
                    langs,
                    ..Settings::default()
                };
                settings
                    .snippets
                    .entry('!')
                    .or_default()
                    .text
                    .insert("이메일".into(), "me@example.com".into());
                let mut mode = lang;
                let mut last = None;
                for ch in keys.chars() {
                    let a = s.key(ch, mode, &settings, &learned);
                    if a.kind != ActionKind::None {
                        mode = a.lang;
                        last = Some((a.kind, a.text.clone()));
                        s.applied();
                    }
                }
                assert_eq!(
                    last,
                    Some((ActionKind::Commit, "me@example.com".to_string())),
                    "{keys} in {lang:?}"
                );
            }
        }
        // Switching to Korean with 한/영 before Space still expands it.
        let mut s = Session::new();
        let mut settings = Settings::default();
        settings
            .snippets
            .entry('!')
            .or_default()
            .text
            .insert("이메일".into(), "me@example.com".into());
        for ch in "!dlapdlf".chars() {
            s.key(ch, Lang::Latin, &settings, &learned);
        }
        s.mode_switched(true);
        let a = s.key(' ', Lang::Hangul, &settings, &learned);
        assert_eq!(
            (a.kind, a.text.as_str(), a.expect.as_str()),
            (ActionKind::Commit, "me@example.com", "!dlapdlf")
        );
    }

    #[test]
    fn sentence_snippets_fill_placeholders_at_enter() {
        let mut f = Field::new(Lang::Latin);
        f.settings.clock = || crate::snippet::LocalTime::from_unix(1_709_647_629);
        f.settings
            .snippets
            .entry(';')
            .or_default()
            .text
            .insert("today date {format}".into(), "{date:{format}}".into());
        f.type_latin("hi ;today date yyyymmdd\n");
        assert_eq!(f.text, "hi 20240305");
        // No such snippet: left as typed, and Enter goes on.
        f.text.clear();
        f.type_latin(";today time x\n");
        assert_eq!(f.text, ";today time x\n");
    }

    #[test]
    fn sentence_snippets_expand_at_space_once_complete() {
        let mut f = Field::new(Lang::Latin);
        f.settings.clock = || crate::snippet::LocalTime::from_unix(1_709_647_629);
        f.settings
            .snippets
            .entry(';')
            .or_default()
            .text
            .insert("today date {format}".into(), "{date:{format}}".into());
        f.settings
            .snippets
            .entry(';')
            .or_default()
            .text
            .insert("echo {text:text} !".into(), "<{text}>".into());
        f.type_latin(";today date yyyymmdd and ");
        assert_eq!(f.text, "20240305 and ");
        f.text.clear();
        f.type_latin(";echo it is late! ok ");
        assert_eq!(f.text, "<it is late> ok ");
        // A longer name could still follow: Space waits, Enter expands.
        f.settings.snippets.entry(';').or_default().text.insert(
            "today date {format} utc".into(),
            "UTC {date:{format}}".into(),
        );
        f.text.clear();
        f.type_latin(";today date yyyymmdd ");
        assert_eq!(f.text, ";today date yyyymmdd ");
        f.type_latin("utc ");
        assert_eq!(f.text, "UTC 20240305 ");
        f.text.clear();
        f.type_latin(";today date yyyymmdd\n");
        assert_eq!(f.text, "20240305");
    }

    #[test]
    fn sentence_snippets_pause_conversion() {
        let mut f = Field::new(Lang::Latin);
        f.settings
            .snippets
            .entry(';')
            .or_default()
            .text
            .insert("greet {name}".into(), "Hello, {name}!".into());
        f.type_latin(";greet dkssud\n");
        assert_eq!(f.text, "Hello, dkssud!");
    }

    #[test]
    fn sentence_placeholders_need_an_end_word() {
        let mut f = Field::new(Lang::Latin);
        f.settings
            .snippets
            .entry(';')
            .or_default()
            .text
            .insert("echo {text:text} !".into(), "<{text}>".into());
        f.type_latin(";echo it is late!\n");
        assert_eq!(f.text, "<it is late>");
        f.text.clear();
        f.type_latin(";echo it is late\n");
        assert_eq!(f.text, ";echo it is late\n");
    }

    #[test]
    fn sentence_snippets_read_hangul_mode() {
        let learned = Learned::default();
        let mut settings = Settings::default();
        settings
            .snippets
            .entry(';')
            .or_default()
            .text
            .insert("today date {format}".into(), "{date:{format}}".into());
        settings.clock = || crate::snippet::LocalTime::from_unix(1_709_647_629);
        let mut s = Session::new();
        let mut last = Action::none();
        for ch in ";today date yyyymmdd\n".chars() {
            last = s.key(ch, Lang::Hangul, &settings, &learned);
        }
        assert_eq!(last.text, "20240305");
        assert!(!last.pass_key);
        // The last syllable is in the preedit, which the addon drops.
        let shown = settings.layouts.korean.compose("today").text;
        let date = settings.layouts.korean.compose("date").text;
        let format = settings.layouts.korean.compose("yyyymmdd").text;
        let mut on_screen = format!(";{shown} {date} {format}");
        on_screen.pop();
        assert_eq!(last.expect, on_screen);
        assert_eq!(last.delete, Some(on_screen.chars().count()));
    }

    #[test]
    fn sentence_snippets_read_the_field_when_conversion_goes_on() {
        let learned = Learned::default();
        let mut settings = Settings {
            sentence_pauses_conversion: false,
            ..Settings::default()
        };
        settings
            .snippets
            .entry(';')
            .or_default()
            .text
            .insert("greet {name}".into(), "Hello, {name}!".into());
        let mut s = Session::new();
        let mut last = Action::none();
        for ch in ";greet dkssud\n".chars() {
            if s.wants_field_text() {
                // The word converted on screen.
                s.field_text("so ;greet 안녕", "");
            }
            last = s.key(ch, Lang::Latin, &settings, &learned);
        }
        assert_eq!(last.text, "Hello, 안녕!");
        assert_eq!(last.expect, ";greet 안녕");
        // Without the field's text nothing is deleted blindly.
        let mut s = Session::new();
        for ch in ";greet dkssud\n".chars() {
            last = s.key(ch, Lang::Latin, &settings, &learned);
        }
        assert_ne!(last.text, "Hello, dkssud!");
    }

    fn calc_settings() -> Settings {
        let mut settings = Settings::default();
        settings.snippets.entry('!').or_default().commands.insert(
            "calc {sum:text}?".into(),
            snippet::Command {
                command: "qalc -t {sum}".into(),
                timeout: 30,
                ..Default::default()
            },
        );
        settings
    }

    /// Types `keys` after `line`, the field reporting `field` before the
    /// last key, and returns what expanding deletes and the values.
    fn calc(
        line: &str,
        keys: &[&str],
        moves: &[(usize, bool, &str)],
        field: Option<&str>,
    ) -> (String, Option<Vec<String>>) {
        let settings = calc_settings();
        let learned = Learned::default();
        let mut s = Session::new();
        s.seed_context(line, "");
        let mut last = Action::none();
        for (i, part) in keys.iter().enumerate() {
            for &(at, right, after) in moves {
                if at == i {
                    assert!(s.sentence_move(right, after, &settings));
                }
            }
            for ch in part.chars() {
                if ch == '\n'
                    && let Some(f) = field
                {
                    s.field_text(f, "");
                }
                last = s.key(ch, Lang::Latin, &settings, &learned);
            }
        }
        (last.expect, s.take_run().map(|r| r.args))
    }

    #[test]
    fn snippet_sentences_read_the_field() {
        let some = |v: &str| Some(vec![v.to_string()]);
        // A conversion of more words.
        assert_eq!(
            calc("", &["!calc 1 GiB to MB?\n"], &[], None).1,
            Some(vec!["1 GiB to MB".to_string()])
        );
        // Keys alone, without a field.
        assert_eq!(
            calc("x ", &["!calc 10*10?\n"], &[], None),
            ("!calc 10*10?".into(), some("10*10"))
        );
        // Right over a bracket the editor closed keeps the keys true.
        assert_eq!(
            calc("x ", &["!calc sqrt(2", "*pi?\n"], &[(1, true, ")")], None),
            ("!calc sqrt(2)*pi?".into(), some("sqrt(2)*pi"))
        );
        // Text the keys never saw (a completion, a paste) comes from the field.
        assert_eq!(
            calc("x ", &["!calc 2+?\n"], &[], Some("x !calc 2+3?")),
            ("!calc 2+3?".into(), some("2+3"))
        );
        // After a move, only the field can tell.
        assert_eq!(
            calc(
                "x ",
                &["!calc 1+", "2?\n"],
                &[(1, false, "")],
                Some("x !calc 1+2?")
            ),
            ("!calc 1+2?".into(), some("1+2"))
        );
        assert_eq!(
            calc("x ", &["!calc 1+", "2?\n"], &[(1, false, "")], None).1,
            None
        );
        // A report behind the keys leaves them to decide.
        assert_eq!(
            calc("x ", &["!calc 10*10?\n"], &[], Some("x !calc 10*1")),
            ("!calc 10*10?".into(), some("10*10"))
        );
        // A line that no longer starts as it did is not the snippet.
        assert_eq!(
            calc(
                "x ",
                &["!calc 1+", "2?\n"],
                &[(1, false, "")],
                Some("y !calc 1+2?")
            )
            .1,
            None
        );
    }

    #[test]
    fn command_snippets_hand_over_a_command() {
        let learned = Learned::default();
        let mut settings = Settings::default();
        settings.snippets.entry(';').or_default().commands.insert(
            "say {x}".into(),
            snippet::Command {
                command: "echo {x}".into(),
                ..Default::default()
            },
        );
        settings.snippets.entry(';').or_default().commands.insert(
            "up".into(),
            snippet::Command {
                command: "uptime".into(),
                shell: snippet::Shell::default(),
                printed: snippet::Printed::Dropped,
                root: true,
                timeout: 30,
                preset: String::new(),
            },
        );
        let mut s = Session::new();
        let mut last = Action::none();
        for ch in ";say hi\n".chars() {
            last = s.key(ch, Lang::Latin, &settings, &learned);
        }
        assert_eq!((last.kind, last.text.as_str()), (ActionKind::Commit, ""));
        assert_eq!(last.expect, ";say hi");
        let run = s.take_run().expect("a command");
        assert_eq!(
            (run.script.as_str(), run.args.as_slice()),
            ("echo \"${1}\"", &["hi".to_string()][..])
        );
        // A one-word name works as `;name` too.
        for ch in ";up ".chars() {
            last = s.key(ch, Lang::Latin, &settings, &learned);
        }
        assert_eq!(
            (last.kind, last.expect.as_str(), last.pass_key),
            (ActionKind::Commit, ";up", false)
        );
        let run = s.take_run().expect("a command");
        assert!(run.root && run.printed == snippet::Printed::Dropped);
        // A value that starts with - is refused, and the snippet stays.
        for ch in ";say -rf
"
        .chars()
        {
            last = s.key(ch, Lang::Latin, &settings, &learned);
        }
        assert_eq!(last.kind, ActionKind::None);
        assert!(s.take_run().is_none());
        assert!(
            s.take_notice()
                .is_some_and(|n| n.contains("can't start with -"))
        );
        // Commands don't run from a config others could have written.
        settings.commands_blocked = Some("blocked".into());
        for ch in ";up ".chars() {
            s.key(ch, Lang::Latin, &settings, &learned);
        }
        assert!(s.take_run().is_none());
        assert_eq!(s.take_notice().as_deref(), Some("blocked"));
        // A snippet that runs a preset hands it over with the typed values;
        // a preset is no shell command, so blocked commands don't stop it.
        settings.snippets.entry(';').or_default().commands.insert(
            "ai {instruction:text} !".into(),
            snippet::Command {
                preset: "Instruction".into(),
                ..Default::default()
            },
        );
        for ch in ";ai make it short!\n".chars() {
            last = s.key(ch, Lang::Latin, &settings, &learned);
        }
        assert_eq!(last.expect, ";ai make it short!");
        let run = s.take_run().expect("a preset");
        assert_eq!(run.preset.as_deref(), Some("Instruction"));
        assert_eq!(
            run.values,
            vec![("instruction".to_string(), "make it short".to_string())]
        );
    }

    #[test]
    fn command_line_options_stay_letters() {
        let learned = Learned::default();
        let settings = Settings::default();
        let typed = |before: &str, keys: &str, lang: Lang| {
            let mut s = Session::new();
            s.seed_context(before, "");
            let mut last = Action::none();
            for ch in keys.chars() {
                last = s.key(ch, lang, &settings, &learned);
            }
            (last.kind, last.text, last.lang)
        };
        // Typed in Hangul mode, the option turns into letters.
        assert_eq!(
            typed("옵션은 ", "-rf ", Lang::Hangul),
            (ActionKind::Commit, "rf".to_string(), Lang::Latin)
        );
        // Typed in Latin mode after Korean, it stays letters.
        assert_eq!(typed("옵션은 ", "-rf ", Lang::Latin).0, ActionKind::None);
        assert_eq!(typed("tar ", "-xzf ", Lang::Latin).0, ActionKind::None);
        // A Korean word after a hyphen is still Korean.
        assert_eq!(typed("목록 ", "-dkssud ", Lang::Hangul).0, ActionKind::None);
        assert_eq!(typed("목록 ", "-zz ", Lang::Hangul).0, ActionKind::None);
    }

    #[test]
    fn conversion_off_fields_still_expand_snippets() {
        let mut f = Field::new(Lang::Latin);
        f.session.set_conversion_off(true);
        f.settings
            .snippets
            .entry(';')
            .or_default()
            .text
            .insert("sig".into(), "Best regards".into());
        f.type_latin("dkssud ;sig ");
        assert_eq!(f.text, "dkssud Best regards ");
    }

    #[test]
    fn midword_requests_replay() {
        let mut s = Session::new();
        let settings = Settings::default();
        let learned = Learned::default();
        assert_eq!(
            s.key('d', Lang::Latin, &settings, &learned).kind,
            ActionKind::None
        );
        assert_eq!(
            s.key('k', Lang::Latin, &settings, &learned).kind,
            ActionKind::None
        );
        let action = s.key('s', Lang::Latin, &settings, &learned);
        assert_eq!(action.kind, ActionKind::Replay);
        assert_eq!(action.text, "dks");
        assert!(!action.pass_key);
        assert_eq!(s.on_screen(), 2);
        s.applied();
        assert_eq!(s.keys(), "dks");
    }
}

#[cfg(test)]
mod flow_tests {
    use super::*;

    #[test]
    fn particle_through_session() {
        let mut s = Session::new();
        let settings = Settings::default();
        let learned = Learned::default();
        let mut last = None;
        for ch in "GitHubdp".chars() {
            let a = s.key(ch, Lang::Latin, &settings, &learned);
            if a.kind != ActionKind::None {
                last = Some(a.clone());
                s.applied();
            }
        }
        // The particle switches as soon as it is complete, keeping the stem.
        let a = last.expect("switch");
        assert_eq!(
            (a.kind, a.text.as_str(), a.delete),
            (ActionKind::Replay, "dp", Some(1))
        );
        assert_eq!(a.expect, "d");
        assert_eq!(s.screen(), "GitHub");
        let undo = s.undo(&settings).expect("undo");
        assert_eq!((undo.text.as_str(), undo.lang), ("GitHubdp", Lang::Latin));
    }

    #[test]
    fn particle_start_keeps_romaji_waiting() {
        // `dataf` reads as romaji, but `f` starts 를 after the English `data`.
        let mut s = Session::new();
        let settings = Settings {
            langs: Langs::of(&Lang::ALL),
            ..Settings::default()
        };
        let learned = Learned::default();
        let mut actions = Vec::new();
        for ch in "datafmf".chars() {
            let a = s.key(ch, Lang::Latin, &settings, &learned);
            if a.kind != ActionKind::None {
                actions.push((ch, a.kind, a.lang, a.text.clone()));
                s.applied();
            }
        }
        assert_eq!(
            actions,
            [('f', ActionKind::Replay, Lang::Hangul, "fmf".to_string())]
        );
        assert_eq!(s.screen(), "data");
    }

    #[test]
    fn particle_after_a_midword_switch() {
        // `key` switches Hangul mode to English; `rk` then switches back for 가.
        let mut s = Session::new();
        let actions = type_keys(&mut s, "keyboardrk", Lang::Hangul, &Settings::default());
        let texts: Vec<_> = actions.iter().map(|a| (a.text.as_str(), a.lang)).collect();
        assert_eq!(texts, [("key", Lang::Latin), ("rk", Lang::Hangul)]);
        // Undo after Space removes the stem, the particle, and the Space.
        type_keys(&mut s, " ", Lang::Hangul, &Settings::default());
        let undo = s.undo(&Settings::default()).expect("undo");
        assert_eq!(undo.expect, "keyboard가 ");
        assert_eq!(undo.text, "keyboardrk ");
    }

    #[test]
    fn hints_say_what_changed() {
        let settings = Settings::default();
        let hint_after = |keys: &str, lang| {
            let mut s = Session::new();
            let learned = Learned::default();
            let mut lang = lang;
            let mut hints = Vec::new();
            for ch in keys.chars() {
                let a = s.key(ch, lang, &settings, &learned);
                if a.kind != ActionKind::None {
                    lang = a.lang;
                    s.applied();
                    hints.extend(s.take_hint());
                }
            }
            hints
        };
        assert_eq!(hint_after("dks", Lang::Latin), ["dks → 안"]);
        assert_eq!(hint_after("ther", Lang::Hangul), ["솓ㄱ → ther"]);
        assert_eq!(
            hint_after("keyboardrk", Lang::Latin),
            ["keyboardrk → keyboard가"]
        );
        assert_eq!(
            hint_after("wm key ", Lang::Hangul),
            ["ㅏ됴 → key", "즈 ㅏ됴 → wm key"]
        );
        // Snippets and undos show nothing.
        let mut s = Session::new();
        let mut with_snippet = Settings::default();
        with_snippet
            .snippets
            .entry(';')
            .or_default()
            .text
            .insert("sig".into(), "Best".into());
        for ch in ";sig ".chars() {
            if s.key(ch, Lang::Latin, &with_snippet, &Learned::default())
                .kind
                != ActionKind::None
            {
                s.applied();
            }
        }
        assert_eq!(s.take_hint(), None);
        let undo = s.undo(&with_snippet);
        assert!(undo.is_some());
        s.applied();
        assert_eq!(s.take_hint(), None);
    }

    #[test]
    fn learns_words_once_the_next_word_starts() {
        let settings = Settings {
            midword: false,
            ..Settings::default()
        };
        let learned = Learned::default();
        let mut s = Session::new();
        let mut typed = Vec::new();
        for ch in "qj hyprctl hello ".chars() {
            s.key(ch, Lang::Latin, &settings, &learned);
            typed.extend(s.take_typed_word());
        }
        // `hello` is in the dictionary; `hyprctl` counts once a next word starts,
        // and `qj`, which 버 could flip, once the next word leaves it alone.
        assert_eq!(
            typed,
            [
                ("qj".to_string(), Lang::Latin),
                ("hyprctl".to_string(), Lang::Latin)
            ]
        );
        // A held word that the next word flips is not learned.
        let mut s = Session::new();
        let mut typed = Vec::new();
        for ch in "qj dkssud ".chars() {
            if s.key(ch, Lang::Latin, &settings, &learned).kind != ActionKind::None {
                s.applied();
            }
            typed.extend(s.take_typed_word());
        }
        assert_eq!(typed, []);

        // Going back into the word means it was not what the user wanted.
        let mut s = Session::new();
        for ch in "qj ".chars() {
            s.key(ch, Lang::Latin, &settings, &learned);
        }
        s.backspace(Lang::Latin, true, &settings.layouts);
        s.key('x', Lang::Latin, &settings, &learned);
        assert_eq!(s.take_typed_word(), None);
    }

    #[test]
    fn known_typed_words_act_like_dictionary_words() {
        let mut words = TypedWords::default();
        assert!(!words.record("qj", Lang::Latin, 2));
        assert!(words.record("qj", Lang::Latin, 2));
        assert_eq!(TypedWords::parse(&words.serialize()), words);
        let mut settings = Settings {
            midword: false,
            ..Settings::default()
        };
        settings.user_words = words.known(2);
        // 버 is a rare word alone, so a learned `qj` wins in Hangul mode.
        let mut s = Session::new();
        let actions = type_keys(&mut s, "qj ", Lang::Hangul, &settings);
        assert_eq!(
            actions.first().map(|a| a.text.as_str()),
            Some("qj"),
            "{actions:?}"
        );
    }

    #[test]
    fn korean_words_are_not_split_as_particles() {
        // 내일 starts with `so` + 이, but the whole word reads as Korean.
        let mut s = Session::new();
        let actions = type_keys(&mut s, "sodlf ", Lang::Latin, &Settings::default());
        assert_eq!(actions[0].text, "sodlf", "{actions:?}");
    }

    #[test]
    fn english_typos_wait_for_the_next_word() {
        let settings = Settings::default();
        let texts = |keys: &str| {
            let mut s = Session::new();
            let actions = type_keys(&mut s, keys, Lang::Latin, &settings);
            actions.iter().map(|a| a.text.clone()).collect::<Vec<_>>()
        };
        // A slip in and, the, or with also spells 물, 곧, or 쟈고.
        for keys in ["anf ", "rhe ", "wirh ", "the anf ", "anf the ", "rhe same "] {
            assert_eq!(texts(keys), Vec::<String>::new(), "{keys}");
        }
        // Korean after it says it was Korean.
        assert_eq!(texts("anf aktutj ").first().unwrap(), "anf aktutj");
        assert_eq!(texts("rhe rkfrp ").first().unwrap(), "rhe rkf");
        // Words people use far more than such slips convert at once.
        assert_eq!(texts("anj "), ["뭐"]);
        assert_eq!(texts("rmfo ").first().unwrap(), "rmfo");
    }

    #[test]
    fn addresses_delete_what_the_engine_committed() {
        // fcitx5-hangul with AutoReorder shows 뭎 for ㅜㅁㅍ, unlike our own
        // composition; the commits below follow a real debug log.
        let settings = Settings::default();
        let learned = Learned::default();
        let mut s = Session::new();
        let key = |s: &mut Session, k: char| s.key(k, Lang::Hangul, &settings, &learned);
        let steps: &[(char, &str)] = &[
            ('w', ""),
            ('w', "ㅈ"),
            ('w', "ㅈ"),
            ('.', "ㅈ"),
            ('n', ""),
            ('a', ""),
            ('v', ""),
            ('e', "뭎"),
            ('r', "ㄷ"),
        ];
        for &(k, commit) in steps {
            assert_eq!(key(&mut s, k).kind, ActionKind::None);
            if !commit.is_empty() {
                s.committed(commit);
            }
        }
        // The address turns into letters at the dot that joins its next
        // part; ㄱ still sits in the preedit, which the addon counts.
        let action = key(&mut s, '.');
        assert_eq!(
            (action.text.as_str(), action.expect.as_str(), action.strict),
            ("www.naver", "ㅈㅈㅈ.뭎ㄷ", true)
        );
    }

    #[test]
    fn a_corrected_typo_still_converts() {
        let settings = Settings {
            midword: false,
            ..Settings::default()
        };
        let learned = Learned::default();
        // `teh` in Hangul mode shows ㅅ도 (ㅅ committed), then three
        // BackSpaces take it all back, the last one the committed ㅅ.
        let mut s = Session::new();
        for (k, commit) in [('t', ""), ('e', "ㅅ"), ('h', "")] {
            s.key(k, Lang::Hangul, &settings, &learned);
            if !commit.is_empty() {
                s.committed(commit);
            }
        }
        s.backspace(Lang::Hangul, false, &settings.layouts);
        s.backspace(Lang::Hangul, false, &settings.layouts);
        s.backspace(Lang::Hangul, true, &settings.layouts);
        let actions = type_keys(&mut s, "the ", Lang::Hangul, &settings);
        let last = actions.last().expect("conversion");
        assert_eq!(
            (last.lang, last.text.as_str()),
            (Lang::Latin, "the"),
            "{actions:?}"
        );

        // In a romaji engine one BackSpace takes a pending letter or a kana.
        let settings = Settings {
            langs: Langs::of(&Lang::ALL),
            ..settings
        };
        let mut s = Session::new();
        type_keys(&mut s, "hellp", Lang::Kana, &settings);
        s.backspace(Lang::Kana, false, &settings.layouts);
        let actions = type_keys(&mut s, "o ", Lang::Kana, &settings);
        let last = actions.last().expect("conversion");
        assert_eq!(
            (last.lang, last.text.as_str()),
            (Lang::Latin, "hello"),
            "{actions:?}"
        );
    }

    #[test]
    fn spaces_follow_the_text_language() {
        assert!(half_width_space("오늘 본 영화는 彼女"));
        assert!(half_width_space("I watched 彼女"));
        assert!(!half_width_space("今日は彼女と映画を見ました"));
        assert!(!half_width_space(""));
        // The line being written decides, not the paragraph above it.
        assert!(!half_width_space(
            "오늘 본 영화 얘기를 길게 써 봤어요\n今日は彼女と"
        ));
        assert!(half_width_space(
            "今日は彼女と映画を見ました\n오늘 본 영화는 彼女"
        ));
        // A line too short to tell goes by the lines above.
        assert!(half_width_space("오늘 본 영화 얘기를 길게 써 봤어요\n彼女"));
        // Within a line, the sentence being written decides first.
        assert!(!half_width_space(
            "오늘 본 영화가 정말 좋았어요. 今日は彼女と"
        ));
        assert!(half_width_space(
            "今日は彼女と映画を見ました。오늘 본 영화는 彼女"
        ));
        // A short sentence goes by the one before it.
        assert!(half_width_space("오늘 본 영화가 정말 좋았어요. 彼女"));
        // Dots inside numbers and addresses end no sentence.
        assert!(!half_width_space("今日は1.5倍の彼女と"));
    }

    #[test]
    fn japanese_with_an_english_word_stays() {
        let settings = Settings {
            langs: Langs::of(&Lang::ALL),
            ..Settings::default()
        };
        // 世界のKitchenから typed in a romaji engine.
        let mut s = Session::new();
        let actions = type_keys(&mut s, "sekainoKitchenkara ", Lang::Kana, &settings);
        assert!(
            actions.iter().all(|a| a.kind == ActionKind::None),
            "{actions:?}"
        );
        // English plus a particle: the English stays, the particle goes to kana.
        for (keys, mode, prefix) in [
            ("kitchenkara ", Lang::Latin, ""),
            ("GitHubde ", Lang::Latin, ""),
            ("Kitchenkara ", Lang::Kana, "Kitchen"),
        ] {
            let mut s = Session::new();
            let actions = type_keys(&mut s, keys, mode, &settings);
            let last = actions.last().expect("split");
            assert_eq!(last.lang, Lang::Kana, "{keys}: {actions:?}");
            assert!(
                matches!(last.text.as_str(), "kara" | "de"),
                "{keys}: {actions:?}"
            );
            assert_eq!(last.prefix, prefix, "{keys}: {actions:?}");
        }
        // Short stems and Korean words are not English plus a particle: のって
        // converts whole, 소재 stays.
        for (keys, mode) in [("notte ", Lang::Latin), ("thwo ", Lang::Hangul)] {
            let mut s = Session::new();
            let actions = type_keys(&mut s, keys, mode, &settings);
            assert!(
                actions
                    .iter()
                    .all(|a| a.prefix.is_empty() && a.text != "tte" && a.text != "wo"),
                "{keys}: {actions:?}"
            );
        }
        // A capitalized word in no list keeps its end: SkyScene is not
        // SkySce + ね, at the space or at a pause.
        for keys in ["SkyScene ", "Skyscene "] {
            let mut s = Session::new();
            let actions = type_keys(&mut s, keys, Lang::Latin, &settings);
            assert!(
                actions.iter().all(|a| a.kind == ActionKind::None),
                "{keys}: {actions:?}"
            );
        }
        let mut s = Session::new();
        type_keys(&mut s, "SkyScene", Lang::Latin, &settings);
        let pause = s.pause(Lang::Latin, &settings, &Learned::default());
        assert!(
            pause.as_ref().is_none_or(|a| a.kind == ActionKind::None),
            "{pause:?}"
        );
        // English alone with capitals still leaves romaji.
        let mut s = Session::new();
        let actions = type_keys(&mut s, "GitHub ", Lang::Kana, &settings);
        assert_eq!(
            actions.last().map(|a| a.lang),
            Some(Lang::Latin),
            "{actions:?}"
        );
    }

    #[test]
    fn switching_away_keeps_earlier_japanese() {
        let settings = Settings {
            langs: Langs::of(&Lang::ALL),
            ..Settings::default()
        };
        let layouts = settings.layouts;
        let mut s = Session::new();
        // 를 typed while the engine still holds 世界のKitchenから.
        type_keys(&mut s, "fm", Lang::Kana, &settings);
        assert_eq!(
            s.preedit_before_word("世界のKitchenからｆｍ", &layouts),
            "世界のKitchenから"
        );
        assert_eq!(
            s.preedit_before_word("世界のKitchenからfm", &layouts),
            "世界のKitchenから"
        );
        // Only the word: nothing to keep.
        assert_eq!(s.preedit_before_word("ｆｍ", &layouts), "");
        // Something else: the word alone, shown otherwise by the engine.
        assert_eq!(s.preedit_before_word("へll", &layouts), "");
        // After earlier text joined the preedit (a bracket), keep it all
        // rather than lose it.
        let mut s = Session::new();
        type_keys(&mut s, "kara)fm", Lang::Kana, &settings);
        assert_eq!(s.preedit_before_word("から）ふｍ", &layouts), "から）ふｍ");
    }

    #[test]
    fn punctuation_follows_the_text_before_it() {
        assert_eq!(
            fitting_punctuation("世界のKitchenから", '.', Lang::Latin),
            Some('。')
        );
        assert_eq!(fitting_punctuation("彼女", ',', Lang::Hangul), Some('、'));
        assert_eq!(fitting_punctuation("안녕", '.', Lang::Kana), Some('.'));
        assert_eq!(fitting_punctuation("hello", '?', Lang::Kana), Some('?'));
        // A dot after letters inside Japanese text stays (naver.com, Kitchen.).
        assert_eq!(fitting_punctuation("見てnaver", '.', Lang::Latin), None);
        // Japanese after Japanese is the engine's to type.
        assert_eq!(fitting_punctuation("から", '.', Lang::Kana), None);
        assert_eq!(fitting_punctuation("", '.', Lang::Latin), None);
    }

    #[test]
    fn words_inserted_into_japanese_convert_on_a_pause() {
        let settings = Settings {
            langs: Langs::of(&Lang::ALL),
            ..Settings::default()
        };
        let learned = Learned::default();
        // Clicked into 世界の|Kitchen, or after 世界のKitchen| before です:
        // no space ends the word, so the pause (or a movement key) does.
        for (before, after, mode) in [
            ("世界の", "Kitchen", Lang::Latin),
            ("世界の", "Kitchen", Lang::Hangul),
            ("世界のKitchen", "です", Lang::Latin),
        ] {
            let mut s = Session::new();
            s.seed_context(before, after);
            type_keys(&mut s, "kara", mode, &settings);
            assert!(s.inserting(), "{before}|{after}");
            let action = s.pause(mode, &settings, &learned).expect("conversion");
            assert_eq!(
                (action.lang, action.text.as_str()),
                (Lang::Kana, "kara"),
                "{before}|{after} {mode:?}"
            );
        }
        // At the end of the text nothing follows, so the space decides.
        let mut s = Session::new();
        s.seed_context("世界の", "");
        type_keys(&mut s, "kara", Lang::Latin, &settings);
        assert!(!s.inserting());
    }

    #[test]
    fn japanese_laughter_stays() {
        let settings = Settings {
            langs: Langs::of(&Lang::ALL),
            ..Settings::default()
        };
        let mut s = Session::new();
        let actions = type_keys(&mut s, "www ", Lang::Kana, &settings);
        assert!(
            actions.iter().all(|a| a.kind == ActionKind::None),
            "{actions:?}"
        );
    }

    #[test]
    fn next_english_word_fixes_a_rare_syllable() {
        // `qj` typed in Hangul mode shows 버, which is rarely a word alone.
        let mut s = Session::new();
        // `key` switches to English mid-word; the held word waits until the
        // word ends, since a Korean particle could still follow.
        let actions = type_keys(&mut s, "qj keyboard ", Lang::Hangul, &Settings::default());
        let fix = actions.last().expect("fix");
        assert_eq!(
            (fix.text.as_str(), fix.expect.as_str()),
            ("qj keyboard", "버 keyboard")
        );
        let mut s = Session::new();
        let actions = type_keys(&mut s, "qj keyboardrk ", Lang::Hangul, &Settings::default());
        assert!(
            actions.iter().all(|a| !a.text.contains("qj")),
            "{actions:?}"
        );
        // In Latin mode, `qj` stays as typed.
        let mut s = Session::new();
        assert!(type_keys(&mut s, "qj ", Lang::Latin, &Settings::default()).is_empty());
    }

    #[test]
    fn undo_works_while_the_next_word_is_typed() {
        let mut s = Session::new();
        let settings = Settings {
            midword: false,
            ..Settings::default()
        };
        let learned = Learned::default();
        let mut lang = Lang::Latin;
        for ch in "dkssud ".chars() {
            let a = s.key(ch, lang, &settings, &learned);
            if a.kind != ActionKind::None {
                lang = a.lang;
                s.applied();
            }
        }
        assert_eq!(lang, Lang::Hangul);
        for ch in "go".chars() {
            assert_eq!(s.key(ch, lang, &settings, &learned).kind, ActionKind::None);
        }
        s.committed("해");
        assert_eq!(s.undo_hint(), Some("dkssud → 안녕"));
        let undo = s.undo(&settings).expect("late undo");
        assert_eq!(
            (
                undo.kind,
                undo.lang,
                undo.text.as_str(),
                undo.expect.as_str()
            ),
            (ActionKind::Commit, Lang::Latin, "dkssud go", "안녕 해")
        );
        assert_eq!(s.applied().as_deref(), Some("dkssud"));
        assert_eq!(s.screen(), "go");
        let redo = s.undo(&settings).expect("redo");
        assert_eq!(
            (redo.lang, redo.text.as_str(), redo.expect.as_str()),
            (Lang::Latin, "안녕 go", "dkssud go")
        );
        assert_eq!(s.applied(), None);
        assert_eq!(s.take_unlearned().as_deref(), Some("dkssud"));
        assert_eq!(s.screen(), "go");
        // Once that word ends, the conversion before it stays.
        let mut s = Session::new();
        let mut lang = Lang::Latin;
        for ch in "dkssud go ".chars() {
            let a = s.key(ch, lang, &settings, &learned);
            if a.kind != ActionKind::None {
                lang = a.lang;
                s.applied();
            }
        }
        s.key('a', lang, &settings, &learned);
        assert!(s.undo(&settings).is_none());
    }

    #[test]
    fn the_switch_key_leaves_sure_conversions() {
        let settings = Settings {
            langs: Langs::of(&Lang::ALL),
            ..Settings::default()
        };
        let sure = |keys: &str, from: Lang| {
            let mut s = Session::new();
            let mut lang = from;
            for ch in keys.chars() {
                let a = s.key(ch, lang, &settings, &Learned::default());
                if a.kind != ActionKind::None {
                    lang = a.lang;
                    s.applied();
                }
            }
            assert_ne!(lang, from, "{keys}");
            s.sure(&settings)
        };
        // No word as typed, and a word in the other mode.
        assert!(sure("dkssud ", Lang::Latin));
        assert!(sure("rkatk ", Lang::Latin));
        assert!(sure("arigatou ", Lang::Latin));
        assert!(sure("hello ", Lang::Hangul));
        assert!(sure("github ", Lang::Hangul));
        // Mid-word too.
        assert!(sure("qusghk", Lang::Latin));
        // Words both ways are guesses, and so are the words held before one.
        assert!(!sure("rm tkf ", Lang::Latin));
        // Nothing converted, nothing to undo.
        let mut s = Session::new();
        type_keys(&mut s, "hello ", Lang::Latin, &settings);
        assert!(!s.sure(&settings));
    }

    #[test]
    fn the_switch_key_types_the_next_word_again() {
        let settings = Settings::default();
        let after = |keys: &str| {
            let mut s = Session::new();
            let mut lang = Lang::Latin;
            for ch in keys.chars() {
                let a = s.key(ch, lang, &settings, &Learned::default());
                if a.kind != ActionKind::None {
                    lang = a.lang;
                    s.applied();
                }
            }
            s.switch_after_sure(lang, &settings)
        };
        // Letters typed in the mode the conversion brought.
        match after("rkatk str") {
            Switch::Act(a) => assert_eq!((a.lang, a.text.as_str()), (Lang::Latin, "str")),
            other => panic!("{other:?}"),
        }
        // Korean stays: the key is for what comes after it.
        assert!(matches!(after("rkatk gks"), Switch::Pass));
        assert!(matches!(after("rkatk "), Switch::Pass));
        // The word went to the mode the key asks for by itself.
        assert!(matches!(after("rkatk kub"), Switch::Stay));
        assert!(matches!(after("dkssu"), Switch::Stay));
    }

    #[test]
    fn midword_conversion_is_undoable_after_space() {
        let mut s = Session::new();
        let settings = Settings::default();
        let learned = Learned::default();
        let mut lang = Lang::Latin;
        for ch in "rkatk ".chars() {
            let a = s.key(ch, lang, &settings, &learned);
            if a.kind != ActionKind::None {
                lang = a.lang;
                s.applied();
            }
        }
        let undo = s.undo(&settings).expect("undo");
        assert_eq!(undo.text, "rkatk ");
        assert_eq!(undo.delete, Some(3));
        assert_eq!(undo.lang, Lang::Latin);
    }

    #[test]
    fn midword_conversion_is_undoable_until_the_word_ends() {
        let settings = Settings::default();
        let learned = Learned::default();
        let mut s = Session::new();
        let mut lang = Lang::Latin;
        let mut switched_at = None;
        for (i, ch) in "qusghk".chars().enumerate() {
            let a = s.key(ch, lang, &settings, &learned);
            if a.kind != ActionKind::None {
                switched_at.get_or_insert(i);
                lang = a.lang;
                s.applied();
            }
        }
        // The switch comes before the last key, which the undo must cover too.
        assert!(switched_at.is_some_and(|i| i < 5), "{switched_at:?}");
        assert_eq!(lang, Lang::Hangul);
        let undo = s.undo(&settings).expect("undo mid-word");
        assert_eq!(
            (undo.kind, undo.lang, undo.text.as_str(), undo.delete),
            (ActionKind::Commit, Lang::Latin, "qusghk", None)
        );
        assert_eq!(s.applied().as_deref(), Some("qusghk"));
        // The rest of the word stays as typed.
        assert_eq!(
            s.key('s', Lang::Latin, &settings, &learned).kind,
            ActionKind::None
        );
        assert!(s.undo(&settings).is_none());
        let end = s.key(' ', Lang::Latin, &settings, &learned);
        assert_eq!(end.kind, ActionKind::None);
    }

    #[test]
    fn the_language_key_converts_words_left_as_typed() {
        // Reverted three times, so gksrnr stays as typed.
        let mut f = super::tests::Field::new(Lang::Latin);
        f.settings.midword = false;
        for _ in 0..3 {
            f.learned.record("gksrnr");
            f.learned.record("gksrmf");
        }
        f.type_latin("gksrnr gksrmf ");
        assert_eq!(f.text, "gksrnr gksrmf ");
        let convert = f.session.undo(&f.settings).expect("convert");
        assert!(convert.strict);
        f.apply(convert);
        assert_eq!((f.text.as_str(), f.lang), ("한국 한글 ", Lang::Hangul));
        assert_eq!(f.session.redo_hint(), Some("gksrnr gksrmf"));
        // The key again: it was meant as a switch, so the words come back
        // and typing goes on in the new mode.
        let back = f.session.undo(&f.settings).expect("take back");
        f.apply(back);
        assert_eq!((f.text.as_str(), f.lang), ("gksrnr gksrmf ", Lang::Hangul));
        assert_eq!(f.session.take_unlearned(), None);

        // A word as typed that is a word stops the run: the key just switches.
        for typed in ["hello ", "gksrnr hello ", "so "] {
            let mut f = super::tests::Field::new(Lang::Latin);
            f.settings.midword = false;
            for _ in 0..3 {
                f.learned.record("gksrnr");
            }
            f.type_latin(typed);
            assert!(f.session.undo(&f.settings).is_none(), "{typed}");
        }

        // Only right after the words, not once the next word starts.
        let mut f = super::tests::Field::new(Lang::Latin);
        f.settings.midword = false;
        for _ in 0..3 {
            f.learned.record("gksrnr");
        }
        f.type_latin("gksrnr h");
        assert!(f.session.undo(&f.settings).is_none());
    }

    #[test]
    fn first_word_only_converts_the_first_word_after_focus() {
        let mut f = super::tests::Field::new(Lang::Latin);
        f.settings.midword = false;
        f.settings.first_word_only = true;
        f.session.focus_in();
        f.type_latin("dkssud ");
        assert_eq!(f.text, "안녕 ");
        f.lang = Lang::Latin;
        f.type_latin("dkssud ");
        assert_eq!(f.text, "안녕 dkssud ");
        // A click keeps the count; focus coming in starts it again.
        f.session.reset();
        f.type_latin("dkssud ");
        assert_eq!(f.text, "안녕 dkssud dkssud ");
        f.session.focus_in();
        f.type_latin("dkssud ");
        assert_eq!(f.text, "안녕 dkssud dkssud 안녕 ");

        // A held first word is still decided by the second, which stays.
        let settings = Settings {
            midword: false,
            first_word_only: true,
            ..Settings::default()
        };
        let learned = Learned::default();
        let mut s = Session::new();
        s.focus_in();
        for ch in "rm ".chars() {
            assert_eq!(
                s.key(ch, Lang::Latin, &settings, &learned).kind,
                ActionKind::None
            );
        }
        assert!(s.holding());
        let mut last = Action::none();
        for ch in "tkfkd ".chars() {
            last = s.key(ch, Lang::Latin, &settings, &learned);
        }
        assert_eq!(
            (last.kind, last.text.as_str()),
            (ActionKind::Commit, "그 사랑")
        );
        // A second word that decides nothing stays as typed, and so does the third.
        let mut f = super::tests::Field::new(Lang::Latin);
        f.settings.midword = false;
        f.settings.first_word_only = true;
        f.session.focus_in();
        f.type_latin("rm hello dkssud ");
        assert_eq!(f.text, "rm hello dkssud ");
    }

    #[test]
    fn letters_joined_to_hangul_are_words_of_the_text() {
        let text = super::DocText::of("배포는 AWS에서, GitHub를 v2로");
        for word in ["aws", "github", "v2"] {
            assert!(text.has_word(word), "{word}");
        }
        for word in ["ws", "git", "v", "hub", ""] {
            assert!(!text.has_word(word), "{word}");
        }
    }

    #[test]
    fn replays_japanese_into_the_input_method() {
        let mut s = Session::new();
        let settings = Settings {
            midword: false,
            langs: Langs::of(&Lang::ALL),
            ..Settings::default()
        };
        let learned = Learned::default();
        let mut last = None;
        for ch in "arigatou ".chars() {
            let a = s.key(ch, Lang::Latin, &settings, &learned);
            if a.kind != ActionKind::None {
                last = Some(a);
                s.applied();
            }
        }
        let action = last.expect("conversion");
        assert_eq!(action.kind, ActionKind::Replay);
        assert_eq!(action.lang, Lang::Kana);
        assert_eq!(action.text, "arigatou");
        assert!(action.pass_key);
        // Space started a conversion in the input method, so nothing is on screen.
        let undo = s.undo(&settings).expect("undo");
        assert_eq!(undo.kind, ActionKind::Commit);
        assert_eq!(undo.text, "arigatou ");
        assert_eq!(undo.delete, Some(0));
    }

    #[test]
    fn late_commits_of_other_keys_do_not_count() {
        let mut s = Session::new();
        let settings = Settings::default();
        let learned = Learned::default();
        s.key('R', Lang::Hangul, &settings, &learned);
        // The previous Space arrives as a commit after the next word started.
        s.committed(" ");
        s.key('e', Lang::Hangul, &settings, &learned);
        s.committed("ㄲ");
        assert_eq!(s.screen(), "ㄲ");
        let mut latin = Session::new();
        latin.key('a', Lang::Latin, &settings, &learned);
        latin.committed("a");
        assert_eq!(latin.screen(), "a");
    }

    #[test]
    fn kana_commits_do_not_count_as_the_word() {
        let mut s = Session::new();
        let settings = Settings {
            langs: Langs::of(&Lang::ALL),
            ..Settings::default()
        };
        let learned = Learned::default();
        s.key('h', Lang::Kana, &settings, &learned);
        s.committed("今日は");
        assert_eq!(s.on_screen(), 0);
    }

    #[test]
    fn next_word_fixes_an_ambiguous_word() {
        let mut f = super::tests::Field::new(Lang::Latin);
        f.settings.midword = false;
        f.type_latin("rm tkfkadms ");
        assert_eq!(f.text, "그 사람은 ");
        let undo = f.session.undo(&f.settings).expect("undo");
        f.apply(undo);
        assert_eq!(f.text, "rm tkfkadms ");
    }

    #[test]
    fn a_word_switching_to_korean_flips_held_words_past_english() {
        for (typed, flipped, restored) in [
            (
                "main dp merge gkwk",
                "main 에 merge 하자",
                "main dp merge gkwk",
            ),
            ("rm tkf", "그 살", "rm tkf"),
        ] {
            let mut f = super::tests::Field::new(Lang::Latin);
            f.settings.langs = Langs::of(&Lang::ALL);
            f.type_latin(typed);
            assert_eq!(f.text, flipped);
            assert_eq!(f.lang, Lang::Hangul);
            // The engine committed all but the last syllable, which the
            // addon drops from its preedit before the undo.
            let last = f.text.pop().unwrap();
            let syllables = flipped.rsplit(' ').next().unwrap();
            f.session.committed(syllables.trim_end_matches(last));
            let undo = f.session.undo(&f.settings).expect("undo");
            f.apply(undo);
            assert_eq!(f.text, restored);
        }
        // Right after the space that ends the word too.
        let mut f = super::tests::Field::new(Lang::Latin);
        f.settings.langs = Langs::of(&Lang::ALL);
        f.type_latin("main dp merge gkwk");
        f.session.committed("하");
        f.session.committed("자");
        f.type_latin(" ");
        assert_eq!(f.text, "main 에 merge 하자 ");
        let undo = f.session.undo(&f.settings).expect("undo");
        f.apply(undo);
        assert_eq!(f.text, "main dp merge gkwk ");
    }

    #[test]
    fn held_words_wait_while_english_after_them_is_typed_again() {
        for typed in [
            // The bridged words deleted whole and typed again.
            "flatpak dp local translate⌫⌫⌫⌫⌫⌫⌫⌫⌫⌫⌫⌫⌫⌫⌫local translate RkfdkshkTsmsep ",
            // The last one after its space.
            "flatpak dp local translate ⌫⌫⌫⌫⌫⌫⌫⌫⌫⌫translate RkfdkshkTsmsep ",
            // Into the middle of one, and on from there.
            "flatpak dp local translate⌫⌫⌫⌫⌫⌫⌫⌫⌫⌫⌫⌫al translate RkfdkshkTsmsep ",
        ] {
            let mut f = super::tests::Field::new(Lang::Latin);
            f.settings.langs = Langs::of(&Lang::ALL);
            f.type_latin(typed);
            assert!(
                f.text.starts_with("flatpak 에 local translate "),
                "{typed}: {}",
                f.text
            );
        }
        // BackSpace into the held words themselves ends the wait.
        let mut f = super::tests::Field::new(Lang::Latin);
        f.settings.langs = Langs::of(&Lang::ALL);
        f.type_latin("flatpak dp local⌫⌫⌫⌫⌫⌫⌫p RkfdkshkTsmsep ");
        assert!(f.text.starts_with("flatpak dp 깔"), "{}", f.text);
    }

    #[test]
    fn actions_name_the_text_they_delete() {
        let mut s = Session::new();
        let settings = Settings {
            midword: false,
            ..Settings::default()
        };
        let learned = Learned::default();
        let mut expects = Vec::new();
        for ch in "rm tkfkadms ".chars() {
            let a = s.key(ch, Lang::Latin, &settings, &learned);
            if a.kind != ActionKind::None {
                assert_eq!(a.delete, Some(a.expect.chars().count()));
                expects.push(a.expect.clone());
                s.applied();
            }
        }
        assert_eq!(expects, ["rm tkfkadms"]);
    }

    /// Digits and punctuation typed alone go with the word after them when
    /// it converts: on a layout with . and / swapped (Gallium's), 1. typed in
    /// Hangul mode reads 1/ until Move turns English.
    #[test]
    fn symbols_follow_the_word_that_converts() {
        let mut table = ['\0'; 95];
        for (i, c) in (' '..='~').enumerate() {
            table[i] = match c {
                '.' => '/',
                '/' => '.',
                c => c,
            };
        }
        let settings = Settings {
            layouts: Layouts {
                latin: crate::LatinLayout::from_table(table),
                ..Layouts::default()
            },
            ..Settings::default()
        };
        let last = |keys: &str, lang| {
            let mut s = Session::new();
            type_keys(&mut s, keys, lang, &settings)
                .pop()
                .map(|a| a.text)
        };
        assert_eq!(last("1/ Move ", Lang::Hangul).as_deref(), Some("1. Move"));
        // Korean after it shows the keys were meant as typed.
        assert_eq!(last("1/ dkssud ", Lang::Hangul), None);
        // So does a word of the same mode before them.
        let mut s = Session::new();
        let a = type_keys(&mut s, "Lesson 1/ dkssud ", Lang::Latin, &settings);
        assert!(
            !a.is_empty() && a.iter().all(|a| !a.text.contains('1')),
            "{a:?}"
        );
        // 1. typed in Latin mode by keys meant for Hangul mode.
        let s390 = Settings {
            layouts: Layouts {
                korean: crate::KoreanLayout::Sebeolsik390,
                ..Layouts::default()
            },
            ..Settings::default()
        };
        let mut s = Session::new();
        let keys = format!(
            "M. {} ",
            crate::KoreanLayout::Sebeolsik390.decompose("커서를")
        );
        let a = type_keys(&mut s, &keys, Lang::Latin, &s390);
        assert!(
            a.iter()
                .any(|a| a.text.starts_with("M. ") && a.lang == Lang::Hangul),
            "{a:?}"
        );
    }

    #[test]
    fn sebeolsik_reads_numbers_acronyms_and_marks() {
        let on = |korean: crate::KoreanLayout| Settings {
            layouts: Layouts {
                korean,
                ..Layouts::default()
            },
            ..Settings::default()
        };
        let texts = |keys: &str, settings: &Settings| {
            let mut s = Session::new();
            type_keys(&mut s, keys, Lang::Hangul, settings)
                .into_iter()
                .filter(|a| a.kind != ActionKind::None)
                .map(|a| a.text)
                .collect::<Vec<_>>()
        };
        let s390 = on(crate::KoreanLayout::Sebeolsik390);
        // 4.0 typed with the number row, which types ㅛ and ㅋ.
        assert_eq!(texts("4.0 ", &s390), ["4", "0"]);
        // Capitals that type symbols and finals alone are an acronym.
        assert_eq!(texts("KTX ", &s390), ["KTX"]);
        let pc = format!("PC{} ", crate::KoreanLayout::Sebeolsik390.decompose("방"));
        assert_eq!(texts(&pc, &s390), ["PC방"]);
        // A number typed on jamo keys reads the symbols before it too.
        assert_eq!(texts("---> 1) ", &s390)[0], "---> 1");
        // : types 4 in Hangul mode on 최종; after an acronym it is a colon.
        let mut s = Session::new();
        let a = type_keys(
            &mut s,
            "NOTE: ",
            Lang::Hangul,
            &on(crate::KoreanLayout::SebeolsikFinal),
        );
        let shown: String = a.iter().map(|a| a.text.as_str()).collect();
        assert!(
            shown == "NOTE:" && a.iter().all(|a| !a.pass_key || a.text.is_empty()),
            "{a:?}"
        );
        // Shift for a final after a syllable is Korean typing (결과값도).
        let dubeol = crate::KoreanLayout::SebeolsikDubeol;
        let keys = format!("{} ", dubeol.decompose("결과값도"));
        assert!(
            texts(&keys, &on(dubeol))
                .iter()
                .all(|t| !t.chars().any(|c| c.is_ascii_alphabetic())),
            "{keys}"
        );
    }

    #[test]
    fn sebeolsik_reads_options_hyphens_and_numbers_typed_with_marks() {
        let on = |korean: crate::KoreanLayout| Settings {
            layouts: Layouts {
                korean,
                ..Layouts::default()
            },
            ..Settings::default()
        };
        let actions = |keys: &str, lang: Lang, settings: &Settings| {
            let mut s = Session::new();
            type_keys(&mut s, keys, lang, settings)
                .into_iter()
                .filter(|a| a.kind != ActionKind::None)
                .collect::<Vec<_>>()
        };
        let fin = crate::KoreanLayout::SebeolsikFinal;
        let sfin = on(fin);
        // Shift+N types - on 최종: an option after a Korean word.
        let keys = format!("{} Nrf ", fin.decompose("옵션"));
        let a = actions(&keys, Lang::Hangul, &sfin);
        assert!(a.iter().any(|a| a.text == "-rf"), "{a:?}");
        // No is a word, not an option.
        let a = actions("No ", Lang::Hangul, &sfin);
        assert!(a.iter().all(|a| a.text != "-o"), "{a:?}");
        // The - key types ) on 최종: between letters it is a hyphen.
        let keys = format!("K-{} ", fin.decompose("팝"));
        let a = actions(&keys, Lang::Hangul, &sfin);
        assert!(a.iter().any(|a| a.text == "K-팝"), "{a:?}");
        // Shift+. types 3 on 390: before Korean typed in Latin mode it was
        // the number.
        let s390 = crate::KoreanLayout::Sebeolsik390;
        let keys = format!(">{}", s390.decompose("시에"));
        let a = actions(&keys, Lang::Latin, &on(s390));
        assert!(
            a.iter()
                .any(|a| a.prefix == "3" && a.expect.starts_with('>')),
            "{a:?}"
        );
        // llama turns English at the dot; cpp를 after it is letters too.
        let keys = format!("llama.cpp{} ", s390.decompose("를"));
        let a = actions(&keys, Lang::Hangul, &on(s390));
        assert!(a.iter().any(|a| a.text == "cpp를"), "{a:?}");
    }

    #[test]
    fn a_mark_after_an_acronym_follows_the_latin_layout() {
        // Hangul mode reads > where the Latin layout types : (Gallium with
        // us for Hangul).
        let mut table = ['\0'; 95];
        for (i, c) in (' '..='~').enumerate() {
            table[i] = match c {
                '>' => ':',
                ':' => '>',
                c => c,
            };
        }
        let settings = Settings {
            layouts: Layouts {
                latin: crate::LatinLayout::from_table(table),
                ..Layouts::default()
            },
            ..Settings::default()
        };
        let mut s = Session::new();
        let a = type_keys(&mut s, "NOTE> ", Lang::Hangul, &settings);
        let shown: String = a.iter().map(|a| a.text.as_str()).collect();
        assert!(
            shown == "NOTE:" && a.iter().all(|a| !a.pass_key || a.text.is_empty()),
            "{a:?}"
        );
    }

    #[test]
    fn enter_ends_the_context() {
        let mut f = super::tests::Field::new(Lang::Latin);
        f.settings.midword = false;
        f.type_latin("rm\ntkfkadms ");
        assert_eq!(f.text, "rm\n사람은 ");
    }

    fn type_keys(s: &mut Session, keys: &str, lang: Lang, settings: &Settings) -> Vec<Action> {
        let learned = Learned::default();
        let mut lang = lang;
        let mut actions = Vec::new();
        for ch in keys.chars() {
            let a = s.key(ch, lang, settings, &learned);
            if a.kind != ActionKind::None {
                lang = a.lang;
                actions.push(a);
                s.applied();
            }
        }
        actions
    }

    /// What typing `keys` in Hangul mode after `before` changes. ⏸ is a
    /// pause.
    fn in_hangul(before: &str, keys: &str, settings: &Settings) -> (Vec<Action>, Session) {
        let learned = Learned::default();
        let mut s = Session::new();
        s.seed_context(before, "");
        let mut actions = Vec::new();
        let mut lang = Lang::Hangul;
        for ch in keys.chars() {
            let a = match ch {
                '⏸' => s.pause(lang, settings, &learned),
                _ => Some(s.key(ch, lang, settings, &learned)),
            };
            if let Some(a) = a.filter(|a| a.kind != ActionKind::None) {
                lang = a.lang;
                s.applied();
                actions.push(a);
            }
        }
        (actions, s)
    }

    #[test]
    fn a_slip_after_korean_stays_korean() {
        let settings = Settings::default();
        for keys in ["rdi ", "osrk "] {
            let (actions, _) = in_hangul("오늘 날씨가 ", keys, &settings);
            assert!(actions.is_empty(), "{keys}: {actions:?}");
        }
        // One that looked like English on the way comes back.
        let (actions, _) = in_hangul("오늘 날씨가 ", "sorrk ", &settings);
        let last = actions.last().expect("a way back");
        assert_eq!((last.lang, last.text.as_str()), (Lang::Hangul, "낵가"));
        // English that people write still changes, also when a common
        // Korean word is one key away (sep and 네, sdk and 나).
        for keys in [
            "github ", "test ", "server ", "sdk ", "gif ", "curl ", "js ", "seo ", "echo ", "soo ",
        ] {
            let (actions, _) = in_hangul("오늘 날씨가 ", keys, &settings);
            assert_eq!(actions.len(), 1, "{keys}: {actions:?}");
            assert_eq!(actions[0].lang, Lang::Latin);
        }
    }

    #[test]
    fn chat_stays_whatever_the_page_says() {
        let settings = Settings::default();
        for before in ["", "RT 해 주세요 ", "rt 해 주세요 ", "OK ", "네 ", "ㄱㅅ "] {
            let (actions, _) = in_hangul(before, "rt ", &settings);
            assert!(actions.is_empty(), "{before}: {actions:?}");
        }
        // Capitals are letters, wherever they come.
        for before in ["", "네 ", "ㄱㅅ ", "OK "] {
            for keys in ["RT ", "QR ", "RT⏸ "] {
                let (actions, _) = in_hangul(before, keys, &settings);
                let text: String = actions.iter().map(|a| a.text.as_str()).collect();
                assert_eq!(text.trim_end(), &keys[..2], "{before}: {actions:?}");
            }
        }
    }

    #[test]
    fn an_acronym_goes_on_in_letters_after_a_pause() {
        let settings = Settings::default();
        let typed = |keys: &str, settings: &Settings| {
            let (actions, s) = in_hangul("네 ", keys, settings);
            let text: String = actions.iter().map(|a| a.text.as_str()).collect();
            assert!(actions.iter().all(|a| a.lang == Lang::Hangul));
            (text.trim_end().to_string(), s)
        };
        for keys in ["AS⏸DF ", "AS⏸E ", "AS⏸D⏸F "] {
            let (text, _) = typed(keys, &settings);
            assert_eq!(text, keys.replace(['⏸', ' '], ""), "{keys}");
        }
        // Undo takes back all of it.
        let (_, mut s) = typed("AS⏸DF", &settings);
        let undo = s.undo(&settings).expect("an undo");
        assert_eq!(undo.expect, "ASDF");
        assert_eq!(undo.text, "ㅁㄴㅇㄹ");
        // On 390 the I of ANSI is a digit.
        let s390 = Settings {
            layouts: Layouts {
                korean: crate::KoreanLayout::Sebeolsik390,
                ..Layouts::default()
            },
            ..Settings::default()
        };
        assert_eq!(typed("AN⏸SI ", &s390).0, "ANSI");
    }

    #[test]
    fn an_acronym_changes_while_it_is_typed() {
        for (korean, last) in [
            (crate::KoreanLayout::Dubeolsik, "PRIS"),
            (crate::KoreanLayout::Sebeolsik390, "KTX"),
            (crate::KoreanLayout::SebeolsikFinal, "KTX"),
        ] {
            let settings = Settings {
                layouts: Layouts {
                    korean,
                    ..Layouts::default()
                },
                ..Settings::default()
            };
            let typed = |keys: &str| {
                let (actions, s) = in_hangul("네 ", keys, &settings);
                let texts = actions.iter().filter(|a| a.kind != ActionKind::None);
                (texts.map(|a| a.text.clone()).collect::<Vec<_>>(), s)
            };
            let name = if last == "KTX" { "KTXSM" } else { "PRISM" };
            let (texts, mut s) = typed(name);
            assert_eq!(texts[0], last, "{korean:?}");
            assert_eq!(texts.concat(), name, "{korean:?}");
            // Undo takes back all of it.
            let undo = s.undo(&settings).expect("an undo");
            assert_eq!(undo.expect, name, "{korean:?}");
            // Its last capital, which types ㄸ on 두벌식, and a particle.
            let keys = format!("README{} ", korean.decompose("는"));
            let text = typed(&keys).0.concat();
            let end = if korean == crate::KoreanLayout::Dubeolsik {
                "README는"
            } else {
                "README"
            };
            assert_eq!(text.trim_end(), end, "{korean:?}");
        }
        // Korean needs these capitals.
        let settings = Settings::default();
        let (actions, _) = in_hangul("", "KTXRkwl ", &settings);
        let text: String = actions.iter().map(|a| a.text.as_str()).collect();
        assert_eq!(text.trim_end(), "KTX");
    }

    #[test]
    fn a_late_shift_release_keeps_korean() {
        let settings = Settings::default();
        for keys in [
            "dlTDj. ",
            "RUTek. ",
            "djEJgrp? ",
            "dksgdkTDJdy, ",
            "RJ. ",
            "EKFdl ",
            "EKFdl. ",
            "RNAdmf ",
        ] {
            for before in ["", "네 "] {
                let (actions, _) = in_hangul(before, keys, &settings);
                let texts: Vec<_> = (actions.iter().filter(|a| a.kind != ActionKind::None))
                    .map(|a| a.text.as_str())
                    .collect();
                assert!(texts.is_empty(), "{before}{keys}: {texts:?}");
            }
        }
        // Capitals that are letters still are.
        for keys in ["QNA. ", "KTX. ", "WiFi. ", "OK. "] {
            let (actions, _) = in_hangul("", keys, &settings);
            let text: String = actions.iter().map(|a| a.text.as_str()).collect();
            assert!(!text.is_empty(), "{keys}");
        }
    }

    #[test]
    fn a_name_in_no_list_stays_in_letters() {
        use crate::{KoreanLayout::*, LatinLayout};
        for (latin, korean) in [
            (LatinLayout::Qwerty, Dubeolsik),
            (LatinLayout::Qwerty, Sebeolsik390),
            (LatinLayout::Qwerty, SebeolsikFinal),
            (LatinLayout::Dvorak, Dubeolsik),
            (LatinLayout::Colemak, Dubeolsik),
            (LatinLayout::Workman, Dubeolsik),
        ] {
            let settings = Settings {
                layouts: Layouts {
                    latin,
                    korean,
                    ..Layouts::default()
                },
                ..Settings::default()
            };
            let learned = Learned::default();
            for name in ["Aspakta", "Aspekta"] {
                let keys = latin.keys_for(name);
                // A pause anywhere in it changes nothing back to Hangul.
                for at in 1..=name.len() {
                    let mut s = Session::new();
                    let mut lang = Lang::Hangul;
                    for (i, k) in keys.chars().enumerate() {
                        let action = s.key(k, lang, &settings, &learned);
                        if action.kind != ActionKind::None {
                            lang = action.lang;
                            s.applied();
                        }
                        if i + 1 == at
                            && let Some(action) = s.pause(lang, &settings, &learned)
                        {
                            lang = action.lang;
                            s.applied();
                        }
                    }
                    let action = s.key(' ', lang, &settings, &learned);
                    let end = if action.kind == ActionKind::None {
                        lang
                    } else {
                        action.lang
                    };
                    assert_eq!(end, Lang::Latin, "{name} {at} on {latin:?} {korean:?}");
                }
                // A particle after it turns, whichever keys type it.
                let d = detector(&settings);
                let whole = format!("{keys}{}", korean.decompose("에서"));
                let split = d.particle_split(&whole).map(|j| j.text);
                assert_eq!(split, Some(format!("{name}에서")), "{latin:?} {korean:?}");
            }
            // The end of a name is no particle (en types 이 on Dvorak).
            let d = detector(&settings);
            for name in ["Persoted", "Finanent"] {
                assert_eq!(
                    d.particle_split(&latin.keys_for(name)),
                    None,
                    "{name} {latin:?}"
                );
            }
        }
        // Shift types a digit on 세벌식 390, so this is 5년차.
        let settings = Settings {
            layouts: Layouts {
                korean: Sebeolsik390,
                ..Layouts::default()
            },
            ..Settings::default()
        };
        assert_eq!(detector(&settings).particle_split("Khesof"), None);
    }

    #[test]
    fn a_syllable_fragment_is_left_alone() {
        let settings = Settings::default();
        let learned = Learned::default();
        // A reset after the ㅂ of 변 leaves the keys us.
        for keys in ["us", "ms", "ml", "ls"] {
            let mut s = Session::new();
            s.set_hangul_composing(true);
            s.seed_context("이거 ", "");
            for ch in keys.chars() {
                let action = s.key(ch, Lang::Hangul, &settings, &learned);
                assert_eq!(action.kind, ActionKind::None, "{keys}");
            }
            assert!(s.pause(Lang::Hangul, &settings, &learned).is_none());
            let action = s.key(' ', Lang::Hangul, &settings, &learned);
            assert_eq!(action.kind, ActionKind::None, "{keys}");
            // The next word is complete, so it converts as usual.
            s.set_hangul_composing(false);
            let next = type_keys(&mut s, "there ", Lang::Hangul, &settings);
            assert!(!next.is_empty(), "{keys}");
        }
    }

    #[test]
    fn a_word_is_in_place_while_the_text_ends_with_it() {
        let settings = Settings::default();
        let mut s = Session::new();
        assert!(!s.in_place("", ""));
        type_keys(&mut s, "th", Lang::Latin, &settings);
        assert!(s.in_place("so th", ""));
        assert!(!s.in_place("so ", ""));
        // Some programs include the preedit in the text they report.
        let mut s = Session::new();
        type_keys(&mut s, "dkssu", Lang::Hangul, &settings);
        s.committed("안");
        assert!(s.in_place("이 안", "녀"));
        assert!(s.in_place("이 안녀", "녀"));
        assert!(!s.in_place("이 ", "녀"));
    }

    #[test]
    fn one_english_word_does_not_turn_the_next_word_english() {
        let settings = Settings::default();
        for (before, keys) in [
            // A lone particle, 도.
            ("main ", "eh "),
            ("설정은 git ", "eh "),
            // 내 and 새 on a Korean line.
            ("오늘 회의에서 linux ", "so "),
            ("오늘 회의에서 linux ", "to "),
        ] {
            let (actions, _) = in_hangul(before, keys, &settings);
            assert!(actions.is_empty(), "{before}{keys}");
        }
        for (before, keys) in [("this is ", "so "), ("I want ", "to ")] {
            let (actions, _) = in_hangul(before, keys, &settings);
            assert!(!actions.is_empty(), "{before}{keys}");
        }
    }

    #[test]
    fn a_pause_waits_for_a_more_common_word_in_the_same_mode() {
        let settings = Settings {
            langs: Langs::of(&Lang::ALL),
            ..Settings::default()
        };
        let learned = Learned::default();
        // These could still become work (잭), being (べい), and まで (made).
        for (keys, lang) in [
            ("wor", Lang::Latin),
            ("bei", Lang::Latin),
            ("mad", Lang::Kana),
            ("made", Lang::Kana),
        ] {
            let mut s = Session::new();
            type_keys(&mut s, keys, lang, &settings);
            let action = s.pause(lang, &settings, &learned);
            assert!(action.is_none(), "{keys}");
        }
        let mut s = Session::new();
        type_keys(&mut s, "dho", Lang::Latin, &settings);
        assert!(s.pause(Lang::Latin, &settings, &learned).is_some());
    }

    #[test]
    fn a_particle_typed_slowly_after_a_name_stays() {
        let settings = Settings::default();
        let (actions, _) = in_hangul("", "S⏸2⏸6⏸U⏸e⏸h⏸ ", &settings);
        let texts: Vec<_> = actions.iter().map(|a| a.text.as_str()).collect();
        assert!(!texts.contains(&"e"), "{texts:?}");
    }

    #[test]
    fn a_pause_ends_a_name_in_capitals_and_digits() {
        use crate::KoreanLayout;
        // What the pause gives, and everything the actions wrote by the end.
        let typed = |korean, keys: &str| -> Vec<String> {
            let settings = Settings {
                layouts: Layouts {
                    korean,
                    ..Layouts::default()
                },
                ..Settings::default()
            };
            let (actions, _) = in_hangul("네 ", keys, &settings);
            assert!(actions.iter().all(|a| a.lang == Lang::Hangul), "{keys}");
            actions.into_iter().map(|a| a.text).collect()
        };
        let dubeol = |keys: &str| typed(KoreanLayout::Dubeolsik, keys);
        for name in ["Y2K", "MP3", "S26U", "A4", "RTX4090"] {
            assert_eq!(dubeol(&format!("{name}⏸")), [name]);
            // The space and Korean after it change nothing more.
            assert_eq!(dubeol(&format!("{name}⏸ ")), [name]);
            assert_eq!(dubeol(&format!("{name}⏸sms ")), [name]);
        }
        assert_eq!(dubeol("S26⏸U "), ["S26", "U"]);
        assert_eq!(dubeol("Y2⏸K "), ["Y2", "K"]);
        // What the pause wrote is not written again.
        assert_eq!(dubeol("MP⏸3 "), ["MP"]);
        // Small letters, a number first, and ㄲ after a digit wait.
        for keys in ["mp3⏸", "3D⏸", "3tl⏸", "MP3R⏸", "3⏸"] {
            assert!(dubeol(keys).is_empty(), "{keys}: {:?}", dubeol(keys));
        }
        // On 세벌식 the digits of a name are jamo keys, and capitals alone
        // may be digits (26 is KU on 최종).
        let last = KoreanLayout::SebeolsikFinal;
        assert_eq!(typed(last, "S26⏸U "), ["S26", "U"]);
        assert_eq!(typed(last, "S2⏸6U "), ["S2", "6", "U"]);
        assert!(typed(last, "KU⏸ifs").is_empty());
        // 보고, not the letter k.
        assert!(typed(last, ";/k⏸/ ").is_empty());
    }

    #[test]
    fn undoing_a_plain_conversion_teaches_nothing() {
        // 를 after English, undone by a key pressed twice too fast.
        let mut settings = Settings::default();
        settings.user_words.insert("fmf".into(), Lang::Latin);
        let mut learned = Learned::default();
        for keys in ["fmf", "dmfh", "dkssud", "gpffh", "gksrnr"] {
            for _ in 0..9 {
                learned.record(keys);
            }
        }
        let end = |keys: &str, mode: Lang, settings: &Settings| {
            let mut s = Session::new();
            let mut lang = mode;
            for ch in keys.chars() {
                let a = s.key(ch, lang, settings, &learned);
                if a.kind != ActionKind::None {
                    lang = a.lang;
                    s.applied();
                }
            }
            lang
        };
        for keys in ["Weight fmf ", "fmf d", "github dmfh ", "dkssud "] {
            assert_eq!(end(keys, Lang::Latin, &settings), Lang::Hangul, "{keys}");
        }
        // Rarer words are learned as before.
        assert_eq!(end("fmf ", Lang::Hangul, &settings), Lang::Hangul);
        settings.midword = false;
        assert_eq!(end("gksrnr ", Lang::Latin, &settings), Lang::Latin);

        let mut f = super::tests::Field::new(Lang::Latin);
        for (typed, learns) in [("fmf ", false), ("gksrnr ", true)] {
            f.lang = Lang::Latin;
            f.type_latin(typed);
            let undo = f.session.undo(&f.settings).expect("an undo");
            f.lang = undo.lang;
            let keys = f.session.applied().expect("keys");
            assert_eq!(
                f.session.learns_revert(&keys, &f.settings),
                learns,
                "{keys}"
            );
            f.session.reset();
        }
    }

    #[test]
    fn held_words_wait_past_a_number() {
        let settings = Settings::default();
        for (keys, text) in [
            ("eh 400 dmfh ", "도 400 으로 "),
            ("eh 2.5 dlqslek ", "도 2.5 입니다 "),
            ("so 3 rodnjf ", "내 3 개월 "),
            ("eh 100akfl ", "도 100마리 "),
            ("so 3 people ", "so 3 people "),
            ("of 10 dlqslek ", "of 10 입니다 "),
            ("so github 3 rodnjf ", "so github 3 개월 "),
            ("so 3 github ", "so 3 github "),
        ] {
            let mut f = super::tests::Field::new(Lang::Latin);
            f.settings = settings.clone();
            // The field has no Hangul engine to replay into.
            f.settings.midword = false;
            f.type_latin(keys);
            assert_eq!(f.text, text, "{keys}");
        }
        // Mid-word all of it is typed again through the Hangul engine.
        let mut s = Session::new();
        let actions = type_keys(&mut s, "eh 400 dmf", Lang::Latin, &settings);
        let a = actions.last().expect("an action");
        assert_eq!((a.kind, a.lang), (ActionKind::Replay, Lang::Hangul));
        assert_eq!(a.expect, "eh 400 dm");
        assert_eq!((a.prefix.as_str(), a.text.as_str()), ("", "eh 400 dmf"));
    }

    #[test]
    fn undo_takes_back_a_name_a_pause_converted() {
        let settings = Settings::default();
        let (_, mut s) = in_hangul("네 ", "S26⏸U", &settings);
        let undo = s.undo(&settings).expect("an undo");
        assert_eq!(undo.expect, "S26U");
        assert_eq!(undo.text, "ㄴ26ㅕ");
    }

    #[test]
    fn the_end_of_an_english_word_on_screen_stays_english() {
        let settings = Settings::default();
        let (actions, _) = in_hangul("go to Ky", "oto ", &settings);
        assert_eq!(actions[0].lang, Lang::Latin, "{actions:?}");
        assert_eq!(actions.len(), 1, "{actions:?}");
    }

    #[test]
    fn end_keeps_a_held_word_waiting_past_words_that_tell_nothing() {
        let settings = Settings::default();
        // 도 typed in Latin mode between db and doop, then End, a space,
        // and 이렇게: the held word flips with doop left as it is.
        let inserted = |after: &str| {
            let mut s = Session::new();
            s.seed_context("db ", after);
            type_keys(&mut s, "eh ", Lang::Latin, &settings);
            s.end_of_line(after, &settings);
            s
        };
        let mut s = inserted("doop");
        type_keys(&mut s, " ", Lang::Latin, &settings);
        let actions = type_keys(&mut s, "dlfjgrp", Lang::Latin, &settings);
        // The word switches to Korean mid-word and the held word flips with it.
        let a = &actions[0];
        assert_eq!(a.lang, Lang::Hangul);
        assert!(a.expect.starts_with("eh doop "), "{a:?}");
        assert_eq!(a.prefix, "도 doop ", "{a:?}");
        // Common English skipped shows an English sentence: eh stays.
        let mut s = inserted("to him");
        type_keys(&mut s, " ", Lang::Latin, &settings);
        let actions = type_keys(&mut s, "dlfjgrp ", Lang::Latin, &settings);
        assert!(
            actions.iter().all(|a| !a.text.contains('도')),
            "{actions:?}"
        );
        // A key joined to the skipped word ends the wait.
        let mut s = inserted("doop");
        type_keys(&mut s, "s", Lang::Latin, &settings);
        assert!(!s.holding());
    }

    #[test]
    fn a_held_word_waits_past_pasted_text() {
        let settings = Settings::default();
        let pasted = |before: &str, report: &str| {
            let mut s = Session::new();
            s.seed_context("Claude Code ", "");
            type_keys(&mut s, "fh ", Lang::Latin, &settings);
            s.paste(before);
            s.seed_context(report, "");
            s
        };
        // Claude Code 로, a pasted command, then 이거: 로 was meant.
        let mut s = pasted("Claude Code fh ", "Claude Code fh \"mcp add x\"");
        type_keys(&mut s, " ", Lang::Latin, &settings);
        let actions = type_keys(&mut s, "dlrj", Lang::Latin, &settings);
        let a = &actions[0];
        assert_eq!(a.lang, Lang::Hangul);
        assert!(a.expect.starts_with("fh \"mcp add x\" "), "{a:?}");
        assert_eq!(a.prefix, "로 \"mcp add x\" ", "{a:?}");
        // A report that doesn't continue the text before the paste, or a
        // paste of more than one line, ends the wait.
        let s = pasted("Claude Code fh ", "other text");
        assert!(!s.holding());
        let s = pasted("Claude Code fh ", "Claude Code fh a\nb");
        assert!(!s.holding());
        // In long text only a sliding window near the cursor is reported.
        let long = "The next line. ".repeat(10) + "Claude Code fh ";
        let s = pasted(&long, &format!("{}\"mcp add x\"", &long[11..]));
        assert!(s.holding());
        let s = pasted(&long, "The next line. \"mcp add x\"");
        assert!(!s.holding());
        // The text before the cursor must end with the held word.
        let s = pasted("Claude Code ", "Claude Code x");
        assert!(!s.holding());
        // Without a report, nothing is known about the screen.
        let mut s = Session::new();
        type_keys(&mut s, "fh ", Lang::Latin, &settings);
        s.paste("fh ");
        type_keys(&mut s, " ", Lang::Latin, &settings);
        assert!(!s.holding());
    }

    #[test]
    fn an_address_turns_into_letters_before_the_space() {
        let settings = Settings::default();
        let learned = Learned::default();
        let actions = |keys: &str| {
            let mut s = Session::new();
            type_keys(&mut s, keys, Lang::Hangul, &settings)
                .iter()
                .map(|a| (a.text.clone(), a.lang))
                .collect::<Vec<_>>()
        };
        // At the key that joins the next part, and the rest is English.
        assert_eq!(
            actions("ghcr.io/thsi "),
            [("ghcr.io".to_string(), Lang::Latin)]
        );
        assert_eq!(
            actions("www.naver.com "),
            [("www.naver".to_string(), Lang::Latin)]
        );
        // A particle after it is Korean text going on (www.naver.com에서).
        assert_eq!(
            actions("www.naver.comdptj "),
            [
                ("www.naver".to_string(), Lang::Latin),
                ("com에서".to_string(), Lang::Hangul)
            ]
        );
        // Korean joined by a dot stays.
        assert!(actions("dkssud.gktpdy ").is_empty());
        // A pause ends the address too, and typing goes on in English.
        let mut s = Session::new();
        type_keys(&mut s, "ghcr.io", Lang::Hangul, &settings);
        let a = s.pause(Lang::Hangul, &settings, &learned).expect("address");
        assert_eq!(
            (a.text.as_str(), a.lang, a.pass_key),
            ("ghcr.io", Lang::Latin, false)
        );
    }

    fn with_word(word: &str, lang: Lang) -> Settings {
        let mut settings = Settings {
            midword: false,
            ..Settings::default()
        };
        settings.words.insert(word.into(), lang);
        settings
    }

    #[test]
    fn learned_words_win_without_context() {
        let settings = with_word("go", Lang::Latin);
        let mut s = Session::new();
        let actions = type_keys(&mut s, "go ", Lang::Hangul, &settings);
        assert_eq!(actions.len(), 1);
        assert_eq!(
            (actions[0].text.as_str(), actions[0].lang),
            ("go", Lang::Latin)
        );
    }

    #[test]
    fn previous_word_overrides_a_learned_word() {
        let settings = with_word("go", Lang::Latin);
        let mut s = Session::new();
        let actions = type_keys(&mut s, "dkssud go ", Lang::Hangul, &settings);
        assert!(actions.is_empty(), "{actions:?}");
    }

    #[test]
    fn next_word_flips_a_learned_word() {
        let settings = with_word("go", Lang::Latin);
        let mut s = Session::new();
        let actions = type_keys(&mut s, "go ", Lang::Hangul, &settings);
        assert_eq!(actions[0].lang, Lang::Latin);
        // The next word is clearly Korean, typed after switching back.
        let actions = type_keys(&mut s, "tkfkdgo ", Lang::Hangul, &settings);
        let last = actions.last().expect("fix");
        assert_eq!(last.text, "해 사랑해");
        assert_eq!(last.expect, "go ");
    }

    #[test]
    fn korean_around_a_learned_english_word_leaves_it() {
        // 층 is no common word, unlike 해.
        let settings = with_word("cmd", Lang::Latin);
        let mut s = Session::new();
        let actions = type_keys(&mut s, "xjalsjfdptj cmd dufrh ", Lang::Hangul, &settings);
        // Typing goes on in English mode, so 열고 converts back.
        let texts: Vec<_> = actions.iter().map(|a| a.text.as_str()).collect();
        assert_eq!(texts, ["cmd", "열고"]);
    }

    #[test]
    fn a_word_typed_after_the_switch_key_is_a_choice() {
        let settings = Settings::default();
        let chosen = |keys: &str, lang| {
            let mut s = Session::new();
            s.seed_context("터미널에서 ", "");
            s.mode_switched(true);
            type_keys(&mut s, keys, lang, &settings);
            s.take_chosen_word()
        };
        assert_eq!(
            chosen("cmd ", Lang::Latin),
            Some(("cmd".into(), Lang::Latin))
        );
        assert_eq!(
            chosen("cmd ", Lang::Hangul),
            Some(("층".into(), Lang::Hangul))
        );
        // 그 is too common to give up, and wlsWk is no English word.
        assert_eq!(chosen("rm ", Lang::Latin), None);
        assert_eq!(chosen("wlsWk ", Lang::Latin), None);
        // Without the switch key nothing is chosen.
        let mut s = Session::new();
        type_keys(&mut s, "cmd ", Lang::Hangul, &settings);
        assert_eq!(s.take_chosen_word(), None);
    }

    #[test]
    fn english_after_the_switch_key_takes_a_particle() {
        let settings = Settings::default();
        let run = |before: &str, keys: &str| {
            let mut s = Session::new();
            s.seed_context(before, "");
            s.mode_switched(true);
            let actions = type_keys(&mut s, keys, Lang::Latin, &settings);
            let texts: Vec<_> = actions.iter().map(|a| a.text.clone()).collect();
            (texts, s.take_chosen_word())
        };
        // 층에 is a Korean word, but the switch key said English.
        let (texts, chosen) = run("\"다음 층에 올라가\" \"", "cmddp ");
        assert_eq!(texts, ["cmd에"]);
        assert_eq!(chosen, Some(("cmd".into(), Lang::Latin)));
        // Punctuation typed after the switch key leads the word.
        let (texts, _) = run("\"다음 층에 올라가\" ", "\"cmddp ");
        assert_eq!(texts, ["cmd에"]);
        let (texts, _) = run("", "(cmddp ");
        assert_eq!(texts, ["cmd에"]);
        // An English word stays whole, and 그 is not given up.
        assert_eq!(run("", "kernel ").0, Vec::<String>::new());
        assert_eq!(run("", "rmdp ").0, Vec::<String>::new());
    }

    #[test]
    fn jamo_chat_in_latin_mode_follows_korean_text() {
        let settings = Settings::default();
        let run = |before: &str, keys: &str| {
            let mut s = Session::new();
            s.seed_context(before, "");
            let actions = type_keys(&mut s, keys, Lang::Latin, &settings);
            actions.iter().map(|a| a.text.clone()).collect::<Vec<_>>()
        };
        assert_eq!(run("main 에 통합. release ", "rr "), ["ㄱㄱ"]);
        assert_eq!(run("이거 push ", "dz "), ["ㅇㅋ"]);
        // Not in English text, and not for common English.
        assert_eq!(run("this is the release ", "rr "), Vec::<String>::new());
        assert_eq!(run("이거 is the release ", "rr "), Vec::<String>::new());
        assert_eq!(run("삼성 smart ", "tv "), Vec::<String>::new());
        assert_eq!(run("", "rr "), Vec::<String>::new());
    }

    #[test]
    fn commands_and_letters_in_prose() {
        let settings = Settings::default();
        let texts = |keys: &str, lang: Lang| {
            let mut s = Session::new();
            let actions = type_keys(&mut s, keys, lang, &settings);
            actions.iter().map(|a| a.text.clone()).collect::<Vec<_>>()
        };
        // Punctuation that leads a word doesn't end the English sentence.
        assert_eq!(texts("The :wq ", Lang::Latin), Vec::<String>::new());
        // Letters that became jamo chat come back when English follows.
        assert_eq!(
            texts("yy yanks ", Lang::Latin).last().map(String::as_str),
            Some("yy yanks")
        );
        // Jamo before a particle typed alone were letters.
        assert_eq!(texts("x fmf ", Lang::Hangul), ["x 를"]);
        assert_eq!(texts("dw fkrh ", Lang::Hangul), ["dw 라고"]);
        // One capital on a key Shift doesn't change is a letter; ㄲ stays.
        assert_eq!(texts("U ", Lang::Hangul), ["U"]);
        assert_eq!(texts("R ", Lang::Hangul), Vec::<String>::new());
        // A file name's ending after capitals that became letters at a dot.
        assert_eq!(texts("AGENTS.mddp ", Lang::Hangul).concat(), "AGENTSmd에");
        assert_eq!(texts("TODO.dkssud ", Lang::Hangul), ["TODO"]);
        // A particle after a digit, in a word that switched to English:
        // only the particle's keys are replaced.
        assert_eq!(texts("fcitx5rk ", Lang::Hangul), ["fcitx", "가"]);
        assert_eq!(texts("fcitx5sms ", Lang::Hangul), ["fcitx", "는"]);
        assert_eq!(texts("fcitx5 ", Lang::Hangul), ["fcitx"]);
        // Also behind other text of the token and before a word that is
        // no particle: only what follows the switched word is judged.
        assert_eq!(texts("qnffjdhrl(fcitx5rk ", Lang::Hangul), ["fcitx", "가"]);
        assert_eq!(texts("fcitx5dyd. ", Lang::Hangul), ["fcitx", "용."]);
        // A name with a dot that switched to English mid-word: the part
        // after the dot takes a particle and never switches mid-word.
        assert_eq!(texts("llama.cppfmf ", Lang::Hangul), ["lla", "cpp를"]);
        assert_eq!(texts("llama.cpp ", Lang::Hangul), ["lla"]);
        assert_eq!(texts("llama.dkssud ", Lang::Hangul), ["lla"]);
        // Capitals joined by a hyphen, and a capitalized word that reads
        // as consonants alone.
        assert_eq!(texts("BY-SA ", Lang::Hangul), ["BY", "SA"]);
        assert_eq!(texts("Esc ", Lang::Hangul), ["Esc"]);
        assert_eq!(texts("Escsk ", Lang::Hangul), ["Esc나"]);
        assert!(texts("Efd ", Lang::Hangul).is_empty());
        // Shift on a word's first key, on a key it doesn't change, with
        // Hangul that is no plausible Korean: letters.
        assert_eq!(texts("Fkeys ", Lang::Hangul), ["Fkeys"]);
        assert_eq!(texts("FKeys ", Lang::Hangul), ["FKeys"]);
        // Such a capital inside the word counts too, unless Shift was
        // released late after a doubled consonant (있어).
        assert_eq!(texts("fKeys ", Lang::Hangul), ["fKeys"]);
        assert!(texts("dlTDj ", Lang::Hangul).is_empty());
        assert!(texts("Dkssud ", Lang::Hangul).is_empty());
        assert!(texts("esc ", Lang::Hangul).is_empty());
        // A listed English word beats a listed Korean one there (밋).
        assert_eq!(texts("Alt ", Lang::Hangul), ["Alt"]);
        assert!(texts("alt ", Lang::Hangul).is_empty());
        // In Latin mode a particle after digits needs Korean before it.
        assert!(texts("fcitx5sms ", Lang::Latin).is_empty());
    }

    #[test]
    fn a_learned_word_typed_in_its_mode_is_no_easier_to_flip() {
        // 에 learned as a choice: English after it must not turn it into dp.
        let settings = with_word("에", Lang::Hangul);
        let mut s = Session::new();
        let actions = type_keys(&mut s, "dkssud d dp Shift ", Lang::Hangul, &settings);
        let texts: Vec<&str> = actions.iter().map(|a| a.text.as_str()).collect();
        assert_eq!(texts, ["Shift"]);
    }

    #[test]
    fn the_switch_key_leaves_a_particle_typed_alone() {
        let settings = Settings::default();
        let mut s = Session::new();
        type_keys(&mut s, "vkswjdtldp d dp ", Lang::Hangul, &settings);
        let action = s.undo(&settings).expect("converts the letter");
        assert_eq!(
            (action.expect.as_str(), action.text.as_str()),
            ("ㅇ 에 ", "d 에 ")
        );
        let mut s = Session::new();
        type_keys(&mut s, "vkswjdtldp dp ", Lang::Hangul, &settings);
        assert!(s.undo(&settings).is_none());
    }

    #[test]
    fn a_wide_space_before_a_word_that_leaves_kana_becomes_plain() {
        let settings = Settings::default();
        let learned = Learned::default();
        let run = |keys: &str, wide: bool| {
            let mut s = Session::new();
            if wide {
                s.after_wide_space();
            }
            keys.chars()
                .map(|k| s.key(k, Lang::Kana, &settings, &learned))
                .find(|a| a.kind != ActionKind::None)
        };
        let a = run("dkssud ", true).unwrap();
        assert_eq!((a.delete, a.expect.as_str()), (Some(1), "\u{3000}"));
        assert_eq!((a.prefix.as_str(), a.text.as_str()), (" ", "dks"));
        assert_eq!((a.kind, a.lang), (ActionKind::Replay, Lang::Hangul));
        let a = run("dkssud ", false).unwrap();
        assert_eq!((a.delete, a.prefix.as_str()), (None, ""));
        // Japanese keeps the engine's space.
        assert!(run("arigatou ", true).is_none());
    }

    #[test]
    fn a_pause_ends_an_acronym_typed_in_hangul_mode() {
        let settings = Settings::default();
        let learned = Learned::default();
        let mut s = Session::new();
        type_keys(&mut s, "UI", Lang::Hangul, &settings);
        let action = s.pause(Lang::Hangul, &settings, &learned).unwrap();
        assert_eq!((action.text.as_str(), action.lang), ("UI", Lang::Hangul));
        // One capital may be the start of more (URL).
        let mut s = Session::new();
        type_keys(&mut s, "U", Lang::Hangul, &settings);
        assert!(s.pause(Lang::Hangul, &settings, &learned).is_none());
    }

    #[test]
    fn chosen_words_are_kept_with_the_typed_ones() {
        let mut typed = TypedWords::default();
        typed.record("hyprctl", Lang::Latin, 2);
        typed.choose("cmd", Lang::Latin);
        let again = TypedWords::parse(&typed.serialize());
        assert_eq!(again, typed);
        assert_eq!(
            again.chosen(),
            HashMap::from([("cmd".to_string(), Lang::Latin)])
        );
        let mut typed = again;
        assert!(typed.unchoose("cmd"));
        assert!(!typed.unchoose("hyprctl"));
        assert!(typed.chosen().is_empty());
        assert_eq!(typed.count("hyprctl"), 1);
    }

    #[test]
    fn next_word_decides_an_unknown_word() {
        let mut s = Session::new();
        let settings = Settings::default();
        // 뽀르토 is in no list and one typo away from no listed word.
        let actions = type_keys(&mut s, "Qhfmxh dkssud ", Lang::Latin, &settings);
        // It flips as soon as 안녕 switches to Korean mid-word.
        let fix = actions
            .iter()
            .find(|a| a.expect.starts_with("Qhfmxh "))
            .expect("fix");
        assert_eq!((fix.kind, fix.lang), (ActionKind::Replay, Lang::Hangul));
        assert!(
            fix.text.starts_with(&crate::hangul::decompose("뽀르토 ")),
            "{actions:?}"
        );
    }

    #[test]
    fn previous_word_decides_an_ambiguous_word() {
        let settings = Settings {
            midword: false,
            ..Settings::default()
        };
        // After a clearly Korean word, `so` typed in Latin mode means 내.
        let mut s = Session::new();
        let mut actions = type_keys(&mut s, "dkssud ", Lang::Latin, &settings);
        actions.extend(type_keys(&mut s, "so ", Lang::Latin, &settings));
        assert_eq!(
            actions.last().map(|a| a.text.as_str()),
            Some("내"),
            "{actions:?}"
        );
        // Alone, it stays English.
        let mut s = Session::new();
        assert!(type_keys(&mut s, "so ", Lang::Latin, &settings).is_empty());
    }

    #[test]
    fn romaji_after_japanese_stays_japanese() {
        let learned = Learned::default();
        let pause = |keys: &str, lang: Lang, settings: &Settings, before: &str| {
            let mut s = Session::new();
            s.seed_context(before, "大きな力");
            let mut out = type_keys(&mut s, keys, lang, settings);
            out.extend(s.pause(lang, settings, &learned));
            out
        };
        let all = Settings {
            langs: Langs::of(&Lang::ALL),
            ..Settings::default()
        };
        let romaja = Settings {
            layouts: Layouts {
                korean: crate::KoreanLayout::Romaja,
                ..Layouts::default()
            },
            ..all.clone()
        };
        // Romaja reads the letters as Korean too (고토니), but they join
        // Japanese on screen.
        for keys in ["gotoni", "iteir"] {
            let a = pause(keys, Lang::Latin, &romaja, "リリース");
            assert!(a.iter().all(|a| a.lang != Lang::Hangul), "{keys}: {a:?}");
        }
        // Kana mode keeps them though a scarce Korean word reads the same (케테).
        assert!(pause("kete", Lang::Kana, &romaja, "続").is_empty());
        // Gallium types w, a, n, and i on QWERTY's v, k, a, and ; keys, so
        // わない types 파마 and then ; in Hangul mode with us.
        let mut table = ['\0'; 95];
        for (i, c) in (' '..='~').enumerate() {
            table[i] = match c {
                'v' => 'w',
                'w' => 'v',
                'k' => 'a',
                'a' => 'n',
                'n' => 'k',
                ';' => 'i',
                'i' => ';',
                c => c,
            };
        }
        let gallium = Settings {
            layouts: Layouts {
                latin: crate::LatinLayout::from_table(table),
                ..Layouts::default()
            },
            ..all.clone()
        };
        let keys = gallium.layouts.latin.keys_for("wanai");
        assert_eq!(keys, "vkak;");
        let a = pause(&keys, Lang::Hangul, &gallium, "合");
        assert!(a.last().is_some_and(|a| a.lang == Lang::Kana), "{a:?}");
    }

    #[test]
    fn marks_typed_with_the_other_layout() {
        let s390 = Settings {
            layouts: Layouts {
                korean: crate::KoreanLayout::Sebeolsik390,
                ..Layouts::default()
            },
            ..Settings::default()
        };
        // ---> typed in Hangul mode is what it shows, not ---P.
        let mut s = Session::new();
        assert!(type_keys(&mut s, "---P ", Lang::Hangul, &s390).is_empty());
        // Typed in Latin mode by its Hangul keys, it changes with the words
        // after it that are Korean.
        let mut s = Session::new();
        let keys = format!(
            "---P {} {} ",
            crate::KoreanLayout::Sebeolsik390.decompose("이"),
            crate::KoreanLayout::Sebeolsik390.decompose("줄의")
        );
        let a = type_keys(&mut s, &keys, Lang::Latin, &s390);
        assert!(
            a.iter()
                .any(|a| a.text.starts_with("---P ") && a.lang == Lang::Hangul),
            "{a:?}"
        );
        // 2. typed in Hangul mode on Dvorak's keys: the number row and the
        // e key type jamo there.
        let dvorak = Settings {
            layouts: Layouts {
                latin: crate::LatinLayout::Dvorak,
                korean: crate::KoreanLayout::Sebeolsik390,
                ..Layouts::default()
            },
            ..Settings::default()
        };
        let mut s = Session::new();
        let keys = format!("{} ", dvorak.layouts.latin.keys_for("2."));
        let a = type_keys(&mut s, &keys, Lang::Hangul, &dvorak);
        assert_eq!(a.last().map(|a| a.text.as_str()), Some("2."), "{a:?}");
        // ---> typed there reads as jamo (ㅌㅌㅌㅋ) and waits for the next word.
        let mut s = Session::new();
        let keys = format!("{} ", dvorak.layouts.latin.keys_for("---> Move"));
        let a = type_keys(&mut s, &keys, Lang::Hangul, &dvorak);
        assert!(a.iter().any(|a| a.text.starts_with("---> ")), "{a:?}");
        // Chat of one jamo stays.
        let mut s = Session::new();
        let keys = format!("{} ", crate::KoreanLayout::Sebeolsik390.decompose("ㅋㅋㅋ"));
        assert!(type_keys(&mut s, &keys, Lang::Hangul, &dvorak).is_empty());
        // 2v is 2. on Dvorak with us for Hangul before Korean; 2w stays.
        let dv2 = Settings {
            layouts: Layouts {
                latin: crate::LatinLayout::Dvorak,
                ..Layouts::default()
            },
            ..Settings::default()
        };
        let korean = crate::KoreanLayout::Dubeolsik.decompose("아래 방향키");
        let mut s = Session::new();
        let a = type_keys(&mut s, &format!("2. {korean} "), Lang::Latin, &dv2);
        assert!(a.iter().any(|a| a.text.starts_with("2. ")), "{a:?}");
        let mut s = Session::new();
        let a = type_keys(&mut s, &format!("2, {korean} "), Lang::Latin, &dv2);
        assert!(a.iter().all(|a| !a.text.starts_with("2")), "{a:?}");
    }

    #[test]
    fn commands_and_key_names_typed_with_the_other_layout() {
        let settings = Settings::default();
        let texts = |keys: &str, lang: Lang, settings: &Settings| {
            let mut s = Session::new();
            type_keys(&mut s, keys, lang, settings)
                .into_iter()
                .map(|a| a.text)
                .collect::<Vec<_>>()
        };
        // :wq typed in Hangul mode is the command; :ㅋㅋ stays chat.
        assert_eq!(texts(":wq ", Lang::Hangul, &settings), ["wq"]);
        assert!(texts(":zz ", Lang::Hangul, &settings).is_empty());
        // <ESC> with < typed by its Hangul-mode key on Dvorak (W in Latin
        // mode) after Korean.
        let dvorak = Settings {
            layouts: Layouts {
                latin: crate::LatinLayout::Dvorak,
                ..Layouts::default()
            },
            ..Settings::default()
        };
        let keys = format!(
            "{} <{} ",
            crate::KoreanLayout::Dubeolsik.decompose("누르고"),
            dvorak.layouts.latin.keys_for("ESC>")
        );
        let all = texts(&keys, Lang::Hangul, &dvorak);
        assert_eq!(all.last().map(String::as_str), Some("<ESC>"), "{all:?}");
        // A word that is English as a whole keeps its letter (West).
        let keys = format!("<{} ", dvorak.layouts.latin.keys_for("est"));
        assert!(
            texts(&keys, Lang::Hangul, &dvorak)
                .iter()
                .all(|t| !t.starts_with('<')),
        );
        // 1. typed in Latin mode on 세벌식 옛글, whose digits are jamo keys in
        // Hangul mode, with Gallium's ; on the . key, before Korean.
        let mut table = ['\0'; 95];
        for (i, c) in (' '..='~').enumerate() {
            table[i] = match c {
                '.' => ';',
                ';' => '.',
                c => c,
            };
        }
        let yetgeul = Settings {
            layouts: Layouts {
                latin: crate::LatinLayout::from_table(table),
                korean: crate::KoreanLayout::SebeolsikYetgeul,
                ..Layouts::default()
            },
            ..Settings::default()
        };
        let keys = format!(
            "1. {} {} ",
            crate::KoreanLayout::SebeolsikYetgeul.decompose("아래"),
            crate::KoreanLayout::SebeolsikYetgeul.decompose("방향키")
        );
        let mut s = Session::new();
        let a = type_keys(&mut s, &keys, Lang::Latin, &yetgeul);
        assert!(
            a.iter()
                .any(|a| a.prefix.starts_with("1. ") || a.text.starts_with("1. ")),
            "{a:?}"
        );
    }
}

/// A chord keyboard whose engine commits everything it types
/// (fcitx5-semoe), on a small layout of the test's own.
#[cfg(test)]
mod chord_tests {
    use super::*;
    use crate::KoreanLayout;
    use crate::semoe::{JOIN, Options};

    struct Field {
        session: Session,
        settings: Settings,
        learned: Learned,
        text: String,
        /// The word's keys, as the engine got them.
        typed: String,
        lang: Lang,
        actions: Vec<Action>,
    }

    impl Field {
        fn new(lang: Lang, options: Options) -> Self {
            let korean = KoreanLayout::semoe(&crate::semoe::tests::small_text(), options)
                .expect("the layout parses");
            Field {
                session: Session::new(),
                settings: Settings {
                    layouts: Layouts {
                        korean,
                        ..Layouts::default()
                    },
                    ..Settings::default()
                },
                learned: Learned::default(),
                text: String::new(),
                typed: String::new(),
                lang,
                actions: Vec::new(),
            }
        }

        /// What the engine has committed of the word, and its preedit.
        fn engine(&self) -> (String, String) {
            let c = self.settings.layouts.korean.compose(&self.typed);
            let mut on: Vec<char> = c.text.chars().collect();
            let pre = on.split_off(on.len() - c.pending.min(on.len()));
            (on.into_iter().collect(), pre.into_iter().collect())
        }

        /// Types keys; `+` between two presses them in one chord.
        fn keys(&mut self, keys: &str) {
            for key in keys.chars() {
                let key = if key == '+' { JOIN } else { key };
                let action = self
                    .session
                    .key(key, self.lang, &self.settings, &self.learned);
                if key == JOIN {
                    self.typed.push(key);
                    continue;
                }
                if action.kind != ActionKind::None {
                    self.apply(&action);
                    self.actions.push(action.clone());
                    if !action.pass_key {
                        continue;
                    }
                }
                self.pass(key);
            }
        }

        fn apply(&mut self, action: &Action) {
            for _ in 0..action.delete.unwrap_or(self.session.on_screen()) {
                self.text.pop();
            }
            self.text.push_str(&action.prefix);
            self.typed.clear();
            self.lang = action.lang;
            self.session.applied();
            match action.kind {
                ActionKind::Commit => self.text.push_str(&action.text),
                _ if action.lang == Lang::Hangul => {
                    self.typed = action.text.clone();
                    let on = self.engine().0;
                    self.text.push_str(&on);
                    if !on.is_empty() {
                        self.session.committed(&on);
                    }
                }
                _ => self.text.push_str(&action.text),
            }
        }

        /// The key reaches the input method.
        fn pass(&mut self, key: char) {
            if self.lang != Lang::Hangul {
                self.text.push(key);
                return;
            }
            let before = self.engine().0;
            if key == ' ' && !self.typed.ends_with(JOIN) {
                let rest = self.engine().1;
                if !rest.is_empty() {
                    self.session.committed(&rest);
                }
                self.text.push_str(&rest);
                self.text.push(' ');
                self.typed.clear();
                return;
            }
            self.typed.push(key);
            let on = self.engine().0;
            let new = on[before.len()..].to_string();
            if !new.is_empty() {
                self.session.committed(&new);
                self.text.push_str(&new);
            }
            // The engine typed the word's end itself.
            if new.ends_with(' ') {
                self.typed.clear();
            }
        }

        fn shown(&self) -> String {
            match self.lang {
                Lang::Hangul => format!("{}{}", self.text, self.engine().1),
                _ => self.text.clone(),
            }
        }
    }

    const SEQUENTIAL: Options = Options {
        chord: false,
        abbreviations: true,
        aliases: false,
        timeout_ms: 40,
    };

    #[test]
    fn korean_chords_stay_in_any_order() {
        for word in ["z+a+r x+f+q ", "r+a+z q+f+x ", "a+r a+w ", "e+d w+a+c "] {
            let mut f = Field::new(Lang::Hangul, Options::default());
            f.keys(word);
            assert!(f.actions.is_empty(), "{word}: {:?}", f.actions);
            assert_eq!(f.lang, Lang::Hangul);
        }
        let mut f = Field::new(Lang::Hangul, SEQUENTIAL);
        f.keys("razqfx rawa ");
        assert!(f.actions.is_empty(), "{:?}", f.actions);
        assert_eq!(f.text, "한국 하나 ");
    }

    #[test]
    fn english_typed_in_hangul_mode_turns_english() {
        for options in [Options::default(), SEQUENTIAL] {
            let mut f = Field::new(Lang::Hangul, options);
            f.keys("read ");
            assert_eq!(f.text, "read ", "{options:?}");
            assert_eq!(f.lang, Lang::Latin);
            let undo = f.session.undo(&f.settings).expect("undo");
            f.apply(&undo);
            assert_eq!(f.lang, Lang::Hangul);
            assert!(!f.text.contains("read"), "{}", f.text);
        }
    }

    #[test]
    fn chords_typed_in_latin_mode_turn_into_hangul() {
        for (typed, options) in [
            ("z+a+r x+f+q ", Options::default()),
            ("r+a+z q+f+x ", Options::default()),
            ("raz qfx ", SEQUENTIAL),
        ] {
            let mut f = Field::new(Lang::Latin, options);
            f.keys(typed);
            assert_eq!(f.shown(), "한 국 ", "{typed}");
            assert_eq!(f.lang, Lang::Hangul);
        }
        // Keys replayed into the engine say which were pressed together.
        let mut f = Field::new(Lang::Latin, Options::default());
        f.keys("z+a+rx+f+q");
        f.keys(" ");
        let replays: Vec<&Action> = f
            .actions
            .iter()
            .filter(|a| a.kind == ActionKind::Replay)
            .collect();
        for a in &replays {
            assert!(
                a.text.starts_with(&format!("z{JOIN}a{JOIN}rx")),
                "{:?}",
                a.text
            );
        }
        assert_eq!(f.shown(), "한국 ");
    }

    #[test]
    fn space_inside_a_chord_ends_the_word_unjudged() {
        let mut f = Field::new(Lang::Hangul, Options::default());
        // Keys that would read as English one after another.
        f.keys("r+e+a+d+ ");
        assert!(f.actions.is_empty(), "{:?}", f.actions);
        assert!(f.session.keys().is_empty());
        // Keys still joining that chord belong to the word that ended.
        f.keys("+z");
        assert!(f.session.keys().is_empty());
        f.typed.clear();
        f.keys("read ");
        assert_eq!(f.lang, Lang::Latin);
        assert!(f.text.ends_with("read "), "{}", f.text);
    }

    #[test]
    fn an_abbreviation_with_a_space_ends_the_word() {
        let mut f = Field::new(Lang::Hangul, Options::default());
        f.keys("z+q");
        // The engine commits it when the chord's keys come up.
        f.session.committed("그는 ");
        assert!(f.session.keys().is_empty());
        f.typed.clear();
        f.text = "그는 ".into();
        f.keys("a+ra+w ");
        assert!(f.actions.is_empty(), "{:?}", f.actions);
        assert_eq!(f.text, "그는 하나 ");
    }

    #[test]
    fn the_symbol_extension_is_left_alone() {
        let mut f = Field::new(Lang::Hangul, Options::default());
        f.keys("reaJ");
        assert!(f.session.keys().is_empty());
        f.keys("q");
        assert!(f.session.keys().is_empty());
        assert!(f.actions.is_empty());
    }

    #[test]
    fn marks_before_english_follow_it() {
        let mut f = Field::new(Lang::Hangul, Options::default());
        f.keys("1; read ");
        assert_eq!(f.text, "1; read ");
        assert_eq!(f.lang, Lang::Latin);
        // The undo brings the marks back too.
        let undo = f.session.undo(&f.settings).expect("undo");
        f.apply(&undo);
        assert!(f.text.starts_with("1> "), "{}", f.text);
        assert!(!f.text.contains("read"), "{}", f.text);
        // After Korean, and before it, they are what they show.
        for (keys, text) in [
            ("r+a+z q+f+x 1; read ", "한 국 1> read "),
            ("1; r+a+z q+f+x ", "1> 한 국 "),
        ] {
            let mut f = Field::new(Lang::Hangul, Options::default());
            f.keys(keys);
            assert_eq!(f.text, text);
        }
        // Nor after the switch key.
        let mut f = Field::new(Lang::Hangul, Options::default());
        f.session.mode_switched(true);
        f.keys("1; read ");
        assert!(f.text.starts_with("1> "), "{}", f.text);
    }

    #[test]
    fn capitals_pressed_one_by_one_are_letters() {
        // J opens the symbol extension.
        let mut f = Field::new(Lang::Hangul, Options::default());
        f.keys("Jazz ");
        assert_eq!(f.text, "Jazz ");
        assert_eq!(f.lang, Lang::Latin);
        for (keys, text) in [
            // An acronym leaves the mode alone: Korean mostly follows.
            ("WEAR ", "WEAR "),
            ("r+a+z WEAR ", "한 WEAR "),
            ("WEARr+a+z ", "WEAR한 "),
            // One sign is a sign, and so is one repeated after Korean (영화;;
            // on fcitx5-semoe's own layout).
            ("A ", "△ "),
            ("q+f+xAA ", "국△△ "),
            ("q+f+xER ", "국ER "),
            ("q+aER ", "가ER "),
            ("r+a+z q+aERe+d ", "한 가ER이 "),
        ] {
            let mut f = Field::new(Lang::Hangul, Options::default());
            f.keys(keys);
            assert_eq!(f.text, text);
            assert_eq!(f.lang, Lang::Hangul, "{keys}");
        }
    }

    #[test]
    fn a_pause_turns_capitals_pressed_one_by_one_into_letters() {
        for (keys, text) in [
            ("WEAR⏸", "WEAR"),
            ("WE⏸AR ", "WEAR "),
            ("W⏸E⏸A⏸R⏸ ", "WEAR "),
            ("W2E⏸ ", "W2E "),
            ("WE⏸2 ", "WE2 "),
            ("WEA⏸r+a+z ", "WEA한 "),
            ("r+a+z WE⏸A ", "한 WEA "),
            // Signs stay signs.
            ("A⏸ ", "△ "),
            ("q+f+xAA⏸ ", "국△△ "),
        ] {
            let mut f = Field::new(Lang::Hangul, Options::default());
            for key in keys.split_inclusive('⏸') {
                f.keys(key.trim_end_matches('⏸'));
                if key.ends_with('⏸')
                    && let Some(action) = f.session.pause(f.lang, &f.settings, &f.learned)
                {
                    f.apply(&action);
                }
            }
            assert_eq!(f.shown(), text, "{keys}");
            assert_eq!(f.lang, Lang::Hangul, "{keys}");
        }
    }

    #[test]
    fn letters_rolled_into_a_chord_still_turn_english() {
        for keys in ["re+ad ", "1; rea+d "] {
            let mut f = Field::new(Lang::Hangul, Options::default());
            f.keys(keys);
            assert!(f.text.ends_with("read "), "{keys}: {}", f.text);
        }
    }

    #[test]
    fn a_word_the_engine_typed_otherwise_is_left_alone() {
        let mut f = Field::new(Lang::Hangul, SEQUENTIAL);
        for key in "read".chars() {
            f.session.key(key, Lang::Hangul, &f.settings, &f.learned);
        }
        // Not what the keys say.
        f.session.committed("흐");
        let action = f.session.key(' ', Lang::Hangul, &f.settings, &f.learned);
        assert_eq!(action.kind, ActionKind::None);
    }
}
