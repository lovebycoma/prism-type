//! C ABI for the fcitx5 addon. All calls come from the fcitx5 main thread,
//! except AI replies, which arrive from worker threads through an eventfd.

#![allow(clippy::missing_safety_doc)]

mod panel;
mod saver;
mod triggers;

use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char};
use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use prism_config::automation::{Automation, Condition, INSTRUCTION, On};
use prism_config::recent::Recent;
use prism_config::{Config, paths};
use prism_core::lexicon::Lexicon;
use prism_core::predict::{Context, WordPairs};
use prism_core::{
    Action, ActionKind, KoreanLayout, Lang, Langs, LatinLayout, Layouts, Learned, Session,
    Settings, Switch, TypedWords, Used,
};

/// Where a `prism-xkb` thread puts the layout it read.
type LatinSlot = Arc<Mutex<Option<Option<LatinLayout>>>>;
/// Where a `prism-semoe` thread puts fcitx5-semoe's keyboard, or why it
/// can't be followed.
type SemoeSlot = Arc<Mutex<Option<Result<KoreanLayout, String>>>>;

/// fcitx5-semoe's input method.
const SEMOE_IM: &str = "semoe";

pub struct PrismEngine {
    config: Config,
    stamps: Vec<Option<SystemTime>>,
    latin: LatinLayout,
    /// A keyboard input method whose XKB symbols a thread is reading, and
    /// where its layout lands (`None` inside when it can't be read).
    latin_pending: Option<(String, LatinSlot)>,
    /// fcitx5-hangul's keyboard, read at each reload.
    korean: KoreanLayout,
    /// The layout fcitx5 gives fcitx5-hangul, whose characters it reads.
    hangul_base: LatinLayout,
    hangul_pending: Option<(String, LatinSlot)>,
    /// The group's Hangul input method, as the addon reports it.
    hangul_im: String,
    /// fcitx5-semoe's keyboard with the options of its config, once a
    /// group has it and a thread has read it; `None` while it can't be
    /// followed, and Hangul then stays out of conversion.
    semoe: Option<KoreanLayout>,
    semoe_pending: Option<SemoeSlot>,
    semoe_wanted: bool,
    /// The layout fcitx5 gives the romaji engine, whose letters it reads.
    kana_base: Option<LatinLayout>,
    kana_pending: Option<(String, LatinSlot)>,
    langs: Langs,
    /// Engine settings per profile, in config order.
    profiles: Vec<Settings>,
    /// The profile of the program that sent the last key.
    current: usize,
    learned: Learned,
    typed: TypedWords,
    paused: bool,
    hotkeys: Vec<Hotkey>,
    combos: Vec<triggers::Combo>,
    ai: Arc<AiQueue>,
    next_id: u64,
    /// Commands snippets handed over, until the addon starts them.
    commands: std::collections::HashMap<u64, prism_core::snippet::Run>,
    /// Why command snippets may not run (`prism_config::commands_refused`).
    commands_refused: Option<String>,
    /// What `prism_command_preset` returned: the automation, the
    /// instruction, and the other values.
    handed: [CString; 3],
    reply_text: CString,
    /// The automations `prism_engine_palette` last listed.
    palette: Vec<CString>,
    field_snippets: triggers::FieldSnippets,
    programs: triggers::Programs,
    program_trigger: CString,
    start_values: CString,
    /// The hint of the block that asks (`prism_engine_preset_asks`).
    ask_hint: CString,
    display: panel::Display,
    rules: prism_config::RuleMatcher,
    key_rules: prism_config::KeyRuleMatcher,
    /// The profile a key rule gave a program's fields (`None` is off),
    /// until another key changes it. Kept by program and field kind:
    /// coming back to a terminal, vim is still in the mode it was left in.
    key_profiles: std::collections::HashMap<(String, u64), Option<usize>>,
    /// The keys `prism_engine_rule_keys` last returned, joined and apart.
    rule_keys: CString,
    rule_key_list: Vec<String>,
    /// The last program and field with what the rules pick for them, since
    /// rules are regular expressions.
    last_target: Option<(String, u64, Target)>,
    /// The program and input method rule of the last focused field. The
    /// starting input method applies when focus arrives from elsewhere.
    last_start: Option<(String, Option<usize>)>,
    gui_path: CString,
    /// Word pairs for next-word suggestions.
    pairs: Arc<WordPairs>,
    pairs_saved: Instant,
    /// The day the learned data last counted as (see `today`).
    today: u32,
    saver: saver::Saver,
    /// The programs and fields typed in lately, shown with the rules.
    recent: Recent,
    suggestions: Vec<CString>,
    accept_key: CString,
    /// Instructions typed for automations, the last first
    /// (`paths::instructions_file`, in the runtime folder).
    instructions: Vec<String>,
    instruction_text: CString,
}

/// What the rules pick for a program's field.
#[derive(Clone, Copy)]
struct Target {
    profile: Option<usize>,
    input_method: Option<(Lang, usize)>,
}

/// A hotkey of one profile: `toggle_conversion`, `palette`, or
/// `preset:NAME`, which starts the automation of that name.
struct Hotkey {
    profile: usize,
    action: CString,
    keys: CString,
    /// The key goes on to the program too.
    passes: bool,
    when: Vec<Condition>,
}

pub struct PrismSession {
    session: Session,
    /// The chords a chord keyboard's engine reads from the keys.
    chords: prism_core::semoe::Chords,
    /// The keys of a combo held back, and what the combo starts.
    combo: prism_core::combo::Keys,
    combo_action: CString,
    combo_text: CString,
    text: CString,
    expect: CString,
    prefix: CString,
    kept: CString,
    hint: CString,
    /// The session before the switch key, while a second press may undo the
    /// conversion instead.
    before_switch: Option<Box<Session>>,
}

#[repr(C)]
pub struct PrismAction {
    kind: u32,
    lang: u32,
    delete_chars: i32,
    pass_key: bool,
    on_screen_after: i32,
    text: *const c_char,
    expect: *const c_char,
    strict: bool,
    prefix: *const c_char,
    /// A command for `prism_command_start`, or 0.
    run: u64,
}

struct Reply {
    id: u64,
    apply: bool,
    /// The text goes in at the cursor and replaces nothing.
    insert: bool,
    text: String,
}

struct AiQueue {
    /// The read end of a pipe the addon watches, and its write end: a pipe
    /// rather than an eventfd, which OpenBSD lacks.
    fd: i32,
    wake_fd: i32,
    replies: Mutex<VecDeque<Reply>>,
    runs: panel::Runs,
}

impl AiQueue {
    fn wake(&self) {
        // SAFETY: writing a byte to a pipe we own; nonblocking, and a full
        // pipe already wakes the addon.
        unsafe { libc::write(self.wake_fd, [1u8].as_ptr().cast(), 1) };
    }

    fn push(&self, reply: Reply) {
        self.replies.lock().unwrap().push_back(reply);
        self.wake();
    }

    fn push_update(&self, update: panel::Update) {
        self.runs.updates.lock().unwrap().push_back(update);
        self.wake();
    }
}

impl Drop for AiQueue {
    fn drop(&mut self) {
        // SAFETY: closing the pipe we created.
        unsafe {
            libc::close(self.fd);
            libc::close(self.wake_fd);
        }
    }
}

pub(crate) fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

pub(crate) unsafe fn str_arg<'a>(ptr: *const c_char) -> &'a str {
    if ptr.is_null() {
        return "";
    }
    // SAFETY: the caller passes a NUL-terminated string.
    unsafe { CStr::from_ptr(ptr) }.to_str().unwrap_or("")
}

fn lang_of(code: u32) -> Lang {
    Lang::from_code(code).unwrap_or(Lang::Latin)
}

/// Input methods that compose romaji in a preedit, like mozc.
const KANA_IMS: [&str; 1] = ["mozc"];

fn watched_files() -> [PathBuf; 8] {
    [
        paths::config_file(),
        paths::learned_file(),
        paths::typed_words_file(),
        prism_config::fcitx_hangul_conf(),
        paths::word_pairs_file(),
        paths::recent_fields_file(),
        paths::instructions_file(),
        prism_config::fcitx_semoe_conf(),
    ]
}

/// Positions of the word pairs and recent fields files in `watched_files`.
const PAIRS_STAMP: usize = 4;
const RECENT_STAMP: usize = 5;
const INSTRUCTIONS_STAMP: usize = 6;
const SEMOE_STAMP: usize = 7;

/// Unsaved word pairs are written after this many changes or this long, and
/// on exit; each save rewrites the whole file.
const PAIRS_SAVE_CHANGES: usize = 100;
const PAIRS_SAVE_AFTER: Duration = Duration::from_secs(180);

/// Days since 1970, the clock learned data is forgotten by.
fn today() -> u32 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| (d.as_secs() / 86_400) as u32)
}

fn stamps() -> Vec<Option<SystemTime>> {
    watched_files()
        .iter()
        .map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
        .collect()
}

