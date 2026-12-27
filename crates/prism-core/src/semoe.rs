//! The Semoe keyboard (세벌식 모아치기 e) as fcitx5-semoe types it: a
//! three-set layout whose syllables are typed as chords, all keys of a
//! syllable pressed together in any order, or one key after another.
//!
//! The automaton follows fcitx5-semoe's engine (`crates/semoe-core`, MIT,
//! © 2026 fcitx5-semoe contributors). Its layout data is CC BY-SA 4.0 and
//! is read from the installed `semoe.layout` at run time, never kept here.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::hangul::{self, Composition};

/// In a key string, the key after this mark was pressed while the chord of
/// the key before it was still open. Keys without marks are grouped by the
/// session's record of how they were pressed (`set_stream`), or else as
/// typed one after another.
pub const JOIN: char = '\u{2}';

const FORMAT: u32 = 1;
const FILLER: u32 = 0x1160;
const CHO_FILLER: u32 = 0x115F;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Cho,
    Jung,
    Jong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    None,
    Char(char),
    Unit(Slot, u32),
    Stage(i32),
}

#[derive(Debug, Clone, Copy)]
struct KeyAction {
    act: Act,
    /// The symbol stage to keep after the key; none falls back to 0.
    next: Option<i32>,
}

/// What `semoe.conf` sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Options {
    /// Chord style (한 번에 모아치기) instead of sequential style.
    pub chord: bool,
    pub abbreviations: bool,
    /// `[chord-alias]` keys stand in for their targets inside a chord.
    pub aliases: bool,
    /// A chord ends this long after its last key press.
    pub timeout_ms: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            chord: true,
            abbreviations: true,
            aliases: false,
            timeout_ms: 40,
        }
    }
}

impl Options {
    /// Reads fcitx5-semoe's config. `None` when Old Hangul mode is on,
    /// which types other text than this reads.
    pub fn from_conf(conf: &str) -> Option<Options> {
        let mut options = Options::default();
        for line in conf.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim().trim_matches('"');
            let on = value.eq_ignore_ascii_case("true");
            match key.trim() {
                "InputStyle" => options.chord = !value.starts_with("Sequential"),
                "ChordTimeout" => {
                    options.timeout_ms = value.parse().unwrap_or(40).clamp(10, 300);
                }
                "Abbreviations" => options.abbreviations = on,
                "SlashVowelShift" => options.aliases = on,
                "OldHangul" if on => return None,
                _ => {}
            }
        }
        Some(options)
    }
}

/// A Semoe layout with the options it is typed with.
pub struct Semoe {
    options: Options,
    /// Key actions with Caps Lock and Old Hangul off, by symbol stage.
    stages: Vec<(i32, [KeyAction; 95])>,
    combine: HashMap<(Slot, u32, u32), u32>,
    /// Virtual units and the jamo they show as.
    display: HashMap<u32, u32>,
    alias: HashMap<char, char>,
    abbrev: HashMap<(u32, u32, u32), String>,
    symbol_states: HashMap<(i32, char), (i32, String)>,
    symbol_results: HashMap<(i32, char), String>,
    /// The fewest keys that type each jamo, in an order that combines.
    unit_keys: HashMap<(Slot, u32), String>,
    /// The key that types a character.
    char_keys: HashMap<char, char>,
}

impl std::fmt::Debug for Semoe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Semoe({:?})", self.options)
    }
}

