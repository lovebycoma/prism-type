//! Keyboard layouts. Keys are identified by physical position, named after
//! the character that position produces on US QWERTY. Each word can then be
//! read through any Latin layout and any Korean layout.

use crate::hangul::{self, Composition};
use crate::layout_tables as t;
use crate::libhangul;
use crate::semoe::Semoe;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum LatinLayout {
    #[default]
    Qwerty,
    Dvorak,
    ProgrammerDvorak,
    Colemak,
    ColemakDh,
    ColemakDhWide,
    Workman,
    /// A layout read from XKB symbols (`xkb::read`), such as a user's own map.
    Custom(&'static [char; 95]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum KoreanLayout {
    #[default]
    Dubeolsik,
    Sebeolsik390,
    SebeolsikFinal,
    SebeolsikNoshift,
    DubeolsikYetgeul,
    SebeolsikDubeol,
    SebeolsikYetgeul,
    Romaja,
    Ahnmatae,
    /// A keyboard that fcitx5-hangul reads through another Latin layout:
    /// it maps the character a key types to a jamo, so on a group whose
    /// layout is Dvorak or Gallium the jamo move with the letters.
    Remapped(&'static Remap),
    /// The Semoe keyboard of fcitx5-semoe, read from its layout file
    /// (`KoreanLayout::semoe`).
    Semoe(&'static Semoe),
}

/// A Korean keyboard and the Latin layout whose characters it reads.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Remap {
    kind: KoreanLayout,
    base: LatinLayout,
}

impl Remap {
    fn key(&self, physical: char) -> char {
        self.base.output(physical)
    }

    fn keys(&self, keys: &str) -> String {
        keys.chars().map(|k| self.key(k)).collect()
    }

    /// The physical keys for keys named on QWERTY.
    fn physical(&self, keys: &str) -> String {
        keys.chars()
            .map(|c| self.base.physical(c).unwrap_or(c))
            .collect()
    }
}

fn table_index(physical: char) -> Option<usize> {
    let code = physical as u32;
    (t::FIRST..t::FIRST + 95)
        .contains(&code)
        .then(|| (code - t::FIRST) as usize)
}

/// US QWERTY shift pairs, used to find the unshifted key of a shifted char.
const SHIFT_PAIRS: &[(char, char)] = &[
    ('`', '~'),
    ('1', '!'),
    ('2', '@'),
    ('3', '#'),
    ('4', '$'),
    ('5', '%'),
    ('6', '^'),
    ('7', '&'),
    ('8', '*'),
    ('9', '('),
    ('0', ')'),
    ('-', '_'),
    ('=', '+'),
    ('[', '{'),
    (']', '}'),
    ('\\', '|'),
    (';', ':'),
    ('\'', '"'),
    (',', '<'),
    ('.', '>'),
    ('/', '?'),
];

/// Returns the unshifted physical key if `physical` needs Shift.
pub fn unshifted(physical: char) -> Option<char> {
    if physical.is_ascii_uppercase() {
        return Some(physical.to_ascii_lowercase());
    }
    SHIFT_PAIRS
        .iter()
        .find(|(_, hi)| *hi == physical)
        .map(|(lo, _)| *lo)
}

/// The character Shift types on a US QWERTY key.
pub fn shifted(physical: char) -> Option<char> {
    if physical.is_ascii_lowercase() {
        return Some(physical.to_ascii_uppercase());
    }
    SHIFT_PAIRS
        .iter()
        .find(|(lo, _)| *lo == physical)
        .map(|(_, hi)| *hi)
}

impl Layouts {
    /// Unshifted keys that type a word in some mode: letters of the Latin
    /// layout or jamo of the Korean one (a to z on QWERTY with 두벌식;
    /// with 세벌식 also digits and punctuation keys).
    pub fn word_keys(&self) -> Vec<char> {
        (' '..='~')
            .filter(|&k| k != ' ' && unshifted(k).is_none())
            .filter(|&k| self.latin.output(k).is_ascii_alphabetic() || self.korean.is_jamo_key(k))
            .collect()
    }
}

impl LatinLayout {
    pub const ALL: [LatinLayout; 7] = [
        LatinLayout::Qwerty,
        LatinLayout::Dvorak,
        LatinLayout::ProgrammerDvorak,
        LatinLayout::Colemak,
        LatinLayout::ColemakDh,
        LatinLayout::ColemakDhWide,
        LatinLayout::Workman,
    ];

    pub fn id(self) -> &'static str {
        match self {
            LatinLayout::Qwerty => "qwerty",
            LatinLayout::Dvorak => "dvorak",
            LatinLayout::ProgrammerDvorak => "programmer-dvorak",
            LatinLayout::Colemak => "colemak",
            LatinLayout::ColemakDh => "colemak-dh",
            LatinLayout::ColemakDhWide => "colemak-dh-wide",
            LatinLayout::Workman => "workman",
            LatinLayout::Custom(_) => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LatinLayout::Qwerty => "QWERTY",
            LatinLayout::Dvorak => "Dvorak",
            LatinLayout::ProgrammerDvorak => "Programmer Dvorak",
            LatinLayout::Colemak => "Colemak",
            LatinLayout::ColemakDh => "Colemak-DH",
            LatinLayout::ColemakDhWide => "Colemak-DH Wide",
            LatinLayout::Workman => "Workman",
            LatinLayout::Custom(_) => "XKB",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.id() == id)
    }

    /// Maps an fcitx5 keyboard input method such as `keyboard-us-colemak_dh`.
    pub fn from_input_method(name: &str) -> Option<Self> {
        let variant = name.strip_prefix("keyboard-")?;
        Some(match variant {
            "us" | "kr" | "kr-kr104" => LatinLayout::Qwerty,
            "us-dvorak" | "us-dvorak-alt-intl" | "us-dvorak-intl" => LatinLayout::Dvorak,
            "us-dvp" => LatinLayout::ProgrammerDvorak,
            "us-colemak" => LatinLayout::Colemak,
            "us-colemak_dh" | "us-colemak_dh_iso" => LatinLayout::ColemakDh,
            "us-colemak_dh_wide" | "us-colemak_dh_wide_iso" => LatinLayout::ColemakDhWide,
            "us-workman" | "us-workman-intl" => LatinLayout::Workman,
            _ => return None,
        })
    }

    fn table(self) -> &'static [char; 95] {
        match self {
            LatinLayout::Qwerty => &t::QWERTY,
            LatinLayout::Dvorak => &t::DVORAK,
            LatinLayout::ProgrammerDvorak => &t::PROGRAMMERDVORAK,
            LatinLayout::Colemak => &t::COLEMAK,
            LatinLayout::ColemakDh => &t::COLEMAKDH,
            LatinLayout::ColemakDhWide => &t::COLEMAKDHWIDE,
            LatinLayout::Workman => &t::WORKMAN,
            LatinLayout::Custom(table) => table,
        }
    }

    /// A layout with this table: a built-in one when it has the same
    /// table, otherwise a custom one. Tables are kept for the process's
    /// life, once each, so a layout stays `Copy`.
    pub fn from_table(table: [char; 95]) -> Self {
        if let Some(l) = Self::ALL.into_iter().find(|l| *l.table() == table) {
            return l;
        }
        static KEPT: std::sync::Mutex<Vec<&'static [char; 95]>> = std::sync::Mutex::new(Vec::new());
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = kept.iter().find(|t| ***t == table) {
            return LatinLayout::Custom(t);
        }
        let t: &'static [char; 95] = Box::leak(Box::new(table));
        kept.push(t);
        LatinLayout::Custom(t)
    }

    /// The character a physical key produces in this layout.
    pub fn output(self, physical: char) -> char {
        table_index(physical)
            .map(|i| self.table()[i])
            .unwrap_or(physical)
    }

    pub fn text(self, keys: &str) -> String {
        keys.chars().map(|k| self.output(k)).collect()
    }

    /// The physical key that produces `ch`, if any.
    pub fn physical(self, ch: char) -> Option<char> {
        let i = self.table().iter().position(|&c| c == ch)?;
        char::from_u32(t::FIRST + i as u32)
    }

    /// Converts text typed in this layout back to physical keys.
    pub fn keys_for(self, text: &str) -> String {
        text.chars()
            .map(|c| self.physical(c).unwrap_or(c))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JamoClass {
    Cho,
    Jung,
    Jong,
}

fn class_of(code: u32) -> Option<JamoClass> {
    match code {
        0x1100..=0x1112 => Some(JamoClass::Cho),
        0x1161..=0x1175 => Some(JamoClass::Jung),
        0x11A8..=0x11C2 => Some(JamoClass::Jong),
        _ => None,
    }
}

const COMPAT_CHO: [char; 19] = [
    'ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ',
    'ㅌ', 'ㅍ', 'ㅎ',
];
const COMPAT_JONG: [char; 27] = [
    'ㄱ', 'ㄲ', 'ㄳ', 'ㄴ', 'ㄵ', 'ㄶ', 'ㄷ', 'ㄹ', 'ㄺ', 'ㄻ', 'ㄼ', 'ㄽ', 'ㄾ', 'ㄿ', 'ㅀ', 'ㅁ',
    'ㅂ', 'ㅄ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ',
];

fn compat(code: u32) -> char {
    match class_of(code) {
        Some(JamoClass::Cho) => COMPAT_CHO[(code - 0x1100) as usize],
        Some(JamoClass::Jung) => char::from_u32(0x314F + code - 0x1161).unwrap_or('?'),
        Some(JamoClass::Jong) => COMPAT_JONG[(code - 0x11A8) as usize],
        None => char::from_u32(code).unwrap_or('?'),
    }
}

impl KoreanLayout {
    pub const ALL: [KoreanLayout; 9] = [
        KoreanLayout::Dubeolsik,
        KoreanLayout::Sebeolsik390,
        KoreanLayout::SebeolsikFinal,
        KoreanLayout::SebeolsikNoshift,
        KoreanLayout::DubeolsikYetgeul,
        KoreanLayout::SebeolsikDubeol,
        KoreanLayout::SebeolsikYetgeul,
        KoreanLayout::Romaja,
        KoreanLayout::Ahnmatae,
    ];

    pub fn id(self) -> &'static str {
        match self {
            KoreanLayout::Remapped(r) => r.kind.id(),
            KoreanLayout::Semoe(_) => "semoe",
            KoreanLayout::Dubeolsik => "dubeolsik",
            KoreanLayout::Sebeolsik390 => "sebeolsik-390",
            KoreanLayout::SebeolsikFinal => "sebeolsik-final",
            KoreanLayout::SebeolsikNoshift => "sebeolsik-noshift",
            KoreanLayout::DubeolsikYetgeul => "dubeolsik-yetgeul",
            KoreanLayout::SebeolsikDubeol => "sebeolsik-dubeol",
            KoreanLayout::SebeolsikYetgeul => "sebeolsik-yetgeul",
            KoreanLayout::Romaja => "romaja",
            KoreanLayout::Ahnmatae => "ahnmatae",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            KoreanLayout::Remapped(r) => r.kind.label(),
            KoreanLayout::Semoe(_) => "세모이 (Semoe)",
            KoreanLayout::Dubeolsik => "두벌식 (Dubeolsik)",
            KoreanLayout::Sebeolsik390 => "세벌식 390 (Sebeolsik 390)",
            KoreanLayout::SebeolsikFinal => "세벌식 최종 (Sebeolsik Final)",
            KoreanLayout::SebeolsikNoshift => "세벌식 순아래 (Sebeolsik Noshift)",
            KoreanLayout::DubeolsikYetgeul => "두벌식 옛글 (Dubeolsik Yetgeul)",
            KoreanLayout::SebeolsikDubeol => "세벌식 두벌 배열 (Sebeolsik Dubeol Layout)",
            KoreanLayout::SebeolsikYetgeul => "세벌식 옛글 (Sebeolsik Yetgeul)",
            KoreanLayout::Romaja => "로마자 (Romaja)",
            KoreanLayout::Ahnmatae => "안마태 (Ahnmatae)",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.id() == id)
    }

    /// Maps the `Keyboard` value of fcitx5-hangul's config.
    pub fn from_fcitx(name: &str) -> Option<Self> {
        Some(match name.trim() {
            "Dubeolsik" => KoreanLayout::Dubeolsik,
            "Sebeolsik 390" => KoreanLayout::Sebeolsik390,
            "Sebeolsik Final" => KoreanLayout::SebeolsikFinal,
            "Sebeolsik Noshift" => KoreanLayout::SebeolsikNoshift,
            "Dubeolsik Yetgeul" => KoreanLayout::DubeolsikYetgeul,
            "Sebeolsik Dubeol Layout" => KoreanLayout::SebeolsikDubeol,
            "Sebeolsik Yetgeul" => KoreanLayout::SebeolsikYetgeul,
            "Romaja" => KoreanLayout::Romaja,
            "Ahnmatae" => KoreanLayout::Ahnmatae,
            _ => return None,
        })
    }

    /// The Semoe keyboard from the text of fcitx5-semoe's `semoe.layout`,
    /// typed with `options`. Kept for the process's life, once for each
    /// text and options, so a layout stays `Copy`.
    pub fn semoe(text: &str, options: crate::semoe::Options) -> Result<Self, String> {
        use std::hash::{Hash, Hasher};
        type Kept = Vec<(u64, crate::semoe::Options, &'static Semoe)>;
        static KEPT: std::sync::Mutex<Kept> = std::sync::Mutex::new(Vec::new());
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut hasher);
        let hash = hasher.finish();
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((.., l)) = kept.iter().find(|(h, o, _)| *h == hash && *o == options) {
            return Ok(KoreanLayout::Semoe(l));
        }
        let l: &'static Semoe = Box::leak(Box::new(Semoe::parse(text, options)?));
        kept.push((hash, options, l));
        Ok(KoreanLayout::Semoe(l))
    }

    fn as_semoe(self) -> Option<&'static Semoe> {
        match self {
            KoreanLayout::Semoe(l) => Some(l),
            KoreanLayout::Remapped(r) => r.kind.as_semoe(),
            _ => None,
        }
    }

    /// True when a syllable's keys are pressed together, in any order, and
    /// the engine commits the syllable when they are released.
    pub fn chorded(self) -> bool {
        self.as_semoe().is_some_and(|l| l.options().chord)
    }

    /// True when everything a key types in Hangul mode comes from the
    /// engine's commits, symbols and digits too, some of them later or as
    /// other text (abbreviations).
    pub fn commits_all(self) -> bool {
        self.as_semoe().is_some()
    }

    /// How long after its last key press a chord ends, in milliseconds.
    pub fn chord_timeout_ms(self) -> u32 {
        self.as_semoe().map_or(0, |l| l.options().timeout_ms)
    }

    /// The symbol stage after a key typed in `stage`, and whether the key
    /// belongs to a symbol extension, where keys type other text than they
    /// do alone. Keyboards without one stay at stage 0.
    pub fn stage_step(self, stage: i32, physical: char) -> (bool, i32) {
        match self.as_semoe() {
            Some(l) => l.stage_step(stage, self.engine_key(physical)),
            None => (false, 0),
        }
    }

    /// True when the key joins or opens a chord.
    pub fn chord_key(self, physical: char) -> bool {
        self.as_semoe()
            .is_some_and(|l| l.chord_key(self.engine_key(physical)))
    }

    /// Physical keys for a replay into the engine, with `semoe::JOIN`
    /// before each key to press in the chord of the key before it.
    pub fn replay_keys(self, keys: &str) -> String {
        match self {
            KoreanLayout::Semoe(l) => l.mark(keys),
            KoreanLayout::Remapped(r) if r.kind.commits_all() => {
                r.physical(&r.kind.replay_keys(&r.keys(keys)))
            }
            _ => keys.to_string(),
        }
    }

    /// What a chord keyboard's engine shows for keys that joined the chord
    /// before them as marked, whatever the record of the keys says.
    pub(crate) fn pressed(self, keys: &[(char, bool)]) -> String {
        match self {
            KoreanLayout::Semoe(l) => l.pressed(keys),
            KoreanLayout::Remapped(r) => {
                let keys: Vec<(char, bool)> = keys.iter().map(|&(k, j)| (r.key(k), j)).collect();
                r.kind.pressed(&keys)
            }
            _ => {
                self.compose(&keys.iter().map(|&(k, _)| k).collect::<String>())
                    .text
            }
        }
    }

    /// The keys someone presses for `text`: `decompose`, and on a chord
    /// keyboard each syllable's keys as one chord (`semoe::JOIN` before a
    /// key that joins), last key first with `reversed`, since a chord's
    /// keys go down in any order.
    pub fn typed_keys(self, text: &str, reversed: bool) -> String {
        let keys = self.decompose(text);
        if !self.chorded() {
            return keys;
        }
        // Nobody pressed these keys: no record says how.
        crate::semoe::set_stream(&[]);
        let marked = self.replay_keys(&keys);
        if !reversed {
            return marked;
        }
        let mut chords: Vec<Vec<char>> = Vec::new();
        let mut joins = false;
        for key in marked.chars() {
            if key == crate::semoe::JOIN {
                joins = true;
                continue;
            }
            match chords.last_mut() {
                Some(chord) if joins => chord.push(key),
                _ => chords.push(vec![key]),
            }
            joins = false;
        }
        let mut out = String::with_capacity(marked.len());
        for chord in chords {
            for (i, key) in chord.into_iter().rev().enumerate() {
                if i > 0 {
                    out.push(crate::semoe::JOIN);
                }
                out.push(key);
            }
        }
        out
    }

    /// The keyboard itself, read on QWERTY.
    pub fn kind(self) -> KoreanLayout {
        match self {
            KoreanLayout::Remapped(r) => r.kind,
            l => l,
        }
    }

    /// The Latin layout whose characters fcitx5-hangul reads.
    pub fn base(self) -> LatinLayout {
        match self {
            KoreanLayout::Remapped(r) => r.base,
            _ => LatinLayout::Qwerty,
        }
    }

    /// This keyboard read through `base`, the layout fcitx5 gives
    /// fcitx5-hangul. Kept for the process's life, once each, so a layout
    /// stays `Copy`.
    pub fn on(self, base: LatinLayout) -> Self {
        let kind = self.kind();
        if base == LatinLayout::Qwerty {
            return kind;
        }
        static KEPT: std::sync::Mutex<Vec<&'static Remap>> = std::sync::Mutex::new(Vec::new());
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(r) = kept.iter().find(|r| r.kind == kind && r.base == base) {
            return KoreanLayout::Remapped(r);
        }
        let r: &'static Remap = Box::leak(Box::new(Remap { kind, base }));
        kept.push(r);
        KoreanLayout::Remapped(r)
    }

    /// Physical keys named as the keyboard reads them on QWERTY.
    pub fn base_keys(self, keys: &str) -> String {
        match self {
            KoreanLayout::Remapped(r) => r.keys(keys),
            _ => keys.to_string(),
        }
    }

    /// The character fcitx5-hangul receives for a physical key.
    pub fn engine_key(self, physical: char) -> char {
        match self {
            KoreanLayout::Remapped(r) => r.key(physical),
            _ => physical,
        }
    }

    fn table(self) -> &'static [u32; 95] {
        match self {
            KoreanLayout::Remapped(r) => r.kind.table(),
            // Read from its file; `code` answers for it.
            KoreanLayout::Semoe(_) => &[0; 95],
            KoreanLayout::Dubeolsik => &t::DUBEOLSIK,
            KoreanLayout::Sebeolsik390 => &t::SEBEOLSIK_390,
            KoreanLayout::SebeolsikFinal => &t::SEBEOLSIK_FINAL,
            KoreanLayout::SebeolsikNoshift => &t::SEBEOLSIK_NOSHIFT,
            KoreanLayout::DubeolsikYetgeul => &t::DUBEOLSIK_YETGEUL,
            KoreanLayout::SebeolsikDubeol => &t::SEBEOLSIK_DUBEOL,
            KoreanLayout::SebeolsikYetgeul => &t::SEBEOLSIK_YETGEUL,
            KoreanLayout::Romaja => &t::ROMAJA,
            KoreanLayout::Ahnmatae => &t::AHNMATAE,
        }
    }

    /// The jamo pairs that combine on this keyboard.
    fn combinations(self) -> &'static [(u32, u32, u32)] {
        match self {
            KoreanLayout::Remapped(r) => r.kind.combinations(),
            KoreanLayout::Semoe(_) => &[],
            KoreanLayout::Romaja => &t::COMBINATIONS_ROMAJA,
            KoreanLayout::Ahnmatae => &t::COMBINATIONS_AHN,
            _ => &t::COMBINATIONS,
        }
    }

    /// libhangul's automaton for keyboards without a composer of their own.
    fn libhangul_kind(self) -> Option<libhangul::Kind> {
        Some(match self {
            KoreanLayout::Remapped(r) => return r.kind.libhangul_kind(),
            KoreanLayout::DubeolsikYetgeul => libhangul::Kind::JamoYet,
            KoreanLayout::Sebeolsik390
            | KoreanLayout::SebeolsikFinal
            | KoreanLayout::SebeolsikNoshift
            | KoreanLayout::SebeolsikDubeol
            | KoreanLayout::Ahnmatae => libhangul::Kind::Jaso,
            KoreanLayout::SebeolsikYetgeul => libhangul::Kind::JasoYet,
            KoreanLayout::Romaja => libhangul::Kind::Romaja,
            KoreanLayout::Dubeolsik | KoreanLayout::Semoe(_) => return None,
        })
    }

    fn code(self, physical: char) -> u32 {
        if let KoreanLayout::Remapped(r) = self {
            return r.kind.code(r.key(physical));
        }
        if let KoreanLayout::Semoe(l) = self {
            return l.code(physical);
        }
        table_index(physical)
            .map(|i| self.table()[i])
            .filter(|&c| c != 0)
            .unwrap_or(physical as u32)
    }

    /// True when the key produces a jamo rather than a symbol.
    pub fn is_jamo_key(self, physical: char) -> bool {
        class_of(self.code(physical)).is_some()
    }

    /// True when the engine composes what the key types: a jamo key, or
    /// one that types an archaic jamo (ᅀ on the 옛글 keyboards, ᅌ on
    /// 안마태), which waits in the preedit like any jamo.
    pub fn composes(self, physical: char) -> bool {
        self.is_jamo_key(physical) || crate::hangul::is_composed(self.symbol(physical))
    }

    /// True when `keys` type a final consonant where no vowel comes before
    /// it in its syllable (CC as ㄻㄻ on 세벌식 390): Korean typing never
    /// leaves one, so such keys were meant as letters or digits.
    pub fn stray_final(self, keys: &str) -> bool {
        self.stray_finals(keys) > 0
    }

    /// How many final consonants `keys` type with no vowel before them in
    /// their syllable: one may be a typo, two hardly are (sns as ㄴㅅㄴ).
    pub fn stray_finals(self, keys: &str) -> usize {
        let mut vowel = false;
        let mut count = 0;
        for k in keys.chars() {
            match class_of(self.code(k)) {
                Some(JamoClass::Cho) | None => vowel = false,
                Some(JamoClass::Jung) => vowel = true,
                Some(JamoClass::Jong) if !vowel => count += 1,
                Some(JamoClass::Jong) => {}
            }
        }
        count
    }

    /// The character a non-jamo key produces in Hangul mode.
    pub fn symbol(self, physical: char) -> char {
        char::from_u32(self.code(physical)).unwrap_or(physical)
    }

    /// True when Shift changes what this key types, so Shift is meaningful in Korean.
    /// On the Romaja keyboard a capital starts a new syllable (nalSsi for 날씨).
    pub fn shift_matters(self, physical: char) -> bool {
        if let KoreanLayout::Remapped(r) = self {
            return r.kind.shift_matters(r.key(physical));
        }
        if self == KoreanLayout::Romaja && physical.is_ascii_uppercase() {
            return true;
        }
        match unshifted(physical) {
            Some(lo) => self.code(lo) != self.code(physical),
            None => true,
        }
    }

    pub fn compose(self, keys: &str) -> Composition {
        if let KoreanLayout::Remapped(r) = self {
            return r.kind.compose(&r.keys(keys));
        }
        if let KoreanLayout::Semoe(l) = self {
            return l.compose(keys);
        }
        if let Some(kind) = self.libhangul_kind() {
            let mut c = libhangul::Context::new(kind, self.combinations());
            for k in keys.chars() {
                c.process(k, self.code(k));
            }
            return c.finish();
        }
        hangul::compose(keys)
    }

    /// What fcitx5-hangul displays with its auto-reorder option, which is on
    /// by default: a vowel typed before its initial consonant still forms the
    /// syllable (kgs is 한). `compose` keeps the typed order, which helps tell
    /// English from Hangul (it is ㅑㅅ, not 샤).
    pub fn compose_reordered(self, keys: &str) -> Composition {
        if let KoreanLayout::Remapped(r) = self {
            return r.kind.compose_reordered(&r.keys(keys));
        }
        match (self, self.libhangul_kind()) {
            (KoreanLayout::Semoe(_), _) => self.compose(keys),
            (_, Some(kind)) => {
                let mut c = libhangul::Context::new(kind, self.combinations()).reordering();
                for k in keys.chars() {
                    c.process(k, self.code(k));
                }
                c.finish()
            }
            _ => hangul::compose_reordered(keys),
        }
    }

    /// Converts Hangul text back to the physical keys that type it.
    pub fn decompose(self, text: &str) -> String {
        match self {
            KoreanLayout::Remapped(r) => return r.physical(&r.kind.decompose(text)),
            // Modern Hangul types the same on both.
            KoreanLayout::Dubeolsik | KoreanLayout::DubeolsikYetgeul => {
                return hangul::decompose(text);
            }
            KoreanLayout::Romaja => return self.romaja_keys(text),
            KoreanLayout::Semoe(l) => return l.decompose(text),
            _ => {}
        }
        let mut out = String::new();
        for ch in text.chars() {
            let code = ch as u32;
            if hangul::is_syllable(ch) {
                let i = code - 0xAC00;
                self.push_keys(0x1100 + i / (21 * 28), &mut out);
                self.push_keys(0x1161 + (i / 28) % 21, &mut out);
                if !i.is_multiple_of(28) {
                    self.push_keys(0x11A7 + i % 28, &mut out);
                }
            } else if let Some(conj) = compat_to_conjoining(ch) {
                self.push_keys(conj, &mut out);
            } else {
                out.push(self.physical_for(code).unwrap_or(ch));
            }
        }
        out
    }

    /// The physical key that types `code`, preferring keys without Shift.
    fn physical_for(self, code: u32) -> Option<char> {
        let keys = self
            .table()
            .iter()
            .enumerate()
            .filter(|&(_, &c)| c == code)
            .filter_map(|(i, _)| char::from_u32(t::FIRST + i as u32));
        let mut first = None;
        for k in keys {
            if unshifted(k).is_none() {
                return Some(k);
            }
            first.get_or_insert(k);
        }
        first
    }

    fn push_keys(self, code: u32, out: &mut String) {
        if let Some(k) = self.physical_for(code) {
            out.push(k);
            return;
        }
        if let Some(&(a, b, _)) = self
            .combinations()
            .iter()
            .find(|&&(a, _, c)| c == code && class_of(a) == class_of(code))
        {
            self.push_keys(a, out);
            self.push_keys(b, out);
            return;
        }
        out.push(compat(code));
    }
}

