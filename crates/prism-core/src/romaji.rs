//! Romaji to kana, following mozc's default table.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Kana read from Latin letters, as a romaji input method would show it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    pub kana: String,
    /// Letters that no romaji sequence starts with, like the `b` in `br`.
    pub invalid: usize,
    /// Kana that Japanese typists rarely produce, like small `ぁ` from `la`.
    pub rare: usize,
    /// Letters at the end that may still become kana, like `ky`.
    pub pending: String,
}

impl Reading {
    /// The kana for a finished word, when every letter became kana.
    /// A final `n` becomes `ん`, as it does when the input method converts.
    pub fn complete(&self) -> Option<String> {
        if self.invalid > 0 {
            return None;
        }
        match self.pending.as_str() {
            "" => Some(self.kana.clone()),
            "n" => Some(format!("{}ん", self.kana)),
            _ => None,
        }
    }

    /// True for a finished word made only of common romaji.
    pub fn is_clean(&self) -> bool {
        self.rare == 0 && self.complete().is_some()
    }
}

struct Table {
    map: HashMap<&'static str, (&'static str, bool)>,
    prefixes: std::collections::HashSet<&'static str>,
    /// The spelling most typists use for each kana or pair of kana.
    spelling: HashMap<&'static str, &'static str>,
    /// The most kana one spelling covers.
    longest: usize,
}

const VOWELS: [(&str, [&str; 5]); 19] = [
    ("", ["あ", "い", "う", "え", "お"]),
    ("k", ["か", "き", "く", "け", "こ"]),
    ("g", ["が", "ぎ", "ぐ", "げ", "ご"]),
    ("s", ["さ", "し", "す", "せ", "そ"]),
    ("z", ["ざ", "じ", "ず", "ぜ", "ぞ"]),
    ("t", ["た", "ち", "つ", "て", "と"]),
    ("d", ["だ", "ぢ", "づ", "で", "ど"]),
    ("n", ["な", "に", "ぬ", "ね", "の"]),
    ("h", ["は", "ひ", "ふ", "へ", "ほ"]),
    ("b", ["ば", "び", "ぶ", "べ", "ぼ"]),
    ("p", ["ぱ", "ぴ", "ぷ", "ぺ", "ぽ"]),
    ("m", ["ま", "み", "む", "め", "も"]),
    ("r", ["ら", "り", "る", "れ", "ろ"]),
    ("f", ["ふぁ", "ふぃ", "ふ", "ふぇ", "ふぉ"]),
    ("j", ["じゃ", "じ", "じゅ", "じぇ", "じょ"]),
    ("sh", ["しゃ", "し", "しゅ", "しぇ", "しょ"]),
    ("ch", ["ちゃ", "ち", "ちゅ", "ちぇ", "ちょ"]),
    ("ts", ["つぁ", "つぃ", "つ", "つぇ", "つぉ"]),
    ("y", ["や", "い", "ゆ", "いぇ", "よ"]),
];

const RARE_ROWS: [(&str, [&str; 5]); 10] = [
    ("c", ["か", "し", "く", "せ", "こ"]),
    ("q", ["くぁ", "くぃ", "く", "くぇ", "くぉ"]),
    ("v", ["ゔぁ", "ゔぃ", "ゔ", "ゔぇ", "ゔぉ"]),
    ("wh", ["うぁ", "うぃ", "う", "うぇ", "うぉ"]),
    ("th", ["てゃ", "てぃ", "てゅ", "てぇ", "てょ"]),
    ("dh", ["でゃ", "でぃ", "でゅ", "でぇ", "でょ"]),
    ("l", ["ぁ", "ぃ", "ぅ", "ぇ", "ぉ"]),
    ("x", ["ぁ", "ぃ", "ぅ", "ぇ", "ぉ"]),
    ("ly", ["ゃ", "ぃ", "ゅ", "ぇ", "ょ"]),
    ("xy", ["ゃ", "ぃ", "ゅ", "ぇ", "ょ"]),
];

// Consonants whose y-row (kya, kyu, kyo) is common.
const Y_ROWS: [(&str, &str); 13] = [
    ("k", "き"),
    ("g", "ぎ"),
    ("s", "し"),
    ("z", "じ"),
    ("t", "ち"),
    ("n", "に"),
    ("h", "ひ"),
    ("b", "び"),
    ("p", "ぴ"),
    ("m", "み"),
    ("r", "り"),
    ("c", "ち"),
    ("d", "ぢ"),
];

const EXTRA: &[(&str, &str, bool)] = &[
    ("nn", "ん", false),
    ("n'", "ん", false),
    ("xn", "ん", true),
    ("-", "ー", false),
    ("wa", "わ", false),
    ("wo", "を", false),
    ("wi", "うぃ", true),
    ("we", "うぇ", true),
    ("wu", "う", true),
    ("ltu", "っ", true),
    ("xtu", "っ", true),
    ("ltsu", "っ", true),
    ("xtsu", "っ", true),
    ("lwa", "ゎ", true),
    ("xwa", "ゎ", true),
    ("lka", "ヵ", true),
    ("xka", "ヵ", true),
    ("lke", "ヶ", true),
    ("xke", "ヶ", true),
    ("twu", "とぅ", true),
    ("dwu", "どぅ", true),
    ("kwa", "くぁ", true),
    ("wyi", "ゐ", true),
    ("wye", "ゑ", true),
    ("hwyu", "ふゅ", true),
    ("dzu", "づ", true),
];