// A layout is kept once for the process's life, so two are the same when
// they are the same object.
impl PartialEq for Semoe {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for Semoe {}

impl std::hash::Hash for Semoe {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::ptr::hash(self, state);
    }
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// `U+XXXX`, or `V<n>` for a virtual unit.
fn code(text: &str) -> Option<u32> {
    match text.strip_prefix("U+") {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => text.strip_prefix('V')?.parse().ok(),
    }
}

fn slot(text: &str) -> Option<Slot> {
    match text {
        "cho" => Some(Slot::Cho),
        "jung" => Some(Slot::Jung),
        "jong" => Some(Slot::Jong),
        _ => None,
    }
}

fn index(key: char) -> Option<usize> {
    (' '..='~').contains(&key).then(|| key as usize - 0x20)
}

impl Semoe {
    /// Reads the text of a `semoe.layout` file (format 1).
    pub fn parse(text: &str, options: Options) -> Result<Semoe, String> {
        let mut l = Semoe {
            options,
            stages: Vec::new(),
            combine: HashMap::new(),
            display: HashMap::new(),
            alias: HashMap::new(),
            abbrev: HashMap::new(),
            symbol_states: HashMap::new(),
            symbol_results: HashMap::new(),
            unit_keys: HashMap::new(),
            char_keys: HashMap::new(),
        };
        let mut section = "";
        let mut format = false;
        for (n, line) in text.lines().enumerate() {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let bad = |what: &str| format!("semoe.layout line {}: {what}", n + 1);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix('[') {
                section = rest.strip_suffix(']').ok_or_else(|| bad("section"))?;
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            if section.is_empty() {
                if f.first() == Some(&"format") {
                    if f.get(1).and_then(|v| v.parse().ok()) != Some(FORMAT) {
                        return Err(bad("unknown format"));
                    }
                    format = true;
                }
                continue;
            }
            if !format {
                return Err(bad("no format line"));
            }
            match section {
                "virtual" if f.len() >= 3 => {
                    let (id, shown) = code(f[0])
                        .zip(code(f[2]))
                        .ok_or_else(|| bad("virtual unit"))?;
                    l.display.insert(id, shown);
                }
                "keys" if f.len() == 7 => {
                    // Caps Lock and Old Hangul rows are not read.
                    if f[2] != "0" || f[3] != "0" {
                        continue;
                    }
                    let key = code(f[0]).and_then(char::from_u32);
                    let at = key.and_then(index).ok_or_else(|| bad("key"))?;
                    let stage: i32 = f[1].parse().map_err(|_| bad("stage"))?;
                    let act = match f[4] {
                        "none" => Act::None,
                        "char" => Act::Char(
                            code(f[5])
                                .and_then(char::from_u32)
                                .ok_or_else(|| bad("character"))?,
                        ),
                        "stage" => Act::Stage(f[5].parse().map_err(|_| bad("stage"))?),
                        other => Act::Unit(
                            slot(other).ok_or_else(|| bad("action"))?,
                            code(f[5]).ok_or_else(|| bad("unit"))?,
                        ),
                    };
                    let next = match f[6] {
                        "-" => None,
                        n => Some(n.parse().map_err(|_| bad("next stage"))?),
                    };
                    let none = KeyAction {
                        act: Act::None,
                        next: None,
                    };
                    let table = match l.stages.iter().position(|(s, _)| *s == stage) {
                        Some(i) => &mut l.stages[i].1,
                        None => {
                            l.stages.push((stage, [none; 95]));
                            &mut l.stages.last_mut().expect("just pushed").1
                        }
                    };
                    table[at] = KeyAction { act, next };
                }
                "chord-alias" if f.len() == 2 => {
                    let key = code(f[0]).and_then(char::from_u32);
                    let target = code(f[1]).and_then(char::from_u32);
                    let (key, target) = key.zip(target).ok_or_else(|| bad("chord alias"))?;
                    if options.chord && options.aliases {
                        l.alias.insert(key, target);
                    }
                }
                "combine" if f.len() == 4 => {
                    let parts = slot(f[0]).zip(code(f[1])).zip(code(f[2]).zip(code(f[3])));
                    let ((s, a), (b, to)) = parts.ok_or_else(|| bad("combination"))?;
                    l.combine.insert((s, a, b), to);
                }
                "abbrev" if f.len() == 2 => {
                    let units: Option<Vec<u32>> = f[0].split(' ').map(code).collect();
                    let units = units.ok_or_else(|| bad("abbreviation"))?;
                    if let [cho, jung, rest @ ..] = units.as_slice() {
                        let jong = rest.first().copied().unwrap_or(0);
                        l.abbrev.insert((*cho, *jung, jong), unescape(f[1]));
                    }
                }
                "symbol-state" if f.len() == 4 => {
                    let state: i32 = f[0].parse().map_err(|_| bad("symbol state"))?;
                    let input = code(f[1]).and_then(char::from_u32);
                    let next: i32 = f[2].parse().map_err(|_| bad("symbol state"))?;
                    let input = input.ok_or_else(|| bad("symbol state"))?;
                    l.symbol_states
                        .insert((state, input), (next, unescape(f[3])));
                }
                "symbol-result" if f.len() == 3 => {
                    let state: i32 = f[0].parse().map_err(|_| bad("symbol result"))?;
                    let input = code(f[1]).and_then(char::from_u32);
                    let input = input.ok_or_else(|| bad("symbol result"))?;
                    l.symbol_results.insert((state, input), unescape(f[2]));
                }
                // Sections this doesn't know (candidates) are left alone.
                _ => {}
            }
        }
        if !format {
            return Err("semoe.layout: no format line".into());
        }
        if !l.stages.iter().any(|(s, _)| *s == 0) {
            return Err("semoe.layout: no keys".into());
        }
        l.index_keys();
        Ok(l)
    }

    /// Works out the fewest keys for every jamo the keys reach, each tried
    /// with one more key at a time, and the key of each character.
    fn index_keys(&mut self) {
        let mut singles: Vec<(char, Slot, u32)> = Vec::new();
        for key in ' '..='~' {
            match self.action(key, 0).map(|a| a.act) {
                Some(Act::Unit(slot, unit)) => singles.push((key, slot, unit)),
                Some(Act::Char(c)) => {
                    let shifted = crate::layout::unshifted(key).is_some();
                    if !shifted || !self.char_keys.contains_key(&c) {
                        self.char_keys.insert(c, key);
                    }
                }
                _ => {}
            }
        }
        // Keys without Shift first, so they are the ones found.
        singles.sort_by_key(|&(key, ..)| crate::layout::unshifted(key).is_some());
        let mut found: HashMap<(Slot, u32), String> = HashMap::new();
        let mut edge: Vec<(Slot, u32, String)> = Vec::new();
        for &(key, slot, unit) in &singles {
            if let std::collections::hash_map::Entry::Vacant(slot_keys) = found.entry((slot, unit))
            {
                slot_keys.insert(key.to_string());
                edge.push((slot, unit, key.to_string()));
            }
        }
        for _ in 0..3 {
            let mut next = Vec::new();
            for (slot, unit, keys) in &edge {
                for &(key, s, added) in &singles {
                    if s != *slot {
                        continue;
                    }
                    let Some(to) = self.combined(*slot, *unit, added) else {
                        continue;
                    };
                    if let std::collections::hash_map::Entry::Vacant(slot_keys) =
                        found.entry((*slot, to))
                    {
                        let keys = format!("{keys}{key}");
                        slot_keys.insert(keys.clone());
                        next.push((*slot, to, keys));
                    }
                }
            }
            edge = next;
        }
        // A virtual unit is typed for the jamo it shows only by its own key.
        self.unit_keys = found
            .into_iter()
            .filter(|((_, unit), _)| !self.display.contains_key(unit))
            .collect();
    }

    pub fn options(&self) -> Options {
        self.options
    }

    fn action(&self, key: char, stage: i32) -> Option<KeyAction> {
        let at = index(key)?;
        let (_, table) = self.stages.iter().find(|(s, _)| *s == stage)?;
        Some(table[at])
    }

    fn combined(&self, slot: Slot, a: u32, b: u32) -> Option<u32> {
        self.combine
            .get(&(slot, a, b))
            .or_else(|| self.combine.get(&(slot, b, a)))
            .copied()
    }

    fn shown(&self, unit: u32) -> u32 {
        self.display.get(&unit).copied().unwrap_or(unit)
    }

    /// What a key types alone: a jamo's code point, or a character.
    pub(crate) fn code(&self, key: char) -> u32 {
        match self.action(key, 0).map(|a| a.act) {
            Some(Act::Unit(_, unit)) => self.shown(unit),
            Some(Act::Char(c)) => c as u32,
            _ => key as u32,
        }
    }

    /// The symbol stage after `key` typed in `stage`, and whether the key
    /// belongs to the symbol extension (Shift+J and what follows it), whose
    /// keys type other text than they do alone.
    pub fn stage_step(&self, stage: i32, key: char) -> (bool, i32) {
        let Some(action) = self.action(key, stage) else {
            return (false, 0);
        };
        match action.act {
            Act::Stage(to) => (true, to),
            _ => (stage != 0, action.next.unwrap_or(0)),
        }
    }

    /// True when the key joins or opens a chord: a jamo key, or a key that
    /// stands in for one inside a chord.
    pub fn chord_key(&self, key: char) -> bool {
        matches!(self.action(key, 0).map(|a| a.act), Some(Act::Unit(..)))
            || self.alias.contains_key(&key)
    }

    /// Whether each key continues the chord of the key before it.
    fn joins(&self, keys: &str) -> (Vec<char>, Vec<bool>) {
        if keys.contains(JOIN) {
            let mut plain = Vec::new();
            let mut joins = Vec::new();
            let mut joined = false;
            for k in keys.chars() {
                if k == JOIN {
                    joined = true;
                } else {
                    plain.push(k);
                    joins.push(std::mem::take(&mut joined));
                }
            }
            return (plain, joins);
        }
        let plain: Vec<char> = keys.chars().collect();
        if let Some(joins) = stream_joins(&plain) {
            return (plain, joins);
        }
        // Word by word: the words before the one being typed may come
        // from a list. Keys nobody pressed go one after another, a
        // syllable's keys together.
        let mut joins = Vec::with_capacity(plain.len());
        for (i, word) in plain.split(|&k| k == ' ').enumerate() {
            if i > 0 {
                joins.push(false);
            }
            match stream_joins(word) {
                Some(pressed) => joins.extend(pressed),
                None => {
                    self.run(word, None, Some(&mut joins));
                }
            }
        }
        (plain, joins)
    }

    fn run(
        &self,
        keys: &[char],
        joins: Option<&[bool]>,
        mut continued: Option<&mut Vec<bool>>,
    ) -> Composition {
        let mut run = Run {
            l: self,
            chord: joins.is_some(),
            cho: 0,
            jung: 0,
            jong: 0,
            stage: 0,
            symbol: 0,
            interim: String::new(),
            alias: None,
            out: Composition::default(),
        };
        for (i, &key) in keys.iter().enumerate() {
            if joins.is_some_and(|j| !j[i]) {
                run.finish_chord();
            }
            let went_on = run.press(key);
            if let Some(c) = continued.as_mut() {
                c.push(went_on);
            }
        }
        let before = run.out.text.chars().count();
        run.finish_chord();
        run.finish_symbol();
        run.out.pending = run.out.text.chars().count() - before;
        run.out
    }

    /// What the engine commits for the keys: abbreviations as their words,
    /// lone jamo as compatibility jamo.
    pub fn compose(&self, keys: &str) -> Composition {
        if !self.options.chord {
            let plain: Vec<char> = keys.chars().filter(|&k| k != JOIN).collect();
            return self.run(&plain, None, None);
        }
        let (plain, joins) = self.joins(keys);
        self.run(&plain, Some(&joins), None)
    }

    /// What the engine commits for keys pressed as marked: whether each
    /// joined the chord of the key before it.
    pub(crate) fn pressed(&self, keys: &[(char, bool)]) -> String {
        let (keys, joins): (Vec<char>, Vec<bool>) = keys.iter().copied().unzip();
        self.run(&keys, self.options.chord.then_some(&joins[..]), None)
            .text
    }

    /// The keys with a `JOIN` before each key pressed in the chord of the
    /// key before it, as a replay must press them. Sequential style has
    /// no chords.
    pub fn mark(&self, keys: &str) -> String {
        if !self.options.chord {
            return keys.replace(JOIN, "");
        }
        let (plain, joins) = self.joins(keys);
        let mut out = String::with_capacity(keys.len() * 2);
        for (i, (&k, &joined)) in plain.iter().zip(&joins).enumerate() {
            // Only keys that a chord takes can be held together.
            if joined && i > 0 && self.chord_key(k) && self.chord_key(plain[i - 1]) {
                out.push(JOIN);
            }
            out.push(k);
        }
        out
    }

    /// The keys that type `text`, each syllable's in the order initial,
    /// medial, final.
    pub fn decompose(&self, text: &str) -> String {
        let mut out = String::new();
        for ch in text.chars() {
            let code = ch as u32;
            let before = out.len();
            let units: &[(Slot, u32)] = &if hangul::is_syllable(ch) {
                let i = code - 0xAC00;
                [
                    (Slot::Cho, 0x1100 + i / 588),
                    (Slot::Jung, 0x1161 + (i / 28) % 21),
                    (Slot::Jong, 0x11A7 + i % 28),
                ]
            } else {
                match crate::layout::compat_to_conjoining(ch) {
                    Some(c @ 0x1100..=0x1112) => [(Slot::Cho, c), (Slot::Cho, 0), (Slot::Cho, 0)],
                    Some(c @ 0x1161..=0x1175) => {
                        [(Slot::Jung, c), (Slot::Jung, 0), (Slot::Jung, 0)]
                    }
                    Some(c) => [(Slot::Jong, c), (Slot::Jong, 0), (Slot::Jong, 0)],
                    None => {
                        out.push(self.char_keys.get(&ch).copied().unwrap_or(ch));
                        continue;
                    }
                }
            };
            let mut typed = true;
            for &(slot, unit) in units {
                if unit == 0 || unit == 0x11A7 {
                    continue;
                }
                match self.unit_keys.get(&(slot, unit)) {
                    Some(keys) => out.push_str(keys),
                    None => typed = false,
                }
            }
            if !typed {
                out.truncate(before);
                out.push(ch);
            }
        }
        out
    }
}

/// The engine's state while it reads keys.
struct Run<'a> {
    l: &'a Semoe,
    chord: bool,
    cho: u32,
    jung: u32,
    jong: u32,
    stage: i32,
    symbol: i32,
    interim: String,
    /// A chord-alias key that opened a chord: its character, and the unit
    /// it becomes when a jamo key joins.
    alias: Option<(char, Slot, u32)>,
    out: Composition,
}

impl Run<'_> {
    fn empty(&self) -> bool {
        self.cho == 0 && self.jung == 0 && self.jong == 0
    }