impl PrismEngine {
    fn new() -> Self {
        let mut fds = [-1i32; 2];
        // SAFETY: plain pipe creation into an array of two descriptors.
        unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) };
        let [fd, wake_fd] = fds;
        let mut engine = PrismEngine {
            config: Config::default(),
            stamps: Vec::new(),
            latin: LatinLayout::Qwerty,
            latin_pending: None,
            korean: KoreanLayout::default(),
            hangul_base: LatinLayout::Qwerty,
            hangul_im: String::new(),
            semoe: None,
            semoe_pending: None,
            semoe_wanted: false,
            hangul_pending: None,
            kana_base: None,
            kana_pending: None,
            langs: Langs::default(),
            profiles: vec![Settings::default()],
            current: 0,
            learned: Learned::default(),
            typed: TypedWords::default(),
            paused: false,
            hotkeys: Vec::new(),
            combos: Vec::new(),
            ai: Arc::new(AiQueue {
                fd,
                wake_fd,
                replies: Mutex::new(VecDeque::new()),
                runs: panel::Runs::default(),
            }),
            next_id: 1,
            commands: Default::default(),
            commands_refused: None,
            handed: Default::default(),
            reply_text: CString::default(),
            palette: Vec::new(),
            field_snippets: Default::default(),
            programs: Default::default(),
            program_trigger: CString::default(),
            start_values: CString::default(),
            ask_hint: CString::default(),
            display: panel::Display::default(),
            rules: prism_config::RuleMatcher::new(&[]),
            key_rules: prism_config::KeyRuleMatcher::new(&[]),
            key_profiles: Default::default(),
            rule_keys: CString::default(),
            rule_key_list: Vec::new(),
            last_target: None,
            last_start: None,
            gui_path: CString::default(),
            pairs: Arc::default(),
            pairs_saved: Instant::now(),
            today: 0,
            saver: saver::Saver::default(),
            recent: Recent::default(),
            suggestions: Vec::new(),
            accept_key: CString::default(),
            instructions: Vec::new(),
            instruction_text: CString::default(),
        };
        engine.reload();
        engine
    }

    fn reload(&mut self) {
        let old = std::mem::replace(&mut self.stamps, stamps());
        // Keep unsaved changes unless something else changed the file, such as
        // the settings window clearing it.
        let files = watched_files();
        let changed = |i: usize| {
            old.get(i) != self.stamps.get(i) && !self.saver.wrote(&files[i], self.stamps[i])
                || old.is_empty()
        };
        if changed(PAIRS_STAMP) {
            self.pairs = Arc::new(WordPairs::parse(
                &std::fs::read_to_string(paths::word_pairs_file()).unwrap_or_default(),
            ));
        }
        if changed(RECENT_STAMP) {
            self.recent = Recent::parse(
                &std::fs::read_to_string(paths::recent_fields_file()).unwrap_or_default(),
            );
        }
        if changed(INSTRUCTIONS_STAMP) {
            self.instructions = prism_config::instructions::parse(
                &std::fs::read_to_string(paths::instructions_file()).unwrap_or_default(),
            );
        }
        let config = Config::load_or_default();
        self.korean = prism_config::fcitx_hangul_layout();
        // fcitx5-semoe's options may have changed.
        if self.semoe_wanted && old.get(SEMOE_STAMP) != self.stamps.get(SEMOE_STAMP) {
            self.read_semoe();
        }
        self.commands_refused = prism_config::commands_refused(&paths::config_file());
        // What keys changed stays while the rules and profiles do.
        let names = |c: &Config| {
            c.profiles
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
        };
        if config.key_rules != self.config.key_rules
            || config.rules != self.config.rules
            || config.profile != self.config.profile
            || names(&config) != names(&self.config)
        {
            self.key_profiles.clear();
        }
        self.config = config;
        if !self.config.recent_fields && !self.recent.fields.is_empty() {
            self.recent = Recent::default();
            self.saver.save(paths::recent_fields_file(), Vec::new());
        }
        self.learned =
            Learned::parse(&std::fs::read_to_string(paths::learned_file()).unwrap_or_default());
        self.typed = TypedWords::parse(
            &std::fs::read_to_string(paths::typed_words_file()).unwrap_or_default(),
        );
        self.forget_unused();
        self.rules = prism_config::RuleMatcher::new(&self.config.rules);
        self.key_rules = prism_config::KeyRuleMatcher::new(&self.config.key_rules);
        self.last_target = None;
        let c = &self.config;
        let cstr = |s: &str| CString::new(s).unwrap_or_default();
        let mut hotkeys = Vec::new();
        for (i, p) in c.profiles.iter().enumerate().filter(|_| c.enabled) {
            let mut add = |action: String, keys: &str, passes: bool, when: &[Condition]| {
                if !keys.trim().is_empty() {
                    hotkeys.push(Hotkey {
                        profile: i,
                        action: cstr(&action),
                        keys: cstr(keys),
                        passes,
                        when: when.to_vec(),
                    });
                }
            };
            if p.conversion.enabled {
                let keys = &p.conversion.toggle_hotkey;
                add("toggle_conversion".into(), keys, false, &[]);
            }
            if p.assistant.enabled {
                for a in p.automations.iter().filter(|a| a.enabled) {
                    for t in a.hotkeys() {
                        let action = if a.opens_palette() {
                            "palette".to_string()
                        } else {
                            format!("preset:{}", a.start_name())
                        };
                        match &t.on {
                            On::Hotkey { keys } => add(action, keys, false, &t.when),
                            On::Key { keys } => add(action, &keys.join(" "), true, &t.when),
                            _ => {}
                        }
                    }
                }
            }
        }
        self.hotkeys = hotkeys;
        self.rebuild_settings();
    }

    fn set_latin(&mut self, layout: LatinLayout) {
        if layout != self.latin {
            self.latin = layout;
            self.rebuild_settings();
        }
    }

    /// Takes the layout a `prism-xkb` thread read, once it is there. A
    /// layout that can't be read counts as QWERTY.
    fn take_latin(&mut self) {
        if let Some(read) = take_read(&mut self.latin_pending) {
            self.set_latin(read);
        }
        if let Some(read) = take_read(&mut self.hangul_pending) {
            self.set_base(Lang::Hangul, read);
        }
        if let Some(read) = take_read(&mut self.kana_pending) {
            self.set_base(Lang::Kana, read);
        }
        self.take_semoe();
    }

    /// Reads fcitx5-semoe's keyboard on a thread: fcitx5's main thread
    /// reads no files.
    fn read_semoe(&mut self) {
        let slot: SemoeSlot = Arc::new(Mutex::new(None));
        self.semoe_pending = Some(slot.clone());
        let started = std::thread::Builder::new()
            .name("prism-semoe".into())
            .spawn(move || {
                let layout = prism_config::semoe_layout();
                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(layout);
            });
        if started.is_err() {
            self.semoe_pending = None;
        }
    }

    /// Takes the keyboard a `prism-semoe` thread read, once it is there.
    fn take_semoe(&mut self) {
        let Some(slot) = self.semoe_pending.as_ref() else {
            return;
        };
        let Some(read) = slot.try_lock().ok().and_then(|mut s| s.take()) else {
            return;
        };
        self.semoe_pending = None;
        let layout = match read {
            Ok(layout) => Some(layout),
            Err(why) => {
                self.log(&format!("semoe: {why}; Hangul is left out of conversion"));
                None
            }
        };
        if layout != self.semoe {
            self.semoe = layout;
            self.rebuild_settings();
        }
    }

    /// True when conversion can follow fcitx5-semoe. The first question
    /// starts reading its keyboard.
    fn semoe_ready(&mut self) -> bool {
        if !self.semoe_wanted {
            self.semoe_wanted = true;
            self.read_semoe();
        }
        self.take_semoe();
        self.semoe.is_some()
    }

    /// The keyboard of the group's Hangul input method.
    fn korean_layout(&self) -> KoreanLayout {
        match self.semoe {
            Some(semoe) if self.hangul_im == SEMOE_IM => semoe,
            _ => self.korean,
        }
    }

    fn set_base(&mut self, lang: Lang, layout: LatinLayout) {
        let changed = match lang {
            Lang::Hangul => std::mem::replace(&mut self.hangul_base, layout) != layout,
            Lang::Kana => self.kana_base.replace(layout) != Some(layout),
            Lang::Latin => false,
        };
        if changed {
            self.rebuild_settings();
        }
    }

    fn rebuild_settings(&mut self) {
        let detected = Layouts {
            latin: self.latin,
            korean: self.korean_layout().on(self.hangul_base),
            kana: self.kana_base,
        };
        self.warm(detected.korean);
        let typed = &self.typed;
        self.profiles = self
            .config
            .profiles
            .iter()
            .map(|p| {
                let mut s = Config::core_settings(detected, self.langs, p);
                s.commands_blocked = self.commands_refused.clone();
                self.config.share_words(&mut s);
                s.enabled &= !self.paused;
                if p.conversion.learn_typed_words {
                    s.user_words = typed.known(p.conversion.learn_typed_after);
                    // The words in the config win.
                    for (word, lang) in typed.chosen() {
                        s.words.entry(word).or_insert(lang);
                    }
                }
                s
            })
            .collect();
        if self.profiles.is_empty() {
            self.profiles.push(Settings::default());
        }
        self.current = self.current.min(self.profiles.len() - 1);
        self.field_snippets = triggers::FieldSnippets::new(&self.config.profiles);
        self.combos = triggers::Combo::all(&self.config, &detected);
    }

    fn learns_typed(&self) -> bool {
        self.config
            .profiles
            .get(self.current)
            .is_some_and(|p| p.conversion.learn_typed_words)
    }

    fn save_typed(&mut self) {
        self.saver.save(
            paths::typed_words_file(),
            self.typed.serialize().into_bytes(),
        );
    }

    /// Remembers the reading the user chose for keys that are a word in two
    /// languages.
    fn record_chosen(&mut self, word: &str, lang: Lang) {
        if self.learns_typed() {
            self.typed.choose(word, lang);
            self.rebuild_settings();
            self.save_typed();
        }
    }

    /// Forgets such a choice when the user undoes a conversion of its keys.
    fn forget_chosen(&mut self, keys: &str) {
        let Some(l) = self.profiles.get(self.current).map(|s| s.layouts) else {
            return;
        };
        let words = [
            l.latin.text(keys).to_lowercase(),
            l.korean.compose(keys).text,
        ];
        let [latin, hangul] = words.map(|w| self.typed.unchoose(&w));
        if latin || hangul {
            self.rebuild_settings();
            self.save_typed();
        }
    }

    /// Counts a word typed and kept; once it is known, every profile that
    /// learns words treats it as a dictionary word.
    fn record_typed(&mut self, word: &str, lang: Lang) {
        let learns = |c: &Config, i: usize| {
            c.profiles
                .get(i)
                .is_some_and(|p| p.conversion.learn_typed_words)
        };
        if !learns(&self.config, self.current) {
            return;
        }
        let after = self
            .config
            .profiles
            .get(self.current)
            .map_or(TypedWords::KNOWN_AFTER, |p| p.conversion.learn_typed_after);
        self.typed.record(word, lang, after);
        // Each profile has its own count before a word is known.
        let count = self.typed.count(word);
        for (i, s) in self.profiles.iter_mut().enumerate() {
            let known = self.config.profiles.get(i).is_some_and(|p| {
                p.conversion.learn_typed_words && count >= p.conversion.learn_typed_after.max(1)
            });
            if known {
                s.user_words.insert(word.to_string(), lang);
            }
        }
        self.save_typed();
    }

    fn save_pairs(&mut self) {
        self.pairs_saved = Instant::now();
        if self.pairs.changes() == 0 {
            return;
        }
        // Serializing tens of thousands of pairs is slow, so the saver thread
        // does it. A pair learned in the meantime goes into a separate copy.
        Arc::make_mut(&mut self.pairs).saved();
        let pairs = self.pairs.clone();
        self.saver
            .save_with(paths::word_pairs_file(), move || pairs.serialize());
    }

    /// Tells the learned data what day it is and forgets what went unused
    /// for as long as the config says. Called when the files are read and
    /// when the day changes.
    fn forget_unused(&mut self) {
        self.today = today();
        self.learned.set_today(self.today);
        self.typed.set_today(self.today);
        Arc::make_mut(&mut self.pairs).set_today(self.today);
        let f = self.config.forget;
        // "Learned" is what the default profile counts as learned.
        let base = self.config.profiles.get(self.config.base_index());
        let (reverts_known, typed_known) = base.map_or((3, TypedWords::KNOWN_AFTER), |p| {
            (
                p.conversion.learn_after_reverts.max(1),
                p.conversion.learn_typed_after,
            )
        });
        if f.reverts_learning_days > 0 || f.reverts_learned_days > 0 {
            let before = self.learned.serialize();
            self.learned.forget_unused(
                f.reverts_learning_days,
                f.reverts_learned_days,
                reverts_known,
            );
            // Entries from before days were kept got today's, so save those too.
            if self.learned.serialize() != before {
                self.save_learned();
            }
        }
        if f.typed_learning_days > 0 || f.typed_learned_days > 0 {
            let before = self.typed.serialize();
            self.typed
                .forget_unused(f.typed_learning_days, f.typed_learned_days, typed_known);
            if self.typed.serialize() != before {
                self.save_typed();
            }
        }
        if f.pairs_learning_days > 0 || f.pairs_learned_days > 0 {
            let before = self.pairs.serialize();
            Arc::make_mut(&mut self.pairs)
                .forget_unused(f.pairs_learning_days, f.pairs_learned_days);
            if self.pairs.serialize() != before {
                Arc::make_mut(&mut self.pairs).touched();
                self.save_pairs();
            }
        }
    }

    /// Counts learned data a word made use of as used today.
    fn mark_used(&mut self, used: Used) {
        match used {
            Used::Revert(keys) => {
                if self.learned.touch(&keys) {
                    self.save_learned();
                }
            }
            Used::Word(word, lang) => {
                if self.typed.touch(&word, lang) {
                    self.save_typed();
                }
            }
        }
    }

    fn save_learned(&mut self) {
        self.saver
            .save(paths::learned_file(), self.learned.serialize().into_bytes());
    }
}

