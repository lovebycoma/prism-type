//! Which reading the text before the cursor points to, for keys that are an
//! English word and a Korean or Japanese word too (sns and 눈, ai and あい). The tables come from scripts/gen-context.py: per pair, how often
//! each is used and the words seen before one more than before the other.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::detect::Lang;

static KO: &str = include_str!("../../../data/dict/context-ko.txt");
static JA: &str = include_str!("../../../data/dict/context-ja.txt");

/// Features of the text that count, the last ones before the cursor.
const CONTEXT: usize = 40;
/// How much of the text is read for them.
const CHARS: usize = 1500;

struct Entry {
    native: &'static str,
    prior: i32,
    /// Sorted by feature.
    weights: Vec<(&'static str, i32)>,
}

pub struct Table {
    entries: HashMap<&'static str, Entry>,
}

static TABLES: [OnceLock<Table>; 2] = [const { OnceLock::new() }; 2];

/// The table for English against `lang`, loaded on first use.
pub fn table(lang: Lang) -> Option<&'static Table> {
    let (slot, data) = match lang {
        Lang::Hangul => (0, KO),
        Lang::Kana => (1, JA),
        Lang::Latin => return None,
    };
    Some(TABLES[slot].get_or_init(|| Table::parse(data)))
}

/// Uses `data` as the table for `lang`, when called before its first use,
/// so the eval can compare tables without a rebuild.
#[doc(hidden)]
pub fn set_table(lang: Lang, data: &'static str) {
    let slot = usize::from(lang == Lang::Kana);
    if lang != Lang::Latin {
        TABLES[slot].get_or_init(|| Table::parse(data));
    }
}

impl Table {
    fn parse(data: &'static str) -> Table {
        let entries = data
            .lines()
            .filter_map(|line| {
                let mut parts = line.split(' ');
                let english = parts.next()?;
                let native = parts.next()?;
                let prior = parts.next()?.parse().ok()?;
                let mut weights: Vec<(&str, i32)> = parts
                    .filter_map(|p| {
                        let (feature, weight) = p.rsplit_once(':')?;
                        Some((feature, weight.parse().ok()?))
                    })
                    .collect();
                weights.sort_unstable_by_key(|w| w.0);
                Some((
                    english,
                    Entry {
                        native,
                        prior,
                        weights,
                    },
                ))
            })
            .collect();
        Table { entries }
    }

    /// The log odds of `english` against `native` after text with these
    /// features, in quarters: positive for English. `None` for a pair the
    /// table doesn't know.
    pub fn score(&self, english: &str, native: &str, features: &[String]) -> Option<i32> {
        self.odds(english, native, features)
            .map(|(prior, evidence)| prior + evidence)
    }

    /// The two parts of `score`: how often each word is used, and what the
    /// text adds.
    pub fn odds(&self, english: &str, native: &str, features: &[String]) -> Option<(i32, i32)> {
        let entry = self.entries.get(english).filter(|e| e.native == native)?;
        let evidence: i32 = features
            .iter()
            .filter_map(|f| {
                let i = entry
                    .weights
                    .binary_search_by_key(&f.as_str(), |w| w.0)
                    .ok()?;
                Some(entry.weights[i].1)
            })
            .sum();
        Some((entry.prior, evidence))
    }

    /// English words of the table that start with `prefix`, with the other
    /// word of each.
    pub fn starting(&self, prefix: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.entries
            .iter()
            .filter(move |(english, _)| english.starts_with(prefix))
            .map(|(english, entry)| (*english, entry.native))
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Script {
    Latin,
    Hangul,
    Katakana,
    Kanji,
    Other,
}

fn script(c: char) -> Script {
    match c {
        'a'..='z' | 'A'..='Z' => Script::Latin,
        '가'..='힣' => Script::Hangul,
        'ァ'..='ヶ' | 'ー' => Script::Katakana,
        '一'..='龥' => Script::Kanji,
        _ => Script::Other,
    }
}

/// The words of `text` the tables know as features, each once: English in
/// small letters, the first two syllables of a Korean word (so endings
/// don't matter), katakana words, and kanji words or their pairs of
/// neighbors. Keep in step with `features` in scripts/gen-context.py.
pub fn features(text: &str) -> Vec<String> {
    let start = text
        .char_indices()
        .rev()
        .nth(CHARS - 1)
        .map_or(0, |(i, _)| i);
    let mut out: Vec<String> = Vec::new();
    let mut run: Vec<char> = Vec::new();
    let mut kind = Script::Other;
    let mut flush = |run: &mut Vec<char>, kind: Script| {
        match kind {
            Script::Latin if run.len() >= 2 => {
                out.push(run.iter().map(char::to_ascii_lowercase).collect());
            }
            Script::Hangul if run.len() >= 2 => out.push(run[..2].iter().collect()),
            Script::Katakana if run.len() >= 2 => out.push(run.iter().collect()),
            Script::Kanji if run.len() <= 2 && !run.is_empty() => out.push(run.iter().collect()),
            Script::Kanji => out.extend(run.windows(2).map(|w| w.iter().collect::<String>())),
            _ => {}
        }
        run.clear();
    };
    for c in text[start..].chars() {
        let s = script(c);
        if s != kind {
            flush(&mut run, kind);
            kind = s;
        }
        if s != Script::Other {
            run.push(c);
        }
    }
    flush(&mut run, kind);
    let from = out.len().saturating_sub(CONTEXT);
    let mut last = out.split_off(from);
    last.sort_unstable();
    last.dedup();
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_of_mixed_text() {
        assert_eq!(
            features("터미널에서 Git 명령어를 실행, サーバーの実行環境を"),
            [
                "git",
                "サーバー",
                "実行",
                "環境",
                "行環",
                "명령",
                "실행",
                "터미"
            ]
        );
    }

    #[test]
    fn the_text_moves_the_score() {
        let ko = table(Lang::Hangul).unwrap();
        let snow = ko
            .score("sns", "눈", &features("겨울 아침에 내린"))
            .unwrap();
        let social = ko
            .score("sns", "눈", &features("블로그와 인스타그램 같은"))
            .unwrap();
        assert!(snow < 0 && social > 0, "{snow} {social}");
        assert_eq!(ko.score("sns", "는", &[]), None);
        assert_eq!(ko.score("hello", "ㅗ디ㅣㅐ", &[]), None);
        let ja = table(Lang::Kana).unwrap();
        let film = ja
            .score("ai", "あい", &features("映画の舞台で主演の"))
            .unwrap();
        let tech = ja
            .score("ai", "あい", &features("人工知能の技術を活用した"))
            .unwrap();
        assert!(film < 0 && tech > 0, "{film} {tech}");
    }
}
