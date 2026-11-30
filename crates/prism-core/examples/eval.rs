//! Simulates typing sample text in the right and wrong mode and counts errors.

use prism_core::{
    Action, ActionKind, KoreanLayout, Lang, LatinLayout, Layouts, Learned, Session, Settings,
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

fn simulate(
    words: &[(&str, &str)],
    lang: Lang,
    settings: &Settings,
) -> (usize, usize, Vec<String>) {
    let learned = Learned::default();
    let mut errors = Vec::new();
    for (keys, expected) in words {
        let mut session = Session::new();
        let mut mode = lang;
        let mut out = String::new();
        let mut screen_keys = String::new();
        for ch in keys.chars().chain(std::iter::once(' ')) {
            let action: Action = session.key(ch, mode, settings, &learned);
            match action.kind {
                ActionKind::None => {}
                ActionKind::Commit => {
                    out = action.text.clone();
                    screen_keys.clear();
                    mode = action.lang;
                    session.applied();
                }
                ActionKind::Replay => {
                    out.clear();
                    screen_keys = action.text.clone();
                    mode = action.lang;
                    session.applied();
                }
            }
            if ch != ' ' {
                if mode == Lang::Hangul {
                    screen_keys.push(ch);
                } else {
                    out.push(settings.layouts.latin.output(ch));
                }
            }
        }
        if !screen_keys.is_empty() {
            out.push_str(&settings.layouts.korean.compose(&screen_keys).text);
        }
        if out != *expected {
            errors.push(format!("{keys} -> {out} (want {expected})"));
        }
    }
    (words.len(), errors.len(), errors)
}

fn main() {
    let clean = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    let en: Vec<String> = ENGLISH.split_whitespace().map(clean).collect();
    let ko: Vec<String> = KOREAN.split_whitespace().map(clean).collect();
    for (latin, korean) in [
        (LatinLayout::Qwerty, KoreanLayout::Dubeolsik),
        (LatinLayout::Dvorak, KoreanLayout::Dubeolsik),
        (LatinLayout::ColemakDh, KoreanLayout::Sebeolsik390),
        (LatinLayout::Colemak, KoreanLayout::SebeolsikFinal),
    ] {
        let layouts = Layouts { latin, korean };
        let en_keys: Vec<String> = en.iter().map(|w| latin.keys_for(w)).collect();
        let ko_keys: Vec<String> = ko.iter().map(|w| korean.decompose(w)).collect();
        let en_pairs: Vec<(&str, &str)> = en_keys
            .iter()
            .zip(&en)
            .map(|(k, w)| (k.as_str(), w.as_str()))
            .collect();
        let ko_pairs: Vec<(&str, &str)> = ko_keys
            .iter()
            .zip(&ko)
            .map(|(k, w)| (k.as_str(), w.as_str()))
            .collect();
        for midword in [false, true] {
            let settings = Settings {
                midword,
                layouts,
                ..Settings::default()
            };
            println!(
                "== {} + {} (midword: {midword})",
                latin.label(),
                korean.label()
            );
            for (name, pairs, lang) in [
                ("English in Latin mode", &en_pairs, Lang::Latin),
                ("English in Hangul mode", &en_pairs, Lang::Hangul),
                ("Korean in Hangul mode", &ko_pairs, Lang::Hangul),
                ("Korean in Latin mode", &ko_pairs, Lang::Latin),
            ] {
                let (total, wrong, errors) = simulate(pairs, lang, &settings);
                println!("  {name}: {}/{} correct", total - wrong, total);
                for e in errors {
                    println!("      {e}");
                }
            }
        }
    }
}