/// What a field is for, from its fcitx5 capability flags, in the names
/// rules match (`prism_config::FIELD_KINDS`). A field that says nothing is
/// `text`.
fn field_kinds(caps: u64) -> Vec<&'static str> {
    const EMAIL: u64 = 1 << 7;
    const DIGIT: u64 = 1 << 8;
    const URL: u64 = 1 << 12;
    const DIALABLE: u64 = 1 << 13;
    const NUMBER: u64 = 1 << 14;
    const NAME: u64 = 1 << 22;
    const TERMINAL: u64 = 1 << 32;
    const DATE: u64 = 1 << 33;
    const TIME: u64 = 1 << 34;
    let mut kinds: Vec<&str> = [
        (EMAIL, "email"),
        (DIGIT | DIALABLE | NUMBER | DATE | TIME, "number"),
        (URL, "url"),
        (TERMINAL, "terminal"),
        (NAME, "name"),
    ]
    .into_iter()
    .filter(|(bits, _)| caps & bits != 0)
    .map(|(_, kind)| kind)
    .collect();
    if kinds.is_empty() {
        kinds.push("text");
    }
    kinds
}

fn write_action(session: &mut PrismSession, action: &Action, out: *mut PrismAction, run: u64) {
    session.text = CString::new(action.text.as_str()).unwrap_or_default();
    session.expect = CString::new(action.expect.as_str()).unwrap_or_default();
    session.prefix = CString::new(action.prefix.as_str()).unwrap_or_default();
    let value = PrismAction {
        kind: match action.kind {
            ActionKind::None => 0,
            ActionKind::Commit => 1,
            ActionKind::Replay => 2,
        },
        lang: action.lang.code(),
        delete_chars: action.delete.map(|d| d as i32).unwrap_or(-1),
        pass_key: action.pass_key,
        on_screen_after: action.on_screen_after.map(|n| n as i32).unwrap_or(-1),
        text: session.text.as_ptr(),
        expect: session.expect.as_ptr(),
        strict: action.strict,
        prefix: session.prefix.as_ptr(),
        run,
    };
    if !out.is_null() {
        // SAFETY: the caller passes a valid pointer to a PrismAction.
        unsafe { out.write(value) };
    }
}

