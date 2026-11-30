//! Decides whether a key sequence was typed in the wrong input mode.

use crate::hangul::{self, Composition};
use crate::layout::{Layouts, unshifted};
use crate::lexicon::Lexicon;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Latin,
    Hangul,
}

impl Lang {
    pub fn other(self) -> Lang {
        match self {
            Lang::Latin => Lang::Hangul,
            Lang::Hangul => Lang::Latin,
        }
    }
}

/// The text that should replace a word, and the mode to continue in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judgement {
    pub text: String,
    pub lang: Lang,
}

const EN_PLAUSIBLE: f32 = -1.6;
const EN_IMPLAUSIBLE: f32 = -1.8;
const EN_PLAUSIBLE_UNKNOWN: f32 = -1.9;
const KO_PLAUSIBLE: f32 = -2.2;
const KO_IMPLAUSIBLE: f32 = -2.3;
const KO_UNSEEN_FLOOR: f32 = -2.6;
const KO_MARGIN: f32 = 0.4;
const EN_RARE_RANK: u32 = 20_000;
const KO_COMMON_RANK: u32 = 1_000;

/// Korean particles and endings that often follow an English word.
const PARTICLES: &[&str] = &[
    "은",
    "는",
    "이",
    "가",
    "을",
    "를",
    "에",
    "의",
    "로",
    "으로",
    "와",
    "과",
    "도",
    "만",
    "에서",
    "에게",
    "한테",
    "께",
    "까지",
    "부터",
    "처럼",
    "보다",
    "랑",
    "이랑",
    "하고",
    "이나",
    "나",
    "이다",
    "입니다",
    "이에요",
    "예요",
    "이야",
    "야",
    "이고",
    "라고",
    "이라고",
    "에는",
    "에서는",
    "으로는",
    "로는",
    "에도",
    "으로도",
    "로도",
    "만큼",
    "마다",
    "밖에",
    "이란",
    "란",
    "인",
    "인데",
    "이면",
    "면",
    "하다",
    "해요",
    "했어요",
    "합니다",
    "했습니다",
    "하는",
    "한",
    "할",
    "해서",
    "하면",
    "했다",
    "해",
    "해줘",
    "하기",
    "했는데",
    "같은",
    "같아요",
    "쓰는",
    "써서",
];

/// Jamo-only slang such as ㅋㅋ or ㅠㅠ.
fn is_jamo_slang(c: &Composition) -> bool {
    c.syllables == 0
        && c.text.chars().count() >= 2
        && c.text
            .chars()
            .all(|j| matches!(j, 'ㅋ' | 'ㅎ' | 'ㅠ' | 'ㅜ'))
}

/// True for a composition of complete syllables with no stray symbols.
fn ko_clean(c: &Composition) -> bool {
    c.is_clean() && c.text.chars().all(hangul::is_syllable)
}

/// The word's two readings: Latin text and Hangul composition.
struct Readings {
    latin: String,
    lower: String,
    /// True when the Latin reading has non-letters inside it, like `t'd`.
    latin_broken: bool,
    ko: Composition,
}

pub struct Detector<'a> {
    lex: &'a Lexicon,
    layouts: Layouts,
}

impl Default for Detector<'static> {
    fn default() -> Self {
        Detector {
            lex: Lexicon::global(),
            layouts: Layouts::default(),
        }
    }
}

impl<'a> Detector<'a> {
    pub fn new(lex: &'a Lexicon, layouts: Layouts) -> Self {
        Detector { lex, layouts }
    }

    fn readings(&self, keys: &str) -> Readings {
        let latin = self.layouts.latin.text(keys);
        let core = latin.trim_matches(|c: char| c.is_ascii_punctuation());
        let latin_broken = core.is_empty() || !core.chars().all(|c| c.is_ascii_alphabetic());
        Readings {
            lower: core.to_ascii_lowercase(),
            latin,
            latin_broken,
            ko: self.layouts.korean.compose(keys),
        }
    }

    fn en_rank(&self, r: &Readings) -> Option<u32> {
        if r.latin_broken {
            None
        } else {
            self.lex.en_rank(&r.lower)
        }
    }

    fn en_score(&self, r: &Readings, complete: bool) -> f32 {
        if r.latin_broken {
            -9.0
        } else {
            self.lex.en_score(&r.lower, complete)
        }
    }

    /// True when the case pattern only makes sense in English, like `GitHub` or `TV`.
    fn has_english_case(&self, keys: &str) -> bool {
        let latin: Vec<char> = self.layouts.latin.text(keys).chars().collect();
        let physical: Vec<char> = keys.chars().collect();
        let letters: Vec<char> = latin
            .iter()
            .copied()
            .filter(|c| c.is_ascii_alphabetic())
            .collect();
        if letters.len() >= 2 && letters.iter().all(|c| c.is_ascii_uppercase()) {
            return true;
        }
        let korean = self.layouts.korean;
        (0..latin.len()).any(|i| {
            if !latin[i].is_ascii_uppercase() || korean.shift_matters(physical[i]) {
                return false;
            }
            // Allow a late Shift release right after a shifted Korean key (RJwnj).
            !(i > 0
                && unshifted(physical[i - 1]).is_some()
                && korean.shift_matters(physical[i - 1]))
        })
    }