/// Rows in which every vowel becomes a small kana, such as `kw` for くぁ.
const SMALL_ROWS: &[(&str, &str)] = &[
    ("kw", "く"),
    ("gw", "ぐ"),
    ("sw", "す"),
    ("zw", "ず"),
    ("tw", "と"),
    ("dw", "ど"),
    ("dz", "づ"),
    ("hw", "ふ"),
];

fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut entries: Vec<(&'static str, &'static str, bool)> = Vec::new();
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        for (rare, rows) in [(false, &VOWELS[..]), (true, &RARE_ROWS[..])] {
            for (c, kana) in rows {
                for (v, k) in ["a", "i", "u", "e", "o"].iter().zip(kana) {
                    // Rows like `y` and `ts` have a few rare members (yi, ye, tsa).
                    let odd = matches!(
                        (*c, *v),
                        ("y", "i" | "e") | ("ts", "a" | "i" | "e" | "o") | ("j", "e")
                    );
                    entries.push((leak(format!("{c}{v}")), k, rare || odd));
                }
            }
        }
        for (c, i) in Y_ROWS {
            let rare = matches!(c, "c" | "d");
            for (v, small, odd) in [
                ("a", "ゃ", false),
                ("i", "ぃ", true),
                ("u", "ゅ", false),
                ("e", "ぇ", true),
                ("o", "ょ", false),
            ] {
                entries.push((
                    leak(format!("{c}y{v}")),
                    leak(format!("{i}{small}")),
                    rare || odd,
                ));
            }
        }
        for (v, small) in [("a", "ゃ"), ("u", "ゅ"), ("o", "ょ")] {
            entries.push((leak(format!("jy{v}")), leak(format!("じ{small}")), true));
            entries.push((leak(format!("fy{v}")), leak(format!("ふ{small}")), true));
            entries.push((leak(format!("vy{v}")), leak(format!("ゔ{small}")), true));
        }
        for (v, small) in [("i", "ぃ"), ("e", "ぇ")] {
            entries.push((leak(format!("jy{v}")), leak(format!("じ{small}")), true));
            entries.push((leak(format!("vy{v}")), leak(format!("ゔ{small}")), true));
        }
        entries.extend(EXTRA);
        for (c, kana) in SMALL_ROWS {
            for (v, small) in [
                ("a", "ぁ"),
                ("i", "ぃ"),
                ("u", "ぅ"),
                ("e", "ぇ"),
                ("o", "ぉ"),
            ] {
                entries.push((
                    leak(format!("{c}{v}")),
                    leak(format!("{kana}{small}")),
                    true,
                ));
            }
        }

        let mut map = HashMap::new();
        let mut prefixes = std::collections::HashSet::new();
        for &(romaji, kana, rare) in &entries {
            map.entry(romaji).or_insert((kana, rare));
            for end in 1..romaji.len() {
                prefixes.insert(&romaji[..end]);
            }
        }
        // Preferred spellings for writing kana back as romaji, longest kana first.
        let mut reverse: Vec<(&'static str, &'static str)> = Vec::new();
        let preferred = [
            "shi", "chi", "tsu", "fu", "ji", "ja", "ju", "jo", "sha", "shu", "sho", "cha", "chu",
            "cho", "wo", "nn", "thi", "dhi", "wi", "we", "fa", "fi", "fe", "fo", "va", "vi", "vu",
            "ve", "vo", "che", "she", "je", "-",
        ];
        for romaji in preferred {
            if let Some(&(kana, _)) = map.get(romaji) {
                reverse.push((kana, romaji));
            }
        }
        for &(romaji, kana, rare) in &entries {
            if !rare && !reverse.iter().any(|(k, _)| *k == kana) {
                reverse.push((kana, romaji));
            }
        }
        for &(romaji, kana, _) in &entries {
            if !reverse.iter().any(|(k, _)| *k == kana) {
                reverse.push((kana, romaji));
            }
        }
        reverse.sort_by_key(|(kana, _)| std::cmp::Reverse(kana.chars().count()));
        let mut spelling = HashMap::new();
        for &(kana, romaji) in &reverse {
            spelling.entry(kana).or_insert(romaji);
        }
        let longest = reverse.first().map_or(1, |(k, _)| k.chars().count());
        Table {
            map,
            prefixes,
            spelling,
            longest,
        }
    })
}

fn is_consonant(c: char) -> bool {
    c.is_ascii_lowercase() && !matches!(c, 'a' | 'i' | 'u' | 'e' | 'o')
}