impl Drop for PrismEngine {
    fn drop(&mut self) {
        self.save_pairs();
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn prism_engine_new() -> *mut PrismEngine {
    guard(std::ptr::null_mut(), || {
        Box::into_raw(Box::new(PrismEngine::new()))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_free(engine: *mut PrismEngine) {
    if !engine.is_null() {
        // SAFETY: created by prism_engine_new.
        drop(unsafe { Box::from_raw(engine) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_reload_if_changed(engine: *mut PrismEngine) {
    // SAFETY: valid engine pointer from prism_engine_new.
    let e = unsafe { &mut *engine };
    guard((), || {
        if e.today != today() {
            e.forget_unused();
            e.rebuild_settings();
        }
        let now = stamps();
        // Our own writes, done on another thread, are no reason to reload,
        // and while one is under way the files say nothing yet.
        if now == e.stamps || e.saver.pending() {
            return;
        }
        let files = watched_files();
        let foreign = now
            .iter()
            .zip(&files)
            .enumerate()
            .any(|(i, (stamp, file))| {
                e.stamps.get(i) != Some(stamp) && !e.saver.wrote(file, *stamp)
            });
        if foreign {
            e.reload();
        } else {
            e.stamps = now;
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_set_latin_im(engine: *mut PrismEngine, im: *const c_char) {
    // SAFETY: valid pointers from the addon.
    let (e, im) = unsafe { (&mut *engine, str_arg(im)) };
    guard((), || {
        if let Some(layout) = resolve_layout(im, &mut e.latin_pending) {
            e.set_latin(layout);
        }
    })
}

/// Reports the layout fcitx5 gives the Hangul or Kana input method (the
/// group's, or the one set for its entry), e.g. "us" or "gallium": the
/// engine reads the characters that layout types (fcitx5-hangul maps them
/// to jamo, mozc reads them as romaji).
///
/// # Safety
/// `engine` must come from `prism_engine_new`; `layout` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_set_im_layout(
    engine: *mut PrismEngine,
    lang: u32,
    layout: *const c_char,
) {
    // SAFETY: valid pointers from the addon.
    let (e, layout) = unsafe { (&mut *engine, str_arg(layout)) };
    guard((), || {
        let lang = lang_of(lang);
        let im = format!("keyboard-{}", if layout.is_empty() { "us" } else { layout });
        let pending = match lang {
            Lang::Hangul => &mut e.hangul_pending,
            Lang::Kana => &mut e.kana_pending,
            Lang::Latin => return,
        };
        if let Some(layout) = resolve_layout(&im, pending) {
            e.set_base(lang, layout);
        }
    })
}

/// Reports the group's Hangul input method (`hangul`, `semoe`), whose
/// keyboard conversion follows.
///
/// # Safety
/// `engine` must come from `prism_engine_new`; `im` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_set_hangul_im(engine: *mut PrismEngine, im: *const c_char) {
    // SAFETY: valid pointers from the addon.
    let (e, im) = unsafe { (&mut *engine, str_arg(im)) };
    guard((), || {
        if e.hangul_im != im {
            e.hangul_im = im.to_string();
            e.rebuild_settings();
        }
    })
}

/// The character fcitx5-hangul reads for a physical key, which a replay
/// sends as the keysym.
///
/// # Safety
/// `engine` must come from `prism_engine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_hangul_key(engine: *const PrismEngine, physical: u32) -> u32 {
    // SAFETY: a valid pointer from the addon.
    let e = unsafe { &*engine };
    guard(physical, || match char::from_u32(physical) {
        Some(c) => e.hangul_base.output(c) as u32,
        None => physical,
    })
}

/// The character the Latin input method types for a physical key.
///
/// # Safety
/// `engine` must come from `prism_engine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_latin_key(engine: *const PrismEngine, physical: u32) -> u32 {
    // SAFETY: a valid pointer from the addon.
    let e = unsafe { &*engine };
    guard(physical, || match char::from_u32(physical) {
        Some(c) => e.latin.output(c) as u32,
        None => physical,
    })
}

/// A keyboard input method's layout when it is built in. Any other one (a
/// user's own map too) is read from its XKB symbols on a thread, since
/// fcitx5's main thread reads no files: `take_read` picks it up later.
fn resolve_layout(im: &str, pending: &mut Option<(String, LatinSlot)>) -> Option<LatinLayout> {
    if let Some(layout) = LatinLayout::from_input_method(im) {
        *pending = None;
        return Some(layout);
    }
    if pending.as_ref().is_some_and(|(name, _)| name == im) {
        return None;
    }
    let slot = Arc::new(Mutex::new(None));
    *pending = Some((im.to_string(), slot.clone()));
    let name = im.to_string();
    let started = std::thread::Builder::new()
        .name("prism-xkb".into())
        .spawn(move || {
            let layout = prism_config::latin_layout(&name);
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(layout);
        });
    if started.is_err() {
        *pending = None;
        return Some(LatinLayout::Qwerty);
    }
    None
}

/// The layout a `prism-xkb` thread read, once it is there. A layout that
/// can't be read counts as QWERTY.
fn take_read(pending: &mut Option<(String, LatinSlot)>) -> Option<LatinLayout> {
    let (_, slot) = pending.as_ref()?;
    let read = slot.try_lock().ok().and_then(|mut s| s.take())?;
    *pending = None;
    Some(read.unwrap_or(LatinLayout::Qwerty))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_active(
    engine: *mut PrismEngine,
    program: *const c_char,
    caps: u64,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, program) = unsafe { (&mut *engine, str_arg(program)) };
    guard(false, || {
        e.take_latin();
        // Snippets work without conversion.
        e.select(program, caps)
            .is_some_and(|i| e.profiles[i].enabled || !e.profiles[i].snippets.is_empty())
    })
}

fn profile_of<'a>(
    e: &'a mut PrismEngine,
    program: &str,
    caps: u64,
) -> Option<&'a prism_config::Profile> {
    let i = e.profile_index(program, caps)?;
    e.config.profiles.get(i)
}

impl PrismEngine {
    fn target(&mut self, program: &str, caps: u64) -> Target {
        if let Some((last, last_caps, target)) = &self.last_target
            && last == program
            && *last_caps == caps
        {
            return *target;
        }
        let kinds = field_kinds(caps);
        // Our own windows are no place for a rule.
        let ours = program.starts_with("prism-type");
        let on = self.config.enabled && self.config.recent_fields;
        if on && !ours && self.recent.note(program, &kinds) {
            self.saver.save(
                paths::recent_fields_file(),
                self.recent.serialize().into_bytes(),
            );
        }
        let matched = self.rules.matched(program, &kinds);
        let usual = self.config.profile_for(&matched);
        let target = Target {
            profile: match self.key_profiles.get(&(program.to_string(), caps)) {
                Some(keyed) if self.config.enabled => *keyed,
                _ => usual,
            },
            input_method: matched.input_method,
        };
        self.last_target = Some((program.to_string(), caps, target));
        target
    }

    /// The keys of the key rules for this field.
    fn rule_keys(&self, program: &str, caps: u64) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        if !self.config.enabled {
            return keys;
        }
        for rule in self.key_rules.matched(program, &field_kinds(caps)) {
            for key in rule.keys.iter().map(|k| k.trim()) {
                if !key.is_empty() && !keys.iter().any(|have| have == key) {
                    keys.push(key.to_string());
                }
            }
        }
        keys
    }

    /// A key of a key rule was pressed: the first rule with the key whose
    /// profile is not the one in use changes the profile from now on.
    /// Returns the language to select, if any, or `None` when no rule did
    /// anything. A rule that only selects a language leaves the profile to
    /// the others, and gives way to the language of the one that changes it.
    fn rule_key(&mut self, program: &str, caps: u64, key: &str) -> Option<Option<Lang>> {
        let kinds = field_kinds(caps);
        let usual = self
            .config
            .profile_for(&self.rules.matched(program, &kinds));
        let current = self.target(program, caps).profile;
        let (only_mode, rules): (Vec<_>, Vec<_>) = self
            .key_rules
            .matched(program, &kinds)
            .into_iter()
            .filter(|rule| rule.keys.iter().any(|k| k.trim() == key))
            .partition(|rule| rule.keep_profile);
        let mode = only_mode
            .iter()
            .find_map(|rule| prism_config::lang_from_code(&rule.input_method));
        let changed = rules.into_iter().find_map(|rule| {
            let name = rule.profile.trim();
            let profile = if name.is_empty() {
                usual
            } else if name.eq_ignore_ascii_case(prism_config::PROFILE_OFF) {
                None
            } else {
                Some(self.config.profile_index(name)?)
            };
            let lang = prism_config::lang_from_code(&rule.input_method);
            (profile != current).then_some(((!name.is_empty()).then_some(profile), lang))
        });
        let Some((keyed, lang)) = changed else {
            return mode.map(Some);
        };
        let field = (program.to_string(), caps);
        match keyed {
            Some(profile) => self.key_profiles.insert(field, profile),
            None => self.key_profiles.remove(&field),
        };
        self.last_target = None;
        Some(lang.or(mode))
    }

    fn profile_index(&mut self, program: &str, caps: u64) -> Option<usize> {
        self.target(program, caps).profile
    }

    /// Makes the field's profile the one in use, with the snippets whose
    /// conditions hold there. `None` where Prism Type is off.
    fn select(&mut self, program: &str, caps: u64) -> Option<usize> {
        let i = self.profile_index(program, caps)?;
        let settings = self.profiles.get_mut(i)?;
        self.current = i;
        if let Some(profile) = self.config.profiles.get(i) {
            self.field_snippets
                .show(i, profile, settings, program, caps);
        }
        Some(i)
    }

    /// The language to start in when focus arrives at this field from
    /// another program or from fields under another rule.
    fn start_lang(&mut self, program: &str, caps: u64) -> Option<Lang> {
        let start = self.target(program, caps).input_method;
        let key = (program.to_string(), start.map(|(_, rule)| rule));
        if self.last_start.as_ref() == Some(&key) {
            return None;
        }
        self.last_start = Some(key);
        start.map(|(lang, _)| lang).filter(|_| self.config.enabled)
    }
}

impl PrismEngine {
    /// Loads the word lists of the group's languages in the background when
    /// conversion is on, so the first word typed doesn't wait about 50 ms.
    fn warm(&self, korean: KoreanLayout) {
        let on = self.config.enabled && self.config.profiles.iter().any(|p| p.conversion.enabled);
        if !on || self.langs.count() < 2 {
            return;
        }
        let (en, ko, ja) = (
            self.langs.has(Lang::Latin),
            self.langs.has(Lang::Hangul),
            self.langs.has(Lang::Kana),
        );
        let layouts = if ko { vec![korean] } else { Vec::new() };
        let _ = std::thread::Builder::new()
            .name("prism-warm".into())
            .spawn(move || Lexicon::global().warm(en, &layouts, ja));
    }

    /// Appends a line to the debug log when `debug_log` is on.
    fn log(&self, message: &str) {
        if !self.config.debug_log {
            return;
        }
        let dir = paths::runtime_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("debug.log"))
        {
            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default();
            let _ = writeln!(
                file,
                "{}.{:03} {message}",
                now.as_secs(),
                now.subsec_millis()
            );
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_log(engine: *mut PrismEngine, message: *const c_char) {
    // SAFETY: valid pointers from the addon.
    let (e, message) = unsafe { (&*engine, str_arg(message)) };
    guard((), || e.log(message));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_debug(engine: *mut PrismEngine) -> bool {
    // SAFETY: valid engine pointer.
    unsafe { &*engine }.config.debug_log
}

/// The language (`Lang` code) whose input method to select now that focus
/// arrived at this field, or -1 to leave the input method alone.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_start_lang(
    engine: *mut PrismEngine,
    program: *const c_char,
    caps: u64,
) -> i32 {
    // SAFETY: valid pointers from the addon.
    let (e, program) = unsafe { (&mut *engine, str_arg(program)) };
    guard(-1, || {
        e.start_lang(program, caps)
            .map_or(-1, |lang| lang.code() as i32)
    })
}

/// The keys of the key rules for this field, as a fcitx5 key list, or an
/// empty string. Valid until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_rule_keys(
    engine: *mut PrismEngine,
    program: *const c_char,
    caps: u64,
) -> *const c_char {
    // SAFETY: valid pointers from the addon.
    let (e, program) = unsafe { (&mut *engine, str_arg(program)) };
    guard(c"".as_ptr(), || {
        let keys = e.rule_keys(program, caps);
        if keys != e.rule_key_list {
            e.rule_keys = CString::new(keys.join(" ")).unwrap_or_default();
            e.rule_key_list = keys;
        }
        e.rule_keys.as_ptr()
    })
}

/// Key number `index` of `prism_engine_rule_keys` was pressed. Returns -2
/// when no rule changes anything, or else the language (`Lang` code)
/// to select, -1 for none. The profile changes for the calls that follow.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_rule_key(
    engine: *mut PrismEngine,
    program: *const c_char,
    caps: u64,
    index: u32,
) -> i32 {
    // SAFETY: valid pointers from the addon.
    let (e, program) = unsafe { (&mut *engine, str_arg(program)) };
    guard(-2, || {
        let keys = e.rule_keys(program, caps);
        let Some(key) = keys.get(index as usize) else {
            return -2;
        };
        match e.rule_key(program, caps, key) {
            None => -2,
            Some(lang) => lang.map_or(-1, |lang| lang.code() as i32),
        }
    })
}

/// True when the selected profile shows the input mode at the cursor.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_show_mode(engine: *mut PrismEngine) -> bool {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    guard(false, || {
        e.config.enabled
            && e.config
                .profiles
                .get(e.current)
                .is_some_and(|p| p.input.show_mode)
    })
}

/// True while a word is being typed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_typing(session: *mut PrismSession) -> bool {
    // SAFETY: valid session pointer.
    !unsafe { &*session }.session.keys().is_empty()
}

/// Reads the switches fcitx5's addon settings show.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_switches(
    engine: *mut PrismEngine,
    enabled: *mut bool,
    conversion: *mut bool,
    assistant: *mut bool,
) {
    // SAFETY: valid pointers from the addon.
    let c = unsafe { &mut (*engine).config };
    let on = c.enabled;
    let (conv, assist) = c
        .global_profile_mut()
        .map(|p| (p.conversion.enabled, p.assistant.enabled))
        .unwrap_or((false, false));
    unsafe {
        enabled.write(on);
        conversion.write(conv);
        assistant.write(assist);
    }
}

/// Saves switches changed in fcitx5's addon settings to Prism Type's own
/// config file, so they live with the rest of its settings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_set_switches(
    engine: *mut PrismEngine,
    enabled: bool,
    conversion: bool,
    assistant: bool,
) {
    // SAFETY: valid engine pointer.
    let e = unsafe { &mut *engine };
    guard((), || {
        let mut config = Config::load().unwrap_or_else(|_| e.config.clone());
        let before = config.clone();
        config.enabled = enabled;
        if let Some(p) = config.global_profile_mut() {
            p.conversion.enabled = conversion;
            p.assistant.enabled = assistant;
        }
        if config != before && config.save().is_ok() {
            e.reload();
        }
    })
}

