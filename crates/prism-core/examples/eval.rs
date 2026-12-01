//! Simulates typing sample text in the right and wrong mode and counts errors.
//!
//! Usage: eval [--quiet] [--late]
//! --quiet hides the individual errors; --late lists wrong-mode words that
//! only switched at Space.
//!
//! eval --dict N [--quiet] types the N most frequent dictionary words in each
//! mode instead, as a stress test for mid-word switching.

use prism_core::{
    ActionKind, KoreanLayout, Lang, Langs, LatinLayout, Layouts, Learned, Session, Settings, romaji,
};

const ENGLISH: &str = "The quick brown fox jumps over the lazy dog. I pushed the commit to GitHub \
yesterday and the build failed because the config file was missing. Please review the pull request \
when you have time. We should refactor the parser and add more unit tests before the release. \
Kubernetes pods restart when the liveness probe fails. Rust makes systems programming safer. \
Let me know if you need anything else from me. The meeting is scheduled for Thursday afternoon. \
Install the package with pacman and restart fcitx to load the addon. Docker images are layered \
filesystems. My favorite editor is neovim with telescope and treesitter plugins enabled. \
Our startup raised funding from investors last quarter and hired three engineers.";

const KOREAN: &str = "안녕하세요 오늘 날씨가 정말 좋네요 내일 회의는 오후 세시에 시작합니다 \
이 문서를 검토해 주시면 감사하겠습니다 저는 어제 친구들과 함께 영화를 봤어요 \
프로그램을 설치한 다음에 다시 시작해 주세요 한국어와 영어를 자동으로 바꿔 줍니다 \
점심 먹고 커피 한잔 할까요 이번 주말에는 집에서 쉬고 싶어요 \
그 사람은 항상 열심히 일하는 것 같아요 문제가 생기면 바로 연락 주세요 \
우리 팀은 새로운 기능을 개발하고 있습니다 버그를 고치느라 밤을 새웠어요";

// Units a Japanese typist would type before pressing Space.
const JAPANESE: &str = "ありがとう こんにちは すみません おはよう ございます わたしは にほんごを \
べんきょう しています きょうは いい てんきですね あしたは あめが ふるそうです でんしゃに のって \
かいしゃへ いきました ともだちと えいがを みました ごはんを たべましょう これは なんですか \
しごとが おわったら れんらく ください しんぶんを よむ のが すきです がっこうの せんせい ちょっと \
まって ほんとうに たのしかった です かいぎは ごご さんじから はじまります このぷろぐらむを \
いんすとーる して ねこが すき でも いぬも かわいい まいにち こーひーを のみます らいしゅう \
とうきょうに いきます おなかが すいた しゅくだいを わすれました だいじょうぶ ですか よろしく \
おねがいします";

/// Renders keys typed in `lang` the way the input method would show them.
fn render(keys: &str, lang: Lang, layouts: &Layouts) -> String {
    match lang {
        Lang::Latin => layouts.latin.text(keys),
        Lang::Hangul => layouts.korean.compose(keys).text,
        Lang::Kana => {
            let r = romaji::reading(&layouts.latin.text(keys));
            r.complete().unwrap_or(r.kana + &r.pending)
        }
    }
}

struct Outcome {
    errors: Vec<String>,
    /// Correct conversions that waited for the word to end.
    late: Vec<String>,
    converted: usize,
}

fn simulate(words: &[(String, String)], lang: Lang, settings: &Settings) -> Outcome {
    let learned = Learned::default();
    let layouts = settings.layouts;
    let mut errors = Vec::new();
    let mut late = Vec::new();
    let mut converted = 0;
    for (keys, expected) in words {
        let mut first_action = None;
        let mut session = Session::new();
        let mut mode = lang;
        let mut out = String::new();
        let mut typed = String::new();
        for (i, ch) in keys.chars().chain(std::iter::once(' ')).enumerate() {
            let action = session.key(ch, mode, settings, &learned);
            if action.kind != ActionKind::None && first_action.is_none() {
                first_action = Some(i);
            }
            match action.kind {
                ActionKind::None => {}
                ActionKind::Commit => {
                    out = action.text.clone();
                    typed.clear();
                    mode = action.lang;
                    session.applied();
                }
                ActionKind::Replay => {
                    // A particle replay keeps the English stem on screen.
                    let mut shown = out.clone() + &render(&typed, mode, &layouts);
                    match action.delete {
                        Some(n) => (0..n).for_each(|_| {
                            shown.pop();
                        }),
                        None => shown.clear(),
                    }
                    out = shown;
                    typed = match action.lang {
                        Lang::Kana => layouts.latin.keys_for(&action.text),
                        _ => action.text.clone(),
                    };
                    mode = action.lang;
                    session.applied();
                }
            }
            if ch != ' ' && action.pass_key {
                typed.push(ch);
            }
        }
        out.push_str(&render(&typed, mode, &layouts));
        if out != *expected {
            errors.push(format!("{keys} -> {out} (want {expected})"));
        } else if let Some(i) = first_action {
            converted += 1;
            if i == keys.chars().count() {
                late.push(format!("{keys} -> {out}"));
            }
        }
    }
    Outcome {
        errors,
        late,
        converted,
    }
}

