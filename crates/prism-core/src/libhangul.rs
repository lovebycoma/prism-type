//! A port of libhangul's input context (hangulinputcontext.c, 0.2.0), the
//! automaton fcitx5-hangul composes with, for the keyboards that have no
//! composer of their own: Dubeolsik Yetgeul, Sebeolsik Dubeol Layout,
//! Sebeolsik Yetgeul, Romaja, and Ahnmatae. Words are judged by their jamo in
//! typed order. `reorder` is libhangul's auto-reorder option, which
//! fcitx5-hangul turns on by default. The other options are off, matching the
//! defaults.

use crate::hangul::Composition;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Jamo,
    Jaso,
    Romaja,
    JamoYet,
    JasoYet,
}

fn is_choseong(c: u32) -> bool {
    (0x1100..=0x115f).contains(&c) || (0xa960..=0xa97c).contains(&c)
}

fn is_jungseong(c: u32) -> bool {
    (0x1160..=0x11a7).contains(&c) || (0xd7b0..=0xd7c6).contains(&c)
}

fn is_jongseong(c: u32) -> bool {
    (0x11a8..=0x11ff).contains(&c) || (0xd7cb..=0xd7fb).contains(&c)
}

fn is_jamo(c: u32) -> bool {
    is_choseong(c) || is_jungseong(c) || is_jongseong(c)
}

fn is_jongseong_conjoinable(c: u32) -> bool {
    (0x11a7..=0x11c2).contains(&c)
}

/// Modern initial consonants as their finals (libhangul's table, modern part).
fn choseong_to_jongseong(c: u32) -> u32 {
    const TABLE: [u32; 19] = [
        0x11a8, 0x11a9, 0x11ab, 0x11ae, 0xd7cd, 0x11af, 0x11b7, 0x11b8, 0xd7e6, 0x11ba, 0x11bb,
        0x11bc, 0x11bd, 0xd7f9, 0x11be, 0x11bf, 0x11c0, 0x11c1, 0x11c2,
    ];
    match c {
        0x1100..=0x1112 => TABLE[(c - 0x1100) as usize],
        _ => 0,
    }
}

/// Modern finals as initials; clusters give their last consonant.
fn jongseong_to_choseong(c: u32) -> u32 {
    const TABLE: [u32; 27] = [
        0x1100, 0x1101, 0x1109, 0x1102, 0x110c, 0x1112, 0x1103, 0x1105, 0x1100, 0x1106, 0x1107,
        0x1109, 0x1110, 0x1111, 0x1112, 0x1106, 0x1107, 0x1109, 0x1109, 0x110a, 0x110b, 0x110c,
        0x110e, 0x110f, 0x1110, 0x1111, 0x1112,
    ];
    match c {
        0x11a8..=0x11c2 => TABLE[(c - 0x11a8) as usize],
        _ => 0,
    }
}

/// A modern final split into the final that stays and the initial that moves on.
fn jongseong_decompose(c: u32) -> (u32, u32) {
    const TABLE: [(u32, u32); 27] = [
        (0, 0x1100),
        (0x11a8, 0x1100),
        (0x11a8, 0x1109),
        (0, 0x1102),
        (0x11ab, 0x110c),
        (0x11ab, 0x1112),
        (0, 0x1103),
        (0, 0x1105),
        (0x11af, 0x1100),
        (0x11af, 0x1106),
        (0x11af, 0x1107),
        (0x11af, 0x1109),
        (0x11af, 0x1110),
        (0x11af, 0x1111),
        (0x11af, 0x1112),
        (0, 0x1106),
        (0, 0x1107),
        (0x11b8, 0x1109),
        (0, 0x1109),
        (0x11ba, 0x1109),
        (0, 0x110b),
        (0, 0x110c),
        (0, 0x110e),
        (0, 0x110f),
        (0, 0x1110),
        (0, 0x1111),
        (0, 0x1112),
    ];
    match c {
        0x11a8..=0x11c2 => TABLE[(c - 0x11a8) as usize],
        _ => (0, 0),
    }
}

