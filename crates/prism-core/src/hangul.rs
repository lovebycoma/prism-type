//! Dubeolsik (standard 2-set) Hangul composition and decomposition.

const CHO: [char; 19] = [
    'ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ',
    'ㅌ', 'ㅍ', 'ㅎ',
];
const JUNG: [char; 21] = [
    'ㅏ', 'ㅐ', 'ㅑ', 'ㅒ', 'ㅓ', 'ㅔ', 'ㅕ', 'ㅖ', 'ㅗ', 'ㅘ', 'ㅙ', 'ㅚ', 'ㅛ', 'ㅜ', 'ㅝ', 'ㅞ',
    'ㅟ', 'ㅠ', 'ㅡ', 'ㅢ', 'ㅣ',
];
const JONG: [char; 28] = [
    '\0', 'ㄱ', 'ㄲ', 'ㄳ', 'ㄴ', 'ㄵ', 'ㄶ', 'ㄷ', 'ㄹ', 'ㄺ', 'ㄻ', 'ㄼ', 'ㄽ', 'ㄾ', 'ㄿ', 'ㅀ',
    'ㅁ', 'ㅂ', 'ㅄ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ',
];

const SYLLABLE_BASE: u32 = 0xAC00;
const SYLLABLE_LAST: u32 = 0xD7A3;

/// Maps a QWERTY key to its dubeolsik jamo. Shift only matters for the
/// seven keys that produce tense consonants or ㅒ/ㅖ.
pub fn key_to_jamo(key: char) -> Option<char> {
    Some(match key {
        'q' => 'ㅂ',
        'w' => 'ㅈ',
        'e' => 'ㄷ',
        'r' => 'ㄱ',
        't' => 'ㅅ',
        'y' => 'ㅛ',
        'u' => 'ㅕ',
        'i' => 'ㅑ',
        'o' => 'ㅐ',
        'p' => 'ㅔ',
        'a' => 'ㅁ',
        's' => 'ㄴ',
        'd' => 'ㅇ',
        'f' => 'ㄹ',
        'g' => 'ㅎ',
        'h' => 'ㅗ',
        'j' => 'ㅓ',
        'k' => 'ㅏ',
        'l' => 'ㅣ',
        'z' => 'ㅋ',
        'x' => 'ㅌ',
        'c' => 'ㅊ',
        'v' => 'ㅍ',
        'b' => 'ㅠ',
        'n' => 'ㅜ',
        'm' => 'ㅡ',
        'Q' => 'ㅃ',
        'W' => 'ㅉ',
        'E' => 'ㄸ',
        'R' => 'ㄲ',
        'T' => 'ㅆ',
        'O' => 'ㅒ',
        'P' => 'ㅖ',
        c if c.is_ascii_uppercase() => return key_to_jamo(c.to_ascii_lowercase()),
        _ => return None,
    })
}

fn jamo_to_keys(jamo: char, out: &mut String) {
    let keys = match jamo {
        'ㅂ' => "q",
        'ㅈ' => "w",
        'ㄷ' => "e",
        'ㄱ' => "r",
        'ㅅ' => "t",
        'ㅛ' => "y",
        'ㅕ' => "u",
        'ㅑ' => "i",
        'ㅐ' => "o",
        'ㅔ' => "p",
        'ㅁ' => "a",
        'ㄴ' => "s",
        'ㅇ' => "d",
        'ㄹ' => "f",
        'ㅎ' => "g",
        'ㅗ' => "h",
        'ㅓ' => "j",
        'ㅏ' => "k",
        'ㅣ' => "l",
        'ㅋ' => "z",
        'ㅌ' => "x",
        'ㅊ' => "c",
        'ㅍ' => "v",
        'ㅠ' => "b",
        'ㅜ' => "n",
        'ㅡ' => "m",
        'ㅃ' => "Q",
        'ㅉ' => "W",
        'ㄸ' => "E",
        'ㄲ' => "R",
        'ㅆ' => "T",
        'ㅒ' => "O",
        'ㅖ' => "P",
        'ㅘ' => "hk",
        'ㅙ' => "ho",
        'ㅚ' => "hl",
        'ㅝ' => "nj",
        'ㅞ' => "np",
        'ㅟ' => "nl",
        'ㅢ' => "ml",
        'ㄳ' => "rt",
        'ㄵ' => "sw",
        'ㄶ' => "sg",
        'ㄺ' => "fr",
        'ㄻ' => "fa",
        'ㄼ' => "fq",
        'ㄽ' => "ft",
        'ㄾ' => "fx",
        'ㄿ' => "fv",
        'ㅀ' => "fg",
        'ㅄ' => "qt",
        _ => {
            out.push(jamo);
            return;
        }
    };
    out.push_str(keys);
}

