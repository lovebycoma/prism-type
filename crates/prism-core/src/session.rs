//! Per-input-field typing state. The input method frontend reports keys and
//! commits; the session answers with actions to apply.

use std::collections::{HashMap, HashSet};

use crate::detect::{Detector, Judgement, Lang, Langs};
use crate::layout::Layouts;
use crate::lexicon::Lexicon;
use crate::romaji;

#[derive(Debug, Clone)]
pub struct Settings {
    pub enabled: bool,
    pub layouts: Layouts,
    /// Languages whose input methods are in the active fcitx5 group.
    pub langs: Langs,
    pub midword: bool,
    pub midword_min_keys: usize,
    pub convert_on_enter: bool,
    pub protect_code: bool,
    pub learn_after_reverts: u32,
    pub never_convert: HashSet<String>,
    pub snippet_prefix: Option<char>,
    pub snippets: HashMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            enabled: true,
            layouts: Layouts::default(),
            langs: Langs::default(),
            midword: true,
            midword_min_keys: 3,
            convert_on_enter: true,
            protect_code: true,
            learn_after_reverts: 3,
            never_convert: HashSet::new(),
            snippet_prefix: Some(';'),
            snippets: HashMap::new(),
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
        }
    }
}

#[derive(Debug, Clone)]
struct LastConversion {
    keys: String,
    original_text: String,
    original_lang: Lang,
    /// Chars to delete when undoing, trailing key included.
    delete: usize,
    trailing: String,
    midword: bool,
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
    /// Chars on screen for the word and its trailing key.
    shown: usize,
    /// The word still sits in a romaji engine; `shown` is known once it commits.
    kana_pending: bool,
}

#[derive(Debug, Clone)]
enum Pending {
    Boundary {
        last: LastConversion,
    },
    Midword {
        last: LastConversion,
        key: char,
        lang: Lang,
    },
    Undo {
        keys: String,
    },
    /// A fix of an earlier word that can't be undone.
    Retro,
}