    fn slot(&mut self, slot: Slot) -> &mut u32 {
        match slot {
            Slot::Cho => &mut self.cho,
            Slot::Jung => &mut self.jung,
            Slot::Jong => &mut self.jong,
        }
    }

    fn push(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                c if hangul::is_syllable(c) => self.out.syllables += 1,
                c if hangul::is_vowel(c) => self.out.lone_vowels += 1,
                c if hangul::is_jamo(c) => self.out.lone_consonants += 1,
                '\u{1160}'..='\u{11A7}' | '\u{D7B0}'..='\u{D7C6}' => self.out.lone_vowels += 1,
                '\u{115F}' => {}
                '\u{1100}'..='\u{11FF}' | '\u{A960}'..='\u{A97F}' | '\u{D7CB}'..='\u{D7FF}' => {
                    self.out.lone_consonants += 1;
                }
                _ => {}
            }
        }
        self.out.text.push_str(text);
    }

    fn finish_syllable(&mut self) {
        if self.empty() {
            return;
        }
        let l = self.l;
        let (cho, jung, jong) = (l.shown(self.cho), l.shown(self.jung), l.shown(self.jong));
        (self.cho, self.jung, self.jong) = (0, 0, 0);
        if l.options.abbreviations && cho != 0 {
            let key = (cho, if jung != 0 { jung } else { FILLER }, jong);
            if let Some(word) = l.abbrev.get(&key) {
                return self.push(word);
            }
        }
        self.push(&render(cho, jung, jong));
    }

    fn finish_chord(&mut self) {
        self.finish_syllable();
        // Nothing joined the alias key: it types its own character.
        if let Some((ch, ..)) = self.alias.take() {
            self.feed_symbol(ch);
        }
    }

    fn end_syllable(&mut self) {
        if self.chord {
            self.finish_chord();
        } else {
            self.finish_syllable();
        }
    }

    fn finish_symbol(&mut self) {
        let interim = std::mem::take(&mut self.interim);
        self.out.text.push_str(&interim);
        self.symbol = 0;
    }

    fn feed_symbol(&mut self, ch: char) {
        let l = self.l;
        if !l.options.abbreviations {
            return self.out.text.push(ch);
        }
        if self.symbol != 0 {
            if let Some(text) = l.symbol_results.get(&(self.symbol, ch)) {
                self.interim.clear();
                self.symbol = 0;
                return self.push(text);
            }
            if let Some((next, interim)) = l.symbol_states.get(&(self.symbol, ch)) {
                self.symbol = *next;
                self.interim = interim.clone();
                return;
            }
            self.finish_symbol();
        }
        match l.symbol_states.get(&(0, ch)) {
            Some((next, interim)) => {
                self.symbol = *next;
                self.interim = interim.clone();
            }
            None => self.out.text.push(ch),
        }
    }

    fn fits(&self, slot: Slot, unit: u32) -> bool {
        let now = match slot {
            Slot::Cho => self.cho,
            Slot::Jung => self.jung,
            Slot::Jong => self.jong,
        };
        now == 0 || self.l.combined(slot, now, unit).is_some()
    }

    /// Adds a unit. True when it went into the syllable being typed.
    fn add_unit(&mut self, slot: Slot, unit: u32) -> bool {
        // Typed one after another, an initial after a medial or final
        // starts the next syllable.
        let starts = !self.chord && slot == Slot::Cho && (self.jung != 0 || self.jong != 0);
        if !starts {
            let now = *self.slot(slot);
            let to = if now == 0 {
                Some(unit)
            } else {
                self.l.combined(slot, now, unit)
            };
            if let Some(to) = to {
                let went_on = !self.empty();
                *self.slot(slot) = to;
                return went_on;
            }
        }
        self.finish_syllable();
        *self.slot(slot) = unit;
        false
    }

    /// One key press. True when the key went into the syllable being typed.
    fn press(&mut self, key: char) -> bool {
        let l = self.l;
        let Some(action) = l.action(key, self.stage).filter(|_| key != ' ') else {
            // Space, Enter: the engine commits what it holds and lets the
            // key through.
            self.finish_chord();
            self.finish_symbol();
            self.stage = 0;
            self.out.text.push(key);
            return false;
        };
        let alias = match action.act {
            Act::Char(_) if self.chord => {
                l.alias
                    .get(&key)
                    .and_then(|&target| match l.action(target, self.stage)?.act {
                        Act::Unit(slot, unit) => Some((slot, unit)),
                        _ => None,
                    })
            }
            _ => None,
        };
        self.stage = action.next.unwrap_or(0);
        match action.act {
            Act::None => false,
            Act::Stage(stage) => {
                self.end_syllable();
                self.finish_symbol();
                self.stage = stage;
                false
            }
            Act::Char(c) => match alias {
                Some((slot, unit)) if self.empty() && self.alias.is_none() => {
                    self.alias = Some((c, slot, unit));
                    false
                }
                Some((slot, unit)) if !self.empty() && self.fits(slot, unit) => {
                    self.add_unit(slot, unit)
                }
                _ => {
                    self.end_syllable();
                    self.feed_symbol(c);
                    false
                }
            },
            Act::Unit(slot, unit) => {
                self.finish_symbol();
                let mut went_on = false;
                if let Some((_, s, u)) = self.alias.take() {
                    self.add_unit(s, u);
                    went_on = true;
                }
                self.add_unit(slot, unit) || went_on
            }
        }
    }
}