    /// Judges a finished word of physical keys. Returns `None` when the word
    /// should stay as typed.
    pub fn judge_word(&self, keys: &str, current: Lang) -> Option<Judgement> {
        if keys.chars().count() < 2 {
            return None;
        }
        match current {
            Lang::Latin => self.latin_to_hangul(keys),
            Lang::Hangul => self.hangul_to_latin(keys),
        }
    }

    fn latin_to_hangul(&self, keys: &str) -> Option<Judgement> {
        if self.has_english_case(keys) {
            return self.split_particle(keys);
        }
        let r = self.readings(keys);
        let ko = &r.ko;
        let to_hangul = || {
            Some(Judgement {
                text: ko.text.clone(),
                lang: Lang::Hangul,
            })
        };
        let ko_rank = if ko_clean(ko) {
            self.lex.ko_rank(&ko.text)
        } else {
            None
        };
        if let Some(en_rank) = self.en_rank(&r)
            && r.latin.len() == r.lower.len()
        {
            return match ko_rank {
                Some(k) if en_rank > EN_RARE_RANK && k < KO_COMMON_RANK => to_hangul(),
                _ => None,
            };
        }
        if let Some(split) = self.split_particle(keys) {
            return Some(split);
        }
        if !ko_clean(ko) {
            return (is_jamo_slang(ko) && self.en_rank(&r).is_none())
                .then(&to_hangul)
                .flatten();
        }
        if ko_rank.is_some() {
            return to_hangul();
        }
        let ko_score = self.lex.ko_score(&ko.text, true);
        let en_score = self.en_score(&r, true);
        let clearly_korean = ko_score > KO_PLAUSIBLE
            || (ko_score > KO_UNSEEN_FLOOR && ko_score - en_score > KO_MARGIN);
        if self.lex.ko_known_syllables(&ko.text) && en_score < EN_IMPLAUSIBLE && clearly_korean {
            return to_hangul();
        }
        None
    }

    fn hangul_to_latin(&self, keys: &str) -> Option<Judgement> {
        let r = self.readings(keys);
        let ko = &r.ko;
        if is_jamo_slang(ko) || r.latin_broken && r.latin.trim().len() == r.latin.len() {
            return None;
        }
        if ko_clean(ko) && self.lex.ko_rank(&ko.text).is_some() {
            return None;
        }
        let to_latin = || {
            Some(Judgement {
                text: r.latin.clone(),
                lang: Lang::Latin,
            })
        };
        let ko_score = self.lex.ko_score(&ko.text, true);
        let ko_plausible =
            ko_clean(ko) && self.lex.ko_known_syllables(&ko.text) && ko_score >= KO_IMPLAUSIBLE;
        if let Some(en_rank) = self.en_rank(&r) {
            if !ko_plausible || (en_rank < 5_000 && ko_score < -1.8) {
                return to_latin();
            }
            return None;
        }
        if let Some(split) = self.split_particle(keys) {
            return Some(split);
        }
        if !ko_clean(ko) && self.en_score(&r, true) > EN_PLAUSIBLE_UNKNOWN {
            return to_latin();
        }
        None
    }

    /// Splits `GitHubdp` into `GitHub` + `에`.
    fn split_particle(&self, keys: &str) -> Option<Judgement> {
        let physical: Vec<char> = keys.chars().collect();
        let len = physical.len();
        for i in (2..=len.saturating_sub(2)).rev() {
            let stem: String = physical[..i].iter().collect();
            let tail: String = physical[i..].iter().collect();
            let particle = self.layouts.korean.compose(&tail);
            if !ko_clean(&particle) || !PARTICLES.contains(&particle.text.as_str()) {
                continue;
            }
            let r = self.readings(&stem);
            if !r.latin.chars().all(|c| c.is_ascii_alphabetic()) {
                continue;
            }
            let max_rank = if r.latin.len() <= 3 { 3_000 } else { 30_000 };
            let english = self.en_rank(&r).is_some_and(|rank| rank < max_rank)
                || (self.has_english_case(&stem) && self.en_score(&r, true) > EN_PLAUSIBLE_UNKNOWN);
            if english {
                return Some(Judgement {
                    text: format!("{}{}", r.latin, particle.text),
                    lang: Lang::Hangul,
                });
            }
        }
        None
    }