/// The settings program, for fcitx5's "Open settings" button.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_gui_path(engine: *mut PrismEngine) -> *const c_char {
    // SAFETY: valid engine pointer.
    let e = unsafe { &mut *engine };
    e.gui_path = CString::new(
        sibling_binary("prism-type-gui")
            .to_string_lossy()
            .into_owned(),
    )
    .unwrap_or_default();
    e.gui_path.as_ptr()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_toggle_pause(engine: *mut PrismEngine) -> bool {
    // SAFETY: valid engine pointer.
    let e = unsafe { &mut *engine };
    guard(false, || {
        e.paused = !e.paused;
        e.rebuild_settings();
        !e.paused
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_undo_enabled(engine: *mut PrismEngine) -> bool {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.config
        .profiles
        .get(e.current)
        .is_some_and(|p| p.conversion.undo_with_language_key)
}

/// How the switch key undoes the conversion a note tells of.
fn undo_key(session: &Session, settings: &Settings) -> &'static str {
    if session.sure(settings) {
        "한/영 ×2"
    } else {
        "한/영"
    }
}

/// What the conversion just applied changed, with the undo key, for a brief
/// note at the cursor. NULL when there is nothing to show.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_hint(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
) -> *const c_char {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&*engine, &mut *session) };
    let hint = guard(None, || {
        // Why a snippet didn't expand comes first, whatever the settings.
        if let Some(notice) = s.session.take_notice() {
            s.hint = CString::new(notice).ok()?;
            return Some(s.hint.as_ptr());
        }
        let hint = s.session.take_hint()?;
        let c = &e.config.profiles.get(e.current)?.conversion;
        if !(c.show_undo_hint && c.undo_with_language_key) {
            return None;
        }
        let key = undo_key(&s.session, &e.profiles[e.current]);
        s.hint = CString::new(format!("{hint}   ↶ {key}")).ok()?;
        Some(s.hint.as_ptr())
    });
    hint.unwrap_or(std::ptr::null())
}

/// Whether the last words may still change with the next word, so they are
/// too early to learn from.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_holding(session: *const PrismSession) -> bool {
    // SAFETY: a valid pointer from the addon.
    let s = unsafe { &*session };
    guard(false, || s.session.holding())
}

/// A romaji engine is about to type its wide space (　) for this Space: if
/// the next word leaves Kana, the space becomes a plain one.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_wide_space(session: *mut PrismSession) {
    // SAFETY: a valid pointer from the addon.
    let s = unsafe { &mut *session };
    guard((), || s.session.after_wide_space());
}

/// The undo note again while the next word is typed and the conversion
/// before it can still be undone. NULL otherwise.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_undo_hint(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
) -> *const c_char {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&*engine, &mut *session) };
    let hint = guard(None, || {
        let c = &e.config.profiles.get(e.current)?.conversion;
        if !(c.show_undo_hint && c.undo_with_language_key) {
            return None;
        }
        let hint = match s.session.redo_hint() {
            Some(converted) => format!("{converted}   ↷ 한/영"),
            None => {
                let key = undo_key(&s.session, &e.profiles[e.current]);
                format!("{}   ↶ {key}", s.session.undo_hint()?)
            }
        };
        s.hint = CString::new(hint).ok()?;
        Some(s.hint.as_ptr())
    });
    hint.unwrap_or(std::ptr::null())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_hotkey_count(engine: *mut PrismEngine) -> u32 {
    // SAFETY: valid engine pointer.
    unsafe { &*engine }.hotkeys.len() as u32
}

/// The profile index a hotkey belongs to.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_hotkey_profile(engine: *mut PrismEngine, index: u32) -> i32 {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.hotkeys
        .get(index as usize)
        .map(|h| h.profile as i32)
        .unwrap_or(-1)
}

