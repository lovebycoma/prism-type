//! Keyboard layouts. Keys are identified by physical position, named after
//! the character that position produces on US QWERTY. Each word can then be
//! read through any Latin layout and any Korean layout.

use crate::hangul::{self, Composition};
use crate::layout_tables as t;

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum KoreanLayout {
    #[default]
    Dubeolsik,
    Sebeolsik390,
    SebeolsikFinal,
    SebeolsikNoshift,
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
        }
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

fn combine(a: u32, b: u32) -> Option<u32> {
    let class = class_of(a)?;
    t::COMBINATIONS
        .iter()
        .find(|&&(x, y, c)| x == a && y == b && class_of(c) == Some(class))
        .map(|&(_, _, c)| c)
}

/// A 3-set (sebeolsik) automaton: keys produce initial, medial, or final jamo directly.
#[derive(Debug, Default)]
struct JasoComposer {
    cho: Option<u32>,
    jung: Option<u32>,
    jong: Option<u32>,
    out: Composition,
}

impl JasoComposer {
    fn flush(&mut self) {
        let (cho, jung, jong) = (self.cho.take(), self.jung.take(), self.jong.take());
        match (cho, jung) {
            (Some(l), Some(v)) => {
                let t = jong.map(|t| t - 0x11A7).unwrap_or(0);
                let code = 0xAC00 + ((l - 0x1100) * 21 + (v - 0x1161)) * 28 + t;
                self.out.text.push(char::from_u32(code).unwrap_or('?'));
                self.out.syllables += 1;
            }
            _ => {
                for (part, is_vowel) in [(cho, false), (jung, true), (jong, false)] {
                    if let Some(code) = part {
                        self.out.text.push(compat(code));
                        if is_vowel {
                            self.out.lone_vowels += 1;
                        } else {
                            self.out.lone_consonants += 1;
                        }
                    }
                }
            }
        }
    }

    fn push(&mut self, code: u32) {
        match class_of(code) {
            Some(JamoClass::Cho) => {
                if let (Some(l), None, None) = (self.cho, self.jung, self.jong)
                    && let Some(c) = combine(l, code)
                {
                    self.cho = Some(c);
                    return;
                }
                self.flush();
                self.cho = Some(code);
            }
            Some(JamoClass::Jung) => {
                if self.jong.is_none() {
                    match self.jung {
                        None => {
                            self.jung = Some(code);
                            return;
                        }
                        Some(v) => {
                            if let Some(c) = combine(v, code) {
                                self.jung = Some(c);
                                return;
                            }
                        }
                    }
                }
                self.flush();
                self.jung = Some(code);
            }
            Some(JamoClass::Jong) => {
                if self.cho.is_some() && self.jung.is_some() {
                    match self.jong {
                        None => {
                            self.jong = Some(code);
                            return;
                        }
                        Some(t) => {
                            if let Some(c) = combine(t, code) {
                                self.jong = Some(c);
                                return;
                            }
                        }
                    }
                }
                self.flush();
                self.jong = Some(code);
                self.flush();
            }
            None => {
                self.flush();
                if let Some(c) = char::from_u32(code) {
                    self.out.text.push(c);
                }
            }
        }
    }
}

impl KoreanLayout {
    pub const ALL: [KoreanLayout; 4] = [
        KoreanLayout::Dubeolsik,
        KoreanLayout::Sebeolsik390,
        KoreanLayout::SebeolsikFinal,
        KoreanLayout::SebeolsikNoshift,
    ];

    pub fn id(self) -> &'static str {
        match self {
            KoreanLayout::Dubeolsik => "dubeolsik",
            KoreanLayout::Sebeolsik390 => "sebeolsik-390",
            KoreanLayout::SebeolsikFinal => "sebeolsik-final",
            KoreanLayout::SebeolsikNoshift => "sebeolsik-noshift",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            KoreanLayout::Dubeolsik => "두벌식 (Dubeolsik)",
            KoreanLayout::Sebeolsik390 => "세벌식 390 (Sebeolsik 390)",
            KoreanLayout::SebeolsikFinal => "세벌식 최종 (Sebeolsik Final)",
            KoreanLayout::SebeolsikNoshift => "세벌식 순아래 (Sebeolsik Noshift)",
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
            _ => return None,
        })
    }

    fn table(self) -> &'static [u32; 95] {
        match self {
            KoreanLayout::Dubeolsik => &t::DUBEOLSIK,
            KoreanLayout::Sebeolsik390 => &t::SEBEOLSIK_390,
            KoreanLayout::SebeolsikFinal => &t::SEBEOLSIK_FINAL,
            KoreanLayout::SebeolsikNoshift => &t::SEBEOLSIK_NOSHIFT,
        }
    }

    fn code(self, physical: char) -> u32 {
        table_index(physical)
            .map(|i| self.table()[i])
            .filter(|&c| c != 0)
            .unwrap_or(physical as u32)
    }

    /// True when the key produces a jamo rather than a symbol.
    pub fn is_jamo_key(self, physical: char) -> bool {
        class_of(self.code(physical)).is_some()
    }

    /// The character a non-jamo key produces in Hangul mode.
    pub fn symbol(self, physical: char) -> char {
        char::from_u32(self.code(physical)).unwrap_or(physical)
    }

    /// True when Shift changes what this key types, so Shift is meaningful in Korean.
    pub fn shift_matters(self, physical: char) -> bool {
        match unshifted(physical) {
            Some(lo) => self.code(lo) != self.code(physical),
            None => true,
        }
    }

    pub fn compose(self, keys: &str) -> Composition {
        match self {
            KoreanLayout::Dubeolsik => hangul::compose(keys),
            _ => {
                let mut c = JasoComposer::default();
                for k in keys.chars() {
                    c.push(self.code(k));
                }
                c.flush();
                c.out
            }
        }
    }

    /// Converts Hangul text back to the physical keys that type it.
    pub fn decompose(self, text: &str) -> String {
        if self == KoreanLayout::Dubeolsik {
            return hangul::decompose(text);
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
        if let Some(&(a, b, _)) = t::COMBINATIONS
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

fn compat_to_conjoining(ch: char) -> Option<u32> {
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
}

impl Layouts {
    pub fn text(&self, keys: &str, lang: crate::Lang) -> String {
        match lang {
            crate::Lang::Latin => self.latin.text(keys),
            crate::Lang::Hangul => self.korean.compose(keys).text,
            crate::Lang::Kana => crate::romaji::reading(&self.latin.text(keys)).kana,
        }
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
    fn sebeolsik_390_basics() {
        let l = KoreanLayout::Sebeolsik390;
        // 390: k=ㄱ(cho), f=ㅏ, s=ㄴ(jong)
        assert_eq!(l.compose("kfs").text, "간");
        assert!(l.is_jamo_key('1'));
        assert!(!KoreanLayout::Dubeolsik.is_jamo_key('1'));
    }
}
