//! Simulates typing sample text in the right and wrong mode and counts errors.
//!
//! Usage: eval [--quiet] [--late]
//! --quiet hides the individual errors; --late lists wrong-mode words that
//! only switched at Space.
//!
//! eval --dict N [--quiet] types the N most frequent dictionary words in each
//! mode instead, as a stress test for mid-word switching.
//!
//! eval --sentence "내 github에서" [hangul] [ja] types one sentence straight
//! through from Latin (or Hangul) mode, with Japanese on too given `ja`, and
//! prints the result; EVAL_TRACE=1 shows each action.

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

// Sentences typed straight through by someone who doesn't watch the input
// mode, for context. Words mix languages the way people write.
const SENTENCES: &[&str] = &[
    "내 github에서 무엇을 해야 할까",
    "품질을 위해서 fastText로 가자",
    "블로그와 인스타그램 같은 sns 계정",
    "공식 sns에 사진을 올렸다",
    "겨울 아침에 내린 눈 때문에",
    "아침에 눈을 떴다",
    "아니다. Leipzig로 가자. 이게 맞다",
    "사실 저 또한 편하게 맘 먹자 해놓고도",
    "모서리 흠 조금씩 있으나 상태 깨끗 합니다",
    "관계자는 이렇게 밝혔다",
    "이 뫼비우스 띠의 돌고 도는 흐름은",
    "하체가 냉해 어혈이 정체된 경우로",
    "the flavor of the month",
    ";rand32 라고 입력하면 된다",
    "함수 (rand32) 를 호출",
    "그 API를 호출하면 에러가 나요",
    "이 PR 좀 봐 주세요",
    "오늘 회의에서 roadmap 얘기를 했어요",
    "새 노트북에 linux를 설치했다",
    "내 폰 문제가 좀 있어",
    "그 애가 먼저 연락했어",
    "이번 release는 다음 주에 나갑니다",
    "코드 리뷰 끝나면 merge 해 주세요",
    "docker 이미지를 다시 빌드했어요",
    "회의는 3시에 시작합니다",
    "내 말 좀 들어 봐",
    "그 사람 진짜 좋은 사람이야",
    "오늘 점심은 뭐 먹을까",
    "이거 slack에 올려 줄래",
    "나 지금 집에 가는 중이야",
    "I pushed the fix to the main branch",
    "so what do you think about it",
    "the build is green now",
    "can you review my pull request",
    "we need more tests for the parser",
    "this is so good",
    "let me know when you are free",
    "my github profile is public",
    "it is not a bug",
    "do you want to go home",
    "to be honest I have no idea",
    "is it ok to merge this",
    "so I did go to the end",
    "he is a good man",
    "이 bug 진짜 이상해",
    "그 test는 통과했어",
    "내 mac에서는 잘 돼",
    "새 branch를 만들었어",
    "이거 code review 해 줄래",
    "오늘 standup 몇 시야",
    "나도 그 영화 봤어",
    "이 정도면 충분해",
    "go to the store and buy milk",
    "she is in the kitchen",
    "what is the plan for today",
    "I so want this to work",
    "the file is too big",
    "we can fix it later",
    "밈이 뭐야",
    "그 짤을 봤어",
    "요즘 밈은 너무 빨라",
    "너 T야",
    "ㄹㅇㅋㅋ 진짜",
    "main에 합치자",
    "이거 game에서 봤어",
    "README는 꾸준히 반영하고 방금도 main에도",
    "대부분 Claude Code 나 Chat GPT 등을 쓸 거야",
    "so I think it is fine",
    "그 G-스팟 말고",
    "몰?루 진짜",
    "en-extra 파일에 넣었어",
    "nodejs 설치했어",
    "진짜 GOAT네",
    "내 github, gitlab 에서 무엇을 해야 할까?",
    "내 github gitlab docker 에서 돌려 봐",
    "QNA 게시판",
    "이건 Q&A 임",
    "QnA 는 여기",
    "R&D 팀",
    "AT&T 망",
    "TV 보다가 KTX 탔음",
    "오늘 PC방 가서 LoL 한판",
    "LG전자 랑 SK하이닉스",
    "CPU온도 확인",
    "KTX is fast",
    "Q. 안녕하세요? A. 네",
    "Q: 이거 됨? A: ㅇㅇ 됨",
    "P.S. 고마워",
    "방금 dev에 커밋하자",
    "git에 올리고 css를 고쳐",
    "src에 있는 csv로 저장",
    "QQQ는 ETF다",
    "PC였다",
    "KTX니까 빠름",
    "cmd를 열어",
    "cmd는 되는데 dns를 바꿔",
    "층을 올라가",
    "행을 추가",
    "이건 K-팝 노래야",
    "그 T-스팟 말고",
    "그 e-mail 주소",
    "en extra 파일",
    "새 branch 만들었어",
    "주소는 www.google.com 이야",
    "naver.com 들어가 봐",
    "했다.그래서 끝",
    "덤 줄게",
    "내가 오늘 치킨을 먹었는데",
    "ㄴㄴ26임. ㅇㅇ",
    "S26U 샀어",
    "아녀ㅕㅕㅕ 진짜",
    "리로이ㅣㅣㅣ 젠킨스",
    "ㅡㅡ 짜증",
    "fr the win",
    "GUI에는 보여주지 말고",
    "100마리 있어",
    "3시에 보자",
    "#태그 달아",
    "@민수 봐",
    "#github 봐",
    "-안녕 해",
    "나도 ㅁㄹ 진짜",
    "이 렌즈 AF 속도가 빨라",
    "ㄲㄲ 웃기네",
    "ㄷㄷㄷ 무섭다",
    "ㅇㅋㅇㅋ 알겠어",
    "ㄱㄱㄱ 가자",
];