const CHO_COMPAT: [u16; 19] = [
    0x3131, 0x3132, 0x3134, 0x3137, 0x3138, 0x3139, 0x3141, 0x3142, 0x3143, 0x3145, 0x3146, 0x3147,
    0x3148, 0x3149, 0x314A, 0x314B, 0x314C, 0x314D, 0x314E,
];

const JONG_COMPAT: [u16; 27] = [
    0x3131, 0x3132, 0x3133, 0x3134, 0x3135, 0x3136, 0x3137, 0x3139, 0x313A, 0x313B, 0x313C, 0x313D,
    0x313E, 0x313F, 0x3140, 0x3141, 0x3142, 0x3144, 0x3145, 0x3146, 0x3147, 0x3148, 0x314A, 0x314B,
    0x314C, 0x314D, 0x314E,
];

/// Archaic jamo that have a compatibility form.
const OLD_COMPAT: [(u32, u16); 29] = [
    (0x1114, 0x3165),
    (0x1115, 0x3166),
    (0x111C, 0x316E),
    (0x111D, 0x3171),
    (0x111E, 0x3172),
    (0x1120, 0x3173),
    (0x1122, 0x3174),
    (0x1123, 0x3175),
    (0x1127, 0x3176),
    (0x1129, 0x3177),
    (0x112B, 0x3178),
    (0x112C, 0x3179),
    (0x112D, 0x317A),
    (0x112E, 0x317B),
    (0x112F, 0x317C),
    (0x1132, 0x317D),
    (0x1136, 0x317E),
    (0x1140, 0x317F),
    (0x1147, 0x3180),
    (0x114C, 0x3181),
    (0x1157, 0x3184),
    (0x1159, 0x3186),
    (0x1184, 0x3187),
    (0x1185, 0x3188),
    (0x1188, 0x3189),
    (0x1191, 0x318A),
    (0x1192, 0x318B),
    (0x1194, 0x318C),
    (0x119E, 0x318D),
];

