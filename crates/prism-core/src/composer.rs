//! Composes what the Korean keyboards other than Dubeolsik type, the way
//! fcitx5-hangul shows it, and counts what makes no syllable.
//!
//! A syllable is three slots: initial, vowel, and final. A key fills a slot,
//! joins the jamo in it (ㅗ and ㅏ are ㅘ), or starts the next syllable. A
//! `Style` says which slot a key is for; a keyboard's table says what joins.

use crate::hangul::Composition;
use crate::layout::{compat, compat_to_conjoining};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    /// Initials, vowels, and finals have keys of their own (세벌식, 안마태).
    ThreeSet,
    /// A consonant has one key, and its place tells what it is (두벌식 옛글).
    TwoSet,
    /// Syllables are spelled by sound: ㅇ isn't typed before a vowel, nor ㅡ
    /// between consonants, and a capital starts a syllable.
    Romaja,
}

const INITIAL: usize = 0;
const VOWEL: usize = 1;
const FINAL: usize = 2;

const IEUNG: u32 = 0x110B;
const JIEUT: u32 = 0x110C;
const EU: u32 = 0x1173;
/// ㅇ as a final.
const NG: u32 = 0x11BC;

/// The slot a conjoining jamo is for, archaic ones included.
fn slot_of(code: u32) -> Option<usize> {
    match code {
        0x1100..=0x115E | 0xA960..=0xA97C => Some(INITIAL),
        0x1161..=0x11A7 | 0xD7B0..=0xD7C6 => Some(VOWEL),
        0x11A8..=0x11FF | 0xD7CB..=0xD7FB => Some(FINAL),
        _ => None,
    }
}

/// A jamo that Hangul syllables of today are made of.
fn is_modern(code: u32) -> bool {
    matches!(code, 0x1100..=0x1112 | 0x1161..=0x1175 | 0x11A8..=0x11C2)
}

/// A consonant as a final. ㄸ, ㅃ, ㅉ, and the archaic ones are none.
fn as_final(initial: u32) -> Option<u32> {
    let letter = is_modern(initial).then(|| compat(initial))?;
    (0x11A8..=0x11C2).find(|&code| compat(code) == letter)
}

/// A consonant as an initial, unless it is a cluster (ㄳ).
fn as_initial(last: u32) -> Option<u32> {
    compat_to_conjoining(compat(last)).filter(|&code| slot_of(code) == Some(INITIAL))
}

/// What a vowel typed after a final does to it, since 각 and ㅏ are 가가:
/// the part that stays in the syllable, and the one that leaves with it.
#[derive(Debug, Clone, Copy)]
struct Loose {
    stays: Option<u32>,
    leaves: u32,
}

pub(crate) struct Composer<'a> {
    style: Style,
    /// (first, second, joined)
    joins: &'a [(u32, u32, u32)],
    any_order: bool,
    slots: [Option<u32>; 3],
    /// The slot of the key before.
    last: usize,
    loose: Option<Loose>,
    out: Composition,
}

impl<'a> Composer<'a> {
    pub(crate) fn new(style: Style, joins: &'a [(u32, u32, u32)]) -> Self {
        Composer {
            style,
            joins,
            any_order: false,
            slots: [None; 3],
            last: INITIAL,
            loose: None,
            out: Composition::default(),
        }
    }

    /// Lets the jamo of a syllable come in any order, as fcitx5-hangul's
    /// AutoReorder option does.
    pub(crate) fn any_order(mut self) -> Self {
        self.any_order = true;
        self
    }

    /// Types a key: the character on it, and the code it has in Hangul mode.
    pub(crate) fn push(&mut self, key: char, code: u32) {
        let Some(slot) = slot_of(code) else {
            self.end_syllable();
            self.out.text.extend(char::from_u32(code));
            return;
        };
        match self.style {
            Style::ThreeSet => self.push_to_slot(slot, code),
            Style::TwoSet if slot == VOWEL => self.push_vowel(code),
            Style::TwoSet => self.push_consonant(code),
            Style::Romaja => {
                if key.is_ascii_uppercase() {
                    self.end_syllable();
                }
                if slot == VOWEL {
                    self.push_vowel(code);
                } else {
                    self.push_consonant(code);
                }
            }
        }
    }

    pub(crate) fn finish(mut self) -> Composition {
        self.out.pending = self.end_syllable();
        self.out
    }

    fn join(&self, slot: usize, code: u32) -> Option<u32> {
        let first = self.slots[slot]?;
        self.joins
            .iter()
            .find(|&&(a, b, joined)| (a, b) == (first, code) && slot_of(joined) == Some(slot))
            .map(|&(_, _, joined)| joined)
    }