/// Romanizations of modern initials, medials, and finals that the Romaja
/// keyboard reads, the usual spelling first.
const ROMAJA_CHO: [&[&str]; 19] = [
    &["g"],
    &["gg"],
    &["n"],
    &["d"],
    &["dd"],
    &["r", "l"],
    &["m"],
    &["b"],
    &["bb"],
    &["s"],
    &["ss"],
    &[""],
    &["j"],
    &["jj"],
    &["ch", "c"],
    &["k"],
    &["t"],
    &["p"],
    &["h"],
];
const ROMAJA_JUNG: [&[&str]; 21] = [
    &["a"],
    &["ae"],
    &["ya"],
    &["yae"],
    &["eo"],
    &["e"],
    &["yeo"],
    &["ye"],
    &["o"],
    &["wa"],
    &["wae"],
    &["oi"],
    &["yo"],
    &["u"],
    &["wo"],
    &["we"],
    &["wi", "ui"],
    &["yu"],
    &["eu"],
    &["eui"],
    &["i"],
];
const ROMAJA_JONG: [&[&str]; 28] = [
    &[""],
    &["g", "k"],
    &["gg", "kk"],
    &["gs"],
    &["n"],
    &["nj"],
    &["nh"],
    &["d", "t"],
    &["l", "r"],
    &["lg"],
    &["lm"],
    &["lb"],
    &["ls"],
    &["lt"],
    &["lp"],
    &["lh"],
    &["m"],
    &["b", "p"],
    &["bs"],
    &["s"],
    &["ss"],
    &["ng"],
    &["j"],
    &["ch", "c"],
    &["k"],
    &["t"],
    &["p"],
    &["h"],
];

