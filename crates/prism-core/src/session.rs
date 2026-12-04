//! Per-input-field typing state. The input method frontend reports keys and
//! commits; the session answers with actions to apply.

use std::collections::{HashMap, HashSet};

use crate::detect::{Detector, Judgement, Lang, Langs, Pairs};
use crate::layout::Layouts;
use crate::lexicon::Lexicon;
use crate::romaji;
use crate::snippet::{self, LocalTime};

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
    pub learn_after_reverts: u32,
    pub never_convert: HashSet<String>,
    /// Words with the language they should end up in, written in that language.
    pub words: HashMap<String, Lang>,
    /// Words learned from typing (see `TypedWords`), counted as dictionary words.
    pub user_words: HashMap<String, Lang>,
    /// Starts a snippet name; `None` turns snippets off. Snippets work even
    /// when conversion is off.
    pub snippet_prefix: Option<char>,
    /// Snippet names, typed in either mode, and their text with variables.
    pub snippets: HashMap<String, String>,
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
            learn_after_reverts: 3,
            never_convert: HashSet::new(),
            words: HashMap::new(),
            user_words: HashMap::new(),
            snippet_prefix: Some(';'),
            snippets: HashMap::new(),
            clock: LocalTime::utc_now,
        }
    }
}

/// Words the user reverted, with how many times.
#[derive(Debug, Clone, Default)]
pub struct Learned {
    counts: HashMap<String, u32>,
}

impl Learned {
    pub fn parse(text: &str) -> Self {
        let counts = text
            .lines()
            .filter_map(|line| {
                let (keys, n) = line.split_once('\t')?;
                Some((keys.to_string(), n.trim().parse().ok()?))
            })
            .collect();
        Learned { counts }
    }

    pub fn serialize(&self) -> String {
        let mut entries: Vec<_> = self.counts.iter().collect();
        entries.sort();
        entries.iter().map(|(k, n)| format!("{k}\t{n}\n")).collect()
    }

    pub fn record(&mut self, keys: &str) {
        *self.counts.entry(keys.to_string()).or_default() += 1;
    }

    pub fn count(&self, keys: &str) -> u32 {
        self.counts.get(keys).copied().unwrap_or(0)
    }

    pub fn remove(&mut self, keys: &str) {
        self.counts.remove(keys);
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
}

impl TypedWords {
    /// Uses before a word counts as known, unless the settings say otherwise.
    pub const KNOWN_AFTER: u32 = 2;
    /// The count a word added by hand gets: known whatever the setting.
    pub const ADDED: u32 = 1_000_000;
    const MAX: usize = 2_000;

    pub fn parse(text: &str) -> Self {
        let counts = text
            .lines()
            .filter_map(|line| {
                let mut parts = line.split('\t');
                let word = parts.next()?.trim();
                let lang = match parts.next()?.trim() {
                    "en" => Lang::Latin,
                    "ko" => Lang::Hangul,
                    _ => return None,
                };
                let n = parts.next()?.trim().parse().ok()?;
                (!word.is_empty()).then(|| (word.to_string(), (lang, n)))
            })
            .collect();
        TypedWords { counts }
    }

    pub fn serialize(&self) -> String {
        let mut entries: Vec<_> = self.counts.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        entries
            .iter()
            .map(|(w, (lang, n))| {
                let code = if *lang == Lang::Hangul { "ko" } else { "en" };
                format!("{w}\t{code}\t{n}\n")
            })
            .collect()
    }

    /// Counts a use. Returns true when the word just became known, after
    /// `after` uses.
    pub fn record(&mut self, word: &str, lang: Lang, after: u32) -> bool {
        if !self.counts.contains_key(word) && self.counts.len() >= Self::MAX {
            // Make room by dropping a word seen once.
            if let Some(rare) = self
                .counts
                .iter()
                .find(|(_, (_, n))| *n < after)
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
        }
        entry.1 = entry.1.saturating_add(1);
        entry.1 == after.max(1)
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
    }