pub fn is_vowel(jamo: char) -> bool {
    JUNG.contains(&jamo)
}

pub fn is_consonant(jamo: char) -> bool {
    CHO.contains(&jamo) || (jamo != '\0' && JONG.contains(&jamo))
}

pub fn is_syllable(c: char) -> bool {
    (SYLLABLE_BASE..=SYLLABLE_LAST).contains(&(c as u32))
}

/// A syllable's initial consonant as a compatibility jamo (녀 → ㄴ).
pub fn initial(syllable: char) -> Option<char> {
    is_syllable(syllable).then(|| CHO[((syllable as u32 - SYLLABLE_BASE) / (21 * 28)) as usize])
}

/// The vowel of a syllable as a compatibility jamo (녀 → ㅕ).
pub fn vowel_of(syllable: char) -> Option<char> {
    is_syllable(syllable).then(|| JUNG[((syllable as u32 - SYLLABLE_BASE) / 28 % 21) as usize])
}

pub fn is_jamo(c: char) -> bool {
    ('\u{3131}'..='\u{3163}').contains(&c)
}

pub fn is_hangul(c: char) -> bool {
    is_syllable(c) || is_jamo(c)
}

/// True for what a Hangul engine composes, conjoining jamo of archaic
/// syllables (ᅀᅣ on the 옛글 keyboards) included.
pub fn is_composed(c: char) -> bool {
    is_hangul(c)
        || matches!(c, '\u{1100}'..='\u{11FF}' | '\u{A960}'..='\u{A97F}' | '\u{D7B0}'..='\u{D7FF}')
}

fn combine_vowels(a: char, b: char) -> Option<char> {
    Some(match (a, b) {
        ('ㅗ', 'ㅏ') => 'ㅘ',
        ('ㅗ', 'ㅐ') => 'ㅙ',
        ('ㅗ', 'ㅣ') => 'ㅚ',
        ('ㅜ', 'ㅓ') => 'ㅝ',
        ('ㅜ', 'ㅔ') => 'ㅞ',
        ('ㅜ', 'ㅣ') => 'ㅟ',
        ('ㅡ', 'ㅣ') => 'ㅢ',
        _ => return None,
    })
}

fn combine_finals(a: char, b: char) -> Option<char> {
    Some(match (a, b) {
        ('ㄱ', 'ㅅ') => 'ㄳ',
        ('ㄴ', 'ㅈ') => 'ㄵ',
        ('ㄴ', 'ㅎ') => 'ㄶ',
        ('ㄹ', 'ㄱ') => 'ㄺ',
        ('ㄹ', 'ㅁ') => 'ㄻ',
        ('ㄹ', 'ㅂ') => 'ㄼ',
        ('ㄹ', 'ㅅ') => 'ㄽ',
        ('ㄹ', 'ㅌ') => 'ㄾ',
        ('ㄹ', 'ㅍ') => 'ㄿ',
        ('ㄹ', 'ㅎ') => 'ㅀ',
        ('ㅂ', 'ㅅ') => 'ㅄ',
        _ => return None,
    })
}