impl KoreanLayout {
    /// Keys that type `text` on the Romaja keyboard: each syllable spelled
    /// the usual way, checked against the automaton, since a final may move
    /// on to a vowel that follows; a capital then starts the syllable, as
    /// libhangul commits before one (안아 is anA).
    fn romaja_keys(self, text: &str) -> String {
        let mut keys = String::new();
        let mut done = String::new();
        for ch in text.chars() {
            done.push(ch);
            let mut options: Vec<String> = Vec::new();
            if hangul::is_syllable(ch) {
                let i = ch as u32 - 0xAC00;
                let (l, v, tail) = (
                    (i / 28 / 21) as usize,
                    ((i / 28) % 21) as usize,
                    (i % 28) as usize,
                );
                // ㄹ after a final ㄹ is spelled l (mollae, hello for 헬로).
                let after_rieul = done
                    .chars()
                    .rev()
                    .nth(1)
                    .is_some_and(|p| hangul::is_syllable(p) && (p as u32 - 0xAC00) % 28 == 8);
                let cho: &[&str] = if l == 5 && after_rieul {
                    &["l", "r"]
                } else {
                    ROMAJA_CHO[l]
                };
                for c in cho {
                    for m in ROMAJA_JUNG[v] {
                        for f in ROMAJA_JONG[tail] {
                            options.push(format!("{c}{m}{f}"));
                        }
                    }
                }
            } else if let Some(code) = compat_to_conjoining(ch) {
                let mut k = String::new();
                self.push_keys(code, &mut k);
                options.push(k);
            } else {
                options.push(self.physical_for(ch as u32).unwrap_or(ch).to_string());
            }
            let capital = |o: &String| {
                let mut c = o.chars();
                c.next()
                    .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                    .unwrap_or_default()
            };
            let fits = |o: &str| self.compose(&(keys.clone() + o)).text == done;
            let best = options
                .iter()
                .find(|o| fits(o))
                .cloned()
                .or_else(|| options.iter().map(capital).find(|o| fits(o)))
                .unwrap_or_else(|| options[0].clone());
            keys.push_str(&best);
        }
        keys
    }
}