    fn start(&mut self, slot: usize, code: u32) {
        self.end_syllable();
        self.slots[slot] = Some(code);
        self.last = slot;
    }

    fn push_to_slot(&mut self, slot: usize, code: u32) {
        let free = self.slots[slot].is_none();
        let in_order = self.slots[slot..].iter().all(Option::is_none);
        if free && (in_order || self.any_order) {
            self.slots[slot] = Some(code);
            self.last = slot;
        } else if let Some(joined) = self.join(slot, code).filter(|_| self.last == slot) {
            self.slots[slot] = Some(joined);
        } else {
            self.start(slot, code);
        }
    }

    fn push_vowel(&mut self, code: u32) {
        if self.slots[FINAL].is_some() {
            let Some(Loose { stays, leaves }) = self.loose else {
                return self.start_with_vowel(code);
            };
            self.slots[FINAL] = stays;
            self.start(INITIAL, leaves);
            self.slots[VOWEL] = Some(code);
        } else if self.slots[VOWEL].is_none() {
            if self.slots[INITIAL].is_none() {
                return self.start_with_vowel(code);
            }
            self.slots[VOWEL] = Some(code);
        } else if let Some(joined) = self.join(VOWEL, code) {
            self.slots[VOWEL] = Some(joined);
        } else {
            self.start_with_vowel(code);
        }
    }

    fn start_with_vowel(&mut self, code: u32) {
        self.start(VOWEL, code);
        if self.style == Style::Romaja {
            self.slots[INITIAL] = Some(IEUNG);
        }
    }

    fn push_consonant(&mut self, code: u32) {
        // The x of Romaja is a ㅈ that joins nothing, and ㄳ as a final.
        let initial = if slot_of(code) == Some(FINAL) {
            JIEUT
        } else {
            code
        };
        match self.slots {
            [None, Some(_), None] if self.any_order => self.slots[INITIAL] = Some(initial),
            [Some(_), None, _] => match self.join(INITIAL, code) {
                Some(joined) => self.slots[INITIAL] = Some(joined),
                None => {
                    if self.style == Style::Romaja {
                        self.slots[VOWEL] = Some(EU);
                    }
                    self.start(INITIAL, initial);
                }
            },
            [Some(_), Some(_), _] => {
                if !self.push_final(code) {
                    self.start(INITIAL, initial);
                }
            }
            _ => self.start(INITIAL, initial),
        }
    }

    /// Adds a consonant below the vowel, if it can stand there.
    fn push_final(&mut self, code: u32) -> bool {
        let Some(last) = (match slot_of(code) {
            Some(FINAL) => Some(code),
            _ => as_final(code),
        }) else {
            return false;
        };
        let Some(before) = self.slots[FINAL] else {
            self.slots[FINAL] = Some(last);
            self.loose = Some(self.loosen(last));
            return true;
        };
        // Two consonants at most, and one key may have typed both (ㄳ).
        let single = self.loose.is_some_and(|l| l.stays.is_none());
        let Some(joined) = self.join(FINAL, last).filter(|_| single) else {
            return false;
        };
        self.slots[FINAL] = Some(joined);
        // n and g are one sound, which no vowel takes apart.
        self.loose = (joined != NG).then_some(Loose {
            stays: Some(before),
            leaves: code,
        });
        true
    }

    fn loosen(&self, last: u32) -> Loose {
        if let Some(leaves) = as_initial(last) {
            return Loose {
                stays: None,
                leaves,
            };
        }
        let parts = self.joins.iter().find(|&&(_, _, joined)| joined == last);
        let &(first, second, _) = parts.expect("a cluster has its parts in the table");
        Loose {
            stays: Some(first),
            leaves: as_initial(second).expect("the second of two consonants is a single one"),
        }
    }

    /// Writes the syllable in progress; returns how many characters it took.
    fn end_syllable(&mut self) -> usize {
        self.loose = None;
        let slots = std::mem::take(&mut self.slots);
        let jamo = || slots.iter().flatten().copied();
        let whole = slots[INITIAL].is_some() && slots[VOWEL].is_some();
        if let (true, [Some(l), Some(v), t]) = (jamo().all(is_modern), slots) {
            let t = t.map_or(0, |t| t - 0x11A7);
            let code = 0xAC00 + ((l - 0x1100) * 21 + v - 0x1161) * 28 + t;
            self.out.text.extend(char::from_u32(code));
            self.out.syllables += 1;
            return 1;
        }
        for code in jamo() {
            // An archaic syllable is its conjoining jamo in a row; letters
            // that make no syllable stand alone.
            let shown = if whole {
                char::from_u32(code)
            } else {
                Some(compat(code))
            };
            self.out.text.extend(shown);
        }
        self.out.lone_vowels += usize::from(slots[VOWEL].is_some());
        self.out.lone_consonants += [INITIAL, FINAL]
            .iter()
            .filter(|&&slot| slots[slot].is_some())
            .count();
        jamo().count()
    }
}