fn split_final(c: char) -> Option<(char, char)> {
    Some(match c {
        'ㄳ' => ('ㄱ', 'ㅅ'),
        'ㄵ' => ('ㄴ', 'ㅈ'),
        'ㄶ' => ('ㄴ', 'ㅎ'),
        'ㄺ' => ('ㄹ', 'ㄱ'),
        'ㄻ' => ('ㄹ', 'ㅁ'),
        'ㄼ' => ('ㄹ', 'ㅂ'),
        'ㄽ' => ('ㄹ', 'ㅅ'),
        'ㄾ' => ('ㄹ', 'ㅌ'),
        'ㄿ' => ('ㄹ', 'ㅍ'),
        'ㅀ' => ('ㄹ', 'ㅎ'),
        'ㅄ' => ('ㅂ', 'ㅅ'),
        _ => return None,
    })
}

fn index_of(table: &[char], c: char) -> Option<u32> {
    table.iter().position(|&x| x == c).map(|i| i as u32)
}

fn make_syllable(cho: char, jung: char, jong: Option<char>) -> char {
    let l = index_of(&CHO, cho).expect("initial consonant");
    let v = index_of(&JUNG, jung).expect("vowel");
    let t = jong.and_then(|c| index_of(&JONG, c)).unwrap_or(0);
    char::from_u32(SYLLABLE_BASE + (l * 21 + v) * 28 + t).expect("valid syllable")
}

/// The outcome of composing a key sequence.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Composition {
    pub text: String,
    pub syllables: usize,
    /// Consonants left without a vowel, such as `ㅋ` in `ㅋㅋ`.
    pub lone_consonants: usize,
    /// Vowels left without an initial consonant, such as `ㅗ` in `ㅗ디ㅣㅐ`.
    pub lone_vowels: usize,
    /// Characters at the end of `text` that the engine still composes in
    /// its preedit: the syllable in progress, several conjoining jamo for
    /// an archaic one (ᅀᅣ).
    pub pending: usize,
}

impl Composition {
    pub fn is_clean(&self) -> bool {
        self.lone_consonants == 0 && self.lone_vowels == 0
    }
}

/// A dubeolsik automaton that mirrors libhangul's "2" keyboard.
#[derive(Debug, Clone, Default)]
pub struct Composer {
    cho: Option<char>,
    jung: Option<char>,
    jong: Option<char>,
    /// libhangul's auto-reorder option: a consonant typed after a lone vowel
    /// becomes its initial (ㅏㅎ is 하).
    reorder: bool,
    out: Composition,
}

impl Composer {
    pub fn new() -> Self {
        Self::default()
    }

    fn flush(&mut self) {
        match (self.cho.take(), self.jung.take(), self.jong.take()) {
            (Some(l), Some(v), t) => {
                self.out.text.push(make_syllable(l, v, t));
                self.out.syllables += 1;
            }
            (Some(l), None, _) => {
                self.out.text.push(l);
                self.out.lone_consonants += 1;
            }
            (None, Some(v), _) => {
                self.out.text.push(v);
                self.out.lone_vowels += 1;
            }
            (None, None, _) => {}
        }
    }

    pub fn push_key(&mut self, key: char) {
        match key_to_jamo(key) {
            Some(jamo) => self.push_jamo(jamo),
            None => {
                self.flush();
                self.out.text.push(key);
            }
        }
    }

    pub fn push_jamo(&mut self, jamo: char) {
        if is_vowel(jamo) {
            self.push_vowel(jamo);
        } else {
            self.push_consonant(jamo);
        }
    }