/// Reads Latin text as romaji. Case is ignored.
pub fn reading(latin: &str) -> Reading {
    let t = table();
    let lower = latin.to_ascii_lowercase();
    let s = lower.as_str();
    let bytes = s.as_bytes();
    let mut out = Reading::default();
    let mut i = 0;
    while i < s.len() {
        if !s.is_char_boundary(i) || !bytes[i].is_ascii() {
            let c = s[i..].chars().next().unwrap_or(' ');
            out.invalid += 1;
            out.kana.push(c);
            i += c.len_utf8();
            continue;
        }
        let matched = (1..=4.min(s.len() - i))
            .rev()
            .filter(|&n| s.is_char_boundary(i + n))
            .find_map(|n| t.map.get(&s[i..i + n]).map(|&(kana, rare)| (n, kana, rare)));
        if let Some((n, kana, rare)) = matched {
            out.kana.push_str(kana);
            out.rare += rare as usize;
            i += n;
            continue;
        }
        let c = bytes[i] as char;
        let next = bytes.get(i + 1).map(|&b| b as char);
        if t.prefixes.contains(&s[i..]) {
            out.pending = s[i..].to_string();
            break;
        }
        match next {
            Some(n) if n == c && is_consonant(c) && c != 'n' => {
                out.kana.push('っ');
                i += 1;
            }
            Some('c') if c == 't' && bytes.get(i + 2) == Some(&b'h') => {
                out.kana.push('っ');
                i += 1;
            }
            // `tc` may still become っch (matchi).
            Some('c') if c == 't' && i + 2 == s.len() => {
                out.pending = s[i..].to_string();
                break;
            }
            Some(n) if c == 'n' && is_consonant(n) && n != 'y' => {
                out.kana.push('ん');
                i += 1;
            }
            _ => {
                out.invalid += 1;
                out.kana.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Writes hiragana as the romaji most typists would use.
pub fn romaji(kana: &str) -> String {
    let t = table();
    let chars: Vec<char> = kana.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let mut double = false;
    let mut piece = String::new();
    while i < chars.len() {
        if chars[i] == 'っ' {
            double = true;
            i += 1;
            continue;
        }
        // The longest kana first (きゃ before き).
        let found = (1..=t.longest.min(chars.len() - i)).rev().find_map(|n| {
            piece.clear();
            piece.extend(&chars[i..i + n]);
            t.spelling.get(piece.as_str()).map(|&r| (n, r))
        });
        let Some((n, r)) = found else {
            out.push(chars[i]);
            i += 1;
            continue;
        };
        if double {
            match r.chars().next() {
                Some(c) if is_consonant(c) && c != 'n' => {
                    out.push(if r.starts_with("ch") { 't' } else { c })
                }
                _ => out.push_str("ltu"),
            }
            double = false;
        }
        out.push_str(r);
        i += n;
    }
    if double {
        out.push_str("ltu");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kana(s: &str) -> Option<String> {
        reading(s).complete()
    }

    #[test]
    fn small_vowels_follow_their_row() {
        for (keys, kana) in [
            ("kwo-ta-", "くぉーたー"),
            ("gwamu", "ぐぁむ"),
            ("hwyu", "ふゅ"),
            ("dzu", "づ"),
            ("dwa", "どぁ"),
            ("vye", "ゔぇ"),
        ] {
            let r = reading(keys);
            assert_eq!(
                (r.complete().as_deref(), r.invalid),
                (Some(kana), 0),
                "{keys}"
            );
        }
        // Converting back to romaji still uses the usual spellings.
        assert_eq!(romaji("づとふぁ"), "dutofa");
    }

    #[test]
    fn reads_common_romaji() {
        for (latin, expected) in [
            ("arigatou", "ありがとう"),
            ("konnnichiha", "こんにちは"),
            ("konnichiha", "こんいちは"),
            ("sushi", "すし"),
            ("kyou", "きょう"),
            ("gakkou", "がっこう"),
            ("matcha", "まっちゃ"),
            ("shinbun", "しんぶん"),
            ("ra-men", "らーめん"),
            ("tsukue", "つくえ"),
            ("fujisan", "ふじさん"),
            ("kanji", "かんじ"),
            ("ninja", "にんじゃ"),
            ("hon'ya", "ほんや"),
        ] {
            assert_eq!(kana(latin).as_deref(), Some(expected), "{latin}");
            assert!(reading(latin).is_clean(), "{latin}");
        }
    }

    #[test]
    fn flags_english_spellings() {
        assert!(reading("hello").rare > 0);
        assert!(reading("aゐ").invalid > 0);
        assert!(reading("the").rare > 0);
        assert!(kana("bring").is_none());
        assert!(kana("street").is_none());
        assert_eq!(reading("ky").pending, "ky");
    }

    #[test]
    fn round_trips() {
        for word in [
            "ありがとう",
            "がっこう",
            "こんにちは",
            "まっちゃ",
            "しゅっぱつ",
            "らーめん",
        ] {
            assert_eq!(kana(&romaji(word)).as_deref(), Some(word), "{word}");
        }
        assert_eq!(romaji("こんにちは"), "konnnichiha");
    }
}