// Text already before the cursor, then what is typed after it: the last word
// reads as both languages and only the text before can tell which.
const AFTER_TEXT: &[(&str, &str)] = &[
    ("회의 끝나고 ", "내"),
    ("오늘은 ", "그"),
    ("나는 ", "새"),
    ("I think ", "so"),
    ("you are ", "to"),
    ("it is ", "so"),
    ("설정을 바꾸려면\n", "CLI 모드"),
    ("Please open the ", "CLI so"),
];

/// Keys someone types for `sentence` without looking at the input mode.
fn sentence_keys(sentence: &str, layouts: &Layouts) -> String {
    let mut keys = String::new();
    for ch in sentence.chars() {
        if ch == ' ' {
            keys.push(' ');
        } else if prism_core::hangul::is_hangul(ch) {
            keys.push_str(&layouts.korean.decompose(&ch.to_string()));
        } else {
            keys.push_str(&layouts.latin.keys_for(&ch.to_string()));
        }
    }
    keys
}

/// Types `keys` from `mode` through one session and returns what the screen
/// shows. Hangul's last syllable and a romaji engine's text sit in a preedit,
/// which an action drops before deleting.
fn type_sentence(keys: &str, mode: Lang, settings: &Settings) -> String {
    type_after(String::new(), keys, "", mode, settings)
}

