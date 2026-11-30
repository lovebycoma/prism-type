//! Simulates typing sample text in the right and wrong mode and counts errors.
//!
//! Usage: eval [--quiet]   (--quiet hides the individual errors)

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

fn simulate(words: &[(String, String)], lang: Lang, settings: &Settings) -> Vec<String> {
    let learned = Learned::default();
    let layouts = settings.layouts;
    let mut errors = Vec::new();
    for (keys, expected) in words {
        let mut session = Session::new();
        let mut mode = lang;
        let mut out = String::new();
        let mut typed = String::new();
        for ch in keys.chars().chain(std::iter::once(' ')) {
            let action = session.key(ch, mode, settings, &learned);
            match action.kind {
                ActionKind::None => {}
                ActionKind::Commit => {
                    out = action.text.clone();
                    typed.clear();
                    mode = action.lang;
                    session.applied();
                }
                ActionKind::Replay => {
                    out.clear();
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
        }
    }
    errors
}

fn main() {
    let quiet = std::env::args().any(|a| a == "--quiet");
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
                    let errors = simulate(words, mode, &settings);
                    // Words typed in their own mode must never change.
                    if word_lang == mode {
                        failures += errors.len();
                    }
                    println!(
                        "  {name}: {}/{} correct",
                        words.len() - errors.len(),
                        words.len()
                    );
                    if !quiet {
                        for e in errors {
                            println!("      {e}");
                        }
                    }
                }
            }
        }
    }
    println!("\nWords wrongly converted in their own mode: {failures}");
}