pub(crate) fn compat_to_conjoining(ch: char) -> Option<u32> {
    if let Some(i) = COMPAT_CHO.iter().position(|&c| c == ch) {
        return Some(0x1100 + i as u32);
    }
    if ('\u{314F}'..='\u{3163}').contains(&ch) {
        return Some(0x1161 + ch as u32 - 0x314F);
    }
    COMPAT_JONG
        .iter()
        .position(|&c| c == ch)
        .map(|i| 0x11A8 + i as u32)
}

/// The Latin and Korean layouts a user types with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Layouts {
    pub latin: LatinLayout,
    pub korean: KoreanLayout,
    /// The layout whose letters a romaji engine reads, when it is not the
    /// Latin one: fcitx5 gives mozc the group's layout, while the Latin
    /// input method may be a keyboard of its own (Gallium).
    pub kana: Option<LatinLayout>,
}

impl Layouts {
    pub fn text(&self, keys: &str, lang: crate::Lang) -> String {
        match lang {
            crate::Lang::Latin => self.latin.text(keys),
            crate::Lang::Hangul => self.korean.compose(keys).text,
            crate::Lang::Kana => crate::romaji::reading(&self.romaji(keys)).kana,
        }
    }

    /// The letters a romaji engine reads for the keys.
    pub fn romaji(&self, keys: &str) -> String {
        self.kana.unwrap_or(self.latin).text(keys)
    }