    /// Judges an unfinished word. Returns the language to switch to now.
    pub fn judge_prefix(&self, keys: &str, current: Lang) -> Option<Lang> {
        let r = self.readings(keys);
        let ko = &r.ko;
        match current {
            Lang::Latin => {
                if self.has_english_case(keys) {
                    return None;
                }
                if !r.latin_broken && self.lex.en_prefix_count(&r.lower, 1) > 0 {
                    return None;
                }
                if ko.lone_vowels > 0 || ko.lone_consonants > 1 {
                    return None;
                }
                let complete: String = if ko.lone_consonants == 1 {
                    let last = ko.text.chars().last()?;
                    if hangul::is_syllable(last) {
                        return None;
                    }
                    ko.text.chars().take(ko.text.chars().count() - 1).collect()
                } else {
                    ko.text.clone()
                };
                if complete.is_empty()
                    || !complete.chars().all(hangul::is_syllable)
                    || !self.lex.ko_known_syllables(&complete)
                {
                    return None;
                }
                // No English word starts with these keys, so a plausible
                // Korean reading is enough.
                (self.lex.ko_score(&complete, false) > KO_UNSEEN_FLOOR).then_some(Lang::Hangul)
            }
            Lang::Hangul => {
                if ko.lone_vowels == 0 || is_jamo_slang(ko) || r.latin_broken {
                    return None;
                }
                if self.lex.en_prefix_count(&r.lower, 1) == 0 {
                    return None;
                }
                (self.en_score(&r, false) > EN_PLAUSIBLE).then_some(Lang::Latin)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(keys: &str, lang: Lang) -> Option<String> {
        Detector::default().judge_word(keys, lang).map(|j| j.text)
    }

    #[test]
    fn converts_korean_typed_in_latin_mode() {
        for (keys, expected) in [
            ("dkssud", "안녕"),
            ("dkssudgktpdy", "안녕하세요"),
            ("rkatkgkqslek", "감사합니다"),
            ("gksrmf", "한글"),
            ("wjdakf", "정말"),
            ("tkfkd", "사랑"),
            ("dhksk", "와나"),
            ("zzz", "ㅋㅋㅋ"),
            ("RJwnj", "꺼줘"),
            ("rk", "가"),
        ] {
            assert_eq!(word(keys, Lang::Latin).as_deref(), Some(expected), "{keys}");
        }
    }

    #[test]
    fn keeps_english_in_latin_mode() {
        for keys in [
            "hello",
            "world",
            "the",
            "push",
            "git",
            "commit",
            "kubernetes",
            "teh",
            "this",
            "would",
            "function",
            "regex",
            "sudo",
            "pacman",
            "nixos",
            "fcitx",
            "code",
            "rust",
            "go",
            "do",
            "so",
            "no",
            "TV",
            "GitHub",
            "README",
            "iPhone",
        ] {
            assert_eq!(word(keys, Lang::Latin), None, "{keys}");
        }
    }

    #[test]
    fn converts_english_typed_in_hangul_mode() {
        for keys in [
            "hello",
            "world",
            "push",
            "git",
            "commit",
            "kubernetes",
            "this",
            "function",
            "sudo",
            "about",
            "python",
            "TV",
        ] {
            assert_eq!(word(keys, Lang::Hangul).as_deref(), Some(keys), "{keys}");
        }
    }

    #[test]
    fn keeps_korean_in_hangul_mode() {
        for keys in [
            "dkssud",
            "gotj",
            "go",
            "so",
            "do",
            "rkatkgkqslek",
            "zzz",
            "qkqh",
        ] {
            assert_eq!(word(keys, Lang::Hangul), None, "{keys}");
        }
    }

    #[test]
    fn splits_english_stem_and_particle() {
        assert_eq!(word("GitHubdp", Lang::Latin).as_deref(), Some("GitHub에"));
        assert_eq!(word("GitHubdp", Lang::Hangul).as_deref(), Some("GitHub에"));
        assert_eq!(word("filedmf", Lang::Latin).as_deref(), Some("file을"));
    }

    #[test]
    fn works_with_other_layouts() {
        use crate::layout::{KoreanLayout, LatinLayout};
        let lex = Lexicon::global();
        for latin in LatinLayout::ALL {
            for korean in KoreanLayout::ALL {
                let d = Detector::new(lex, Layouts { latin, korean });
                let ko_keys = korean.decompose("안녕하세요");
                let got = d.judge_word(&ko_keys, Lang::Latin).map(|j| j.text);
                assert_eq!(
                    got.as_deref(),
                    Some("안녕하세요"),
                    "{latin:?} {korean:?} {ko_keys}"
                );
                let en_keys = latin.keys_for("hello");
                let got = d.judge_word(&en_keys, Lang::Hangul).map(|j| j.text);
                assert_eq!(
                    got.as_deref(),
                    Some("hello"),
                    "{latin:?} {korean:?} {en_keys}"
                );
                assert_eq!(
                    d.judge_word(&en_keys, Lang::Latin),
                    None,
                    "{latin:?} {korean:?}"
                );
                assert_eq!(
                    d.judge_word(&ko_keys, Lang::Hangul),
                    None,
                    "{latin:?} {korean:?}"
                );
            }
        }
    }

    #[test]
    fn switches_mid_word() {
        let d = Detector::default();
        assert_eq!(d.judge_prefix("dks", Lang::Latin), Some(Lang::Hangul));
        assert_eq!(d.judge_prefix("thr", Lang::Latin), None);
        assert_eq!(d.judge_prefix("hel", Lang::Hangul), Some(Lang::Latin));
        assert_eq!(d.judge_prefix("dks", Lang::Hangul), None);
    }
}