    pub fn clear(&mut self) {
        self.counts.clear();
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
}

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
    bridged: u8,
}

/// At most this many English words may sit between held words and the
/// Korean word that flips them (Chat GPT is two).
const MAX_BRIDGED: u8 = 3;

/// At most this many ambiguous words in a row wait for a clear word.
const MAX_HELD_WORDS: usize = 6;

impl Held {
    /// Keeps waiting past `word`, an English word typed after held English
    /// that may be Korean. When the held words flip, it flips to `korean` if
    /// that is a Korean word too (vhs, 폰), or stays as typed (github).
    fn bridge(self, word: &str, korean: Option<String>, trailing: char) -> Held {
        let alt_word = korean.unwrap_or_else(|| word.to_string());
        Held {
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

    /// The held words followed by `next`, when both wait for the same language.
    fn then(self, next: Held) -> Held {
        let joinable = self.lang == next.lang
            && self.alt.lang == next.alt.lang
            && !self.kana_pending
            && !next.kana_pending
            && self.words < MAX_HELD_WORDS;
        if !joinable {
            return next;
        }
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
    },
    Undo {
        keys: String,
    },
    /// A fix of an earlier word that can't be undone.
    Retro,
}

#[derive(Debug, Default)]
pub struct Session {
    /// Every key since the last space, digits and punctuation included, for
    /// phrases that span them (G-스팟, 몰?루).
    token: String,
    /// Something in the token already converted, so the field no longer
    /// shows it as typed.
    token_converted: bool,
    /// True once a word ended since the last reset, so the session knows its
    /// own context; until then the text before the cursor stands in.
    context_known: bool,
    /// The language most recent words before the cursor are in (lines above
    /// included), for words the previous word can't decide (CLI 모드).
    doc_lang: Option<Lang>,
    /// The previous word was an acronym, which says nothing about language.
    after_acronym: bool,
    /// The next word starts inside a word already on screen (typing into
    /// 단만), with the language of the letters next to the cursor.
    inside_word: Option<Option<Lang>>,
    keys: String,
    start_lang: Option<Lang>,
    /// Text of the current word that is visible in the application.
    screen: String,
    code: bool,
    dirty: bool,
    locked: bool,
    attached: bool,
    snippet: bool,
    /// Mode the word started in, when it was converted mid-word.
    midword_from: Option<Lang>,
    /// Keys at the start of the word that stay English before a Korean
    /// particle (`keyboard` in keyboard가).
    stem: usize,
    /// A romaji input method may still hold earlier text in its preedit.
    kana_composing: bool,
    held: Option<Held>,
    /// The field asks for no conversion, such as an email address field.
    conversion_off: bool,
    /// Language of the previous word, when it was clear.
    prev_lang: Option<Lang>,
    last: Option<LastConversion>,
    pending: Option<Pending>,
    /// `before → after` for the pending conversion.
    pending_hint: Option<String>,
    /// `before → after` for the conversion just applied, until taken.
    hint: Option<String>,
    /// A word in no dictionary kept as typed; it counts once the next word
    /// starts, or, when it is held for context, once the next word ends
    /// without flipping it.
    kept: Option<Kept>,
    /// A kept word the user moved on from, until taken.
    typed: Option<(String, Lang)>,
}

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

/// True for an acronym such as CLI or API: two or more capitals.
fn is_acronym(word: &str) -> bool {
    word.chars().count() >= 2 && word.chars().all(|c| c.is_ascii_uppercase())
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

/// What an action's `text` should be to produce `keys` in `lang`.
fn replay_text(keys: &str, lang: Lang, layouts: &Layouts) -> String {
    match lang {
        Lang::Kana => layouts.latin.text(keys),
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
        self.screen.chars().count()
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
        self.code = false;
        self.dirty = false;
        self.locked = false;
        self.snippet = false;
        self.midword_from = None;
        self.stem = 0;
    }

    /// Forgets everything, e.g. after a click, focus change, or cursor key.
    pub fn reset(&mut self) {
        self.end_word();
        self.attached = false;
        self.kana_composing = false;
        self.held = None;
        self.prev_lang = None;
        self.token.clear();
        self.after_acronym = false;
        self.context_known = false;
        self.last = None;
        self.pending = None;
        self.kept = None;
    }

    /// Takes the language of the word before the cursor as the previous
    /// word's, when the session has no context of its own, e.g. after a click
    /// into an existing sentence. `before` and `after` are the text around
    /// the cursor; only `before` is used, since text after the cursor is
    /// more often stale or a hidden buffer's (VS Code). Typing right after a
    /// letter edits that word, so it takes the letter's language.
    pub fn seed_context(&mut self, before: &str, _after: &str) {
        if self.keys.is_empty() {
            self.doc_lang = text_majority(before);
        }
        if self.context_known || !self.keys.is_empty() || self.held.is_some() {
            self.inside_word = None;
            return;
        }
        let neighbor = before.chars().next_back().filter(|c| c.is_alphanumeric());
        self.inside_word = neighbor.map(|c| text_lang(&c.to_string()));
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

    /// A word in no dictionary that was typed and kept, once.
    pub fn take_typed_word(&mut self) -> Option<(String, Lang)> {
        self.typed.take()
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
        settings.enabled && !self.conversion_off
    }

    /// Keeps the first `chars` of the visible text, after the frontend
    /// committed text that stays part of the word.
    pub fn set_on_screen(&mut self, chars: usize) {
        if chars != self.on_screen() {
            self.screen = self.screen.chars().take(chars).collect();
        }
    }

    /// Reports text the input method committed for this field.
    pub fn committed(&mut self, text: &str) {
        if let Some(h) = self.held.as_mut().filter(|h| h.kana_pending) {
            h.screen = text.to_string();
            h.shown_text = text.to_string();
            h.kana_pending = false;
            return;
        }
        // Only Hangul is composed by the engine; Latin letters are counted from
        // the keys, and a romaji engine commits earlier text, never this word.
        // Some frontends also deliver unused keys such as Space as late commits,
        // which belong to no word.
        if self.start_lang == Some(Lang::Hangul) {
            self.screen
                .extend(text.chars().filter(|&c| crate::hangul::is_hangul(c)));
        }
    }

    /// Reports a manual input method switch.
    pub fn mode_switched(&mut self) {
        // A snippet name reads the same in any mode, so it still expands.
        if !self.keys.is_empty() && !self.snippet {
            self.dirty = true;
        }
        self.last = None;
        // Between words, held words still wait: 한/영 then a clear word may
        // decide them (so github, 한/영, 에서).
        if !self.keys.is_empty() {
            self.held = None;
        }
        self.prev_lang = None;
        self.kept = None;
    }

    /// Reports Backspace. `preedit_empty` tells whether the engine had no preedit.
    pub fn backspace(&mut self, lang: Lang, preedit_empty: bool) {
        self.last = None;
        if self.keys.is_empty() {
            self.attached = false;
            self.held = None;
            self.kept = None;
            return;
        }
        if lang == Lang::Hangul && preedit_empty {
            self.dirty = true;
            self.screen.pop();
            return;
        }
        // Backspace removes a whole kana, so the keys no longer match.
        if lang == Lang::Kana {
            self.dirty = true;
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
        let action = self.key_inner(physical, lang, settings, learned);
        if action.kind != ActionKind::None {
            self.token_converted = true;
        }
        if matches!(physical, ' ' | '\n' | '\t') {
            self.token_converted = false;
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
        if !self.converting(settings) && settings.snippet_prefix.is_none() {
            self.reset();
            return Action::none();
        }
        if matches!(physical, ' ' | '\n' | '\t') {
            if let Some(action) = self.finish_token(physical, lang, settings) {
                return action;
            }
            self.token.clear();
        } else {
            self.token.push(physical);
        }
        let class = classify(physical, lang, &settings.layouts);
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
            if self.start_lang.is_none() {
                self.start_lang = Some(lang);
                self.attached = false;
            }
            self.code = true;
            if lang != Lang::Kana {
                self.screen.push(typed(physical, lang, &settings.layouts));
            }
            return Action::none();
        }
        // A romaji engine would compose the prefix and name itself.
        if self.keys.is_empty()
            && !self.code
            && lang != Lang::Kana
            && settings.snippet_prefix == Some(ch)
        {
            self.last = None;
            self.start_lang = Some(lang);
            self.snippet = true;
            self.screen = ch.to_string();
            return Action::none();
        }
        self.boundary(ch, lang, settings, learned)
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
        let r = romaji::reading(&settings.layouts.latin.text(&self.keys));
        r.invalid == 0 && r.pending.is_empty() && !r.kana.is_empty()
    }

    fn letter(&mut self, ch: char, lang: Lang, settings: &Settings, learned: &Learned) -> Action {
        let counts_now = match lang {
            Lang::Latin => true,
            Lang::Hangul => !settings.layouts.korean.is_jamo_key(ch),
            Lang::Kana => false,
        };
        self.last = None;
        if self.keys.is_empty() && !self.snippet {
            if let Some(k) = self.kept.take_if(|k| !k.held) {
                self.typed = Some((k.word, k.lang));
            }
            if self.start_lang.is_none() {
                self.screen.clear();
            }
            self.start_lang = Some(lang);
            // Typing into a word already on screen: its letters say the
            // language (어 into 단만 from Latin mode is Korean).
            if let Some(Some(target)) = self.inside_word.take()
                && target != lang
                && target != Lang::Kana
                && lang != Lang::Kana
                && self.converting(settings)
                && settings.langs.has(target)
                && settings.pairs.allows(lang, target)
            {
                return self.midword(Some(ch), lang, target, settings);
            }
            self.code |= self.attached && settings.protect_code;
            self.attached = false;
            // Converting would also discard what the preedit holds before this word.
            self.dirty |= lang == Lang::Kana && self.kana_composing;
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
            && romaji::reading(&settings.layouts.latin.text(&candidate)).invalid > 0
        {
            let target = detector(settings)
                .judge_word(&candidate, Lang::Kana)
                .map_or(from, |j| j.lang);
            if target != Lang::Kana {
                return self.midword(Some(ch), lang, target, settings);
            }
        }
        let blocked = self.dirty
            || self.code
            || self.locked
            || self.snippet
            || !self.converting(settings)
            || self.phrase_ahead(settings);
        if settings.midword && !blocked && candidate.len() >= settings.midword_min_keys {
            let learned_here = settings
                .words
                .get(&detector(settings).reading(&candidate, lang))
                == Some(&lang);
            if !learned_here
                && !is_excluded(&candidate, settings, learned)
                && let Some(target) = detector(settings).judge_prefix(&candidate, lang)
            {
                return self.midword(Some(ch), lang, target, settings);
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
            && !is_excluded(&candidate, settings, learned)
            && let Some(stem) = detector(settings).particle_prefix(&candidate)
        {
            return self.particle(ch, stem, settings);
        }
        self.keys.push(ch);
        if counts_now {
            self.screen.push(typed(ch, lang, &settings.layouts));
        }
        Action::none()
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
        };
        let before = layouts.text(&keys, lang);
        let (action, hint) = match target {
            Lang::Hangul | Lang::Kana => (
                Action {
                    kind: ActionKind::Replay,
                    lang: target,
                    text: replay_text(&keys, target, &layouts),
                    delete: None,
                    pass_key: false,
                    on_screen_after: None,
                    expect: self.screen.clone(),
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
                    },
                    format!("{before} → {text}"),
                )
            }
        };
        self.pending_hint = Some(hint);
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
        });
        action
    }

    /// Typing paused in the middle of a word: judges the word as if Space
    /// ended it and converts it the way a mid-word switch does, so typing can
    /// go on in the new mode.
    pub fn pause(&mut self, lang: Lang, settings: &Settings, learned: &Learned) -> Option<Action> {
        if self.keys.chars().count() < 2
            || self.pending.is_some()
            || self.dirty
            || self.code
            || self.locked
            || self.snippet
            || self.start_lang != Some(lang)
            || !self.converting(settings)
            || is_excluded(&self.keys, settings, learned)
        {
            return None;
        }
        let target = match self
            .user_word(settings)
            .filter(|&t| settings.pairs.allows(lang, t))
        {
            Some(target) => target,
            None => {
                let j = detector(settings).judge_word(&self.keys, lang)?;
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
        });
        Action {
            kind: ActionKind::Replay,
            lang: Lang::Hangul,
            text: tail,
            delete: Some(expect.chars().count()),
            pass_key: false,
            on_screen_after: None,
            expect,
        }
    }

    /// The current word as shown in `lang`, with an English stem kept.
    fn shown(&self, lang: Lang, layouts: &Layouts) -> String {
        let (stem, rest) = self.keys.split_at(self.stem);
        format!("{}{}", layouts.latin.text(stem), layouts.text(rest, lang))
    }

    fn boundary(&mut self, ch: char, lang: Lang, settings: &Settings, learned: &Learned) -> Action {
        self.last = None;
        // Inside what may be a phrase with punctuation (몰?루), nothing
        // converts and held words keep waiting for the space.
        if !matches!(ch, ' ' | '\n' | '\t') && self.phrase_ahead(settings) {
            self.end_word();
            return Action::none();
        }
        if !self.keys.is_empty() {
            self.context_known = true;
        }
        // Space converts and Enter commits; other keys join the preedit.
        let composing = lang == Lang::Kana && !matches!(ch, ' ' | '\n' | '\t');
        let convertible = !self.keys.is_empty()
            && (self.snippet || self.converting(settings))
            && !self.dirty
            && !self.code
            && !self.locked
            && (ch != '\n' || settings.convert_on_enter);
        let mut user = None;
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
        } else if !convertible {
            // A word that switched to English mid-word may still end in a
            // Korean particle (mac에서는).
            let switched = self.locked
                && self.midword_from.is_some()
                && lang == Lang::Latin
                && self.stem == 0
                && !self.dirty
                && !self.code
                && !self.snippet
                && self.converting(settings)
                && (ch != '\n' || settings.convert_on_enter);
            switched
                .then(|| detector(settings).particle_split(&self.keys))
                .flatten()
                .map(|j| (j.text, j.lang))
        } else if self.snippet {
            self.snippet_text(settings).map(|text| (text, lang))
        } else if let Some(target) = self
            .user_word(settings)
            .filter(|&t| settings.pairs.allows(lang, t))
        {
            user = Some(target);
            (target != lang).then(|| (self.text_in(target, settings), target))
        } else if is_excluded(&self.keys, settings, learned) {
            None
        } else {
            detector(settings)
                .judge_word(&self.keys, lang)
                .filter(|j| !settings.never_convert.contains(&j.text))
                .map(|j| (j.text, j.lang))
        };
        // A word that reads well in two languages follows the previous word.
        if judgement.is_none()
            && phrase.is_none()
            && user.is_none()
            && convertible
            && !self.snippet
            && !is_excluded(&self.keys, settings, learned)
            && let Some(prev) = self
                .prev_lang
                .or(self.doc_lang.filter(|_| self.after_acronym))
            && prev != lang
            && prev != Lang::Kana
            && let Some(alt) = detector(settings).alternative(&self.keys, lang)
            && alt.lang == prev
        {
            judgement = Some((alt.text, alt.lang));
        }
        let attached = CODE_PUNCTUATION.contains(ch);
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
            return action;
        }
        // A held word that the word after it left alone was meant as typed.
        if let Some(k) = prior.filter(|k| k.held) {
            self.typed = Some((k.word, k.lang));
        }
        let final_lang = judgement.as_ref().map_or(lang, |(_, target)| *target);
        let confident = user.is_some()
            || judgement.is_some()
            || (convertible && detector(settings).is_confident(&self.keys, lang));
        // An acronym (CLI, API) is as common in Korean text as in English,
        // so it says nothing about the next word.
        let acronym =
            final_lang == Lang::Latin && is_acronym(&settings.layouts.latin.text(&self.keys));
        let prev_lang = (ch == ' ' && confident && !acronym).then_some(final_lang);
        let after_acronym = ch == ' ' && acronym;
        let held = match user {
            // A learned word can still be flipped by the next word.
            Some(_) if ch == ' ' => self.hold_user_word(final_lang, judgement.as_ref(), settings),
            _ if convertible && !self.snippet && judgement.is_none() && ch == ' ' => {
                self.hold(lang, settings)
            }
            _ => None,
        };
        let kept = (judgement.is_none()
            && user.is_none()
            && convertible
            && !self.snippet
            && matches!(ch, ' ' | '\n'))
        .then(|| self.unknown_word(lang, settings))
        .flatten()
        .map(|(word, lang)| Kept {
            word,
            lang,
            held: held.is_some(),
        });
        let Some((text, target)) = judgement else {
            // A word converted mid-word stays undoable until the next key.
            let undo = match self.midword_from {
                Some(from) if !self.dirty && !self.keys.is_empty() => Some(LastConversion {
                    keys: self.keys.clone(),
                    original_text: settings.layouts.text(&self.keys, from),
                    original_lang: from,
                    screen: shown_after(&self.shown(lang, &settings.layouts), lang, ch),
                    trailing: ch.to_string(),
                    midword: false,
                }),
                _ => None,
            };
            // One English word may sit between held words and the clear
            // Korean word that flips them (내 github 에서).
            let bridge = (ch == ' '
                && lang == Lang::Latin
                && convertible
                && !self.snippet
                && !self.code
                && self.keys.chars().all(|c| c.is_ascii_alphabetic()))
            .then(|| {
                let typed = settings.layouts.latin.text(&self.keys);
                let korean = detector(settings).bridge_reading(&self.keys);
                (typed, korean)
            });
            self.end_word();
            self.last = undo;
            self.kept = kept;
            // Ambiguous words in a row wait together for a clear word.
            self.held = match (self.held.take(), held) {
                (Some(prior), Some(next)) => Some(prior.then(next)),
                (Some(prior), None)
                    if prior.lang == Lang::Latin
                        && prior.alt.lang == Lang::Hangul
                        && prior.bridged < MAX_BRIDGED
                        && !prior.kana_pending =>
                {
                    bridge.map(|(word, korean)| prior.bridge(&word, korean, ch))
                }
                (_, next) => next,
            };
            self.prev_lang = prev_lang;
            self.after_acronym = after_acronym;
            self.attached = attached;
            self.kana_composing = composing;
            return Action::none();
        };
        self.held = held;
        self.prev_lang = prev_lang;
        self.after_acronym = after_acronym;
        let original_text = if self.snippet {
            format!(
                "{}{}",
                settings.snippet_prefix.unwrap_or_default(),
                settings.layouts.text(&self.keys, lang)
            )
        } else {
            settings.layouts.text(&self.keys, lang)
        };
        let shown = match target {
            Lang::Kana => romaji::reading(&text).complete().unwrap_or_default(),
            _ => text.clone(),
        };
        self.pending_hint = (!self.snippet).then(|| format!("{original_text} → {shown}"));
        let last = LastConversion {
            keys: self.keys.clone(),
            original_text,
            original_lang: lang,
            screen: shown_after(&shown, target, ch),
            trailing: ch.to_string(),
            midword: false,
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
            pass_key: true,
            on_screen_after: None,
            expect: self.screen.clone(),
        }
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
        (clean && !detector(settings).is_word(&self.keys, lang)).then_some((word, lang))
    }

    /// The expansion of the snippet name typed so far, with its variables
    /// filled. Names match as typed in Latin or Hangul mode.
    fn snippet_text(&self, settings: &Settings) -> Option<String> {
        let l = settings.layouts;
        let template = settings
            .snippets
            .get(&l.latin.text(&self.keys))
            .or_else(|| settings.snippets.get(&l.korean.compose(&self.keys).text))?;
        Some(snippet::render(template, &(settings.clock)()))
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
            Some(prev) if prev != wanted && d.is_word(&self.keys, prev) => Some(prev),
            _ => Some(wanted),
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
        if lang == Lang::Kana || !self.converting(settings) || self.snippet {
            return None;
        }
        let layouts = &settings.layouts;
        let d = detector(settings);
        // English joined by hyphens typed in Hangul mode (en-extra as
        // 두-ㄷㅌㅅㄱㅁ): code protection kept each part as typed.
        let hyphenated = lang == Lang::Hangul
            && !self.token_converted
            && settings.pairs.allows(Lang::Hangul, Lang::Latin)
            && d.hyphenated_english(&self.token);
        let phrase: String = match d.token_phrase(&self.token) {
            Some(p) => p.to_string(),
            None if hyphenated => layouts.latin.text(&self.token),
            None => return None,
        };
        let phrase = phrase.as_str();
        let target = if hyphenated {
            Lang::Latin
        } else {
            Lang::Hangul
        };
        let shown = token_text(&self.token, lang, layouts);
        if shown == phrase {
            return None;
        }
        let ends_composing = lang == Lang::Hangul
            && self
                .token
                .chars()
                .next_back()
                .is_some_and(|k| layouts.korean.is_jamo_key(k));
        let mut on_screen = shown.clone();
        if ends_composing {
            on_screen.pop();
        }
        // The phrase is clearly Korean, so a held word meant in Korean flips
        // with it (그 G-스팟).
        let (before, before_shown) = match self.take_held(target) {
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
        };
        self.pending_hint = Some(format!("{original} → {text}"));
        self.pending = Some(Pending::Boundary { last });
        self.held = None;
        self.prev_lang = Some(target);
        self.context_known = true;
        Some(Action {
            kind: ActionKind::Commit,
            lang: target,
            text,
            delete: Some(on_screen.chars().count()),
            expect: on_screen,
            pass_key: true,
            on_screen_after: None,
        })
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
        if shown_lang == Lang::Kana {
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
            kana_pending: false,
            words: 1,
            bridged: 0,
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

    /// Holds the current word when another language reads it as a common word too.
    fn hold(&self, lang: Lang, settings: &Settings) -> Option<Held> {
        let alt = detector(settings).alternative(&self.keys, lang)?;
        let shown_text = settings.layouts.text(&self.keys, lang);
        let kana = lang == Lang::Kana;
        Some(Held {
            lang,
            screen: if kana {
                String::new()
            } else {
                format!("{shown_text} ")
            },
            shown_text,
            alt,
            trailing: ' ',
            kana_pending: kana,
            words: 1,
            bridged: 0,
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
        let h = self.take_held(target)?;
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
            screen: shown_after(&text, target, ch),
            trailing: ch.to_string(),
            midword: false,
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
            pass_key: true,
            on_screen_after: None,
        })
    }

    /// Reports the language toggle key. Returns an action that reverts the
    /// conversion that just happened, if any.
    pub fn undo(&mut self, settings: &Settings) -> Option<Action> {
        let last = self.last.take()?;
        // An undo says the words around it are not a guide.
        self.prev_lang = None;
        self.held = None;
        self.pending = Some(Pending::Undo {
            keys: last.keys.clone(),
        });
        let layouts = &settings.layouts;
        let to_kana = last.original_lang == Lang::Kana;
        let kind = if to_kana {
            ActionKind::Replay
        } else {
            ActionKind::Commit
        };
        if last.midword {
            return Some(Action {
                kind,
                lang: last.original_lang,
                text: if to_kana {
                    replay_text(&self.keys, Lang::Kana, layouts)
                } else {
                    layouts.text(&self.keys, last.original_lang)
                },
                delete: None,
                pass_key: false,
                on_screen_after: None,
                expect: self.screen.clone(),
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
            pass_key: false,
            on_screen_after: None,
        })
    }

    /// Confirms that the frontend applied the last action. Returns keys that
    /// were reverted, so the caller can update and persist `Learned`.
    pub fn applied(&mut self) -> Option<String> {
        let hint = self.pending_hint.take();
        match self.pending.take()? {
            Pending::Boundary { last } => {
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
            } => {
                self.hint = hint;
                self.keys.extend(key);
                self.stem = stem;
                self.midword_from = Some(last.original_lang);
                self.start_lang = Some(lang);
                self.locked = true;
                self.screen = screen;
                self.last = Some(last);
                None
            }
            Pending::Retro => {
                self.end_word();
                None
            }
            Pending::Undo { keys } => {
                if self.keys.is_empty() {
                    self.end_word();
                } else {
                    self.dirty = true;
                    self.screen.clear();
                }
                Some(keys)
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

fn is_excluded(keys: &str, settings: &Settings, learned: &Learned) -> bool {
    if learned.count(keys) >= settings.learn_after_reverts {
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
        || romaji::reading(&l.latin.text(keys))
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
            match action.kind {
                ActionKind::Commit => self.text.push_str(&action.text),
                ActionKind::Replay => self.text.push_str(&hangul::compose(&action.text).text),
                ActionKind::None => {}
            }
            if let Some(keys) = self.session.applied() {
                self.learned.record(&keys);
            }
        }

        // Simulates a Latin field. Hangul output is committed whole at boundaries.
        pub(super) fn type_latin(&mut self, input: &str) {
            for ch in input.chars() {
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
            actions("so I did go to the end ", Lang::Hangul),
            [(ActionKind::Commit, "so I did go to the".into(), Some(10))]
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
        f.type_latin("dkssud ");
        let undo = f.session.undo(&f.settings).expect("undo");
        f.apply(undo);
        assert_eq!(f.text, "dkssud ");
        assert_eq!(f.lang, Lang::Latin);
        f.type_latin("dkssud ");
        assert_eq!(f.text, "dkssud dkssud ");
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
            .insert("sig".into(), "Best regards".into());
        f.type_latin(";sig ");
        assert_eq!(f.text, "Best regards ");
    }

    #[test]
    fn snippets_fill_variables_and_work_without_conversion() {
        let mut f = Field::new(Lang::Latin);
        f.settings.enabled = false;
        f.settings.clock = || crate::snippet::LocalTime::from_unix(1_709_647_629);
        f.settings
            .snippets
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
                    snippet_prefix: Some('!'),
                    ..Settings::default()
                };
                settings
                    .snippets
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
        let mut settings = Settings {
            snippet_prefix: Some('!'),
            ..Settings::default()
        };
        settings
            .snippets
            .insert("이메일".into(), "me@example.com".into());
        for ch in "!dlapdlf".chars() {
            s.key(ch, Lang::Latin, &settings, &learned);
        }
        s.mode_switched();
        let a = s.key(' ', Lang::Hangul, &settings, &learned);
        assert_eq!(
            (a.kind, a.text.as_str(), a.expect.as_str()),
            (ActionKind::Commit, "me@example.com", "!dlapdlf")
        );
    }

    #[test]
    fn conversion_off_fields_still_expand_snippets() {
        let mut f = Field::new(Lang::Latin);
        f.session.set_conversion_off(true);
        f.settings
            .snippets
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
        with_snippet.snippets.insert("sig".into(), "Best".into());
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
        for ch in "qj niri hello ".chars() {
            s.key(ch, Lang::Latin, &settings, &learned);
            typed.extend(s.take_typed_word());
        }
        // `hello` is in the dictionary; `niri` counts once a next word starts,
        // and `qj`, which 버 could flip, once the next word leaves it alone.
        assert_eq!(
            typed,
            [
                ("qj".to_string(), Lang::Latin),
                ("niri".to_string(), Lang::Latin)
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
        s.backspace(Lang::Latin, true);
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
        assert_eq!(actions[0].text, "sodl", "{actions:?}");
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
    fn next_word_decides_an_unknown_word() {
        let mut s = Session::new();
        let settings = Settings::default();
        // 개빡친 is in no list (개빡침 is now a hand-kept word).
        let actions = type_keys(&mut s, "roQkrcls dkssud ", Lang::Latin, &settings);
        let last = actions.last().expect("fix");
        assert_eq!(last.text, "개빡친 안녕", "{actions:?}");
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
}