/// Consonants in a modern final: 2 for doubles and clusters.
fn jongseong_components(c: u32) -> i32 {
    match c {
        0x11a9 | 0x11aa | 0x11ac | 0x11ad | 0x11b0..=0x11b6 | 0x11b9 | 0x11bb => 2,
        0x11a8..=0x11c2 => 1,
        _ => 0,
    }
}

/// The initial that moves on when a vowel follows the final `jong`, built
/// from the final `prev` (hangul_jongseong_get_diff, modern part).
fn jongseong_get_diff(prev: u32, jong: u32) -> u32 {
    // The last consonant of each modern final, as an initial.
    const LAST: [u32; 27] = [
        0x1100, 0x1100, 0x1109, 0x1102, 0x110c, 0x1112, 0x1103, 0x1105, 0x1100, 0x1106, 0x1107,
        0x1109, 0x1110, 0x1111, 0x1112, 0x1106, 0x1107, 0x1109, 0x1109, 0x1109, 0x110b, 0x110c,
        0x110e, 0x110f, 0x1110, 0x1111, 0x1112,
    ];
    if prev == 0 {
        return jongseong_to_choseong(jong);
    }
    match jongseong_components(jong) - jongseong_components(prev) - 1 {
        0 if (0x11a8..=0x11c2).contains(&jong) => LAST[(jong - 0x11a8) as usize],
        2 => jongseong_to_choseong(jong),
        _ => 0,
    }
}

fn jamo_to_syllable(cho: u32, jung: u32, jong: u32) -> Option<char> {
    let jong = if jong == 0 { 0x11a7 } else { jong };
    if !(0x1100..=0x1112).contains(&cho)
        || !(0x1161..=0x1175).contains(&jung)
        || !is_jongseong_conjoinable(jong)
    {
        return None;
    }
    char::from_u32(0xac00 + ((cho - 0x1100) * 21 + (jung - 0x1161)) * 28 + (jong - 0x11a7))
}

/// Compatibility jamo for a modern conjoining jamo (hangul_jamo_to_cjamo).
fn jamo_to_cjamo(c: u32) -> Option<char> {
    const CHO: [u32; 19] = [
        0x3131, 0x3132, 0x3134, 0x3137, 0x3138, 0x3139, 0x3141, 0x3142, 0x3143, 0x3145, 0x3146,
        0x3147, 0x3148, 0x3149, 0x314a, 0x314b, 0x314c, 0x314d, 0x314e,
    ];
    const JONG: [u32; 27] = [
        0x3131, 0x3132, 0x3133, 0x3134, 0x3135, 0x3136, 0x3137, 0x3139, 0x313a, 0x313b, 0x313c,
        0x313d, 0x313e, 0x313f, 0x3140, 0x3141, 0x3142, 0x3144, 0x3145, 0x3146, 0x3147, 0x3148,
        0x314a, 0x314b, 0x314c, 0x314d, 0x314e,
    ];
    let code = match c {
        0x1100..=0x1112 => CHO[(c - 0x1100) as usize],
        0x1161..=0x1175 => 0x314f + c - 0x1161,
        0x11a8..=0x11c2 => JONG[(c - 0x11a8) as usize],
        _ => return None,
    };
    char::from_u32(code)
}

/// One keyboard's automaton state: libhangul's HangulBuffer and the text
/// committed so far.
pub(crate) struct Context<'a> {
    kind: Kind,
    combinations: &'a [(u32, u32, u32)],
    /// Lets a jamo join a syllable even when it was typed too late in the
    /// order.
    reorder: bool,
    cho: u32,
    jung: u32,
    jong: u32,
    stack: Vec<u32>,
    out: Composition,
}

impl<'a> Context<'a> {
    pub(crate) fn new(kind: Kind, combinations: &'a [(u32, u32, u32)]) -> Self {
        Self {
            kind,
            combinations,
            reorder: false,
            cho: 0,
            jung: 0,
            jong: 0,
            stack: Vec::new(),
            out: Composition::default(),
        }
    }