    fn push_consonant(&mut self, c: char) {
        match (self.cho, self.jung, self.jong) {
            (None, None, _) => self.cho = Some(c),
            (None, Some(_), None) if self.reorder => self.cho = Some(c),
            (Some(_), Some(_), None) if JONG.contains(&c) => self.jong = Some(c),
            (Some(_), Some(_), Some(t)) => match combine_finals(t, c) {
                Some(cc) => self.jong = Some(cc),
                None => {
                    self.flush();
                    self.cho = Some(c);
                }
            },
            _ => {
                self.flush();
                self.cho = Some(c);
            }
        }
    }

    fn push_vowel(&mut self, v: char) {
        match (self.cho, self.jung, self.jong) {
            (_, None, _) => self.jung = Some(v),
            (_, Some(prev), None) => match combine_vowels(prev, v) {
                Some(vv) => self.jung = Some(vv),
                None => {
                    self.flush();
                    self.jung = Some(v);
                }
            },
            (Some(_), Some(_), Some(t)) => {
                let (keep, moved) = match split_final(t) {
                    Some((a, b)) => (Some(a), b),
                    None => (None, t),
                };
                self.jong = keep;
                self.flush();
                self.cho = Some(moved);
                self.jung = Some(v);
            }
            (None, Some(_), Some(_)) => unreachable!("a final needs an initial"),
        }
    }

    /// Returns the composition so far, including the syllable in progress.
    pub fn peek(&self) -> Composition {
        let mut copy = self.clone();
        copy.flush();
        copy.out
    }

    pub fn finish(mut self) -> Composition {
        let before = self.out.text.chars().count();
        self.flush();
        self.out.pending = self.out.text.chars().count() - before;
        self.out
    }
}

/// Composes QWERTY keys as if typed in dubeolsik. Non-letter keys pass through.
pub fn compose(keys: &str) -> Composition {
    compose_with(Composer::new(), keys)
}

/// `compose` with libhangul's auto-reorder option on.
pub(crate) fn compose_reordered(keys: &str) -> Composition {
    let composer = Composer {
        reorder: true,
        ..Composer::default()
    };
    compose_with(composer, keys)
}

fn compose_with(mut composer: Composer, keys: &str) -> Composition {
    for key in keys.chars() {
        composer.push_key(key);
    }
    composer.finish()
}

/// Converts Hangul text back to the QWERTY keys that produce it.
pub fn decompose(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for c in text.chars() {
        let code = c as u32;
        if is_syllable(c) {
            let index = code - SYLLABLE_BASE;
            jamo_to_keys(CHO[(index / (21 * 28)) as usize], &mut out);
            jamo_to_keys(JUNG[((index / 28) % 21) as usize], &mut out);
            let t = (index % 28) as usize;
            if t != 0 {
                jamo_to_keys(JONG[t], &mut out);
            }
        } else {
            jamo_to_keys(c, &mut out);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composes_common_words() {
        assert_eq!(compose("dkssudgktpdy").text, "안녕하세요");
        assert_eq!(compose("gksrmf").text, "한글");
        assert_eq!(compose("RJwnj").text, "꺼줘");
        assert_eq!(compose("dhkswjs").text, "완전");
        assert_eq!(compose("rkqt").text, "값");
        assert_eq!(compose("dlfrdj").text, "읽어");
        assert_eq!(compose("akfgdk").text, "맗아");
        assert_eq!(compose("zzz").text, "ㅋㅋㅋ");
    }

    #[test]
    fn flags_lone_jamo() {
        let c = compose("hello");
        assert_eq!(c.text, "ㅗ디ㅣㅐ");
        assert_eq!(c.lone_vowels, 3);
        assert!(!c.is_clean());
        assert!(compose("dkssud").is_clean());
    }

    #[test]
    fn round_trips() {
        for word in [
            "안녕하세요",
            "읽었습니다",
            "꽃밭",
            "왜냐하면",
            "ㅋㅋ",
            "의사",
        ] {
            assert_eq!(compose(&decompose(word)).text, word, "{word}");
        }
        assert_eq!(decompose("한글"), "gksrmf");
    }
}