#[derive(Debug, Default)]
pub struct Session {
    keys: String,
    start_lang: Option<Lang>,
    on_screen: usize,
    code: bool,
    dirty: bool,
    locked: bool,
    attached: bool,
    snippet: bool,
    /// Mode the word started in, when it was converted mid-word.
    midword_from: Option<Lang>,
    /// A romaji input method may still hold earlier text in its preedit.
    kana_composing: bool,
    held: Option<Held>,
    last: Option<LastConversion>,
    pending: Option<Pending>,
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

fn detector(settings: &Settings) -> Detector<'static> {
    Detector::new(Lexicon::global(), settings.layouts).with_langs(settings.langs)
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
        self.on_screen
    }

    fn end_word(&mut self) {
        self.keys.clear();
        self.start_lang = None;
        self.on_screen = 0;
        self.code = false;
        self.dirty = false;
        self.locked = false;
        self.snippet = false;
        self.midword_from = None;
    }

    /// Forgets everything, e.g. after a click, focus change, or cursor key.
    pub fn reset(&mut self) {
        self.end_word();
        self.attached = false;
        self.kana_composing = false;
        self.held = None;
        self.last = None;
        self.pending = None;
    }

    pub fn set_on_screen(&mut self, chars: usize) {
        self.on_screen = chars;
    }

    /// Reports text the input method committed for this field.
    pub fn committed(&mut self, text: &str) {
        if let Some(h) = self.held.as_mut().filter(|h| h.kana_pending) {
            h.shown = text.chars().count();
            h.shown_text = text.to_string();
            h.kana_pending = false;
            return;
        }
        // A romaji input method commits earlier text, never the current word.
        if self.start_lang.is_some_and(|l| l != Lang::Kana) {
            self.on_screen += text.chars().count();
        }
    }

    /// Reports a manual input method switch.
    pub fn mode_switched(&mut self) {
        if !self.keys.is_empty() {
            self.dirty = true;
        }
        self.last = None;
        self.held = None;
    }

    /// Reports Backspace. `preedit_empty` tells whether the engine had no preedit.
    pub fn backspace(&mut self, lang: Lang, preedit_empty: bool) {
        self.last = None;
        if self.keys.is_empty() {
            self.attached = false;
            self.held = None;
            return;
        }
        if lang == Lang::Hangul && preedit_empty {
            self.dirty = true;
            self.on_screen = self.on_screen.saturating_sub(1);
            return;
        }
        // Backspace removes a whole kana, so the keys no longer match.
        if lang == Lang::Kana {
            self.dirty = true;
            return;
        }
        self.keys.pop();
        if lang == Lang::Latin {
            self.on_screen = self.on_screen.saturating_sub(1);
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
        self.pending = None;
        if !settings.enabled {
            self.reset();
            return Action::none();
        }
        let class = classify(physical, lang, &settings.layouts);
        let ch = match class {
            KeyClass::Word => return self.letter(physical, lang, settings, learned),
            KeyClass::Digit => physical,
            KeyClass::Other(typed) => typed,
        };
        if matches!(class, KeyClass::Digit) {
            self.last = None;
            if self.start_lang.is_none() {
                self.start_lang = Some(lang);
                self.attached = false;
            }
            self.code = true;
            self.on_screen += 1;
            return Action::none();
        }
        if self.keys.is_empty() && !self.code && settings.snippet_prefix == Some(ch) {
            self.last = None;
            self.start_lang = Some(lang);
            self.snippet = true;
            self.on_screen = 1;
            return Action::none();
        }
        self.boundary(ch, lang, settings, learned)
    }

    fn letter(&mut self, ch: char, lang: Lang, settings: &Settings, learned: &Learned) -> Action {
        let counts_now = match lang {
            Lang::Latin => true,
            Lang::Hangul => !settings.layouts.korean.is_jamo_key(ch),
            Lang::Kana => false,
        };
        self.last = None;
        if self.keys.is_empty() && !self.snippet {
            if self.start_lang.is_none() {
                self.on_screen = 0;
            }
            self.start_lang = Some(lang);
            self.code |= self.attached && settings.protect_code;
            self.attached = false;
            // Converting would also discard what the preedit holds before this word.
            self.dirty |= lang == Lang::Kana && self.kana_composing;
        }
        if self.start_lang != Some(lang) {
            self.dirty = true;
        }
        let blocked = self.dirty || self.code || self.locked || self.snippet;
        if settings.midword && !blocked && self.keys.len() + 1 >= settings.midword_min_keys {
            let mut candidate = self.keys.clone();
            candidate.push(ch);
            if !is_excluded(&candidate, settings, learned)
                && let Some(target) = detector(settings).judge_prefix(&candidate, lang)
            {
                return self.midword(ch, lang, target, settings);
            }
        }
        self.keys.push(ch);
        if counts_now {
            self.on_screen += 1;
        }
        Action::none()
    }

    /// Converts the word so far plus `ch`. The key itself is swallowed and
    /// included in the action, because its keysym belongs to the old layout.
    fn midword(&mut self, ch: char, lang: Lang, target: Lang, settings: &Settings) -> Action {
        let layouts = settings.layouts;
        let mut keys = self.keys.clone();
        keys.push(ch);
        let last = LastConversion {
            keys: self.keys.clone(),
            original_text: layouts.text(&self.keys, lang),
            original_lang: lang,
            delete: 0,
            trailing: String::new(),
            midword: true,
        };
        let action = match target {
            Lang::Hangul | Lang::Kana => Action {
                kind: ActionKind::Replay,
                lang: target,
                text: replay_text(&keys, target, &layouts),
                delete: None,
                pass_key: false,
                on_screen_after: None,
            },
            Lang::Latin => {
                let text = layouts.latin.text(&keys);
                let on_screen_after = Some(text.chars().count());
                match self.take_held(Lang::Latin) {
                    Some(h) => Action {
                        kind: ActionKind::Commit,
                        lang: target,
                        text: format!("{}{}{text}", h.alt.text, h.trailing),
                        delete: Some(h.shown + self.on_screen),
                        pass_key: false,
                        on_screen_after,
                    },
                    None => Action {
                        kind: ActionKind::Commit,
                        lang: target,
                        text,
                        delete: None,
                        pass_key: false,
                        on_screen_after,
                    },
                }
            }
        };
        self.pending = Some(Pending::Midword {
            last,
            key: ch,
            lang: target,
        });
        action
    }

    fn boundary(&mut self, ch: char, lang: Lang, settings: &Settings, learned: &Learned) -> Action {
        self.last = None;
        // Space converts and Enter commits; other keys join the preedit.
        let composing = lang == Lang::Kana && !matches!(ch, ' ' | '\n' | '\t');
        let convertible = !self.keys.is_empty()
            && !self.dirty
            && !self.code
            && !self.locked
            && (ch != '\n' || settings.convert_on_enter);
        let judgement = if !convertible {
            None
        } else if self.snippet {
            settings
                .snippets
                .get(&settings.layouts.latin.text(&self.keys))
                .map(|text| (text.clone(), lang))
        } else if is_excluded(&self.keys, settings, learned) {
            None
        } else {
            detector(settings)
                .judge_word(&self.keys, lang)
                .filter(|j| !settings.never_convert.contains(&j.text))
                .map(|j| (j.text, j.lang))
        };
        let attached = CODE_PUNCTUATION.contains(ch);
        // A word converted mid-word is locked but can still decide the held word.
        let fixable = !self.keys.is_empty() && !self.dirty && !self.code && !self.snippet;
        if fixable
            && (ch != '\n' || settings.convert_on_enter)
            && let Some(action) = self.fix_held(ch, lang, judgement.as_ref(), settings)
        {
            self.attached = attached;
            return action;
        }
        let held = (convertible && !self.snippet && judgement.is_none() && ch == ' ')
            .then(|| self.hold(lang, settings))
            .flatten();
        let Some((text, target)) = judgement else {
            // A word converted mid-word stays undoable until the next key.
            let undo = match self.midword_from {
                Some(from) if !self.dirty && !self.keys.is_empty() => Some(LastConversion {
                    keys: self.keys.clone(),
                    original_text: settings.layouts.text(&self.keys, from),
                    original_lang: from,
                    delete: shown_after(&settings.layouts.text(&self.keys, lang), lang, ch),
                    trailing: ch.to_string(),
                    midword: false,
                }),
                _ => None,
            };
            self.end_word();
            self.last = undo;
            self.held = held;
            self.attached = attached;
            self.kana_composing = composing;
            return Action::none();
        };
        self.held = None;
        let original_text = if self.snippet {
            format!(
                "{}{}",
                settings.snippet_prefix.unwrap_or_default(),
                settings.layouts.latin.text(&self.keys)
            )
        } else {
            settings.layouts.text(&self.keys, lang)
        };
        let shown = match target {
            Lang::Kana => romaji::reading(&text).complete().unwrap_or_default(),
            _ => text.clone(),
        };
        let last = LastConversion {
            keys: self.keys.clone(),
            original_text,
            original_lang: lang,
            delete: shown_after(&shown, target, ch),
            trailing: ch.to_string(),
            midword: false,
        };
        self.pending = Some(Pending::Boundary { last });
        self.attached = attached;
        self.kana_composing = target == Lang::Kana && !matches!(ch, ' ' | '\n' | '\t');
        Action {
            kind: if target == Lang::Kana {
                ActionKind::Replay
            } else {
                ActionKind::Commit
            },
            lang: target,
            text,
            delete: None,
            pass_key: true,
            on_screen_after: None,
        }
    }

    /// The held word, when the current word shows it was meant in `lang`.
    fn take_held(&mut self, lang: Lang) -> Option<Held> {
        match &self.held {
            Some(h) if h.alt.lang == lang && !h.kana_pending && h.shown > 0 => self.held.take(),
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
            shown: if kana {
                0
            } else {
                shown_text.chars().count() + 1
            },
            shown_text,
            alt,
            trailing: ' ',
            kana_pending: kana,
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
                (layouts.text(&self.keys, lang), lang)
            }
            None => return None,
        };
        if target == Lang::Kana || lang == Lang::Kana && judgement.is_none() {
            return None;
        }
        let h = self.take_held(target)?;
        let text = format!("{}{}{current_text}", h.alt.text, h.trailing);
        let delete = h.shown + self.on_screen;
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
            delete: shown_after(&text, target, ch),
            trailing: ch.to_string(),
            midword: false,
        });
        self.pending = Some(match last {
            Some(last) => Pending::Boundary { last },
            None => Pending::Retro,
        });
        Some(Action {
            kind: ActionKind::Commit,
            lang: target,
            text,
            delete: Some(delete),
            pass_key: true,
            on_screen_after: None,
        })
    }

    /// Reports the language toggle key. Returns an action that reverts the
    /// conversion that just happened, if any.
    pub fn undo(&mut self, settings: &Settings) -> Option<Action> {
        let last = self.last.take()?;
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
            delete: Some(last.delete),
            pass_key: false,
            on_screen_after: None,
        })
    }

    /// Confirms that the frontend applied the last action. Returns keys that
    /// were reverted, so the caller can update and persist `Learned`.
    pub fn applied(&mut self) -> Option<String> {
        match self.pending.take()? {
            Pending::Boundary { last } => {
                self.end_word();
                self.last = Some(last);
                None
            }
            Pending::Midword { last, key, lang } => {
                self.keys.push(key);
                self.midword_from = Some(last.original_lang);
                self.start_lang = Some(lang);
                self.locked = true;
                self.on_screen = 0;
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
                    self.on_screen = 0;
                }
                Some(keys)
            }
        }
    }
}

/// Chars left on screen after typing `text` in `lang` and then `key`. A romaji
/// input method keeps text in its preedit until Enter commits it.
fn shown_after(text: &str, lang: Lang, key: char) -> usize {
    match lang {
        Lang::Kana if key == '\n' => text.chars().count(),
        Lang::Kana => 0,
        _ => text.chars().count() + 1,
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
        for ch in "GitHubdp ".chars() {
            let a = s.key(ch, Lang::Latin, &settings, &learned);
            if a.kind != ActionKind::None {
                last = Some(a.clone());
                s.applied();
            }
        }
        assert_eq!(last.map(|a| a.text), Some("GitHub에".to_string()));
        assert!(s.undo(&settings).is_some());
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
    fn enter_ends_the_context() {
        let mut f = super::tests::Field::new(Lang::Latin);
        f.settings.midword = false;
        f.type_latin("rm\ntkfkadms ");
        assert_eq!(f.text, "rm\n사람은 ");
    }
}