    /// Turns on auto-reorder.
    pub(crate) fn reordering(mut self) -> Self {
        self.reorder = true;
        self
    }

    /// Types one key: `ascii` as US QWERTY names it, `ch` what the keyboard maps it to.
    pub(crate) fn process(&mut self, ascii: char, ch: u32) {
        match self.kind {
            Kind::Jaso | Kind::JasoYet => self.process_jaso(ch),
            Kind::Romaja => self.process_romaja(ascii, ch),
            Kind::Jamo | Kind::JamoYet => self.process_jamo(ch),
        }
    }

    pub(crate) fn finish(mut self) -> Composition {
        let before = self.out.text.chars().count();
        self.save_commit();
        self.out.pending = self.out.text.chars().count() - before;
        self.out
    }

    fn combine(&self, first: u32, second: u32) -> u32 {
        if self.kind == Kind::Jamo
            && first == second
            && ((0x1100..=0x1112).contains(&first)
                || (0x1161..=0x1175).contains(&first)
                || is_jongseong_conjoinable(first))
        {
            return 0;
        }
        let combined = self
            .combinations
            .iter()
            .find(|&&(a, b, _)| a == first && b == second)
            .map_or(0, |&(_, _, c)| c);
        // option_non_choseong_combi is off: two initials never make a final.
        if is_choseong(first) && is_choseong(second) && is_jongseong(combined) {
            return 0;
        }
        combined
    }

    /// libhangul lets the Yetgeul keyboards hold an archaic final (ᇉ for
    /// ㄸ) until a vowel moves it on; only modern finals are kept here,
    /// which ends in the same text for every modern word (어떤).
    fn ic_choseong_to_jongseong(&self, cho: u32) -> u32 {
        let jong = choseong_to_jongseong(cho);
        if is_jongseong_conjoinable(jong) {
            jong
        } else {
            0
        }
    }

    fn has_jung(&self) -> bool {
        self.jung != 0
    }

    fn has_jong(&self) -> bool {
        self.jong != 0
    }

    /// hangul_ic_push: false (after a flush) for anything but a jamo.
    fn push(&mut self, c: u32) -> bool {
        if !is_jamo(c) {
            self.flush();
            return false;
        }
        if is_choseong(c) {
            self.cho = c;
        } else if is_jungseong(c) {
            self.jung = c;
        } else {
            self.jong = c;
        }
        self.stack.push(c);
        true
    }

    fn pop(&mut self) -> u32 {
        self.stack.pop().unwrap_or(0)
    }

    fn peek(&self) -> u32 {
        self.stack.last().copied().unwrap_or(0)
    }

    fn clear(&mut self) {
        self.cho = 0;
        self.jung = 0;
        self.jong = 0;
        self.stack.clear();
    }

    fn flush(&mut self) {
        self.save_commit();
    }

    fn commit_char(&mut self, ch: u32) {
        if let Some(c) = char::from_u32(ch) {
            self.out.text.push(c);
        }
    }

    /// hangul_ic_save_commit_string: the buffer becomes committed text.
    fn save_commit(&mut self) {
        let (cho, jung, jong) = (self.cho, self.jung, self.jong);
        self.clear();
        let lone = |out: &mut Composition, c: u32| {
            if is_jungseong(c) {
                out.lone_vowels += 1;
            } else {
                out.lone_consonants += 1;
            }
        };
        let push = |out: &mut Composition, c: u32| {
            if let Some(ch) = char::from_u32(c) {
                out.text.push(ch);
            }
        };
        match (cho, jung, jong) {
            (0, 0, 0) => {}
            (c, v, t) if c != 0 && v != 0 => match jamo_to_syllable(c, v, t) {
                Some(s) => {
                    self.out.text.push(s);
                    self.out.syllables += 1;
                }
                None => {
                    for part in [c, v, t] {
                        if part != 0 {
                            push(&mut self.out, part);
                            lone(&mut self.out, part);
                        }
                    }
                }
            },
            // libhangul shows jamo without a syllable with fillers
            // (ᄒᅠᆼ); compatibility jamo (ㅎㅇ) keep one character each, as
            // the text and its deletion are counted.
            (c, v, t) => {
                for part in [c, v, t] {
                    if part == 0 {
                        continue;
                    }
                    match jamo_to_cjamo(part) {
                        Some(ch) => self.out.text.push(ch),
                        None => push(&mut self.out, part),
                    }
                    lone(&mut self.out, part);
                }
            }
        }
    }