    /// Whether a romaji engine reads other letters than the Latin layout
    /// types for the keys.
    pub fn kana_differs(&self) -> bool {
        self.kana.is_some_and(|k| k != self.latin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_layouts_map_physical_keys() {
        // The QWERTY positions of "hello" in each layout.
        assert_eq!(LatinLayout::Qwerty.text("hello"), "hello");
        assert_eq!(LatinLayout::Dvorak.keys_for("hello"), "jdpps");
        assert_eq!(LatinLayout::Dvorak.text("jdpps"), "hello");
        assert_eq!(LatinLayout::Colemak.keys_for("hello"), "hkuu;");
        assert_eq!(LatinLayout::ColemakDh.keys_for("hello"), "mkuu;");
        assert_eq!(LatinLayout::Dvorak.text("Q"), "\"");
    }

    /// fcitx5-hangul on a Dvorak group reads Dvorak's letters: the key that
    /// types d there types ㅇ.
    #[test]
    fn korean_keyboards_read_their_base_layout() {
        let l = KoreanLayout::Dubeolsik.on(LatinLayout::Dvorak);
        let keys = LatinLayout::Dvorak.keys_for("dkssud");
        assert_eq!(l.compose(&keys).text, "안녕");
        assert_eq!(l.decompose("안녕"), keys);
        assert_eq!(l.id(), "dubeolsik");
        assert_eq!(l.kind(), KoreanLayout::Dubeolsik);
        assert_eq!(l, KoreanLayout::Dubeolsik.on(LatinLayout::Dvorak));
        assert_eq!(
            KoreanLayout::Dubeolsik.on(LatinLayout::Qwerty),
            KoreanLayout::Dubeolsik
        );
        // Keys that type no jamo type the base layout's characters.
        assert_eq!(l.symbol(LatinLayout::Dvorak.physical('.').unwrap()), '.');
        let s390 = KoreanLayout::Sebeolsik390.on(LatinLayout::Dvorak);
        let keys = s390.decompose("한글 1.");
        assert_eq!(s390.compose(&keys).text, "한글 1.");
    }

    /// Random key strings: the port of libhangul's automaton composes what
    /// the dubeolsik composer does.
    #[test]
    fn libhangul_port_matches_the_composers() {
        let mut seed: u64 = 0x5eed;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as u32
        };
        let layout = KoreanLayout::Dubeolsik;
        {
            for _ in 0..200_000 {
                let len = 1 + next() % 8;
                let keys: String = (0..len)
                    .map(|_| {
                        // Mostly letters, which carry the jamo.
                        let k = if next() % 4 == 0 {
                            0x21 + next() % 94
                        } else {
                            u32::from(b'a') + next() % 26
                        };
                        let k = char::from_u32(k).unwrap();
                        if next() % 5 == 0 {
                            k.to_ascii_uppercase()
                        } else {
                            k
                        }
                    })
                    .collect();
                let mut c = libhangul::Context::new(libhangul::Kind::Jamo, layout.combinations());
                for k in keys.chars() {
                    c.process(k, layout.code(k));
                }
                let port = c.finish();
                let ours = layout.compose(&keys);
                assert_eq!(port.text, ours.text, "{keys:?}");
                assert_eq!(
                    (port.syllables, port.lone_consonants, port.lone_vowels),
                    (ours.syllables, ours.lone_consonants, ours.lone_vowels),
                    "{keys:?}"
                );
            }
        }
    }

    /// Every keyboard types the common Korean words back as they are.
    #[test]
    fn keyboards_round_trip_common_words() {
        let words: Vec<&str> = include_str!("../../../data/dict/ko.txt")
            .lines()
            .filter_map(|l| l.split_whitespace().next())
            .filter(|w| w.chars().all(hangul::is_syllable))
            .take(20_000)
            .collect();
        for layout in KoreanLayout::ALL {
            let wrong: Vec<_> = words
                .iter()
                .filter(|w| layout.compose(&layout.decompose(w)).text != **w)
                .take(5)
                .collect();
            assert!(wrong.is_empty(), "{layout:?}: {wrong:?}");
        }
    }

    #[test]
    fn new_keyboards_type_words() {
        for layout in KoreanLayout::ALL {
            for word in [
                "안녕하세요",
                "값을",
                "읽었다",
                "괜찮아",
                "뭐해",
                "의사",
                "꽃잎",
                "없어",
            ] {
                let keys = layout.decompose(word);
                assert_eq!(layout.compose(&keys).text, word, "{layout:?} {keys:?}");
            }
        }
        assert_eq!(KoreanLayout::Romaja.decompose("안녕"), "annyeong");
    }

    #[test]
    fn sebeolsik_round_trips() {
        for layout in KoreanLayout::ALL {
            for word in [
                "안녕하세요",
                "읽었습니다",
                "꽃밭",
                "왜냐하면",
                "의사",
                "값어치",
            ] {
                let keys = layout.decompose(word);
                assert_eq!(layout.compose(&keys).text, word, "{layout:?} {word} {keys}");
            }
        }
    }

    #[test]
    fn archaic_jamo_wait_in_the_preedit() {
        // Shift+A types ᅀ on 두벌식 옛글: the engine composes it.
        let k = KoreanLayout::DubeolsikYetgeul;
        assert!(!k.is_jamo_key('A') && k.composes('A'));
        let c = k.compose("AI");
        assert_eq!(c.pending, c.text.chars().count());
        assert_eq!(KoreanLayout::Dubeolsik.compose("dkssud").pending, 1);
    }

    #[test]
    fn sebeolsik_390_basics() {
        let l = KoreanLayout::Sebeolsik390;
        // 390: k=ㄱ(cho), f=ㅏ, s=ㄴ(jong)
        assert_eq!(l.compose("kfs").text, "간");
        assert!(l.is_jamo_key('1'));
        assert!(!KoreanLayout::Dubeolsik.is_jamo_key('1'));
    }
}