/// Selects `program`'s profile for the calls that follow and returns its
/// index, or -1 when Prism Type is off there.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_select(
    engine: *mut PrismEngine,
    program: *const c_char,
    caps: u64,
) -> i32 {
    // SAFETY: valid pointers from the addon.
    let (e, program) = unsafe { (&mut *engine, str_arg(program)) };
    guard(-1, || e.select(program, caps).map_or(-1, |i| i as i32))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_hotkey_action(
    engine: *mut PrismEngine,
    index: u32,
) -> *const c_char {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.hotkeys
        .get(index as usize)
        .map(|h| h.action.as_ptr())
        .unwrap_or(c"".as_ptr())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_hotkey_keys(
    engine: *mut PrismEngine,
    index: u32,
) -> *const c_char {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.hotkeys
        .get(index as usize)
        .map(|h| h.keys.as_ptr())
        .unwrap_or(c"".as_ptr())
}

/// Whether the key of hotkey `index` goes on to the program too.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_hotkey_passes(engine: *mut PrismEngine, index: u32) -> bool {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.hotkeys.get(index as usize).is_some_and(|h| h.passes)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_lang_of_im(
    engine: *mut PrismEngine,
    name: *const c_char,
    is_keyboard: bool,
) -> i32 {
    // SAFETY: valid pointers from the addon.
    let (e, name) = unsafe { (&mut *engine, str_arg(name)) };
    if is_keyboard {
        Lang::Latin.code() as i32
    } else if name == "hangul" {
        Lang::Hangul.code() as i32
    } else if name == SEMOE_IM {
        // Only once its keyboard is read, and not with Old Hangul on.
        if guard(false, || e.semoe_ready()) {
            Lang::Hangul.code() as i32
        } else {
            -1
        }
    } else if KANA_IMS.contains(&name) {
        Lang::Kana.code() as i32
    } else {
        -1
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_set_langs(engine: *mut PrismEngine, mask: u32) {
    // SAFETY: valid engine pointer.
    let e = unsafe { &mut *engine };
    guard((), || {
        let langs: Vec<Lang> = Lang::ALL
            .into_iter()
            .filter(|l| mask & (1 << l.code()) != 0)
            .collect();
        let langs = Langs::of(&langs);
        if langs != e.langs {
            e.langs = langs;
            e.rebuild_settings();
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn prism_session_new() -> *mut PrismSession {
    Box::into_raw(Box::new(PrismSession {
        session: Session::new(),
        chords: Default::default(),
        combo: Default::default(),
        combo_action: CString::default(),
        combo_text: CString::default(),
        text: CString::default(),
        expect: CString::default(),
        prefix: CString::default(),
        kept: CString::default(),
        hint: CString::default(),
        before_switch: None,
    }))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_free(session: *mut PrismSession) {
    if !session.is_null() {
        // SAFETY: created by prism_session_new.
        drop(unsafe { Box::from_raw(session) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_reset(session: *mut PrismSession) {
    // SAFETY: valid session pointer.
    let s = unsafe { &mut *session };
    guard((), || s.session.reset())
}

/// The user pasted with `before` the text before the cursor; held words
/// may wait past the pasted text.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_paste(session: *mut PrismSession, before: *const c_char) {
    // SAFETY: valid pointers from the addon.
    let (s, before) = unsafe { (&mut *session, str_arg(before)) };
    guard((), || s.session.paste(before));
}

/// End moved the cursor to the end of the line past `skipped`; held words
/// may keep waiting for the next word.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_end_of_line(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    skipped: *const c_char,
) {
    // SAFETY: valid pointers from the addon.
    let (e, s, skipped) = unsafe { (&mut *engine, &mut *session, str_arg(skipped)) };
    guard((), || match e.profiles.get(e.current) {
        Some(settings) => {
            s.session.end_of_line(skipped, settings);
            if e.config.debug_log && s.session.holding() {
                e.log(&format!("end of line past {skipped:?}: still held"));
            }
        }
        None => s.session.reset(),
    });
}

/// A key moved the cursor within the line (`right` for Right), `after`
/// following it: true when a snippet sentence goes on instead of ending.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_sentence_move(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    right: bool,
    after: *const c_char,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, s, after) = unsafe { (&mut *engine, &mut *session, str_arg(after)) };
    guard(false, || match e.profiles.get(e.current) {
        Some(settings) => s.session.sentence_move(right, after, settings),
        None => false,
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_focus_in(session: *mut PrismSession) {
    // SAFETY: valid session pointer.
    let s = unsafe { &mut *session };
    guard((), || s.session.focus_in());
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_mode_switched(session: *mut PrismSession, by_key: bool) {
    // SAFETY: valid session pointer.
    let s = unsafe { &mut *session };
    guard((), || s.session.mode_switched(by_key))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_committed(session: *mut PrismSession, text: *const c_char) {
    // SAFETY: valid pointers from the addon.
    let (s, text) = unsafe { (&mut *session, str_arg(text)) };
    guard((), || s.session.committed(text))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_backspace(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    lang: u32,
    preedit_empty: bool,
) {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&*engine, &mut *session) };
    guard((), || {
        let layouts = e
            .profiles
            .get(e.current)
            .map_or_else(Layouts::default, |p| p.layouts);
        s.session.backspace(lang_of(lang), preedit_empty, &layouts);
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_on_screen(session: *mut PrismSession) -> u32 {
    // SAFETY: valid session pointer.
    unsafe { &*session }.session.on_screen() as u32
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_set_on_screen(session: *mut PrismSession, chars: u32) {
    // SAFETY: valid session pointer.
    let s = unsafe { &mut *session };
    guard((), || s.session.set_on_screen(chars as usize))
}

/// Reports a key press before `prism_session_key`, for keyboards whose
/// engine reads chords (fcitx5-semoe): `code` pairs the press with its
/// release, `kind` is 0 for a key that types a character (`physical`), 1
/// for Space, 2 for BackSpace, and 3 for any other key, and `time_ms` is
/// monotonic. Returns false when the session must not see the key: the
/// engine ignores it (a held key repeating), or types it another way
/// than the session reads it (Caps Lock on).
///
/// # Safety
/// `engine` and `session` must be valid pointers from this library.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_press(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    code: u32,
    physical: u32,
    kind: u32,
    lang: u32,
    caps_lock: bool,
    time_ms: u64,
) -> bool {
    use prism_core::semoe::Press;
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&mut *engine, &mut *session) };
    guard(true, || {
        let Some(korean) = e.profiles.get(e.current).map(|p| p.layouts.korean) else {
            return true;
        };
        if !korean.commits_all() {
            return true;
        }
        let hangul = lang_of(lang) == Lang::Hangul;
        let press = match kind {
            0 => match char::from_u32(physical) {
                Some(key) if korean.chord_key(key) => Press::Chord,
                Some(_) => Press::Symbol,
                None => Press::Other,
            },
            1 => Press::Space,
            2 => Press::BackSpace,
            _ => Press::Other,
        };
        let active = hangul && korean.chorded();
        let Some(joined) = s
            .chords
            .press(code, press, active, time_ms, korean.chord_timeout_ms())
        else {
            return false;
        };
        // The engine reads the keys as if Caps Lock were off.
        if hangul && caps_lock {
            s.session.reset();
            return false;
        }
        s.session.join_next(joined && korean.chorded());
        true
    })
}

/// Reports a key release, for keyboards whose engine reads chords.
///
/// # Safety
/// `session` must come from `prism_session_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_release(session: *mut PrismSession, code: u32) {
    // SAFETY: valid session pointer.
    let s = unsafe { &mut *session };
    guard((), || s.chords.release(code))
}

/// True when replays into the Hangul input method press keys together
/// (`\x02` before a key in an action's text joins it to the key before).
///
/// # Safety
/// `engine` must come from `prism_engine_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_hangul_chords(engine: *const PrismEngine) -> bool {
    // SAFETY: a valid pointer from the addon.
    let e = unsafe { &*engine };
    guard(false, || {
        e.profiles
            .get(e.current)
            .is_some_and(|p| p.layouts.korean.commits_all())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_key(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    physical: u32,
    lang: u32,
    out: *mut PrismAction,
) {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&mut *engine, &mut *session) };
    let action = guard(None, || {
        let ch = char::from_u32(physical)?;
        let action = s
            .session
            .key(ch, lang_of(lang), &e.profiles[e.current], &e.learned);
        if e.config.debug_log {
            e.log(&format!(
                "key {ch:?} {:?} keys={:?} screen={:?} [{}] -> {:?} {:?} {:?} delete={:?} expect={:?}",
                lang_of(lang),
                s.session.keys(),
                s.session.screen(),
                s.session.debug_state(),
                action.kind,
                action.lang,
                action.text,
                action.delete,
                action.expect
            ));
        }
        if let Some((word, lang)) = s.session.take_typed_word() {
            e.record_typed(&word, lang);
        }
        if let Some((word, lang)) = s.session.take_chosen_word() {
            e.record_chosen(&word, lang);
        }
        if let Some(used) = s.session.take_used() {
            e.mark_used(used);
        }
        let run = s.session.take_run().map_or(0, |run| {
            let id = e.next_id;
            e.next_id += 1;
            e.commands.insert(id, run);
            id
        });
        Some((action, run))
    });
    let (action, run) = action.unwrap_or((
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
        },
        0,
    ));
    write_action(s, &action, out, run);
}

/// Whether the switch key should wait for a second press before it does
/// anything: the conversion it could undo is hardly wrong.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_sure(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&*engine, &*session) };
    guard(false, || s.session.sure(&e.profiles[e.current]))
}

/// Whether the switch key, pressed once after such a conversion, must wait to
/// learn if a second press follows: what it does then changes the text.
/// Otherwise it acts at once, and this keeps the session for the second press
/// (`prism_session_before_switch`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_switch_waits(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    lang: u32,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&*engine, &mut *session) };
    guard(true, || {
        let mut copy = Box::new(s.session.clone());
        let typing = !copy.keys().is_empty();
        let what = copy.switch_after_sure(lang_of(lang), &e.profiles[e.current]);
        let waits = match what {
            Switch::Stay => false,
            Switch::Pass => typing,
            Switch::Act(_) => true,
        };
        s.before_switch = (!waits).then(|| Box::new(s.session.clone()));
        waits
    })
}

/// Brings back the session `prism_session_switch_waits` kept, if any.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_before_switch(session: *mut PrismSession) {
    // SAFETY: valid session pointer.
    let s = unsafe { &mut *session };
    guard((), || {
        if let Some(before) = s.before_switch.take() {
            s.session = *before;
        }
    })
}

/// The switch key after such a conversion, pressed once. False when it
/// should switch as usual; else it is used up, and `out` may hold an action.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_switch(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    lang: u32,
    out: *mut PrismAction,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&*engine, &mut *session) };
    match guard(Switch::Pass, || {
        s.session
            .switch_after_sure(lang_of(lang), &e.profiles[e.current])
    }) {
        Switch::Pass => false,
        Switch::Stay => true,
        Switch::Act(action) => {
            write_action(s, &action, out, 0);
            true
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_undo(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    out: *mut PrismAction,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&*engine, &mut *session) };
    match guard(None, || s.session.undo(&e.profiles[e.current])) {
        Some(action) => {
            write_action(s, &action, out, 0);
            true
        }
        None => false,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_applied(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
) {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&mut *engine, &mut *session) };
    guard((), || {
        let learns = e
            .config
            .profiles
            .get(e.current)
            .is_some_and(|p| p.conversion.learn_reverts);
        if let Some(keys) = s.session.applied() {
            e.forget_chosen(&keys);
            if learns
                && (e.profiles.get(e.current))
                    .is_none_or(|settings| s.session.learns_revert(&keys, settings))
            {
                e.learned.record(&keys);
                e.save_learned();
            }
        }
        if let Some(keys) = s.session.take_unlearned()
            && learns
        {
            e.learned.unrecord(&keys);
            e.save_learned();
        }
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_event_fd(engine: *mut PrismEngine) -> i32 {
    // SAFETY: valid engine pointer.
    unsafe { &*engine }.ai.fd
}

/// Finds a program next to the addon: `<prefix>/lib/.../libprismtype.so` -> `<prefix>/bin`.
pub(crate) fn sibling_binary(name: &str) -> PathBuf {
    let mut info: libc::Dl_info = unsafe { std::mem::zeroed() };
    let addr = sibling_binary as *const libc::c_void;
    // SAFETY: dladdr fills `info` for an address inside this library.
    if unsafe { libc::dladdr(addr, &mut info) } != 0 && !info.dli_fname.is_null() {
        // SAFETY: dladdr returns a NUL-terminated path.
        let lib = PathBuf::from(
            unsafe { CStr::from_ptr(info.dli_fname) }
                .to_string_lossy()
                .into_owned(),
        );
        for up in [2, 3] {
            let mut dir = lib.clone();
            for _ in 0..up {
                dir.pop();
            }
            let candidate = dir.join("bin").join(name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from(name)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_ai_start(
    engine: *mut PrismEngine,
    preset: *const c_char,
    text: *const c_char,
    source: *const c_char,
    result: *const c_char,
    instruction: *const c_char,
    values: *const c_char,
) -> u64 {
    // SAFETY: valid pointers from the addon.
    let (e, preset, text, source, result, instruction, values) = unsafe {
        (
            &mut *engine,
            str_arg(preset),
            str_arg(text),
            str_arg(source),
            str_arg(result),
            str_arg(instruction),
            str_arg(values),
        )
    };
    guard(0, || {
        let id = e.next_id;
        e.next_id += 1;
        let profile = e
            .config
            .profiles
            .get(e.current)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let mut command = Command::new(sibling_binary("prism-type-gui"));
        command.args([
            "popup",
            "--profile",
            &profile,
            "--preset",
            preset,
            "--source",
            source,
        ]);
        if !result.is_empty() {
            command.args(["--result", result]);
        }
        let input = panel::with_input(&mut command, instruction, values, text);
        let child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return 0 };
        let queue = Arc::clone(&e.ai);
        std::thread::spawn(move || {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(input.as_bytes());
            }
            let mut out = String::new();
            if let Some(mut stdout) = child.stdout.take() {
                let _ = stdout.read_to_string(&mut out);
            }
            let _ = child.wait();
            let reply = serde_json::from_str::<serde_json::Value>(out.trim()).ok();
            let applied = reply
                .as_ref()
                .and_then(|v| v["text"].as_str())
                .filter(|_| reply.as_ref().is_some_and(|v| v["action"] == "apply"));
            queue.push(Reply {
                id,
                apply: applied.is_some(),
                insert: reply.as_ref().is_some_and(|v| v["show"] == "insert"),
                text: applied.unwrap_or_default().to_string(),
            });
        });
        id
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_ai_poll(
    engine: *mut PrismEngine,
    id: *mut u64,
    apply: *mut bool,
    insert: *mut bool,
    text: *mut *const c_char,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let e = unsafe { &mut *engine };
    let mut drained = [0u8; 64];
    // SAFETY: emptying the pipe we own; nonblocking.
    while unsafe { libc::read(e.ai.fd, drained.as_mut_ptr().cast(), drained.len()) }
        == drained.len() as isize
    {}
    let Some(reply) = guard(None, || e.ai.replies.lock().unwrap().pop_front()) else {
        return false;
    };
    e.reply_text = CString::new(reply.text).unwrap_or_default();
    // SAFETY: the caller passes valid out pointers.
    unsafe {
        id.write(reply.id);
        apply.write(reply.apply);
        insert.write(reply.insert);
        text.write(e.reply_text.as_ptr());
    }
    true
}

/// Whether `program`'s profile suggests next words, with its delay and the
/// key that inserts the first suggestion.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_predict_settings(
    engine: *mut PrismEngine,
    program: *const c_char,
    caps: u64,
    delay_ms: *mut u32,
    accept_key: *mut *const c_char,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, program) = unsafe { (&mut *engine, str_arg(program)) };
    guard(false, || {
        let Some(p) = profile_of(e, program, caps).filter(|p| p.prediction.enabled) else {
            return false;
        };
        let delay = p.prediction.delay_ms.min(10_000) as u32;
        let key = CString::new(p.prediction.accept_key.trim()).unwrap_or_default();
        e.accept_key = key;
        // SAFETY: the caller passes valid out pointers.
        unsafe {
            delay_ms.write(delay);
            accept_key.write(e.accept_key.as_ptr());
        }
        true
    })
}

/// Learns the word pair that ends at `before`, the text before the cursor.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_predict_learn(
    engine: *mut PrismEngine,
    program: *const c_char,
    caps: u64,
    before: *const c_char,
) {
    // SAFETY: valid pointers from the addon.
    let (e, program, before) = unsafe { (&mut *engine, str_arg(program), str_arg(before)) };
    guard((), || {
        let prediction = profile_of(e, program, caps).map(|p| &p.prediction);
        if !prediction.is_some_and(|p| p.enabled && p.learn) {
            return;
        }
        let Some(context) = Context::parse(before) else {
            return;
        };
        Arc::make_mut(&mut e.pairs).learn(&context);
        if e.pairs.changes() >= PAIRS_SAVE_CHANGES || e.pairs_saved.elapsed() >= PAIRS_SAVE_AFTER {
            e.save_pairs();
        }
    })
}

/// Suggestions for the word after `before`. Returns how many.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_predict(
    engine: *mut PrismEngine,
    program: *const c_char,
    caps: u64,
    before: *const c_char,
) -> u32 {
    // SAFETY: valid pointers from the addon.
    let (e, program, before) = unsafe { (&mut *engine, str_arg(program), str_arg(before)) };
    guard(0, || {
        e.suggestions.clear();
        let Some(count) = profile_of(e, program, caps)
            .filter(|p| p.prediction.enabled)
            .map(|p| p.prediction.count.clamp(1, 9))
        else {
            return 0;
        };
        let Some(context) = Context::parse(before) else {
            return 0;
        };
        e.suggestions = e
            .pairs
            .suggest(&context, count, Lexicon::global())
            .iter()
            .filter_map(|w| CString::new(w.as_str()).ok())
            .collect();
        e.suggestions.len() as u32
    })
}

/// A suggestion from the last `prism_predict`. Valid until the next call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_predict_word(engine: *mut PrismEngine, index: u32) -> *const c_char {
    // SAFETY: valid engine pointer.
    let e = unsafe { &*engine };
    e.suggestions
        .get(index as usize)
        .map_or(c"".as_ptr(), |w| w.as_ptr())
}

/// How long a pause converts the current word after, in milliseconds, for
/// the selected profile; 0 when it doesn't.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_engine_pause_ms(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
) -> u32 {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&*engine, &*session) };
    guard(0, || {
        let on = e.profiles.get(e.current).is_some_and(|s| s.enabled);
        match e.config.profiles.get(e.current) {
            // A word inserted into a sentence has no space to end it.
            Some(p) if on && (p.conversion.convert_on_pause || s.session.inserting()) => {
                p.conversion.pause_ms.clamp(200, 5_000) as u32
            }
            _ => 0,
        }
    })
}

/// Typing paused, or with `sure` the cursor is leaving the word: converts
/// the current word as if Space ended it. Returns true with an action to
/// apply.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_pause(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    lang: u32,
    sure: bool,
    out: *mut PrismAction,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (e, s) = unsafe { (&mut *engine, &mut *session) };
    let action = guard(None, || {
        let settings = e.profiles.get(e.current)?;
        let action = if sure {
            s.session.leave(lang_of(lang), settings, &e.learned)?
        } else {
            s.session.pause(lang_of(lang), settings, &e.learned)?
        };
        if e.config.debug_log {
            e.log(&format!(
                "pause keys={:?} -> {:?} {:?} {:?} expect={:?}",
                s.session.keys(),
                action.kind,
                action.lang,
                action.text,
                action.expect
            ));
        }
        Some(action)
    });
    match action {
        Some(action) => {
            write_action(s, &action, out, 0);
            true
        }
        None => false,
    }
}

/// True when `primary`, the last text selected anywhere, sits right after or
/// right before the cursor: most likely a selection the client has but
/// doesn't report (Zen reports no anchor). Clients report only text near the
/// cursor, so a long selection (dragged over many lines) matches as far as
/// the report reaches. Single characters match too easily to count.
fn hidden_selection(before: &str, after: &str, primary: &str) -> bool {
    let overlap = |seen: &str| seen.chars().count().min(primary.chars().count()) >= 2;
    let forward = if after.len() >= primary.len() {
        after.starts_with(primary)
    } else {
        primary.starts_with(after)
    };
    let backward = if before.len() >= primary.len() {
        before.ends_with(primary)
    } else {
        primary.ends_with(before)
    };
    (forward && overlap(after)) || (backward && overlap(before))
}

/// False when `before`, the text the field reports before the cursor, shows
/// something other than `expect`, the text a deletion would remove. A report
/// may lag behind fast typing by a few characters, so `expect` without its
/// last few characters counts too.
fn expect_consistent(before: &str, expect: &str) -> bool {
    let expect: Vec<char> = expect.chars().collect();
    let lag = 3.min(expect.len().saturating_sub(1));
    (0..=lag).any(|k| before.ends_with(&expect[..expect.len() - k].iter().collect::<String>()))
}

/// What a report of the text before the cursor says about a deletion.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deletion {
    /// The report is about something else.
    Unknown = 0,
    /// The text, or a part of it, is still there.
    Pending = 1,
    Done = 2,
}

/// How much text tells one place in a field from another.
const PLACE: usize = 32;

/// Whether `text` before the cursor, which was `left` and then the text to
/// delete, shows it gone. Positions can't tell: many programs report only what
/// is near the cursor of a long text, so it stays where it is. `ahead` means
/// the text to delete was committed after the last report, so the client may
/// still report earlier states of the text.
fn deletion(left: &str, expect: &str, text: &str, ahead: bool) -> Deletion {
    let end_of = |text: &str| {
        let start = text.char_indices().rev().nth(PLACE - 1);
        start.map_or(0, |(i, _)| i)
    };
    let long = |text: &str| text.chars().count() >= PLACE;
    let (place, left_long) = (&left[end_of(left)..], long(left));
    let ends = expect.char_indices().map(|(i, _)| i).chain([expect.len()]);
    // The longest first: what is left may end like the text to delete.
    for end in ends.rev() {
        let shown = text.strip_suffix(&expect[..end]);
        if shown.is_some_and(|t| {
            if left_long {
                t.ends_with(place)
            } else {
                t == place
            }
        }) {
            return if end > 0 {
                Deletion::Pending
            } else {
                Deletion::Done
            };
        }
    }
    let there = format!("{left}{expect}");
    if ahead && (there.starts_with(text) || long(text) && there.contains(&text[end_of(text)..])) {
        return Deletion::Pending;
    }
    Deletion::Unknown
}

/// See `deletion`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_deletion(
    left: *const c_char,
    expect: *const c_char,
    text: *const c_char,
    ahead: bool,
) -> u32 {
    // SAFETY: valid pointers from the addon.
    let (left, expect, text) = unsafe { (str_arg(left), str_arg(expect), str_arg(text)) };
    guard(Deletion::Unknown, || deletion(left, expect, text, ahead)) as u32
}

/// What `text` before the cursor, reported well after `expect` was deleted
/// behind `left` and `added` typed, says about the client's reports: `Done`
/// when the text is gone, `Pending` when it still stands there. Then they
/// never show deletions (a terminal, whose hidden text field only grows).
fn deletion_shown(left: &str, expect: &str, added: &str, text: &str) -> Deletion {
    if expect.is_empty() || added.is_empty() {
        return Deletion::Unknown;
    }
    let start = left.char_indices().rev().nth(PLACE - 1).map(|(i, _)| i);
    let place = &left[start.unwrap_or(0)..];
    let has = |there: String| match start {
        Some(_) => text.contains(&there),
        None => text.starts_with(&there),
    };
    if has(format!("{place}{expect}{added}")) {
        Deletion::Pending
    } else if has(format!("{place}{added}")) {
        Deletion::Done
    } else {
        Deletion::Unknown
    }
}

/// See `deletion_shown`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_deletion_shown(
    left: *const c_char,
    expect: *const c_char,
    added: *const c_char,
    text: *const c_char,
) -> u32 {
    // SAFETY: valid pointers from the addon.
    let (left, expect) = unsafe { (str_arg(left), str_arg(expect)) };
    // SAFETY: the same.
    let (added, text) = unsafe { (str_arg(added), str_arg(text)) };
    guard(Deletion::Unknown, || {
        deletion_shown(left, expect, added, text)
    }) as u32
}

/// See `expect_consistent`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_expect_consistent(
    before: *const c_char,
    expect: *const c_char,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (before, expect) = unsafe { (str_arg(before), str_arg(expect)) };
    guard(true, || expect_consistent(before, expect))
}

/// Whether a space typed in a romaji engine with nothing to convert should be
/// a plain space, because the text before the cursor is mostly Korean or
/// English (see `prism_core::half_width_space`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_half_width_space(before: *const c_char) -> bool {
    // SAFETY: valid pointer from the addon.
    let before = unsafe { str_arg(before) };
    guard(false, || prism_core::half_width_space(before))
}