static EN_DICT: &str = include_str!("../../../data/dict/en.txt");
static KO_DICT: &str = include_str!("../../../data/dict/ko.txt");
static JA_DICT: &str = include_str!("../../../data/dict/ja.txt");

fn dict_words(data: &str, n: usize) -> Vec<String> {
    data.lines()
        .filter_map(|l| l.split(' ').next())
        .take(n)
        .map(str::to_string)
        .collect()
}

fn dict_stress(n: usize, quiet: bool) {
    let layouts = Layouts::default();
    let en_ko = Settings::default();
    let all = Settings {
        langs: Langs::of(&Lang::ALL),
        ..Settings::default()
    };
    let en: Vec<_> = dict_words(EN_DICT, n)
        .into_iter()
        .filter(|w| w.len() >= 2)
        .map(|w| (layouts.latin.keys_for(&w), w))
        .collect();
    let ko: Vec<_> = dict_words(KO_DICT, n)
        .into_iter()
        .filter(|w| w.chars().all(prism_core::hangul::is_syllable))
        .map(|w| (layouts.korean.decompose(&w), w))
        .collect();
    // Kana words whose romaji reads back as the same kana.
    let ja: Vec<_> = dict_words(JA_DICT, n)
        .into_iter()
        .filter(|w| w.chars().count() >= 2)
        .filter_map(|w| {
            let typed = romaji::romaji(&w);
            (romaji::reading(&typed).complete().as_deref() == Some(w.as_str()))
                .then(|| (layouts.latin.keys_for(&typed), w))
        })
        .collect();
    for (name, words, mode, own, settings) in [
        ("English in Latin mode", &en, Lang::Latin, true, &en_ko),
        ("Korean in Hangul mode", &ko, Lang::Hangul, true, &en_ko),
        ("English in Hangul mode", &en, Lang::Hangul, false, &en_ko),
        ("Korean in Latin mode", &ko, Lang::Latin, false, &en_ko),
        ("en+ko+ja: English in Latin mode", &en, Lang::Latin, true, &all),
        ("en+ko+ja: Korean in Hangul mode", &ko, Lang::Hangul, true, &all),
        ("en+ko+ja: Japanese in Kana mode", &ja, Lang::Kana, true, &all),
        ("en+ko+ja: English in Hangul mode", &en, Lang::Hangul, false, &all),
        ("en+ko+ja: Korean in Latin mode", &ko, Lang::Latin, false, &all),
        ("en+ko+ja: Japanese in Latin mode", &ja, Lang::Latin, false, &all),
        ("en+ko+ja: Japanese in Hangul mode", &ja, Lang::Hangul, false, &all),
        ("en+ko+ja: English in Kana mode", &en, Lang::Kana, false, &all),
        ("en+ko+ja: Korean in Kana mode", &ko, Lang::Kana, false, &all),
    ] {
        let o = simulate(words, mode, settings);
        let early = o.converted - o.late.len();
        if own {
            println!("{name}: {} changed of {}", o.errors.len(), words.len());
            if !quiet {
                for e in &o.errors {
                    println!("      {e}");
                }
            }
        } else {
            println!(
                "{name}: {} correct of {}, {early}/{} before Space",
                words.len() - o.errors.len(),
                words.len(),
                o.converted
            );
            if !quiet {
                for e in &o.errors {
                    println!("      {e}");
                }
            }
        }
    }
}