/// Like `type_sentence`, after `screen` is already in the field. The addon
/// shows the session the text before the cursor when a word starts.
fn type_after(
    mut screen: String,
    keys: &str,
    after: &str,
    mut mode: Lang,
    settings: &Settings,
) -> String {
    let learned = Learned::default();
    let layouts = settings.layouts;
    let mut session = Session::new();
    let mut typed = String::new();
    let committed = |typed: &str, mode: Lang| -> (String, String) {
        let text = render(typed, mode, &layouts);
        match mode {
            Lang::Latin => (text, String::new()),
            Lang::Hangul if !typed.is_empty() => {
                let mut on: Vec<char> = text.chars().collect();
                // Only Hangul sits in the preedit; punctuation commits it.
                let pre = on
                    .pop_if(|c| !c.is_ascii())
                    .map(String::from)
                    .unwrap_or_default();
                (on.into_iter().collect(), pre)
            }
            _ => (String::new(), text),
        }
    };
    for ch in keys.chars().chain(std::iter::once(' ')) {
        if session.keys().is_empty() {
            session.seed_context(&screen, after);
        }
        let action = session.key(ch, mode, settings, &learned);
        if std::env::var_os("EVAL_TRACE").is_some() && action.kind != ActionKind::None {
            eprintln!(
                "{ch:?} {mode:?} screen={screen:?} typed={typed:?} -> {:?} {:?} {:?} del={:?} expect={:?}",
                action.kind, action.lang, action.text, action.delete, action.expect
            );
        }
        if action.kind != ActionKind::None {
            let (on, _) = committed(&typed, mode);
            screen.push_str(&on);
            // Like the addon: no count means the word the session has on screen.
            let n = action.delete.unwrap_or(session.on_screen());
            for _ in 0..n {
                screen.pop();
            }
            typed.clear();
            match action.kind {
                ActionKind::Commit => screen.push_str(&action.text),
                _ => {
                    typed = match action.lang {
                        Lang::Kana => layouts.latin.keys_for(&action.text),
                        _ => action.text.clone(),
                    }
                }
            }
            mode = action.lang;
            session.applied();
            // Replayed keys go through the engine, which commits finished syllables.
            if action.kind == ActionKind::Replay && mode == Lang::Hangul {
                let on = committed(&typed, mode).0;
                if !on.is_empty() {
                    session.committed(&on);
                }
            }
        }
        if action.kind == ActionKind::None || action.pass_key {
            if ch == ' ' {
                let (on, pre) = committed(&typed, mode);
                if mode == Lang::Hangul {
                    session.committed(&pre);
                }
                screen.push_str(&on);
                screen.push_str(&pre);
                screen.push(' ');
                typed.clear();
            } else {
                let before = committed(&typed, mode).0;
                typed.push(ch);
                // fcitx5-hangul commits each finished syllable.
                let after = committed(&typed, mode).0;
                if mode == Lang::Hangul && after.len() > before.len() {
                    session.committed(&after[before.len()..]);
                }
            }
        }
    }
    let (on, pre) = committed(&typed, mode);
    screen + &on + &pre
}