/// The part of a romaji engine's `preedit` to commit before switching away,
/// valid until the next call: earlier Japanese not yet confirmed, without the
/// current word, which the switch replaces.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_preedit_kept(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
    preedit: *const c_char,
) -> *const c_char {
    // SAFETY: valid pointers from the addon.
    let (e, s, preedit) = unsafe { (&*engine, &mut *session, str_arg(preedit)) };
    let kept = guard(preedit.to_string(), || {
        let layouts = e
            .profiles
            .get(e.current)
            .map_or_else(Layouts::default, |p| p.layouts);
        s.session.preedit_before_word(preedit, &layouts)
    });
    s.kept = CString::new(kept).unwrap_or_default();
    s.kept.as_ptr()
}

/// The punctuation to type instead of `typed` (a Unicode code point) in
/// `lang`, or 0 to let the key through: Japanese punctuation right after
/// Japanese, plain punctuation right after Korean or English in a romaji
/// engine. Only when Japanese is in the group.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_fitting_punctuation(
    engine: *mut PrismEngine,
    before: *const c_char,
    typed: u32,
    lang: u32,
) -> u32 {
    // SAFETY: valid pointers from the addon.
    let (e, before) = unsafe { (&*engine, str_arg(before)) };
    let fit = || {
        let typed = char::from_u32(typed)?;
        if !e.langs.has(Lang::Kana) || e.langs.count() < 2 {
            return None;
        }
        prism_core::fitting_punctuation(before, typed, lang_of(lang)).map(u32::from)
    };
    guard(0, || fit().unwrap_or(0))
}