fn compat(unit: u32) -> Option<char> {
    let c = match unit {
        0x1100..=0x1112 => u32::from(CHO_COMPAT[(unit - 0x1100) as usize]),
        0x1161..=0x1175 => 0x314F + (unit - 0x1161),
        0x11A8..=0x11C2 => u32::from(JONG_COMPAT[(unit - 0x11A8) as usize]),
        _ => u32::from(OLD_COMPAT.iter().find(|(jamo, _)| *jamo == unit)?.1),
    };
    char::from_u32(c)
}

/// A syllable as the engine commits it: a modern one as one character, a
/// jamo alone in its compatibility form, anything else as conjoining jamo
/// with fillers.
fn render(cho: u32, jung: u32, jong: u32) -> String {
    let mut out = String::new();
    let mut push = |c: u32| out.push(char::from_u32(c).unwrap_or('\u{FFFD}'));
    let modern = (0x1100..=0x1112).contains(&cho)
        && (0x1161..=0x1175).contains(&jung)
        && (jong == 0 || (0x11A8..=0x11C2).contains(&jong));
    if modern {
        let tail = if jong == 0 { 0 } else { jong - 0x11A7 };
        push(0xAC00 + (cho - 0x1100) * 588 + (jung - 0x1161) * 28 + tail);
        return out;
    }
    let units = [cho, jung, jong];
    let mut present = units.into_iter().filter(|&u| u != 0);
    if let (Some(only), None) = (present.next(), present.next())
        && let Some(c) = compat(only)
    {
        return c.to_string();
    }
    push(if cho != 0 { cho } else { CHO_FILLER });
    push(if jung != 0 { jung } else { FILLER });
    if jong != 0 {
        push(jong);
    }
    out
}