    fn push_or_retry(&mut self, c: u32) {
        if !self.push(c) {
            self.push(c);
        }
    }

    fn process_jamo(&mut self, ch: u32) {
        if !is_jamo(ch) && ch > 0 {
            self.save_commit();
            self.commit_char(ch);
            return;
        }
        if self.has_jong() {
            if is_choseong(ch) {
                let jong = self.ic_choseong_to_jongseong(ch);
                let combined = self.combine(self.jong, jong);
                if is_jongseong(combined) {
                    self.push_or_retry_pair(combined, ch);
                } else {
                    self.save_commit();
                    self.push(ch);
                }
            } else if is_jungseong(ch) {
                let pop = self.pop();
                let peek = self.peek();
                if is_jongseong(peek) {
                    let choseong = jongseong_get_diff(peek, self.jong);
                    if choseong == 0 {
                        self.save_commit();
                        self.push(ch);
                    } else {
                        self.jong = peek;
                        self.save_commit();
                        self.push(choseong);
                        self.push(ch);
                    }
                } else {
                    self.jong = 0;
                    self.save_commit();
                    self.push(jongseong_to_choseong(pop));
                    self.push(ch);
                }
            } else {
                self.flush();
            }
        } else if self.has_jung() {
            if is_choseong(ch) {
                if self.cho != 0 {
                    let jong = self.ic_choseong_to_jongseong(ch);
                    if is_jongseong(jong) {
                        self.push_or_retry_pair(jong, ch);
                    } else {
                        self.save_commit();
                        self.push(ch);
                    }
                } else {
                    if !self.reorder {
                        self.save_commit();
                    }
                    self.push(ch);
                }
            } else if is_jungseong(ch) {
                let combined = self.combine(self.jung, ch);
                if is_jungseong(combined) {
                    self.push(combined);
                } else {
                    self.save_commit();
                    self.push(ch);
                }
            } else {
                self.flush();
            }
        } else if self.cho != 0 {
            if is_choseong(ch) {
                let combined = self.combine(self.cho, ch);
                if is_jongseong(combined) {
                    self.cho = 0;
                    let pop = self.pop();
                    self.push(choseong_to_jongseong(pop));
                }
                self.push_or_retry_pair(combined, ch);
            } else {
                self.push_or_retry(ch);
            }
        } else {
            self.push(ch);
        }
    }

    /// `if (!push(a)) { if (!push(b)) return false; }`
    fn push_or_retry_pair(&mut self, a: u32, b: u32) {
        if !self.push(a) {
            self.push(b);
        }
    }