/// Sentence-level accuracy, which is where context matters.
fn sentences(quiet: bool) -> usize {
    let layouts = Layouts::default();
    let settings = Settings {
        layouts,
        langs: Langs::of(&[Lang::Latin, Lang::Hangul]),
        ..Settings::default()
    };
    let mut right = 0;
    let mut total = 0;
    // Also with Japanese on, where romaji competes (main에 is not まいん).
    let all = Settings {
        langs: Langs::of(&Lang::ALL),
        ..settings.clone()
    };
    for start in [Lang::Latin, Lang::Hangul] {
        for sentence in SENTENCES {
            total += 1;
            let got = type_sentence(&sentence_keys(sentence, &layouts), start, &all);
            if got.trim_end() == *sentence {
                right += 1;
            } else if !quiet {
                println!("      {start:?}, en+ko+ja: {got} (want {sentence})");
            }
        }
    }
    for start in [Lang::Latin, Lang::Hangul] {
        for sentence in SENTENCES {
            total += 1;
            let got = type_sentence(&sentence_keys(sentence, &layouts), start, &settings);
            if got.trim_end() == *sentence {
                right += 1;
            } else if !quiet {
                println!("      {start:?}: {got} (want {sentence})");
            }
        }
    }
    for start in [Lang::Latin, Lang::Hangul] {
        for (before, typed) in AFTER_TEXT {
            total += 1;
            let want = format!("{before}{typed}");
            let keys = sentence_keys(typed, &layouts);
            let got = type_after(before.to_string(), &keys, "", start, &settings);
            if got.trim_end() == want {
                right += 1;
            } else if !quiet {
                println!("      {start:?}: {got} (want {want})");
            }
        }
    }
    // Typed into a word already there: its letters decide the language.
    // Typed between words: a word that reads well in two languages follows
    // the text after it.
    for (before, typed, after) in [
        ("단", "어", "만"),
        ("회의", "가", ""),
        (
            "내 개인 Desktop 에서 Rust ",
            "및",
            "Unreal Engine 서버를 열고 있는데",
        ),
    ] {
        for start in [Lang::Latin, Lang::Hangul] {
            total += 1;
            let keys = sentence_keys(typed, &layouts);
            let got = type_after(before.to_string(), &keys, after, start, &settings);
            let want = format!("{before}{typed}");
            if got.trim_end() == want {
                right += 1;
            } else if !quiet {
                println!("      {start:?}: {got} (want {want}, typed inside a word)");
            }
        }
    }
    println!("Sentences typed without watching the mode: {right}/{total}");
    right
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
        (
            "en+ko+ja: English in Latin mode",
            &en,
            Lang::Latin,
            true,
            &all,
        ),
        (
            "en+ko+ja: Korean in Hangul mode",
            &ko,
            Lang::Hangul,
            true,
            &all,
        ),
        (
            "en+ko+ja: Japanese in Kana mode",
            &ja,
            Lang::Kana,
            true,
            &all,
        ),
        (
            "en+ko+ja: English in Hangul mode",
            &en,
            Lang::Hangul,
            false,
            &all,
        ),
        (
            "en+ko+ja: Korean in Latin mode",
            &ko,
            Lang::Latin,
            false,
            &all,
        ),
        (
            "en+ko+ja: Japanese in Latin mode",
            &ja,
            Lang::Latin,
            false,
            &all,
        ),
        (
            "en+ko+ja: Japanese in Hangul mode",
            &ja,
            Lang::Hangul,
            false,
            &all,
        ),
        (
            "en+ko+ja: English in Kana mode",
            &en,
            Lang::Kana,
            false,
            &all,
        ),
        (
            "en+ko+ja: Korean in Kana mode",
            &ko,
            Lang::Kana,
            false,
            &all,
        ),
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

/// One typo in `keys`, chosen by `i`: two keys swapped, a neighbor in the
/// row, one key missing, or one typed twice.
fn typo(keys: &str, i: usize) -> Option<String> {
    const ROWS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
    let b = keys.as_bytes();
    if b.len() < 4 || !b.iter().all(u8::is_ascii_lowercase) {
        return None;
    }
    let at = (i * 7 + 1) % (b.len() - 1);
    let mut out = b.to_vec();
    match i % 4 {
        0 if b[at] != b[at + 1] => out.swap(at, at + 1),
        1 => {
            let row = ROWS.iter().find(|r| r.contains(b[at] as char))?;
            let col = row.find(b[at] as char)?;
            let near = if col + 1 < row.len() {
                col + 1
            } else {
                col - 1
            };
            out[at] = row.as_bytes()[near];
        }
        2 => {
            out.remove(at);
        }
        3 => out.insert(at, b[at]),
        _ => return None,
    }
    String::from_utf8(out).ok()
}

/// Types the most common words with one typo each, in the wrong mode and
/// in their own: a typo should show in the language it was meant in.
fn typos(n: usize, quiet: bool) {
    let layouts = Layouts::default();
    let settings = Settings {
        langs: Langs::of(&Lang::ALL),
        ..Settings::default()
    };
    let detector = prism_core::Detector::default();
    let en: Vec<String> = dict_words(EN_DICT, n)
        .into_iter()
        .filter(|w| w.len() >= 4)
        .map(|w| layouts.latin.keys_for(&w))
        .collect();
    let ko: Vec<String> = dict_words(KO_DICT, n)
        .into_iter()
        .filter(|w| w.chars().all(prism_core::hangul::is_syllable))
        .map(|w| layouts.korean.decompose(&w))
        .collect();
    let latin = |text: &str| text.trim().is_ascii();
    let hangul = |text: &str| !text.chars().any(|c| c.is_ascii_alphabetic());
    for (name, words, mode, meant) in [
        (
            "English typo in Hangul mode",
            &en,
            Lang::Hangul,
            Lang::Latin,
        ),
        ("Korean typo in Latin mode", &ko, Lang::Latin, Lang::Hangul),
        ("English typo in Latin mode", &en, Lang::Latin, Lang::Latin),
        (
            "Korean typo in Hangul mode",
            &ko,
            Lang::Hangul,
            Lang::Hangul,
        ),
    ] {
        let (mut total, mut right) = (0, 0);
        for (i, keys) in words.iter().enumerate() {
            let Some(typed) = typo(keys, i) else { continue };
            // A typo that is a word itself says nothing.
            if detector.is_word(&typed, Lang::Latin) || detector.is_word(&typed, Lang::Hangul) {
                continue;
            }
            total += 1;
            let shown = type_sentence(&format!("{typed} "), mode, &settings);
            let ok = match meant {
                Lang::Latin => latin(&shown),
                _ => hangul(&shown),
            };
            right += usize::from(ok);
            if !ok && !quiet {
                println!("      {typed} -> {shown}");
            }
        }
        println!(
            "{name}: {right} of {total} shown in the language meant ({:.1}%)",
            100.0 * right as f64 / total.max(1) as f64
        );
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

/// Words the lists lack but grammar makes: every short listed word with a
/// particle that fits it, typed in its own mode. None may change.
fn generated_own_mode(quiet: bool) {
    let layouts = Layouts::default();
    let lex = prism_core::lexicon::Lexicon::global();
    let d = prism_core::Detector::new(lex, layouts).with_langs(Langs::of(&Lang::ALL));
    let report = |name: &str, total: usize, changed: Vec<String>| {
        println!(
            "Generated {name} with particles, typed in its own mode: {} of {total} changed",
            changed.len()
        );
        if !quiet {
            for c in changed.iter().take(40) {
                println!("      {c}");
            }
        }
    };

    let listed: std::collections::HashSet<&str> = KO_DICT
        .lines()
        .filter_map(|l| l.split(' ').next())
        .collect();
    let (mut total, mut changed) = (0, Vec::new());
    for stem in KO_DICT
        .lines()
        .filter_map(|l| l.split(' ').next())
        .take(60_000)
    {
        let Some(last) = stem.chars().next_back() else {
            continue;
        };
        if stem.chars().count() > 2 || !stem.chars().all(prism_core::hangul::is_syllable) {
            continue;
        }
        let code = (last as u32 - 0xAC00) % 28;
        let (closed, l) = (code != 0, code == 8);
        let forms = [
            if closed { "은" } else { "는" },
            if closed { "이" } else { "가" },
            if closed { "을" } else { "를" },
            if closed && !l { "으로" } else { "로" },
            "에",
            "도",
        ];
        for p in forms {
            let word = format!("{stem}{p}");
            if listed.contains(word.as_str()) {
                continue;
            }
            total += 1;
            let keys = layouts.korean.decompose(&word);
            if let Some(j) = d.judge_word(&keys, Lang::Hangul)
                && j.text != word
            {
                changed.push(format!("{word} -> {}", j.text));
            }
        }
    }
    report("Korean", total, changed);

    let listed: std::collections::HashSet<&str> = JA_DICT
        .lines()
        .filter_map(|l| l.split(' ').next())
        .collect();
    let particles = [
        "ha", "ga", "wo", "ni", "de", "to", "mo", "no", "kara", "made", "desu", "da",
    ];
    let (mut total, mut changed) = (0, Vec::new());
    for word in JA_DICT
        .lines()
        .filter_map(|l| l.split(' ').next())
        .take(30_000)
    {
        let spelled = prism_core::romaji::romaji(word);
        // Spellings nobody types (ltu for っ) and marks alone are no test.
        if word.chars().count() < 2
            || word.ends_with('っ')
            || word.chars().all(|c| c == 'ー')
            || spelled.contains(['l', 'x'])
            || !spelled.is_ascii()
            || prism_core::romaji::reading(&spelled).complete().as_deref() != Some(word)
        {
            continue;
        }
        for p in particles {
            let keys = format!("{spelled}{p}");
            let kana = prism_core::romaji::reading(&keys).complete();
            if kana.as_deref().is_some_and(|k| listed.contains(k)) {
                continue;
            }
            total += 1;
            if let Some(j) = d.judge_word(&keys, Lang::Kana) {
                changed.push(format!("{word}+{p} -> {}", j.text));
            }
        }
    }
    report("Japanese", total, changed);
}

/// Replays a typing history (`pairs.tsv`: previous word, word, count) as a
/// benchmark on real text: every word is typed after its previous word,
/// once in each mode, and should come out as it was written. Counts are
/// weighted by use. `--history FILE [ja] [--quiet]`
fn history(path: &str, langs: Langs, quiet: bool) {
    let layouts = Layouts::default();
    let settings = Settings {
        layouts,
        langs,
        ..Settings::default()
    };
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    });
    let kind = |w: &str| {
        let hangul = w.chars().any(prism_core::hangul::is_syllable);
        let latin = w.chars().any(|c| c.is_ascii_alphabetic());
        match (hangul, latin) {
            _ if !w
                .chars()
                .all(|c| c.is_ascii() || prism_core::hangul::is_hangul(c)) =>
            {
                "other"
            }
            (true, true) => "mixed",
            (true, false) => "Korean",
            (false, true) => "English",
            _ => "other",
        }
    };
    // (words, right, misses) by the word's language and the mode it was typed in.
    type Row = (u64, u64, Vec<(u64, String)>);
    let mut rows: std::collections::BTreeMap<(&str, &str), Row> = Default::default();
    for line in text.lines() {
        let mut cols = line.split('\t');
        let (Some(prev), Some(word), Some(count)) = (cols.next(), cols.next(), cols.next()) else {
            continue;
        };
        let Ok(count) = count.parse::<u64>() else {
            continue;
        };
        let k = kind(word);
        if k == "other" || kind(prev) == "other" && !prev.is_empty() {
            continue;
        }
        let before = if prev.is_empty() {
            String::new()
        } else {
            format!("{prev} ")
        };
        let want = format!("{before}{word} ");
        for (mode, name) in [(Lang::Latin, "Latin mode"), (Lang::Hangul, "Hangul mode")] {
            let got = type_after(
                before.clone(),
                &sentence_keys(word, &layouts),
                "",
                mode,
                &settings,
            );
            let row = rows.entry((k, name)).or_default();
            row.0 += count;
            if got == want {
                row.1 += count;
            } else {
                row.2.push((
                    count,
                    format!("{prev} | {word} -> {}", &got[before.len()..]),
                ));
            }
        }
    }
    for ((k, mode), (total, right, mut wrong)) in rows {
        println!(
            "{k} words typed in {mode}: {right} of {total} right ({:.2}%), {} kinds wrong",
            100.0 * right as f64 / total.max(1) as f64,
            wrong.len()
        );
        if !quiet {
            wrong.sort_by_key(|w| std::cmp::Reverse(w.0));
            for (count, line) in wrong.iter().take(60) {
                println!("      {count}x {line}");
            }
        }
    }
}

/// Types words whose keys are a word in two languages after real text:
/// `--context FILE` reads `lang label english native text` lines, tab
/// separated (lang `ko` or `ja`, label `en` or `native`), and types the
/// English word's keys after the text in each mode. Only the text before the
/// cursor can tell which reading was meant.
fn context(path: &str, quiet: bool) {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    });
    // (cases, right, misses) by language, label, and mode.
    type Row = (u64, u64, Vec<String>);
    let mut rows: std::collections::BTreeMap<(String, String, &str), Row> = Default::default();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let [lang, label, english, native, before] = f[..] else {
            continue;
        };
        let (langs, own) = match lang {
            "ko" => (Langs::of(&[Lang::Latin, Lang::Hangul]), Lang::Hangul),
            _ => (Langs::of(&[Lang::Latin, Lang::Kana]), Lang::Kana),
        };
        let settings = Settings {
            langs,
            ..Settings::default()
        };
        let want = if label == "en" { english } else { native };
        let mut before = before.to_string();
        if lang == "ko" {
            before.push(' ');
        }
        for (mode, name) in [(Lang::Latin, "Latin"), (own, "own")] {
            let got = type_after(before.clone(), english, "", mode, &settings);
            let got = got.strip_prefix(before.as_str()).unwrap_or(&got).trim();
            let row = rows
                .entry((lang.to_string(), label.to_string(), name))
                .or_default();
            row.0 += 1;
            if got == want {
                row.1 += 1;
            } else if row.2.len() < 12 {
                row.2.push(format!("{english} → {got} (want {want})"));
            }
        }
    }
    for ((lang, label, mode), (n, right, misses)) in rows {
        println!(
            "{lang} {label} typed in {mode} mode: {right} of {n} right ({:.2}%)",
            100.0 * right as f64 / n.max(1) as f64
        );
        if !quiet {
            println!("  {}", misses.join(", "));
        }
    }
}