thread_local! {
    /// The keys the session on this thread saw last, as the engine reads
    /// them, and whether each joined the chord of the key before it.
    static STREAM: RefCell<(Vec<char>, Vec<bool>)> = const { RefCell::new((Vec::new(), Vec::new())) };
}

/// Tells `compose` how the keys typed lately were pressed, so the keys of a
/// word, which callers pass without marks, are grouped as their chords were.
pub fn set_stream(keys: &[(char, bool)]) {
    STREAM.with(|s| {
        let mut s = s.borrow_mut();
        s.0.clear();
        s.1.clear();
        s.0.extend(keys.iter().map(|k| k.0));
        s.1.extend(keys.iter().map(|k| k.1));
    });
}

/// How `keys` were pressed, when the stream holds them: at its end, right
/// before its last key (a word judged before the key that follows it), or
/// where they last were.
fn stream_joins(keys: &[char]) -> Option<Vec<bool>> {
    STREAM.with(|s| {
        let s = s.borrow();
        let (stream, joins) = (&s.0, &s.1);
        let n = keys.len();
        if n == 0 || n > stream.len() {
            return None;
        }
        let at = |start: usize| (stream[start..start + n] == *keys).then_some(start);
        let last = stream.len() - n;
        let start = at(last)
            .or_else(|| last.checked_sub(1).and_then(at))
            .or_else(|| (0..last).rev().find_map(at))?;
        Some(joins[start..start + n].to_vec())
    })
}

/// The chords fcitx5-semoe reads from key presses and releases, by time: a
/// chord takes the keys pressed while any of its keys is held, until
/// `timeout_ms` after its last press.
#[derive(Debug, Default, Clone)]
pub struct Chords {
    chord: Vec<u32>,
    held: Vec<u32>,
    deadline: Option<u64>,
}

/// What a key is to the chord in progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// A jamo key, or a key that stands in for one inside a chord.
    Chord,
    /// A key that types a character: it ends the chord.
    Symbol,
    Space,
    BackSpace,
    /// Any other key: the engine commits what it holds.
    Other,
}

impl Chords {
    /// A key press. `Some(joined)`: whether the key came while a chord was
    /// open, which it then joins. `None` for the repeat of a key that is
    /// held, which the engine ignores while it is the input method in use
    /// (`active`).
    pub fn press(
        &mut self,
        code: u32,
        kind: Press,
        active: bool,
        time_ms: u64,
        timeout_ms: u32,
    ) -> Option<bool> {
        if self.deadline.is_some_and(|d| time_ms >= d) {
            self.chord.clear();
            self.deadline = None;
        }
        if self.held.contains(&code) {
            return (!active).then_some(false);
        }
        let joined = !self.chord.is_empty();
        match kind {
            Press::Chord => {
                self.chord.push(code);
                self.deadline = Some(time_ms + u64::from(timeout_ms));
            }
            Press::Space if joined => self.chord.push(code),
            Press::BackSpace => return Some(false),
            Press::Space | Press::Symbol | Press::Other => {
                self.chord.clear();
                self.deadline = None;
            }
        }
        // The engine takes these keys, and so ignores their repeats.
        if matches!(kind, Press::Chord | Press::Symbol) || kind == Press::Space && joined {
            self.held.push(code);
        }
        Some(joined && kind != Press::Other)
    }

    pub fn release(&mut self, code: u32) {
        self.held.retain(|&c| c != code);
        let before = self.chord.len();
        self.chord.retain(|&c| c != code);
        if before > 0 && self.chord.is_empty() {
            self.deadline = None;
        }
    }