#[cfg(test)]
mod tests {
    use crate::KoreanLayout;

    /// (keys, in typed order, in any order), a bar before what is pending.
    fn check(layout: KoreanLayout, cases: &[(&str, &str, &str)]) {
        for &(keys, strict, any) in cases {
            for (c, expected) in [
                (layout.compose(keys), strict),
                (layout.compose_reordered(keys), any),
            ] {
                let done = c.text.chars().count() - c.pending;
                let mut shown: String = c.text.chars().take(done).collect();
                shown.push('|');
                shown.extend(c.text.chars().skip(done));
                assert_eq!(shown, expected, "{layout:?} {keys}");
            }
        }
    }

    #[test]
    fn three_sets_fill_their_slots() {
        check(
            KoreanLayout::Sebeolsik390,
            &[
                ("kfx", "|각", "|각"),
                ("kkvfxx", "|꽊", "|꽊"),
                ("kfkf", "가|가", "가|가"),
                ("kfxk", "각|ㄱ", "각|ㄱ"),
                ("kfd", "가|ㅣ", "가|ㅣ"),
                // A final needs no vowel before it to wait for the next key.
                ("kx", "|ㄱㄱ", "|ㄱㄱ"),
                ("kxf", "ㄱㄱ|ㅏ", "|각"),
                ("fk", "ㅏ|ㄱ", "|가"),
                ("xfk", "ㄱㅏ|ㄱ", "|각"),
                ("fkxx", "ㅏ|ㄱㄲ", "|갂"),
                // Jamo join only right after each other.
                ("vkd", "ㅗ|기", "고|ㅣ"),
                ("vxd", "ㅗㄱ|ㅣ", "ㅗㄱ|ㅣ"),
                ("kf.", "가.|", "가.|"),
            ],
        );
    }

    #[test]
    fn two_sets_tell_a_consonant_by_its_place() {
        check(
            KoreanLayout::DubeolsikYetgeul,
            &[
                ("rkr", "|각", "|각"),
                ("rkrk", "가|가", "가|가"),
                // A cluster gives its second part to the vowel, a double
                // consonant typed with one key goes whole.
                ("rkqtk", "갑|사", "갑|사"),
                ("rkrrk", "각|가", "각|가"),
                ("rkRk", "가|까", "가|까"),
                ("rkE", "가|ㄸ", "가|ㄸ"),
                ("rkfrr", "갉|ㄱ", "갉|ㄱ"),
                ("rrk", "|까", "|까"),
                ("kr", "ㅏ|ㄱ", "|가"),
                ("hrk", "ㅗ|가", "|과"),
                // Archaic jamo make no syllable of one character.
                ("Ak", "|\u{1140}\u{1161}", "|\u{1140}\u{1161}"),
                (
                    "rKs",
                    "|\u{1100}\u{119E}\u{11AB}",
                    "|\u{1100}\u{119E}\u{11AB}",
                ),
                ("rkA", "가|\u{1140}", "가|\u{1140}"),
            ],
        );
    }

    #[test]
    fn romaja_is_spelled_by_sound() {
        let cases = [
            ("annyeong", "안|녕"),
            ("hello", "헬|로"),
            ("nalssi", "낤|시"),
            ("nalSsi", "날|씨"),
            ("ganga", "강|아"),
            ("gangga", "강|가"),
            ("gagga", "각|가"),
            ("kalkka", "칼크|카"),
            ("chch", "츠|ㅊ"),
            ("waa", "와|아"),
            ("kA", "ㅋ|아"),
            ("xa", "|자"),
            ("jx", "즈|ㅈ"),
            ("kax", "|칷"),
            ("kaxa", "칵|사"),
        ];
        check(KoreanLayout::Romaja, &cases.map(|(k, t)| (k, t, t)));
    }

    #[test]
    fn jamo_without_a_syllable_are_counted() {
        let c = KoreanLayout::Sebeolsik390.compose("kfxfkx");
        assert_eq!(
            (
                c.text.as_str(),
                c.syllables,
                c.lone_consonants,
                c.lone_vowels
            ),
            ("각ㅏㄱㄱ", 1, 2, 1)
        );
    }
}