/// See `hidden_selection`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_hidden_selection(
    before: *const c_char,
    after: *const c_char,
    primary: *const c_char,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (before, after, primary) = unsafe { (str_arg(before), str_arg(after), str_arg(primary)) };
    guard(false, || hidden_selection(before, after, primary))
}

/// Gives the session the text before the cursor when a word starts, so a
/// fresh session (after a click or focus change) knows the previous word.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_context(
    session: *mut PrismSession,
    before: *const c_char,
    after: *const c_char,
) {
    // SAFETY: valid pointers from the addon.
    let (s, before, after) = unsafe { (&mut *session, str_arg(before), str_arg(after)) };
    guard((), || s.session.seed_context(before, after));
}

/// See `Session::set_hangul_composing`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_set_composing(session: *mut PrismSession, composing: bool) {
    // SAFETY: valid pointer from the addon.
    let s = unsafe { &mut *session };
    guard((), || s.session.set_hangul_composing(composing));
}

/// See `Session::in_place`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_in_place(
    session: *mut PrismSession,
    before: *const c_char,
    preedit: *const c_char,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (s, before, preedit) = unsafe { (&*session, str_arg(before), str_arg(preedit)) };
    guard(false, || s.session.in_place(before, preedit))
}

/// Whether the session wants the field's text before the next key
/// (`prism_session_field_text`): a sentence snippet is being typed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_wants_text(
    engine: *mut PrismEngine,
    session: *mut PrismSession,
) -> bool {
    // SAFETY: valid pointers from the addon.
    let (_, s) = unsafe { (&*engine, &*session) };
    guard(false, || s.session.wants_field_text())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_session_field_text(
    session: *mut PrismSession,
    before: *const c_char,
    preedit: *const c_char,
) {
    // SAFETY: valid pointers from the addon.
    let (s, before, preedit) = unsafe { (&mut *session, str_arg(before), str_arg(preedit)) };
    guard((), || s.session.field_text(before, preedit));
}

/// The automation a snippet handed over as `run` of an action, to start like
/// its hotkey does, with the instruction and the other values typed for it
/// (a JSON array of pairs) in `instruction` and `values`. "" is the palette
/// and `SWITCH_KEY` the switch key. NULL when the snippet runs a command instead (`prism_command_start`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_command_preset(
    engine: *mut PrismEngine,
    id: u64,
    instruction: *mut *const c_char,
    values: *mut *const c_char,
) -> *const c_char {
    // SAFETY: valid engine pointer.
    let e = unsafe { &mut *engine };
    guard(std::ptr::null(), || {
        let Some(preset) = e.commands.get(&id).and_then(|r| r.preset.clone()) else {
            return std::ptr::null();
        };
        let mut run = e.commands.remove(&id).unwrap_or_default();
        e.commands.clear();
        let automation = e.current_profile().and_then(|p| p.automation(&preset));
        let preset = match automation {
            Some(a) => a.start_name().to_string(),
            None => preset,
        };
        // What was typed for the variable the automation asks for.
        let asked = automation
            .and_then(Automation::ask)
            .map_or(INSTRUCTION, |(into, _)| into)
            .to_string();
        let typed = run
            .values
            .iter()
            .position(|(name, _)| *name == asked)
            .map(|i| run.values.remove(i).1)
            .unwrap_or_default();
        let cstring = |s: String| CString::new(s.replace('\0', "")).unwrap_or_default();
        e.handed = [
            cstring(preset),
            cstring(typed),
            cstring(serde_json::to_string(&run.values).unwrap_or_default()),
        ];
        // SAFETY: out pointers from the addon; the strings live in the
        // engine until the next call.
        unsafe {
            *instruction = e.handed[1].as_ptr();
            *values = e.handed[2].as_ptr();
        }
        e.handed[0].as_ptr()
    })
}

/// Starts the command a snippet handed over as `run` of an action. Its
/// output, or an error to show, comes back through `prism_ai_poll` with the
/// same id. False when nothing will come back.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prism_command_start(engine: *mut PrismEngine, id: u64) -> bool {
    // SAFETY: valid engine pointer.
    let e = unsafe { &mut *engine };
    guard(false, || {
        let Some(run) = e.commands.remove(&id) else {
            return false;
        };
        e.commands.clear();
        let queue = Arc::clone(&e.ai);
        let debug = e.config.debug_log;
        if debug {
            e.log(&format!(
                "command: {:?} with {} argument(s){}",
                run.script,
                run.args.len(),
                if run.root { " as root" } else { "" }
            ));
        }
        std::thread::spawn(move || {
            let (apply, text) = run_command(&run);
            queue.push(Reply {
                id,
                apply,
                insert: false,
                text,
            });
        });
        true
    })
}

/// Runs a snippet's command: its output to type, or an error to show.
fn run_command(run: &prism_core::snippet::Run) -> (bool, String) {
    use prism_core::snippet::Printed;
    let job = prism_config::exec::Job {
        argv: run.argv(),
        stdin: None,
        capture: run.printed != Printed::Dropped,
        root: run.root,
        timeout: run.timeout,
    };
    match prism_config::exec::run(&job) {
        Ok(out) => match run.printed {
            Printed::Typed => (true, out),
            Printed::Shown => (false, panel::note(&out)),
            Printed::Dropped => (false, String::new()),
        },
        Err(why) => (false, why),
    }
}

#[cfg(test)]
mod selection_tests {
    use super::hidden_selection;

    #[test]
    fn finds_selections_the_client_does_not_report() {
        // Shift+Home from the end of the middle line: the cursor is at its start.
        let after = "저리 문장 전부 완성하면 됨.\n다음 줄";
        assert!(hidden_selection(
            "위 줄\n",
            after,
            "저리 문장 전부 완성하면 됨."
        ));
        // Shift+End: the cursor is at the end.
        assert!(hidden_selection(
            "위 줄\n저리 문장",
            "\n다음 줄",
            "저리 문장"
        ));
        assert!(!hidden_selection("위 줄\n", after, "다른 글"));
        assert!(!hidden_selection("위 줄\n", after, "저"));
        assert!(!hidden_selection("위 줄\n", after, ""));
        // A drag longer than the report: the visible part matches.
        let long = "저리 문장 전부 완성하면 됨.\n다음 줄\n그 다음 줄";
        assert!(hidden_selection("위 줄\n", "저리 문장 전부", long));
        assert!(hidden_selection("줄\n그 다음 줄", "", long));
        // At the end of the field nothing after the cursor counts.
        assert!(!hidden_selection("위 줄\n", "", long));
        assert!(!hidden_selection("위 줄\n", "저리 다른", long));
    }

    #[test]
    fn tells_clients_that_never_report_deletions() {
        use super::{Deletion::*, deletion_shown};
        let long = "이 글은 아주 길다 ".repeat(6);
        for left in ["", "이 글은 ", &long] {
            let shown = |text: String| deletion_shown(left, "꼐냐", "PRISM", &text);
            assert_eq!(shown(format!("{left}꼐냐PRISM은")), Pending);
            assert_eq!(shown(format!("{left}PRISM은")), Done);
            assert_eq!(shown(format!("{left}꼐냐")), Unknown);
            assert_eq!(shown("다른 글".into()), Unknown);
            assert_eq!(deletion_shown(left, "", "PRISM", left), Unknown);
            assert_eq!(deletion_shown(left, "꼐냐", "", left), Unknown);
        }
        // Only what is near the cursor of a long text.
        let near: String = long.chars().skip(8).collect();
        let text = format!("{near}꼐냐PRISM");
        assert_eq!(deletion_shown(&long, "꼐냐", "PRISM", &text), Pending);
    }

    #[test]
    fn a_report_tells_whether_a_deletion_is_done() {
        use super::{Deletion::*, deletion};
        let long = "이 글은 아주 길다 ".repeat(8);
        for left in ["", "나 ", "가", long.as_str()] {
            for (after, told) in [("", Done), ("dk", Pending), ("dkssud", Pending)] {
                assert_eq!(
                    deletion(left, "dkssud", &format!("{left}{after}"), false),
                    told
                );
            }
            // Partly deleted, or a report from before the last keys.
            assert_eq!(deletion(left, "가가", &format!("{left}가"), false), Pending);
            assert_eq!(deletion(left, "dkssud", "다른 글", false), Unknown);
        }
        // The text to delete was committed after the last report.
        for left in ["", "나 ", long.as_str()] {
            let all = format!("{left}watchtower dkssud");
            let left = format!("{left}watchtower ");
            for (cut, told) in [(6, Done), (8, Pending), (0, Pending)] {
                let text = &all[..all.len() - cut];
                assert_eq!(deletion(&left, "dkssud", text, true), told);
            }
            assert_eq!(deletion(&left, "dkssud", "다른 글", true), Unknown);
        }
        // Only the text near the cursor is reported.
        let near: String = long.chars().skip(20).collect();
        assert_eq!(deletion(&long, "dkssud", &near, false), Done);
        assert_eq!(
            deletion(&long, "dkssud", &format!("{near}dks"), false),
            Pending
        );
    }

    #[test]
    fn checks_reports_against_the_expected_text() {
        use super::expect_consistent;
        let expect = "ㅈㅈㅈ.뭎ㄷㄱ.채";
        assert!(expect_consistent("안녕하세요 ㅈㅈㅈ.뭎ㄷㄱ.채", expect));
        // A report a key or two behind.
        assert!(expect_consistent("안녕하세요 ㅈㅈㅈ.뭎ㄷㄱ.", expect));
        // Another composition than the field shows: deleting by count would
        // remove text before the token.
        assert!(!expect_consistent(
            "안녕하세요 ㅈㅈㅈ.뭎ㄷㄱ.채",
            "ㅈㅈㅈ.ㅜㅁㅍㄷㄱ.채"
        ));
    }
}