    fn process_jaso(&mut self, ch: u32) {
        if is_choseong(ch) {
            if self.cho == 0 {
                if !self.reorder && (self.has_jung() || self.has_jong()) {
                    self.save_commit();
                    self.push(ch);
                } else {
                    self.push_or_retry(ch);
                }
            } else {
                let combined = if is_choseong(self.peek()) {
                    self.combine(self.cho, ch)
                } else {
                    0
                };
                if combined != 0 {
                    self.push_or_retry(combined);
                } else {
                    self.save_commit();
                    self.push(ch);
                }
            }
        } else if is_jungseong(ch) {
            if self.jung == 0 {
                if !self.reorder && self.has_jong() {
                    self.save_commit();
                    self.push(ch);
                } else {
                    self.push_or_retry(ch);
                }
            } else {
                let combined = if is_jungseong(self.peek()) {
                    self.combine(self.jung, ch)
                } else {
                    0
                };
                if combined != 0 {
                    self.push_or_retry(combined);
                } else {
                    self.save_commit();
                    self.push_or_retry(ch);
                }
            }
        } else if is_jongseong(ch) {
            if self.jong == 0 {
                self.push_or_retry(ch);
            } else {
                let combined = if is_jongseong(self.peek()) {
                    self.combine(self.jong, ch)
                } else {
                    0
                };
                if combined != 0 {
                    self.push_or_retry(combined);
                } else {
                    self.save_commit();
                    self.push_or_retry(ch);
                }
            }
        } else if ch > 0 {
            self.save_commit();
            self.commit_char(ch);
        } else {
            self.save_commit();
        }
    }

    fn process_romaja(&mut self, ascii: char, mut ch: u32) {
        if !is_jamo(ch) && ch > 0 {
            self.save_commit();
            self.commit_char(ch);
            return;
        }
        if ascii.is_ascii_uppercase() {
            self.save_commit();
        }
        let x = ascii == 'x' || ascii == 'X';
        if self.has_jong() {
            if x {
                self.save_commit();
                self.push(0x110c);
            } else if is_choseong(ch) || is_jongseong(ch) {
                let jong = if is_jongseong(ch) {
                    ch
                } else {
                    self.ic_choseong_to_jongseong(ch)
                };
                let combined = self.combine(self.jong, jong);
                if is_jongseong(combined) {
                    self.push_or_retry_pair(combined, ch);
                } else {
                    self.save_commit();
                    self.push(ch);
                }
            } else if is_jungseong(ch) {
                if self.jong == 0x11bc {
                    self.save_commit();
                    self.cho = 0x110b;
                    self.push(ch);
                } else {
                    let pop = self.pop();
                    let peek = self.peek();
                    if is_jungseong(peek) {
                        let pop = if pop == 0x11aa {
                            self.jong = 0x11a8;
                            0x11ba
                        } else {
                            self.jong = 0;
                            pop
                        };
                        self.save_commit();
                        self.push(jongseong_to_choseong(pop));
                        self.push(ch);
                    } else {
                        let (jong, cho) = jongseong_decompose(self.jong);
                        self.jong = jong;
                        self.save_commit();
                        self.push(cho);
                        self.push(ch);
                    }
                }
            } else {
                self.flush();
            }
        } else if self.has_jung() {
            if is_choseong(ch) {
                if self.cho != 0 {
                    let jong = self.ic_choseong_to_jongseong(ch);
                    if is_jongseong(jong) {
                        self.push_or_retry_pair(jong, ch);
                    } else {
                        self.save_commit();
                        self.push(ch);
                    }
                } else {
                    self.push_or_retry(ch);
                }
            } else if is_jungseong(ch) {
                let combined = self.combine(self.jung, ch);
                if is_jungseong(combined) {
                    self.push(combined);
                } else {
                    self.save_commit();
                    self.cho = 0x110b;
                    self.push(ch);
                }
            } else if is_jongseong(ch) {
                self.push_or_retry(ch);
            } else {
                self.flush();
            }
        } else if self.cho != 0 {
            if is_choseong(ch) {
                let combined = self.combine(self.cho, ch);
                if combined == 0 {
                    self.jung = 0x1173;
                    self.flush();
                    self.push(ch);
                } else {
                    self.push_or_retry_pair(combined, ch);
                }
            } else if is_jongseong(ch) {
                self.jung = 0x1173;
                self.save_commit();
                if x {
                    ch = 0x110c;
                }
                self.push(ch);
            } else {
                self.push_or_retry(ch);
            }
        } else {
            if x {
                ch = 0x110c;
            }
            if self.push(ch) && self.cho == 0 && self.jung != 0 {
                self.cho = 0x110b;
            }
        }
    }
}