/// Types Korean words the lexicon has never seen in Hangul mode and counts
/// those that would switch to English mid-word.
fn held_out_korean(quiet: bool) {
    const KEEP: usize = 70_000;
    let lex = prism_core::lexicon::Lexicon::with_korean_limit(KEEP);
    let layouts = Layouts::default();
    let d = prism_core::Detector::new(&lex, layouts);
    let words: Vec<String> = KO_DICT
        .lines()
        .skip(KEEP)
        .filter_map(|l| l.split(' ').next())
        .filter(|w| w.chars().all(prism_core::hangul::is_syllable))
        .map(str::to_string)
        .collect();
    let mut switched = Vec::new();
    for w in &words {
        let keys = layouts.korean.decompose(w);
        let chars: Vec<char> = keys.chars().collect();
        if let Some(n) = (3..=chars.len()).find(|&n| {
            d.judge_prefix(&chars[..n].iter().collect::<String>(), Lang::Hangul)
                .is_some()
        }) {
            switched.push(format!("{w} at {}", chars[..n].iter().collect::<String>()));
        }
    }
    println!(
        "Unseen Korean in Hangul mode: {} of {} would switch mid-word",
        switched.len(),
        words.len()
    );
    if !quiet {
        for s in switched {
            println!("      {s}");
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--dict") {
        let n = args
            .get(i + 1)
            .and_then(|n| n.parse().ok())
            .unwrap_or(10_000);
        dict_stress(n, args.iter().any(|a| a == "--quiet"));
        held_out_korean(args.iter().any(|a| a == "--quiet"));
        return;
    }
    let quiet = std::env::args().any(|a| a == "--quiet");
    let show_late = std::env::args().any(|a| a == "--late");
    let (mut early_total, mut converted_total) = (0, 0);
    let clean = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    let en: Vec<String> = ENGLISH.split_whitespace().map(clean).collect();
    let ko: Vec<String> = KOREAN.split_whitespace().map(clean).collect();
    let ja: Vec<String> = JAPANESE.split_whitespace().map(str::to_string).collect();
    let mut failures = 0;
    for (latin, korean) in [
        (LatinLayout::Qwerty, KoreanLayout::Dubeolsik),
        (LatinLayout::Dvorak, KoreanLayout::Dubeolsik),
        (LatinLayout::ColemakDh, KoreanLayout::Sebeolsik390),
        (LatinLayout::Colemak, KoreanLayout::SebeolsikFinal),
    ] {
        let layouts = Layouts { latin, korean };
        let pairs = |words: &[String], keys: &dyn Fn(&str) -> String| -> Vec<(String, String)> {
            words.iter().map(|w| (keys(w), w.clone())).collect()
        };
        let en_pairs = pairs(&en, &|w| latin.keys_for(w));
        let ko_pairs = pairs(&ko, &|w| korean.decompose(w));
        let ja_pairs = pairs(&ja, &|w| latin.keys_for(&romaji::romaji(w)));
        for (langs, label) in [
            (Langs::of(&[Lang::Latin, Lang::Hangul]), "en+ko"),
            (Langs::of(&Lang::ALL), "en+ko+ja"),
            (Langs::of(&[Lang::Latin, Lang::Kana]), "en+ja"),
        ] {
            for midword in [false, true] {
                let settings = Settings {
                    midword,
                    layouts,
                    langs,
                    ..Settings::default()
                };
                println!(
                    "== {} + {}, {label} (midword: {midword})",
                    latin.label(),
                    korean.label()
                );
                for (name, words, word_lang, mode) in [
                    ("English in Latin mode", &en_pairs, Lang::Latin, Lang::Latin),
                    (
                        "English in Hangul mode",
                        &en_pairs,
                        Lang::Latin,
                        Lang::Hangul,
                    ),
                    ("English in Kana mode", &en_pairs, Lang::Latin, Lang::Kana),
                    (
                        "Korean in Hangul mode",
                        &ko_pairs,
                        Lang::Hangul,
                        Lang::Hangul,
                    ),
                    ("Korean in Latin mode", &ko_pairs, Lang::Hangul, Lang::Latin),
                    ("Korean in Kana mode", &ko_pairs, Lang::Hangul, Lang::Kana),
                    ("Japanese in Kana mode", &ja_pairs, Lang::Kana, Lang::Kana),
                    ("Japanese in Latin mode", &ja_pairs, Lang::Kana, Lang::Latin),
                    (
                        "Japanese in Hangul mode",
                        &ja_pairs,
                        Lang::Kana,
                        Lang::Hangul,
                    ),
                ] {
                    if !langs.has(word_lang) || !langs.has(mode) {
                        continue;
                    }
                    let Outcome {
                        errors,
                        late,
                        converted,
                    } = simulate(words, mode, &settings);
                    // Words typed in their own mode must never change.
                    if word_lang == mode {
                        failures += errors.len();
                    }
                    let early = if midword && word_lang != mode {
                        early_total += converted - late.len();
                        converted_total += converted;
                        format!(", {}/{converted} before Space", converted - late.len())
                    } else {
                        String::new()
                    };
                    println!(
                        "  {name}: {}/{} correct{early}",
                        words.len() - errors.len(),
                        words.len()
                    );
                    if !quiet {
                        for e in errors {
                            println!("      {e}");
                        }
                    }
                    if show_late && midword {
                        for l in late {
                            println!("      late: {l}");
                        }
                    }
                }
            }
        }
    }
    println!("\nConversions made before Space (midword on): {early_total}/{converted_total}");
    println!("Words wrongly converted in their own mode: {failures}");
}