/// Types real sentences straight through: `--text FILE [N]` reads sentence
/// lines (a Leipzig `*-sentences.txt` or plain lines), keeps up to N that are
/// only English letters or only Hangul, and types each from every mode with
/// each set of languages. Nothing may change text typed in its own mode, and
/// text typed in another mode should come out as written.
fn text(path: &str, limit: usize, quiet: bool) {
    let data = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    });
    let layouts = Layouts::default();
    let trace = std::env::var_os("EVAL_TRACE").is_some();
    let plain = |s: &str, own: fn(char) -> bool| {
        s.split(' ').count() >= 4 && s.chars().all(|c| c == ' ' || own(c)) && !s.contains("  ")
    };
    let mut english = Vec::new();
    let mut korean = Vec::new();
    // Spread over the file: Leipzig files are sorted.
    let lines: Vec<&str> = data.lines().collect();
    let step = (lines.len() / (limit * 40).max(1)).max(1);
    for line in lines.iter().step_by(step) {
        let s = line.split_once('\t').map_or(*line, |(_, s)| s);
        let s = s.trim().trim_end_matches('.');
        if plain(s, |c| c.is_ascii_alphabetic()) && english.len() < limit {
            english.push(s);
        } else if plain(s, prism_core::hangul::is_syllable) && korean.len() < limit {
            korean.push(s);
        }
    }
    let sets = [
        ("en+ko", Langs::of(&[Lang::Latin, Lang::Hangul])),
        ("en+ja", Langs::of(&[Lang::Latin, Lang::Kana])),
        ("en+ko+ja", Langs::of(&Lang::ALL)),
    ];
    for (name, sentences) in [("English", &english), ("Korean", &korean)] {
        if sentences.is_empty() {
            continue;
        }
        for (set, langs) in sets {
            if name == "Korean" && !langs.has(Lang::Hangul) {
                continue;
            }
            let settings = Settings {
                layouts,
                langs,
                ..Settings::default()
            };
            for mode in Lang::ALL.into_iter().filter(|&m| langs.has(m)) {
                let (mut words, mut right, mut whole) = (0u64, 0u64, 0u64);
                let mut wrong: std::collections::HashMap<String, u64> = Default::default();
                for s in sentences.iter() {
                    let got = type_sentence(&sentence_keys(s, &layouts), mode, &settings);
                    let got: Vec<&str> = got.split_whitespace().collect();
                    let want: Vec<&str> = s.split_whitespace().collect();
                    words += want.len() as u64;
                    whole += (got == want) as u64;
                    if trace && got != want {
                        println!("  [{mode:?} {set}] {s}\n    → {}", got.join(" "));
                    }
                    if got.len() != want.len() {
                        *wrong
                            .entry(format!("({} words for {})", got.len(), want.len()))
                            .or_default() += 1;
                        continue;
                    }
                    for (g, w) in got.iter().zip(&want) {
                        if g == w {
                            right += 1;
                        } else {
                            *wrong.entry(format!("{w} → {g}")).or_default() += 1;
                        }
                    }
                }
                println!(
                    "{name} text typed in {mode:?} mode, {set}: {right} of {words} words right ({:.3}%), {whole} of {} sentences",
                    100.0 * right as f64 / words.max(1) as f64,
                    sentences.len()
                );
                if !quiet {
                    let mut wrong: Vec<_> = wrong.into_iter().collect();
                    wrong.sort_by_key(|w| (std::cmp::Reverse(w.1), w.0.clone()));
                    let list: Vec<String> = wrong
                        .iter()
                        .take(25)
                        .map(|(w, n)| format!("{w} ×{n}"))
                        .collect();
                    println!("  {}", list.join(", "));
                }
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // CONTEXT_KO and CONTEXT_JA name context tables to try in place of the
    // bundled ones.
    for (var, lang) in [("CONTEXT_KO", Lang::Hangul), ("CONTEXT_JA", Lang::Kana)] {
        if let Ok(path) = std::env::var(var) {
            match std::fs::read_to_string(&path) {
                Ok(data) => prism_core::context::set_table(lang, data.leak()),
                Err(e) => eprintln!("{path}: {e}"),
            }
        }
    }
    if let Some(i) = args.iter().position(|a| a == "--text") {
        let limit = args.get(i + 2).and_then(|n| n.parse().ok()).unwrap_or(2000);
        text(&args[i + 1], limit, args.iter().any(|a| a == "--quiet"));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--context") {
        context(&args[i + 1], args.iter().any(|a| a == "--quiet"));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--history") {
        let langs = if args.iter().any(|a| a == "ja") {
            Langs::of(&Lang::ALL)
        } else {
            Langs::of(&[Lang::Latin, Lang::Hangul])
        };
        history(&args[i + 1], langs, args.iter().any(|a| a == "--quiet"));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--sentence") {
        let layouts = Layouts::default();
        // Japanese too when `ja` follows.
        let langs = if args.iter().any(|a| a == "ja") {
            Langs::of(&Lang::ALL)
        } else {
            Langs::of(&[Lang::Latin, Lang::Hangul])
        };
        let settings = Settings {
            layouts,
            langs,
            ..Settings::default()
        };
        let start = if args.get(i + 2).map(String::as_str) == Some("hangul") {
            Lang::Hangul
        } else {
            Lang::Latin
        };
        println!(
            "{}",
            type_sentence(&sentence_keys(&args[i + 1], &layouts), start, &settings)
        );
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--typos") {
        let n = args
            .get(i + 1)
            .and_then(|n| n.parse().ok())
            .unwrap_or(5_000);
        typos(n, args.iter().any(|a| a == "--quiet"));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--dict") {
        let n = args
            .get(i + 1)
            .and_then(|n| n.parse().ok())
            .unwrap_or(10_000);
        dict_stress(n, args.iter().any(|a| a == "--quiet"));
        held_out_korean(args.iter().any(|a| a == "--quiet"));
        generated_own_mode(args.iter().any(|a| a == "--quiet"));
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
    sentences(quiet);
    println!("Words wrongly converted in their own mode: {failures}");
}