    pub fn clear(&mut self) {
        *self = Chords::default();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The installed layout, when fcitx5-semoe is on this machine.
    fn installed(options: Options) -> Option<Semoe> {
        let path = std::env::var("EVAL_SEMOE")
            .unwrap_or_else(|_| "/usr/share/fcitx5/semoe/semoe.layout".into());
        let text = std::fs::read_to_string(path).ok()?;
        Some(Semoe::parse(&text, options).expect("the installed layout parses"))
    }

    fn permutations(keys: &[char]) -> Vec<Vec<char>> {
        if keys.len() <= 1 {
            return vec![keys.to_vec()];
        }
        let mut out = Vec::new();
        for i in 0..keys.len() {
            let mut rest = keys.to_vec();
            let first = rest.remove(i);
            for mut p in permutations(&rest) {
                p.insert(0, first);
                out.push(p);
            }
        }
        out
    }

    fn chord(keys: &[char]) -> String {
        let mut out = String::new();
        for (i, k) in keys.iter().enumerate() {
            if i > 0 {
                out.push(JOIN);
            }
            out.push(*k);
        }
        out
    }

    /// A small layout in the file's format, with key assignments of its
    /// own: q w e r type initials, a s d f vowels (f a virtual one shown
    /// as ㅜ), z x c finals.
    fn small(options: Options) -> Semoe {
        Semoe::parse(&small_text(), options).expect("the layout parses")
    }

    pub(crate) fn small_text() -> String {
        let mut text = String::from("format\t1\n[virtual]\nV900\tjung\tU+116E\n[keys]\n");
        let mut key = |key: char, stage: i32, action: &str, arg: &str, next: &str| {
            text.push_str(&format!(
                "U+{:04X}\t{stage}\t0\t0\t{action}\t{arg}\t{next}\n",
                key as u32
            ));
        };
        for (k, unit) in [
            ('q', "U+1100"),
            ('w', "U+1102"),
            ('e', "U+110B"),
            ('r', "U+1112"),
        ] {
            key(k, 0, "cho", unit, "-");
        }
        for (k, unit) in [
            ('a', "U+1161"),
            ('s', "U+1169"),
            ('d', "U+1175"),
            ('f', "V900"),
        ] {
            key(k, 0, "jung", unit, "-");
        }
        for (k, unit) in [('z', "U+11AB"), ('x', "U+11A8"), ('c', "U+11AF")] {
            key(k, 0, "jong", unit, "-");
        }
        for k in ['1', ',', '.', '/', '!'] {
            key(k, 0, "char", &format!("U+{:04X}", k as u32), "-");
        }
        // Shift and a letter type a sign, and one key another mark than Latin.
        for (k, sign) in [
            ('D', "U+2661"),
            ('E', "U+2191"),
            ('R', "U+2193"),
            ('A', "U+25B3"),
            ('W', "U+300C"),
            (';', "U+003E"),
        ] {
            key(k, 0, "char", sign, "-");
        }
        key('J', 0, "stage", "100", "-");
        key('q', 100, "char", "U+203B", "-");
        key('w', 100, "char", "U+2192", "101");
        key('q', 101, "char", "U+2190", "-");
        text.push_str(
            "[chord-alias]\nU+002F\tU+0073\n\
             [combine]\ncho\tU+1100\tU+1100\tU+1101\n\
             jung\tU+1169\tU+1161\tU+116A\njung\tV900\tU+1175\tU+1171\n\
             jong\tU+11AF\tU+11A8\tU+11B0\n\
             [abbrev]\nU+1100 U+1160 U+11AB\t그는 \nU+1112 U+1161 U+11A8\t한국\n\
             [symbol-state]\n0\tU+002C\t7\t,\n\
             [symbol-result]\n7\tU+002E\t…\n",
        );
        text
    }

    const SEQUENTIAL: Options = Options {
        chord: false,
        abbreviations: true,
        aliases: false,
        timeout_ms: 40,
    };

    fn text(l: &Semoe, keys: &str) -> String {
        set_stream(&[]);
        l.compose(keys).text
    }

    #[test]
    fn a_chord_types_a_syllable_in_any_order() {
        let l = small(Options::default());
        for p in permutations(&['r', 's', 'a', 'z']) {
            assert_eq!(text(&l, &chord(&p)), "환", "{p:?}");
        }
        // Two keys of one slot combine, in either order.
        assert_eq!(text(&l, &chord(&['x', 'c', 'e', 'd'])), "읽");
        assert_eq!(text(&l, &chord(&['q', 'a', 'q'])), "까");
        // The virtual vowel shows as its jamo and combines as itself.
        assert_eq!(text(&l, &chord(&['e', 'f'])), "우");
        assert_eq!(text(&l, &chord(&['d', 'f', 'e'])), "위");
    }

    #[test]
    fn chords_follow_how_the_keys_were_pressed() {
        let l = small(Options::default());
        let ga_na = format!("{}{}", chord(&['a', 'q']), chord(&['w', 'a']));
        assert_eq!(text(&l, &ga_na), "가나");
        let c = l.compose(&ga_na);
        assert_eq!((c.text.as_str(), c.pending), ("가나", 1));
        // Without marks the record of the keys says which were together.
        set_stream(&[('a', false), ('q', true), ('w', false), ('a', true)]);
        assert_eq!(l.compose("aqwa").text, "가나");
        // The word before its last key, and a part of it.
        assert_eq!(l.compose("aqw").text, "가ㄴ");
        assert_eq!(l.compose("aq").text, "가");
        // Keys nobody pressed are read one after another.
        set_stream(&[]);
        assert_eq!(l.compose("qawa").text, "가나");
        assert_eq!(l.mark("qawa"), format!("q{JOIN}aw{JOIN}a"));
        assert_eq!(l.mark("qa wa"), format!("q{JOIN}a w{JOIN}a"));
        // A unit that doesn't fit the chord's syllable starts the next one.
        assert_eq!(text(&l, &chord(&['q', 'a', 'w'])), "가ㄴ");
    }

    #[test]
    fn sequential_style_reads_keys_in_order() {
        let l = small(SEQUENTIAL);
        assert_eq!(text(&l, "rsazwa"), "환나");
        assert_eq!(text(&l, "qq"), "ㄲ");
        // An initial after a vowel starts a syllable.
        assert_eq!(text(&l, "aq"), "ㅏㄱ");
        assert_eq!(l.mark(&format!("q{JOIN}a")), "qa");
    }

    #[test]
    fn abbreviations_type_their_words() {
        let l = small(Options::default());
        assert_eq!(text(&l, &chord(&['z', 'q'])), "그는 ");
        assert_eq!(text(&l, &chord(&['x', 'a', 'r'])), "한국");
        assert_eq!(text(&l, &chord(&['a', 'r'])), "하");
        let off = small(Options {
            abbreviations: false,
            ..Options::default()
        });
        assert_eq!(text(&off, &chord(&['x', 'a', 'r'])), "학");
    }

    #[test]
    fn an_alias_key_is_a_vowel_only_inside_a_chord() {
        let l = small(Options {
            aliases: true,
            ..Options::default()
        });
        assert_eq!(text(&l, &chord(&['e', '/'])), "오");
        assert_eq!(text(&l, &chord(&['/', 'e'])), "오");
        assert_eq!(text(&l, "/"), "/");
        assert!(l.chord_key('/') && l.chord_key('q') && !l.chord_key('1'));
        assert_eq!(text(&small(Options::default()), &chord(&['e', '/'])), "ㅇ/");
    }

    #[test]
    fn symbols_wait_for_the_key_that_completes_them() {
        let l = small(Options::default());
        assert_eq!(text(&l, ",."), "…");
        assert_eq!(text(&l, ",1"), ",1");
        assert_eq!(text(&l, &format!("{},", chord(&['q', 'a']))), "가,");
        assert_eq!(text(&l, "q1 "), "ㄱ1 ");
    }

    #[test]
    fn the_symbol_extension_is_told_apart() {
        let l = small(Options::default());
        assert_eq!(l.stage_step(0, 'q'), (false, 0));
        assert_eq!(l.stage_step(0, 'J'), (true, 100));
        assert_eq!(l.stage_step(100, 'q'), (true, 0));
        assert_eq!(l.stage_step(100, 'w'), (true, 101));
        assert_eq!(text(&l, "Jq"), "※");
        assert_eq!(text(&l, "Jwq"), "→←");
        assert_eq!(l.code('q'), 0x1100);
        assert_eq!(l.code('f'), 0x116E);
        assert_eq!(l.code('1'), '1' as u32);
    }

    #[test]
    fn text_comes_back_from_its_keys() {
        for options in [Options::default(), SEQUENTIAL] {
            let l = small(options);
            for word in ["환", "가나", "읽고", "위", "ㄱ", "ㅏ", "1,"] {
                let keys = l.decompose(word);
                assert_eq!(text(&l, &keys), word, "{keys}");
            }
            assert_eq!(l.decompose("간"), "qaz");
        }
    }

    #[test]
    fn options_come_from_the_config_file() {
        assert_eq!(Options::from_conf(""), Some(Options::default()));
        let conf = "InputStyle=\"Sequential (순서대로)\"\nChordTimeout=500\n\
                    Abbreviations=False\nSlashVowelShift=True\n";
        assert_eq!(
            Options::from_conf(conf),
            Some(Options {
                chord: false,
                abbreviations: false,
                aliases: true,
                timeout_ms: 300,
            })
        );
        assert_eq!(Options::from_conf("OldHangul=True\n"), None);
        assert!(Semoe::parse("[keys]\n", Options::default()).is_err());
        assert!(Semoe::parse("format\t9\n[keys]\n", Options::default()).is_err());
    }

    #[test]
    fn keys_join_a_chord_while_it_is_open() {
        let mut c = Chords::default();
        assert_eq!(c.press(1, Press::Chord, true, 0, 40), Some(false));
        assert_eq!(c.press(2, Press::Chord, true, 10, 40), Some(true));
        // The engine ignores a held key's repeats.
        assert_eq!(c.press(2, Press::Chord, true, 20, 40), None);
        assert_eq!(c.press(2, Press::Chord, false, 20, 40), Some(false));
        // Space joins an open chord.
        assert_eq!(c.press(9, Press::Space, true, 30, 40), Some(true));
        for code in [1, 2, 9] {
            c.release(code);
        }
        assert_eq!(c.press(3, Press::Chord, true, 100, 40), Some(false));
        // Still held, but too long after the last press.
        assert_eq!(c.press(4, Press::Chord, true, 200, 40), Some(false));
        c.release(3);
        c.release(4);
        assert_eq!(c.press(9, Press::Space, true, 300, 40), Some(false));
        // A symbol ends the chord.
        assert_eq!(c.press(5, Press::Chord, true, 400, 40), Some(false));
        assert_eq!(c.press(6, Press::Symbol, true, 410, 40), Some(true));
        assert_eq!(c.press(7, Press::Chord, true, 420, 40), Some(false));
    }

    #[test]
    fn the_installed_layout_types_every_syllable_in_any_order() {
        let Some(l) = installed(Options::default()) else {
            return;
        };
        set_stream(&[]);
        for code in 0xAC00..=0xD7A3u32 {
            let ch = char::from_u32(code).unwrap().to_string();
            let keys: Vec<char> = l.decompose(&ch).chars().collect();
            assert!(!keys.is_empty(), "{ch}");
            assert_eq!(l.compose(&keys.iter().collect::<String>()).text, ch);
            // Every order of four keys, and the reverse of longer chords.
            let orders = if keys.len() <= 4 {
                permutations(&keys)
            } else {
                vec![keys.iter().rev().copied().collect()]
            };
            for p in orders {
                assert_eq!(l.compose(&chord(&p)).text, ch, "{p:?}");
            }
        }
    }

    #[test]
    fn the_installed_layout_types_the_korean_word_list() {
        let list = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/dict/ko.txt");
        let Ok(list) = std::fs::read_to_string(list) else {
            return;
        };
        for options in [Options::default(), SEQUENTIAL] {
            let Some(l) = installed(options) else {
                return;
            };
            set_stream(&[]);
            let mut words = 0;
            for word in list.lines().filter_map(|l| l.split_whitespace().next()) {
                if !word.chars().all(hangul::is_syllable) {
                    continue;
                }
                let keys = l.decompose(word);
                assert_eq!(l.compose(&keys).text, word, "{keys}");
                assert_eq!(l.compose(&l.mark(&keys)).text, word, "{keys}");
                words += 1;
            }
            assert!(words > 10_000, "{words}");
        }
    }
}
