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
//!
//! eval --slips [N] types the N most common words of each language with
//! every one-key typo in their own mode, alone and after a word of that
//! language, and counts those that leave the mode.
//!
//! eval --own [N] types the N most common Korean and Japanese words in their
//! own mode, Korean ones with particles too, on pages that speak for the
//! English word on the same keys, and lists those that turned.
//!
//! eval --names [N] types N capitalized names in no list in Latin and in
//! Hangul mode, alone and with a particle, and with a pause after each
//! letter in turn, and lists those that don't come out as typed.
//!
//! eval --late-shift [N] types the N most common Korean words that need Shift
//! as a fast typist does, who lets go of it one or two keys late, with each
//! ending, and lists those that don't stay Korean.
//!
//! eval --paused FILE [N] types N lines of a text, pausing after each key in
//! turn, and lists the words a pause changed. EVAL_USER=DIR also loads the
//! words and reverts learned in that folder.
//!
//! On Semoe's chord keyboard, EVAL_SEMOE_ROLL and EVAL_SEMOE_MISS (percent)
//! type with overlapping letters and with keys too late for their chord.

use prism_core::semoe::JOIN;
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

/// The keys someone presses for Korean `text`. On a chord keyboard a
/// syllable's keys are one chord, pressed last key first unless
/// `EVAL_SEMOE_ORDER=plain`: a chord's keys go down in any order.
fn typed_korean(korean: KoreanLayout, text: &str) -> String {
    let plain = std::env::var("EVAL_SEMOE_ORDER").is_ok_and(|o| o == "plain");
    let keys = korean.typed_keys(text, !plain);
    let miss = percent("EVAL_SEMOE_MISS");
    if miss == 0 || !korean.chorded() {
        return keys;
    }
    let chance = |i: usize| scatter(&keys, i) < miss;
    keys.char_indices()
        .filter(|&(i, k)| k != JOIN || !chance(i))
        .map(|(_, k)| k)
        .collect()
}

/// A percentage from the environment, 0 when unset. On a chord keyboard,
/// `EVAL_SEMOE_ROLL` is how many letters of a word in Latin letters go down
/// before the key before them is up, and `EVAL_SEMOE_MISS` how many keys of
/// a syllable come too late for its chord.
fn percent(name: &str) -> u64 {
    std::env::var(name).map_or(0, |v| v.parse().unwrap_or_else(|e| panic!("{name}: {e}")))
}

/// A number below 100 that is the same in every run for a place in a text.
fn scatter(text: &str, at: usize) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    (text, at).hash(&mut hasher);
    hasher.finish() % 100
}

/// The Korean keyboard `EVAL_KOREAN` names. `semoe` is read from
/// fcitx5-semoe's layout file (`EVAL_SEMOE`, or the installed one), typed
/// in chords unless `EVAL_SEMOE_STYLE=sequential`.
fn korean_by_name(id: &str) -> Option<KoreanLayout> {
    if id != "semoe" {
        let layout = KoreanLayout::from_id(id);
        assert!(layout.is_some(), "no Korean layout is named {id}");
        return layout;
    }
    let file = std::env::var("EVAL_SEMOE")
        .unwrap_or_else(|_| "/usr/share/fcitx5/semoe/semoe.layout".into());
    let text = std::fs::read_to_string(&file)
        .unwrap_or_else(|e| panic!("EVAL_KOREAN=semoe needs {file}: {e}"));
    let options = prism_core::semoe::Options {
        chord: std::env::var("EVAL_SEMOE_STYLE").map_or(true, |s| s != "sequential"),
        ..Default::default()
    };
    Some(KoreanLayout::semoe(&text, options).unwrap_or_else(|e| panic!("{file}: {e}")))
}

/// Renders keys typed in `lang` the way the input method would show them.
fn render(keys: &str, lang: Lang, layouts: &Layouts) -> String {
    match lang {
        Lang::Latin => layouts.latin.text(&keys.replace(JOIN, "")),
        Lang::Hangul => layouts.korean.compose(keys).text,
        Lang::Kana => {
            // A romaji engine keeps letters as typed from a capital on.
            let text = layouts.romaji(&keys.replace(JOIN, ""));
            let cut = text
                .find(|c: char| c.is_ascii_uppercase())
                .unwrap_or(text.len());
            let r = romaji::reading(&text[..cut]);
            r.complete().unwrap_or(r.kana + &r.pending) + &text[cut..]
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
                    out = shown + &action.prefix;
                    typed = match action.lang {
                        Lang::Kana => kana_keys(&layouts, &action.text),
                        _ => action.text.clone(),
                    };
                    mode = action.lang;
                    session.applied();
                }
            }
            if ch != ' ' && action.pass_key && !(ch == JOIN && mode != Lang::Hangul) {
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
    "그다음 tar -xzf 파일을 풀어",
    "오늘 RT 해 주셔서 ㄱㅅ 합니다",
    "먼저 ls -al 해보고",
    "옵션 -rf 같은 입력",
    "git commit -m 메시지",
    "부산-울산-경남권 지역은",
    "목록은 -안녕 이렇게",
    "웃음 -ㅋㅋ 이렇게",
    "내 github에서 무엇을 해야 할까",
    "main 에 merge 하자",
    "품질을 위해서 fastText로 가자",
    "단백질과 유전자의 dna 구조",
    "이번 dna에 유전자를 넣었다",
    "공식 sns는 여기고 sns를 끊었다",
    "생일 사진 눈이 온다",
    "눈나 뭐해",
    "집 으로 가자",
    "so... what is the plan",
    "so, what is the plan",
    "영, 일",
    "내... 생각은 다르다",
    "그. 안녕하세요",
    "그, 그리고 이것",
    "Use :wq to save a file and exit",
    "The ccow jumpedd ovverr thhe mooon and back",
    "명령 모드에서 x 를 누르면 글자를 지울 수 있습니다",
    "한 단어를 끝까지 지우려면 dw 라고 치면 됩니다",
    "대문자 U 를 눌러서 그 줄을 원래 상태로",
    "숫자 G 해당 줄로 이동합니다",
    "그리고 AGENTS.md에 이거 적어둡시다",
    "이제 fcitx5가 설치된 곳에서 fcitx5는 그대로 둔다",
    "애드온 불러오기(fcitx5가 한다)는 fcitx5용. 그리고 llama.cpp를 쓴다",
    "라이선스는 CC BY-SA 4.0 이고 Esc나 다른 키로 닫는다",
    "키보드의 Fkeys 줄과 FKeys 설정을 본다",
    "이제 mp3는 그대로 두고 fcitx5는 다시 시작한다",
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
    "캐시OS 설정을 열었다",
    "postmarketOS라고 들어봤어",
    "감사OS에 올렸다",
    "영화를 3D 로 봤다",
    "집에서 1km 떨어진 곳",
    "she met an 18-year-old man",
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
    "webp로 하는 방법 알려주셈",
    "사진을 heic에서 webp로 바꿨어",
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
    "이미지는 ghcr.io/thsi 에서 받으세요",
    "메일은 user@gmail.com 로 보내",
    "했다.그래서 끝",
    "덤 줄게",
    "내가 오늘 치킨을 먹었는데",
    "ㄴㄴ26임. ㅇㅇ",
    "S26U 샀어",
    "아녀ㅕㅕㅕ 진짜",
    "리로이ㅣㅣㅣ 젠킨스",
    "ㅡㅡ 짜증",
    "fr the win",
    "main 에 통합. release ㄱㄱ",
    "이거 push ㄱㄱ",
    "지금 ㅇㄷ야",
    "와 ㅁㅊ다",
    "잠깐 ㄱㄷ",
    "삼성 vs 애플",
    "Todo 라고 적음",
    "이거 Todo 에 적어",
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
    // Acronyms typed in small letters follow the context, and chat stays.
    ("I moved the files to ", "aws"),
    ("the old ", "tv is"),
    ("insert the ", "sd card"),
    ("배포는 AWS에서 하고 ", "aws 설정은"),
    ("거실 TV가 고장 나서 ", "tv를 샀다"),
    ("좋아 ", "ㅇㅋ"),
    ("그래 ", "ㄱㄱ 가자"),
];

/// Keys someone types for `sentence` without looking at the input mode.
fn sentence_keys(sentence: &str, layouts: &Layouts) -> String {
    // Digits and punctuation are typed where the mode of the letters
    // around them has them: the Hangul layout's keys after Hangul.
    let chars: Vec<char> = sentence.chars().collect();
    let hangul_around = |i: usize| {
        let letter = |c: &char| c.is_alphabetic();
        chars[..i]
            .iter()
            .rev()
            .find(|c| letter(c))
            .or_else(|| chars[i..].iter().find(|c| letter(c)))
            .is_some_and(|&c| prism_core::hangul::is_hangul(c))
    };
    let roll = match layouts.korean.chorded() {
        true => percent("EVAL_SEMOE_ROLL"),
        false => 0,
    };
    let mut keys = String::new();
    let mut hangul = String::new();
    for (i, &ch) in chars.iter().enumerate() {
        // A run of Hangul is typed whole: on the Romaja keyboard a syllable's
        // keys depend on the one before it (단어 is danEo).
        if prism_core::hangul::is_hangul(ch) {
            hangul.push(ch);
            continue;
        }
        keys.push_str(&typed_korean(layouts.korean, &std::mem::take(&mut hangul)));
        if ch == ' ' {
            keys.push(' ');
        } else if let Some(k) = (!ch.is_alphabetic() && hangul_around(i))
            .then(|| hangul_symbol_key(layouts.korean, ch))
            .flatten()
        {
            keys.push(k);
        } else {
            let joined = ch.is_ascii_alphabetic() && i > 0 && chars[i - 1].is_ascii_alphabetic();
            if joined && roll > 0 && scatter(sentence, i) < roll {
                keys.push(JOIN);
            }
            keys.push_str(&layouts.latin.keys_for(&ch.to_string()));
        }
    }
    keys.push_str(&typed_korean(layouts.korean, &hangul));
    keys
}

/// The physical key that types `ch` in Hangul mode, if one does.
fn hangul_symbol_key(korean: KoreanLayout, ch: char) -> Option<char> {
    if !korean.is_jamo_key(ch) && korean.symbol(ch) == ch {
        return Some(ch);
    }
    (' '..='~').find(|&k| !korean.is_jamo_key(k) && korean.symbol(k) == ch)
}

/// Types `keys` from `mode` through one session and returns what the screen
/// shows. Hangul's last syllable and a romaji engine's text sit in a preedit,
/// which an action drops before deleting.
fn type_sentence(keys: &str, mode: Lang, settings: &Settings) -> String {
    type_after(String::new(), keys, "", mode, settings)
}

/// Like `type_sentence`, after `screen` is already in the field. The addon
/// shows the session the text before the cursor when a word starts.
fn type_after(screen: String, keys: &str, after: &str, mode: Lang, settings: &Settings) -> String {
    type_until(screen, keys, after, mode, settings, false)
}

/// Like `type_after`; with `pause` the last word ends with a pause in
/// typing instead of a space, as a word put in front of other text does.
const PAUSE: char = '\u{1}';

fn type_until(
    screen: String,
    keys: &str,
    after: &str,
    mode: Lang,
    settings: &Settings,
    pause: bool,
) -> String {
    type_learned(
        screen,
        keys,
        after,
        mode,
        settings,
        pause,
        &Learned::default(),
    )
}

fn type_learned(
    mut screen: String,
    keys: &str,
    after: &str,
    mut mode: Lang,
    settings: &Settings,
    pause: bool,
    learned: &Learned,
) -> String {
    let layouts = settings.layouts;
    let mut session = Session::new();
    let mut typed = String::new();
    let committed = |typed: &str, mode: Lang| -> (String, String) {
        let text = render(typed, mode, &layouts);
        match mode {
            Lang::Latin => (text, String::new()),
            Lang::Hangul if !typed.is_empty() => {
                // Only the syllable in progress sits in the preedit, an
                // archaic one as several jamo (ᅀᅣ); punctuation commits it.
                let mut on: Vec<char> = text.chars().collect();
                let pending = layouts.korean.compose(typed).pending;
                let pre: String = on
                    .split_off(on.len() - pending.min(on.len()))
                    .into_iter()
                    .collect();
                (on.into_iter().collect(), pre)
            }
            _ => (String::new(), text),
        }
    };
    // `PAUSE` among the keys is a pause in typing too.
    let end = if pause { PAUSE } else { ' ' };
    let events = keys.chars().chain(std::iter::once(end));
    for ch in events.map(|c| (c != PAUSE).then_some(c)) {
        if session.keys().is_empty() {
            session.seed_context(&screen, after);
        }
        let action = match ch {
            Some(ch) => session.key(ch, mode, settings, learned),
            None => match session.pause(mode, settings, learned) {
                Some(action) => action,
                None => continue,
            },
        };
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
            screen.push_str(&action.prefix);
            typed.clear();
            match action.kind {
                ActionKind::Commit => screen.push_str(&action.text),
                _ => {
                    typed = match action.lang {
                        Lang::Kana => kana_keys(&layouts, &action.text),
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
        let Some(ch) = ch else { continue };
        if ch == JOIN {
            typed.push(ch);
            continue;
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
    let layouts = eval_layouts();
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
static EN_MORE_DICT: &str = include_str!("../../../data/dict/en-more.txt");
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
    let layouts = eval_layouts();
    let en_ko = Settings {
        layouts,
        ..Settings::default()
    };
    let all = Settings {
        langs: Langs::of(&Lang::ALL),
        layouts,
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
        .map(|w| (typed_korean(layouts.korean, &w), w))
        .collect();
    // Kana words whose romaji reads back as the same kana.
    let ja: Vec<_> = dict_words(JA_DICT, n)
        .into_iter()
        .filter(|w| w.chars().count() >= 2)
        .filter_map(|w| {
            let typed = romaji::romaji(&w);
            (romaji::reading(&typed).complete().as_deref() == Some(w.as_str()))
                .then(|| (kana_keys(&layouts, &typed), w))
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
            if std::env::var_os("EVAL_LATE").is_some() {
                for l in &o.late {
                    println!("      late: {l}");
                }
            }
        }
    }
}

/// One typo in `keys`, chosen by `i`: two keys swapped, a neighbor in the
/// row, one key missing, or one typed twice.
fn typo(keys: &str, i: usize) -> Option<String> {
    // Letter rows first, so QWERTY words keep the neighbors they always
    // had; the full rows give the keys other layouts type letters with.
    const ROWS: [&str; 6] = [
        "qwertyuiop",
        "asdfghjkl",
        "zxcvbnm",
        "qwertyuiop[]",
        "asdfghjkl;'",
        "zxcvbnm,./",
    ];
    let b = keys.as_bytes();
    if b.len() < 4
        || !b
            .iter()
            .all(|&c| ROWS.iter().any(|r| r.contains(c as char)))
    {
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
    let layouts = eval_layouts();
    let settings = Settings {
        langs: Langs::of(&Lang::ALL),
        layouts,
        ..Settings::default()
    };
    let detector = prism_core::Detector::new(prism_core::lexicon::Lexicon::global(), layouts);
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
            // On a chord keyboard the typo is a wrong key in a chord.
            let typed = if meant == Lang::Hangul {
                prism_core::semoe::set_stream(&[]);
                layouts.korean.replay_keys(&typed)
            } else {
                typed
            };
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
    for (name, mode) in [
        ("Korean out of order in Hangul mode", Lang::Hangul),
        ("Korean out of order in Latin mode", Lang::Latin),
    ] {
        let (mut total, mut right) = (0, 0);
        for (i, word) in dict_words(KO_DICT, n).iter().enumerate() {
            let Some(typed) = out_of_order(word, i, layouts.korean) else {
                continue;
            };
            total += 1;
            let shown = type_sentence(&format!("{typed} "), mode, &settings);
            let ok = hangul(&shown);
            right += usize::from(ok);
            if !ok && !quiet {
                println!("      {word}: {typed} -> {shown}");
            }
        }
        println!("{name}: {right} of {total} shown in Hangul");
    }
}

/// The keys of `word` with one syllable's vowel typed before its initial
/// consonant. fcitx5-hangul still displays the word correctly.
fn out_of_order(word: &str, i: usize, korean: KoreanLayout) -> Option<String> {
    let at = i % word.chars().count();
    let typed: String = word
        .chars()
        .enumerate()
        .map(|(j, c)| {
            let mut keys: Vec<char> = korean.decompose(&c.to_string()).chars().collect();
            if j == at && keys.len() > 1 {
                keys.swap(0, 1);
            }
            keys.into_iter().collect::<String>()
        })
        .collect();
    (typed != korean.decompose(word) && korean.compose_reordered(&typed).text == word)
        .then_some(typed)
}

/// Every single typo in `keys`: two keys swapped, a neighbor in the row
/// hit instead, one key missing, or one typed twice.
fn all_typos(keys: &str) -> Vec<String> {
    const ROWS: [&str; 3] = ["qwertyuiop[]", "asdfghjkl;'", "zxcvbnm,./"];
    let k: Vec<char> = keys.chars().collect();
    let mut out = Vec::new();
    for i in 0..k.len() {
        let mut push = |edit: &dyn Fn(&mut Vec<char>)| {
            let mut v = k.clone();
            edit(&mut v);
            out.push(v.into_iter().collect::<String>());
        };
        if i + 1 < k.len() && k[i] != k[i + 1] {
            push(&|v| v.swap(i, i + 1));
        }
        push(&|v| {
            v.remove(i);
        });
        push(&|v| v.insert(i, k[i]));
        let lower = k[i].to_ascii_lowercase();
        if let Some((row, at)) = ROWS.iter().find_map(|r| Some((r, r.find(lower)?))) {
            for n in [at.checked_sub(1), Some(at + 1)].into_iter().flatten() {
                if let Some(c) = row.chars().nth(n).filter(char::is_ascii_lowercase) {
                    push(&|v| {
                        v[i] = if lower == k[i] {
                            c
                        } else {
                            c.to_ascii_uppercase()
                        }
                    });
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Types the most common words in their own mode with every typo there is,
/// and counts those that leave the mode, each weighted by how often its
/// word is used: at Space, and with a pause in the middle of the word.
fn slips(n: usize, quiet: bool) {
    let layouts = eval_layouts();
    let detector = prism_core::Detector::new(prism_core::lexicon::Lexicon::global(), layouts);
    let counted = |data: &str| -> Vec<(String, f64)> {
        data.lines()
            .filter_map(|l| {
                let (word, count) = l.split_once(' ')?;
                Some((word.to_string(), count.trim().parse().ok()?))
            })
            .take(n)
            .collect()
    };
    let en: Vec<_> = counted(EN_DICT)
        .into_iter()
        .map(|(w, c)| (layouts.latin.keys_for(&w), c))
        .collect();
    let ko: Vec<_> = counted(KO_DICT)
        .into_iter()
        .filter(|(w, _)| w.chars().all(prism_core::hangul::is_syllable))
        .map(|(w, c)| (typed_korean(layouts.korean, &w), c))
        .collect();
    let ja: Vec<_> = counted(JA_DICT)
        .into_iter()
        .map(|(w, c)| (kana_keys(&layouts, &romaji::romaji(&w)), c))
        .collect();
    let two = Langs::of(&[Lang::Latin, Lang::Hangul]);
    let all = Langs::of(&Lang::ALL);
    for (name, words, mode, langs, before) in [
        ("Korean in Hangul mode", &ko, Lang::Hangul, two, ""),
        ("  after Korean", &ko, Lang::Hangul, two, "오늘은 "),
        ("English in Latin mode", &en, Lang::Latin, two, ""),
        ("  after English", &en, Lang::Latin, two, "the "),
        (
            "en+ko+ja: Korean in Hangul mode",
            &ko,
            Lang::Hangul,
            all,
            "",
        ),
        ("  after Korean", &ko, Lang::Hangul, all, "오늘은 "),
        ("en+ko+ja: English in Latin mode", &en, Lang::Latin, all, ""),
        ("  after English", &en, Lang::Latin, all, "the "),
        ("en+ko+ja: Japanese in Kana mode", &ja, Lang::Kana, all, ""),
        ("  after Japanese", &ja, Lang::Kana, all, "今日は"),
    ] {
        let settings = Settings {
            langs,
            layouts,
            ..Settings::default()
        };
        let settings = &settings;
        let left = |keys: &str| -> Option<String> {
            let shown = type_after(before.into(), &format!("{keys} "), "", mode, settings);
            let shown = shown[before.len().min(shown.len())..].to_string();
            let own = match mode {
                Lang::Latin => shown.is_ascii(),
                _ => {
                    // Romaji that is no kana stays letters in the engine too.
                    shown.trim() == render(keys, mode, &layouts).trim()
                        || !shown.chars().any(|c| c.is_ascii_alphabetic())
                            && (mode == Lang::Hangul
                                || !shown.chars().any(prism_core::hangul::is_syllable))
                }
            };
            (!own).then(|| shown.trim().to_string())
        };
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(12));
        let parts: Vec<_> = std::thread::scope(|scope| {
            let tasks: Vec<_> = (0..threads)
                .map(|t| {
                    let (left, detector) = (&left, &detector);
                    scope.spawn(move || {
                        let (mut total, mut wrong, mut paused_total, mut paused) =
                            (0.0, 0.0, 0.0, 0.0);
                        let mut bad = Vec::new();
                        for (keys, count) in words.iter().skip(t).step_by(threads) {
                            let slips = all_typos(keys);
                            let share = count / slips.len().max(1) as f64;
                            for typed in &slips {
                                total += share;
                                if let Some(shown) = left(typed) {
                                    wrong += share;
                                    let word = detector.word_rank(typed, Lang::Latin);
                                    bad.push((share, keys, typed.clone(), shown, word));
                                }
                                let cuts = 2..typed.chars().count();
                                let share = share / cuts.len().max(1) as f64;
                                for at in cuts {
                                    let mut keys = typed.clone();
                                    keys.insert(at, PAUSE);
                                    paused_total += share;
                                    let shown =
                                        type_after(before.into(), &keys, "", mode, settings);
                                    let shown = shown[before.len().min(shown.len())..].to_string();
                                    let own = match mode {
                                        Lang::Latin => shown.is_ascii(),
                                        Lang::Hangul => {
                                            !shown.chars().any(|c| c.is_ascii_alphabetic())
                                        }
                                        Lang::Kana => {
                                            shown.trim() == render(typed, mode, &layouts).trim()
                                        }
                                    };
                                    paused += if own { 0.0 } else { share };
                                }
                            }
                        }
                        (total, wrong, paused_total, paused, bad)
                    })
                })
                .collect();
            tasks.into_iter().filter_map(|t| t.join().ok()).collect()
        });
        let sum = |f: fn(&(f64, f64, f64, f64, Vec<_>)) -> f64| parts.iter().map(f).sum::<f64>();
        println!(
            "{name}: {:.3}% of typos leave the mode, {:.3}% with a pause in the word",
            100.0 * sum(|p| p.1) / sum(|p| p.0).max(1.0),
            100.0 * sum(|p| p.3) / sum(|p| p.2).max(1.0),
        );
        if !quiet {
            let total = sum(|p| p.0);
            let mut bad: Vec<_> = parts.into_iter().flat_map(|p| p.4).collect();
            bad.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (share, meant, typed, shown, word) in bad.iter().take(20_000) {
                println!(
                    "      {:.4}% {} {typed} -> {shown}{}",
                    100.0 * share / total,
                    render(meant, mode, &layouts),
                    word.map_or(String::new(), |rank| format!(" (English {rank})"))
                );
            }
        }
    }
}

/// Names in capitals and numbers with Korean, typed in Hangul mode.
const PAUSED: &[&str] = &[
    "KTX",
    "SNS",
    "ASDF",
    "CCTV",
    "RTX",
    "Y2K",
    "MP3",
    "MP4",
    "PS5",
    "S26U",
    "GPT4",
    "USB3",
    "H264",
    "RTX4090",
    "B2B",
    "BY-SA",
    "CC-BY-SA",
    "KTX에서",
    "Y2K는",
    "MP3는",
    "MP3까지",
    "S26U도",
    "GPT4로",
    "A4용지",
    "3시",
    "3까지",
    "2차",
    "10뿐",
    "26만",
    "100마리",
];

/// Types common words in their own mode, and names in capitals in Hangul
/// mode, with a pause after each key in turn and after every key, and counts
/// what a pause changed.
fn pauses(n: usize, quiet: bool) {
    let layouts = eval_layouts();
    let paused = |keys: &str| -> Vec<String> {
        let keys: Vec<char> = keys.chars().collect();
        // Keys pressed together leave no time for a pause.
        let gaps: Vec<usize> = (1..=keys.len())
            .filter(|&i| keys[i - 1] != JOIN && keys.get(i) != Some(&JOIN))
            .collect();
        let with = |at: &dyn Fn(usize) -> bool| -> String {
            let mut out = String::new();
            for (i, &k) in keys.iter().enumerate() {
                out.push(k);
                if at(i + 1) && gaps.contains(&(i + 1)) {
                    out.push(PAUSE);
                }
            }
            out
        };
        let mut out: Vec<String> = gaps.iter().map(|&g| with(&|i| i == g)).collect();
        out.push(with(&|_| true));
        out
    };
    let words = |data: &str| dict_words(data, n);
    let korean: Vec<_> = (words(KO_DICT).into_iter())
        .filter(|w| w.chars().all(prism_core::hangul::is_syllable))
        .map(|w| (typed_korean(layouts.korean, &w), w))
        .collect();
    let english: Vec<_> = (words(EN_DICT).into_iter())
        .map(|w| (layouts.latin.keys_for(&w), w))
        .collect();
    let japanese: Vec<_> = (words(JA_DICT).into_iter())
        .map(|w| (kana_keys(&layouts, &romaji::romaji(&w)), w))
        .collect();
    let names: Vec<_> = (PAUSED.iter())
        .map(|w| (sentence_keys(w, &layouts), w.to_string()))
        .collect();
    let two = Langs::of(&[Lang::Latin, Lang::Hangul]);
    let all = Langs::of(&Lang::ALL);
    for (name, words, mode, langs) in [
        ("Korean in Hangul mode", &korean, Lang::Hangul, two),
        ("English in Latin mode", &english, Lang::Latin, two),
        (
            "Names in capitals in Hangul mode",
            &names,
            Lang::Hangul,
            two,
        ),
        (
            "en+ko+ja: Korean in Hangul mode",
            &korean,
            Lang::Hangul,
            all,
        ),
        (
            "en+ko+ja: English in Latin mode",
            &english,
            Lang::Latin,
            all,
        ),
        (
            "en+ko+ja: Japanese in Kana mode",
            &japanese,
            Lang::Kana,
            all,
        ),
        ("en+ko+ja: Names in capitals", &names, Lang::Hangul, all),
    ] {
        let settings = &Settings {
            langs,
            layouts,
            ..Settings::default()
        };
        let (mut total, mut wrong, mut changed) = (0, 0, 0);
        let mut bad = Vec::new();
        for (keys, word) in words {
            for before in ["", "네 "] {
                let typed = |keys: &str| -> String {
                    let shown = type_after(before.into(), &format!("{keys} "), "", mode, settings);
                    shown.strip_prefix(before).unwrap_or(&shown).trim().into()
                };
                let whole = typed(keys);
                for keys in paused(keys) {
                    let shown = typed(&keys);
                    total += 1;
                    wrong += usize::from(
                        shown != if mode == Lang::Kana { &whole } else { word }.as_str(),
                    );
                    if shown != whole {
                        changed += 1;
                        bad.push(format!(
                            "{before}{word}: {} -> {shown}",
                            keys.replace(PAUSE, "⏸")
                        ));
                    }
                }
            }
        }
        println!("{name}: {total} pauses, {wrong} not as meant, {changed} changed by the pause");
        if !quiet {
            for line in bad.iter().take(200) {
                println!("      {line}");
            }
        }
    }
}

/// Types common Korean words with Shift held past the key that needed it, over
/// keys that type the same jamo with it. See the usage above.
fn late_shift(n: usize, quiet: bool) {
    let layouts = eval_layouts();
    let korean = layouts.korean;
    // `late` is how many keys after a shifted one go down before Shift is up.
    let held = |keys: &str, late: usize| -> Option<String> {
        let mut left = 0;
        let mut changed = false;
        let out = keys
            .chars()
            .map(|k| {
                if k.is_ascii_uppercase() {
                    left = late;
                } else if left > 0
                    && k.is_ascii_lowercase()
                    && !korean.shift_matters(k.to_ascii_uppercase())
                {
                    left -= 1;
                    changed = true;
                    return k.to_ascii_uppercase();
                } else {
                    left = 0;
                }
                k
            })
            .collect();
        changed.then_some(out)
    };
    let words: Vec<(String, String)> = (dict_words(KO_DICT, n).into_iter())
        .filter(|w| w.chars().all(prism_core::hangul::is_syllable))
        .map(|w| (typed_korean(korean, &w), w))
        .collect();
    let two = Langs::of(&[Lang::Latin, Lang::Hangul]);
    for (langs, label) in [(two, "en+ko"), (Langs::of(&Lang::ALL), "en+ko+ja")] {
        let settings = &Settings {
            langs,
            layouts,
            ..Settings::default()
        };
        for late in [1, 2] {
            for end in ["", ".", ",", "?"] {
                // The key that types the mark in Hangul mode.
                let mark: String = (end.chars())
                    .filter_map(|c| {
                        ('!'..='~').find(|&k| !korean.is_jamo_key(k) && korean.symbol(k) == c)
                    })
                    .collect();
                let (mut total, mut wrong) = (0, 0);
                let mut bad = Vec::new();
                for (keys, word) in &words {
                    let Some(keys) = held(keys, late) else {
                        continue;
                    };
                    for before in ["", "네 "] {
                        let line = format!("{keys}{mark} ");
                        let shown = type_after(before.into(), &line, "", Lang::Hangul, settings);
                        let shown = shown.strip_prefix(before).unwrap_or(&shown).trim();
                        total += 1;
                        if shown != format!("{word}{end}") {
                            wrong += 1;
                            bad.push(format!("{before}{word}{end}: {keys} -> {shown}"));
                        }
                    }
                }
                println!(
                    "{label}: Shift {late} late, ended by \"{end} \": {wrong} of {total} wrong"
                );
                if !quiet {
                    for line in bad.iter().take(100) {
                        println!("      {line}");
                    }
                }
            }
        }
    }
}

/// Types capitalized names in no list (a real few, and ones made of the
/// halves of two English words) in Latin and in Hangul mode, alone and with
/// a particle, at once and with a pause after each letter in turn, and
/// counts those that don't come out as typed.
fn names(n: usize, quiet: bool) {
    let layouts = eval_layouts();
    let known: std::collections::HashSet<String> = [EN_DICT, EN_MORE_DICT]
        .iter()
        .flat_map(|d| dict_words(d, usize::MAX))
        .collect();
    let parts: Vec<String> = (dict_words(EN_DICT, 6000).into_iter().skip(500))
        .filter(|w| (5..=9).contains(&w.len()) && w.bytes().all(|b| b.is_ascii_lowercase()))
        .collect();
    let half = |w: &str| w.len() / 2 + 1;
    let made = (0..parts.len()).map(|i| {
        let (a, b) = (&parts[i], &parts[(i * 7919 + 13) % parts.len()]);
        format!("{}{}", &a[..half(a)], &b[half(b)..])
    });
    let names: Vec<String> = (["aspakta", "aspekta", "prismtype", "vscodium"].iter())
        .map(ToString::to_string)
        .chain(made)
        .filter(|w| w.len() >= 5 && !known.contains(w))
        .take(n)
        .map(|w| format!("{}{}", w[..1].to_uppercase(), &w[1..]))
        .collect();
    let two = Langs::of(&[Lang::Latin, Lang::Hangul]);
    for (langs, label) in [(two, "en+ko"), (Langs::of(&Lang::ALL), "en+ko+ja")] {
        let settings = &Settings {
            langs,
            layouts,
            ..Settings::default()
        };
        for mode in [Lang::Latin, Lang::Hangul] {
            for particle in ["", "에"] {
                let (mut wrong, mut paused, mut total) = (0, 0, 0);
                let mut bad = Vec::new();
                for name in &names {
                    for before in ["", "네 "] {
                        let keys = layouts.latin.keys_for(name);
                        let end = typed_korean(layouts.korean, particle);
                        let want = format!("{name}{particle}");
                        let right = |keys: &str| {
                            let line = format!("{keys}{end} ");
                            let shown = type_after(before.into(), &line, "", mode, settings);
                            let shown = shown.strip_prefix(before).unwrap_or(&shown).trim();
                            (shown == want, shown.to_string())
                        };
                        let (ok, shown) = right(&keys);
                        wrong += usize::from(!ok);
                        if !ok {
                            bad.push(format!("{before}{want} -> {shown}"));
                        }
                        for at in 1..=keys.chars().count() {
                            let mut keys: Vec<char> = keys.chars().collect();
                            keys.insert(at, PAUSE);
                            let keys: String = keys.into_iter().collect();
                            let (fine, shown) = right(&keys);
                            total += 1;
                            paused += usize::from(ok && !fine);
                            if ok && !fine {
                                let keys = keys.replace(PAUSE, "⏸");
                                bad.push(format!("{before}{want}: {keys} -> {shown}"));
                            }
                        }
                    }
                }
                println!(
                    "{label}: names{} in {mode:?} mode: {wrong} of {} wrong, {paused} of {total} made wrong by a pause",
                    if particle.is_empty() {
                        ""
                    } else {
                        " with a particle"
                    },
                    names.len() * 2,
                );
                if !quiet {
                    for line in bad.iter().take(200) {
                        println!("      {line}");
                    }
                }
            }
        }
    }
}

/// Types each line of `path` starting in English and in Korean mode, pausing
/// after each key in turn and then after every key, and lists the words a
/// pause changed. `EVAL_USER=DIR` also loads the words and reverts learned in
/// that folder (usually `~/.local/share/prism-type`). Earlier lines stay in
/// the text as context.
fn paused(path: &str, limit: usize, quiet: bool) {
    let data = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    });
    let layouts = eval_layouts();
    let user = std::env::var("EVAL_USER").ok();
    let read = |name: &str| {
        (user.as_ref())
            .and_then(|dir| std::fs::read_to_string(format!("{dir}/{name}")).ok())
            .unwrap_or_default()
    };
    let typed = prism_core::TypedWords::parse(&read("typed.tsv"));
    let learned = Learned::parse(&read("learned.tsv"));
    let lines: Vec<&str> = (data.lines())
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.chars().count() <= 120)
        .take(limit)
        .collect();
    for (name, langs) in [
        ("en+ko", Langs::of(&[Lang::Latin, Lang::Hangul])),
        ("en+ko+ja", Langs::of(&Lang::ALL)),
    ] {
        let settings = &Settings {
            layouts,
            langs,
            user_words: typed.known(3),
            words: typed.chosen(),
            ..Settings::default()
        };
        for mode in [Lang::Hangul, Lang::Latin] {
            let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
            let (typed, learned, lines) = (&settings, &learned, &lines);
            let work = |t: usize| {
                let mut found = (0, 0, std::collections::BTreeMap::<String, usize>::new());
                for i in (t..lines.len()).step_by(threads) {
                    let page = lines[i.saturating_sub(5)..i].join("\n") + "\n";
                    let keys: Vec<char> = sentence_keys(lines[i], &layouts).chars().collect();
                    let shown = |keys: &str| -> Vec<String> {
                        let all = type_learned(page.clone(), keys, "", mode, typed, false, learned);
                        (all.strip_prefix(page.as_str()).unwrap_or(&all))
                            .split(' ')
                            .map(str::to_string)
                            .collect()
                    };
                    let plain = shown(&keys.iter().collect::<String>());
                    for at in 1..=keys.len() + 1 {
                        let mut paused = String::new();
                        for (k, &key) in keys.iter().enumerate() {
                            paused.push(key);
                            let gap = key != JOIN && keys.get(k + 1) != Some(&JOIN);
                            if gap && (k + 1 == at || at > keys.len()) {
                                paused.push(PAUSE);
                            }
                        }
                        let got = shown(&paused);
                        found.0 += 1;
                        if got == plain {
                            continue;
                        }
                        found.1 += 1;
                        let want: Vec<&str> = lines[i].split(' ').collect();
                        for (n, word) in got.iter().enumerate() {
                            let (was, want) = (plain.get(n), want.get(n));
                            if was != Some(word) && want != Some(&word.as_str()) {
                                let every = if at > keys.len() { " (every key)" } else { "" };
                                let want = want.unwrap_or(&"");
                                *found
                                    .2
                                    .entry(format!("{want} → {word}{every}"))
                                    .or_default() += 1;
                            }
                        }
                    }
                }
                found
            };
            let work = &work;
            let parts: Vec<_> = std::thread::scope(|s| {
                let all: Vec<_> = (0..threads).map(|t| s.spawn(move || work(t))).collect();
                all.into_iter().map(|h| h.join().unwrap()).collect()
            });
            let mut bad = std::collections::BTreeMap::<String, usize>::new();
            let (mut total, mut changed) = (0, 0);
            for (t, c, words) in parts {
                total += t;
                changed += c;
                for (word, n) in words {
                    *bad.entry(word).or_default() += n;
                }
            }
            let words: usize = bad.values().sum();
            println!(
                "{name}, {mode:?} mode: {total} pauses, {changed} changed the line, {words} words made wrong"
            );
            if !quiet {
                let mut bad: Vec<_> = bad.into_iter().collect();
                bad.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
                for (word, n) in bad.iter().take(150) {
                    println!("      {n}x {word}");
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
    let layouts = eval_layouts();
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
        let keys = typed_korean(layouts.korean, w);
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
    let layouts = eval_layouts();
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
            let keys = typed_korean(layouts.korean, &word);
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
            if let Some(j) = d.judge_word(&kana_keys(&layouts, &keys), Lang::Kana) {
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
    let layouts = eval_layouts();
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

/// The words that speak most for the English word of each pair in a context
/// table.
fn english_context(data: &'static str) -> std::collections::HashMap<&'static str, String> {
    data.lines()
        .filter_map(|line| {
            let mut parts = line.split(' ');
            let (english, _, _) = (parts.next()?, parts.next()?, parts.next()?);
            let mut weights: Vec<(i32, &str)> = parts
                .filter_map(|p| p.rsplit_once(':'))
                .filter_map(|(word, w)| Some((w.parse().ok()?, word)))
                .filter(|(_, word)| !word.is_ascii())
                .collect();
            weights.sort_unstable_by_key(|(w, _)| -w);
            let words: Vec<&str> = weights.iter().take(6).map(|(_, word)| *word).collect();
            Some((english, words.join(" ")))
        })
        .collect()
}

/// `--own [N]`: see the usage above.
fn own(n: usize, quiet: bool) {
    const ENDINGS: [&str; 10] = ["", "이", "가", "을", "은", "에", "도", "나", "네", "야"];
    let layouts = eval_layouts();
    let ko_context = english_context(include_str!("../../../data/dict/context-ko.txt"));
    let ja_context = english_context(include_str!("../../../data/dict/context-ja.txt"));
    for (mode, dict) in [(Lang::Hangul, KO_DICT), (Lang::Kana, JA_DICT)] {
        let korean = mode == Lang::Hangul;
        let settings = Settings {
            langs: Langs::of(&[Lang::Latin, mode]),
            layouts,
            ..Settings::default()
        };
        let context = if korean { &ko_context } else { &ja_context };
        let mut words = dict_words(dict, n);
        words.retain(|w| !korean || w.chars().all(prism_core::hangul::is_syllable));
        let mut rows: [(&str, usize, Vec<String>); 4] = [
            ("alone", 0, Vec::new()),
            ("the page has the English word", 0, Vec::new()),
            ("the words before speak for it", 0, Vec::new()),
            ("the words after speak for it", 0, Vec::new()),
        ];
        for word in &words {
            let keys_of = |text: &str| {
                if korean {
                    typed_korean(layouts.korean, text)
                } else {
                    kana_keys(&layouts, &romaji::romaji(text))
                }
            };
            let english = layouts.latin.text(&keys_of(word)).to_lowercase();
            let spoken = context.get(english.as_str());
            for ending in if korean { &ENDINGS[..] } else { &ENDINGS[..1] } {
                let text = format!("{word}{ending}");
                let keys = keys_of(&text);
                let (open, first) = if korean {
                    ("설정을 바꾸고 ", "설정에서 ")
                } else {
                    ("設定を変えて、", "設定で")
                };
                for (row, before, next) in [
                    (0, String::new(), ""),
                    (1, format!("{first}{english} {open}"), ""),
                    (2, spoken.map_or(String::new(), |c| format!("{c} ")), ""),
                    (3, open.to_string(), spoken.map_or("", |c| c.as_str())),
                ] {
                    if row >= 2 && spoken.is_none() {
                        continue;
                    }
                    let after: String = next
                        .split(' ')
                        .take(if korean { 2 } else { 0 })
                        .map(|w| keys_of(w) + " ")
                        .collect();
                    let shown = type_after(
                        before.clone(),
                        &format!("{keys} {after}"),
                        "",
                        mode,
                        &settings,
                    );
                    let shown = shown.strip_prefix(before.as_str()).unwrap_or(&shown);
                    rows[row].1 += 1;
                    if shown.chars().any(|c| c.is_ascii_alphabetic()) {
                        rows[row].2.push(format!("{text} → {}", shown.trim()));
                    }
                }
            }
        }
        let name = if korean { "Korean" } else { "Japanese" };
        for (row, total, turned) in rows {
            println!(
                "{name} in its own mode, {row}: {} of {total} turned",
                turned.len()
            );
            if !quiet && !turned.is_empty() {
                println!("  {}", turned.join(", "));
            }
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
    let layouts = eval_layouts();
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

/// Japanese has no spaces: a run of hiragana or of Latin letters is taken
/// out of a sentence and typed back between the text around it, ended by a
/// pause, in every mode. Kanji can't be typed here, so they only surround.
fn insert_japanese(lines: &[&str], step: usize, limit: usize, quiet: bool) {
    let layouts = eval_layouts();
    let trace = std::env::var_os("EVAL_TRACE").is_some();
    let hiragana = |c: char| ('\u{3041}'..='\u{3096}').contains(&c);
    let japanese = |c: char| {
        hiragana(c)
            || ('\u{30a1}'..='\u{30fa}').contains(&c)
            || ('\u{4e00}'..='\u{9fff}').contains(&c)
    };
    // (before, run, after, the run's own mode)
    let mut cases: Vec<(String, String, String, Lang)> = Vec::new();
    let mut sentences = 0;
    for line in lines.iter().step_by(step) {
        let s = line.split_once('\t').map_or(*line, |(_, s)| s).trim();
        if sentences >= limit
            || !s.chars().any(hiragana)
            || s.chars().any(prism_core::hangul::is_hangul)
        {
            continue;
        }
        let chars: Vec<char> = s.chars().collect();
        let mut found = 0;
        let mut i = 0;
        while i < chars.len() && found < 3 {
            let kind = |c: char| match c {
                c if hiragana(c) => 1,
                c if c.is_ascii_alphabetic() => 2,
                _ => 0,
            };
            let k = kind(chars[i]);
            let mut j = i;
            while j < chars.len() && kind(chars[j]) == k {
                j += 1;
            }
            let around = i > 0 && j < chars.len() && japanese(chars[i - 1]) && japanese(chars[j]);
            if k != 0 && around && (2..=8).contains(&(j - i)) {
                let run: String = chars[i..j].iter().collect();
                let own = if k == 1 { Lang::Kana } else { Lang::Latin };
                let keys = if k == 1 {
                    kana_keys(&layouts, &romaji::romaji(&run))
                } else {
                    layouts.latin.keys_for(&run)
                };
                if k == 2 || render(&keys, Lang::Kana, &layouts) == run {
                    cases.push((
                        chars[..i].iter().collect(),
                        run,
                        chars[j..].iter().collect(),
                        own,
                    ));
                    found += 1;
                }
            }
            i = j.max(i + 1);
        }
        sentences += (found > 0) as usize;
    }
    if cases.is_empty() {
        return;
    }
    let settings = Settings {
        layouts,
        langs: Langs::of(&Lang::ALL),
        ..Settings::default()
    };
    for mode in Lang::ALL {
        for own in [Lang::Kana, Lang::Latin] {
            let (mut total, mut right) = (0u64, [0u64; 2]);
            let mut wrong: std::collections::HashMap<String, u64> = Default::default();
            for (before, run, after, _) in cases.iter().filter(|c| c.3 == own) {
                let keys = match own {
                    Lang::Kana => kana_keys(&layouts, &romaji::romaji(run)),
                    _ => layouts.latin.keys_for(run),
                };
                let cut = keys.len() / 2;
                let halved = format!("{}{PAUSE}{}", &keys[..cut], &keys[cut..]);
                total += 1;
                for (n, keys) in [&keys, &halved].into_iter().enumerate() {
                    let got = type_until(before.clone(), keys, after, mode, &settings, true);
                    if got.strip_prefix(before.as_str()) == Some(run.as_str()) {
                        right[n] += 1;
                    } else {
                        let end = ["pause", "halfway"][n];
                        let got = got
                            .strip_prefix(before.as_str())
                            .unwrap_or(&got)
                            .to_string();
                        if trace {
                            println!("  [{mode:?} {end}] {before}|{run}|{after} → {got}");
                        }
                        *wrong.entry(format!("{run} → {got} ({end})")).or_default() += 1;
                    }
                }
            }
            let kind = if own == Lang::Kana {
                "hiragana"
            } else {
                "Latin letters"
            };
            let pct = |n: u64| 100.0 * n as f64 / total.max(1) as f64;
            println!(
                "Japanese text, {mode:?} mode, en+ko+ja, {kind}: pause {:.2}%, paused halfway {:.2}% of {total}",
                pct(right[0]),
                pct(right[1]),
            );
            if !quiet {
                let mut wrong: Vec<_> = wrong.into_iter().collect();
                wrong.sort_by_key(|w| (std::cmp::Reverse(w.1), w.0.clone()));
                let list: Vec<String> = wrong
                    .iter()
                    .take(30)
                    .map(|(w, n)| format!("{w} ×{n}"))
                    .collect();
                println!("  {}", list.join(", "));
            }
        }
    }
}

/// Words put into the middle of real sentences: each sentence loses a word,
/// which is typed back between the text before and after it in every mode,
/// ended by a space or by a pause. "appended" types the same word with
/// nothing after it, to show what the text after the cursor costs or gives.
fn insert(path: &str, limit: usize, quiet: bool) {
    let data = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    });
    let layouts = eval_layouts();
    let trace = std::env::var_os("EVAL_TRACE").is_some();
    let syllable = prism_core::hangul::is_syllable;
    let letters = |s: &str| {
        s.split(' ').count() >= 4
            && !s.contains("  ")
            && s.chars()
                .all(|c| c == ' ' || c.is_ascii_alphabetic() || syllable(c))
    };
    let (mut english, mut korean, mut mixed) = (Vec::new(), Vec::new(), Vec::new());
    let lines: Vec<&str> = data.lines().collect();
    let step = (lines.len() / (limit * 40).max(1)).max(1);
    for line in lines.iter().step_by(step) {
        let s = line.split_once('\t').map_or(*line, |(_, s)| s);
        let s = s.trim().trim_end_matches('.');
        if !letters(s) {
            continue;
        }
        let ascii = s.chars().any(|c| c.is_ascii_alphabetic());
        let hangul = s.chars().any(syllable);
        let list = match (ascii, hangul) {
            (true, false) => &mut english,
            (false, true) => &mut korean,
            _ => &mut mixed,
        };
        if list.len() < limit {
            list.push(s);
        }
    }
    insert_japanese(&lines, step, limit, quiet);
    let sets = [
        ("en+ko", Langs::of(&[Lang::Latin, Lang::Hangul])),
        ("en+ko+ja", Langs::of(&Lang::ALL)),
    ];
    for (name, sentences) in [
        ("English", &english),
        ("Korean", &korean),
        ("Mixed", &mixed),
    ] {
        if sentences.is_empty() {
            continue;
        }
        for (set, langs) in sets {
            let settings = Settings {
                layouts,
                langs,
                ..Settings::default()
            };
            for mode in Lang::ALL.into_iter().filter(|&m| langs.has(m)) {
                if mode == Lang::Kana && name != "English" {
                    continue;
                }
                // Space, pause, appended.
                // Each for words of this mode's language, then of another.
                let mut right = [[0u64; 6]; 2];
                // Words long enough to cut in two.
                let mut cut_total = [0u64; 2];
                let mut damaged = [0u64; 2];
                let mut total = [0u64; 2];
                let mut wrong: [std::collections::HashMap<String, u64>; 2] = Default::default();
                for s in sentences.iter() {
                    let words: Vec<&str> = s.split(' ').collect();
                    let mut places = vec![0, words.len() / 2, words.len() - 2];
                    places.dedup();
                    for i in places {
                        let word = words[i];
                        let own = if word.chars().any(syllable) {
                            Lang::Hangul
                        } else {
                            Lang::Latin
                        };
                        // A token of both (AI가) is in no mode's own language.
                        let both = word.chars().any(|c| c.is_ascii()) && own == Lang::Hangul;
                        let k = (own != mode || both) as usize;
                        let mut before = words[..i].join(" ");
                        if i > 0 {
                            before.push(' ');
                        }
                        let rest = words[i + 1..].join(" ");
                        let keys = sentence_keys(word, &layouts);
                        total[k] += 1;
                        // The same word with a pause in the middle of it.
                        let cut = keys
                            .char_indices()
                            .nth(keys.chars().count() / 2)
                            .map_or(0, |(i, _)| i);
                        let halved = format!("{}{PAUSE}{}", &keys[..cut], &keys[cut..]);
                        // The word's end typed after its start already on
                        // screen, and its start typed in front of its end.
                        let chars: Vec<char> = word.chars().collect();
                        let (head, tail) = chars.split_at(chars.len() / 2);
                        let (head, tail): (String, String) =
                            (head.iter().collect(), tail.iter().collect());
                        let whole = (before.clone(), word.to_string());
                        let mut runs = vec![
                            (&whole, keys.clone(), rest.clone(), false),
                            (&whole, keys.clone(), format!(" {rest}"), true),
                            (&whole, keys.clone(), String::new(), false),
                            (&whole, halved, rest.clone(), false),
                        ];
                        let ends = (format!("{before}{head}"), tail.clone());
                        let starts = (before.clone(), head.clone());
                        if !head.is_empty() {
                            cut_total[k] += 1;
                            runs.push((&ends, sentence_keys(&tail, &layouts), rest.clone(), false));
                            runs.push((
                                &starts,
                                sentence_keys(&head, &layouts),
                                format!("{tail} {rest}"),
                                true,
                            ));
                        }
                        for (n, ((before, word), keys, after, pause)) in
                            runs.into_iter().enumerate()
                        {
                            let got =
                                type_until(before.clone(), &keys, &after, mode, &settings, pause);
                            match got.strip_prefix(before.as_str()) {
                                Some(got) if got.trim_end() == word => right[k][n] += 1,
                                Some(got) => {
                                    if n != 2 {
                                        let end = match n {
                                            0 => "space",
                                            1 => "pause",
                                            3 => "halfway",
                                            4 => "end",
                                            _ => "start",
                                        };
                                        *wrong[k]
                                            .entry(format!("{word} → {} ({end})", got.trim_end()))
                                            .or_default() += 1;
                                        if trace {
                                            println!(
                                                "  [{mode:?} {set} {end}] {before}|{word}|{after} → {got}"
                                            );
                                        }
                                    }
                                }
                                None => damaged[k] += 1,
                            }
                        }
                    }
                }
                for (k, kind) in ["own mode", "other mode"].into_iter().enumerate() {
                    if total[k] == 0 {
                        continue;
                    }
                    let pct = |n: u64| 100.0 * n as f64 / total[k] as f64;
                    let cut = |n: u64| 100.0 * n as f64 / cut_total[k].max(1) as f64;
                    println!(
                        "{name} text, {mode:?} mode, {set}, word of {kind}: space {:.2}%, pause {:.2}%, paused halfway {:.2}%, end of a word {:.2}%, start of a word {:.2}%, appended {:.2}% of {}; text before damaged {}",
                        pct(right[k][0]),
                        pct(right[k][1]),
                        pct(right[k][3]),
                        cut(right[k][4]),
                        cut(right[k][5]),
                        pct(right[k][2]),
                        total[k],
                        damaged[k],
                    );
                    if !quiet {
                        let mut wrong: Vec<_> = wrong[k].iter().collect();
                        wrong.sort_by_key(|w| (std::cmp::Reverse(*w.1), w.0.clone()));
                        let list: Vec<String> = wrong
                            .iter()
                            .take(30)
                            .map(|(w, n)| format!("{w} ×{n}"))
                            .collect();
                        println!("  {}", list.join(", "));
                    }
                }
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(at) = args.iter().position(|a| a == "--tutor") {
        let dir = args.get(at + 1).filter(|a| !a.starts_with("--"));
        if !tutor(dir.map(String::as_str), args.iter().any(|a| a == "--quiet")) {
            eprintln!("no vimtutor files found; pass their folder: eval --tutor DIR");
            std::process::exit(1);
        }
        return;
    }
    if args.iter().any(|a| a == "--readme") {
        readme(args.iter().any(|a| a == "--quiet"));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--insert") {
        let limit = args.get(i + 2).and_then(|n| n.parse().ok()).unwrap_or(1000);
        insert(&args[i + 1], limit, args.iter().any(|a| a == "--quiet"));
        return;
    }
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
    if let Some(i) = args.iter().position(|a| a == "--mixed") {
        let limit = args.get(i + 2).and_then(|n| n.parse().ok()).unwrap_or(2000);
        mixed(&args[i + 1], limit, args.iter().any(|a| a == "--quiet"));
        return;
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
    if let Some(i) = args.iter().position(|a| a == "--own") {
        let n = args.get(i + 1).and_then(|n| n.parse().ok()).unwrap_or(3000);
        own(n, args.iter().any(|a| a == "--quiet"));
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
        let layouts = eval_layouts();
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
    if let Some(i) = args.iter().position(|a| a == "--slips") {
        let n = args.get(i + 1).and_then(|n| n.parse().ok()).unwrap_or(1000);
        slips(n, args.iter().any(|a| a == "--quiet"));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--names") {
        let n = args.get(i + 1).and_then(|n| n.parse().ok()).unwrap_or(500);
        names(n, args.iter().any(|a| a == "--quiet"));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--late-shift") {
        let n = args.get(i + 1).and_then(|n| n.parse().ok()).unwrap_or(5000);
        late_shift(n, args.iter().any(|a| a == "--quiet"));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--pauses") {
        let n = args.get(i + 1).and_then(|n| n.parse().ok()).unwrap_or(2000);
        pauses(n, args.iter().any(|a| a == "--quiet"));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--paused") {
        let limit = args.get(i + 2).and_then(|n| n.parse().ok()).unwrap_or(200);
        paused(&args[i + 1], limit, args.iter().any(|a| a == "--quiet"));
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
    let combos = if layouts_chosen() {
        vec![eval_layouts()]
    } else {
        [
            (LatinLayout::Qwerty, KoreanLayout::Dubeolsik),
            (LatinLayout::Dvorak, KoreanLayout::Dubeolsik),
            (LatinLayout::ColemakDh, KoreanLayout::Sebeolsik390),
            (LatinLayout::Colemak, KoreanLayout::SebeolsikFinal),
        ]
        .into_iter()
        .map(|(latin, korean)| Layouts {
            latin,
            korean,
            kana: None,
        })
        .collect()
    };
    for layouts in combos {
        let (latin, korean) = (layouts.latin, layouts.korean);
        let pairs = |words: &[String], keys: &dyn Fn(&str) -> String| -> Vec<(String, String)> {
            words.iter().map(|w| (keys(w), w.clone())).collect()
        };
        let en_pairs = pairs(&en, &|w| latin.keys_for(w));
        let ko_pairs = pairs(&ko, &|w| typed_korean(korean, w));
        let ja_pairs = pairs(&ja, &|w| kana_keys(&layouts, &romaji::romaji(w)));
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
    readme(true);
    tutor(None, true);
    println!("Words wrongly converted in their own mode: {failures}");
}

/// The text of a Markdown file as people write it: paragraphs, list items,
/// and table cells, without code blocks, inline code (examples of keys typed
/// in the wrong mode), link targets, addresses, or emphasis marks.
fn markdown_text(md: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut fenced = false;
    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || trimmed.starts_with('<') || trimmed.starts_with("![") {
            continue;
        }
        // Table borders, then each cell on its own.
        if trimmed.starts_with('|') && trimmed.chars().all(|c| "|-: ".contains(c)) {
            continue;
        }
        for cell in trimmed.split('|') {
            let mut text = String::new();
            let mut rest = cell;
            // Inline code ends the text before it, like a line break.
            let mut pieces = Vec::new();
            while let Some(start) = rest.find('`') {
                text.push_str(&rest[..start]);
                pieces.push(std::mem::take(&mut text));
                rest = rest[start + 1..]
                    .find('`')
                    .map_or("", |end| &rest[start + 1 + end + 1..]);
            }
            text.push_str(rest);
            pieces.push(text);
            for piece in pieces {
                let piece = strip_markdown(&piece);
                if piece.split_whitespace().count() >= 2 {
                    out.push(piece);
                }
            }
        }
    }
    out
}

fn strip_markdown(s: &str) -> String {
    let mut s = s.trim().to_string();
    // [text](target) keeps the text.
    while let Some(open) = s.find("](") {
        let Some(close) = s[open..].find(')') else {
            break;
        };
        s.replace_range(open..open + close + 1, "");
    }
    let s = s.replace(['[', ']', '*'], "");
    let s = s.trim_start_matches('#').trim();
    let s = s
        .strip_prefix("- ")
        .unwrap_or(s)
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start_matches(". ");
    s.split_whitespace()
        .filter(|w| !w.contains("://") && !w.contains('/') && !w.contains('_'))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Splits text into runs that can be typed: Latin and Hangul with spaces and
/// ASCII punctuation. Anything else (kana, kanji, arrows) ends a run.
fn typable_runs(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_ascii_graphic() || c == ' ' || prism_core::hangul::is_syllable(c)))
        .map(|r| r.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|r| r.split(' ').count() >= 2 && r.chars().any(|c| c.is_alphabetic()))
        .collect()
}

/// Types runs of mixed text straight through from Latin and from Hangul
/// mode, and counts the words that come out as written, by their language.
fn type_runs(name: &str, runs: &[String], listed: usize) {
    let layouts = eval_layouts();
    let trace = std::env::var_os("EVAL_TRACE").is_some();
    // English, Korean, and tokens with both or neither (v2, API를, 100).
    let class = |w: &str| {
        let ko = w.chars().any(prism_core::hangul::is_syllable);
        let en = w.chars().any(|c| c.is_ascii_alphabetic());
        match (en, ko) {
            (true, false) => 0,
            (false, true) => 1,
            _ => 2,
        }
    };
    for (set, langs) in [
        ("en+ko", Langs::of(&[Lang::Latin, Lang::Hangul])),
        ("en+ko+ja", Langs::of(&Lang::ALL)),
    ] {
        let settings = Settings {
            layouts,
            langs,
            ..Settings::default()
        };
        for mode in [Lang::Latin, Lang::Hangul] {
            let (mut words, mut right) = ([0u64; 3], [0u64; 3]);
            let mut wrong: std::collections::HashMap<String, u64> = Default::default();
            for run in runs {
                let got = type_sentence(&sentence_keys(run, &layouts), mode, &settings);
                let got: Vec<&str> = got.split_whitespace().collect();
                let want: Vec<&str> = run.split_whitespace().collect();
                for w in &want {
                    words[class(w)] += 1;
                }
                if trace && got != want {
                    println!("  [{name} {mode:?} {set}] {run}\n    → {}", got.join(" "));
                }
                if got.len() != want.len() {
                    *wrong
                        .entry(format!("({} words for {})", got.len(), want.len()))
                        .or_default() += 1;
                    continue;
                }
                for (g, w) in got.iter().zip(&want) {
                    if g == w {
                        right[class(w)] += 1;
                    } else {
                        *wrong.entry(format!("{w} → {g}")).or_default() += 1;
                    }
                }
            }
            let (all, ok): (u64, u64) = (words.iter().sum(), right.iter().sum());
            let share = |i: usize| {
                if words[i] == 0 {
                    return "none".to_string();
                }
                format!(
                    "{} of {} ({:.2}%)",
                    right[i],
                    words[i],
                    100.0 * right[i] as f64 / words[i] as f64
                )
            };
            println!(
                "{name} typed from {mode:?} mode, {set}: {ok} of {all} words right ({:.2}%)",
                100.0 * ok as f64 / all.max(1) as f64
            );
            println!(
                "  English {}, Korean {}, other {}",
                share(0),
                share(1),
                share(2)
            );
            let mut wrong: Vec<_> = wrong.into_iter().collect();
            wrong.sort_by_key(|w| (std::cmp::Reverse(w.1), w.0.clone()));
            let list: Vec<String> = wrong
                .iter()
                .take(listed)
                .map(|(w, n)| format!("{w} ×{n}"))
                .collect();
            if !list.is_empty() {
                println!("  {}", list.join(", "));
            }
        }
    }
}

/// Types real sentences with everything in them, mixed scripts and
/// punctuation included (`scripts/gen-bench.py`), up to `limit` spread over
/// the file. Japanese sentences go through `insert_japanese`.
fn mixed(path: &str, limit: usize, quiet: bool) {
    let data = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        std::process::exit(1);
    });
    let lines: Vec<&str> = data.lines().filter(|l| !l.trim().is_empty()).collect();
    let step = (lines.len() / limit.max(1)).max(1);
    let kana = |c: char| ('\u{3041}'..='\u{30fa}').contains(&c);
    if lines.iter().take(20).any(|l| l.chars().any(kana)) {
        insert_japanese(&lines, step, limit, quiet);
        return;
    }
    let runs: Vec<String> = lines
        .iter()
        .step_by(step)
        .take(limit)
        .flat_map(|l| typable_runs(l))
        .collect();
    let name = std::path::Path::new(path)
        .file_name()
        .map_or(path.into(), |n| n.to_string_lossy());
    type_runs(&name, &runs, if quiet { 8 } else { 40 });
}

/// Types the READMEs as someone would write them, without watching the
/// mode: real mixed text, English, Korean, and Japanese. The Japanese one
/// goes through `insert_japanese`, since kanji can't be typed here.
fn readme(quiet: bool) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    for file in ["README.md", "README.ko.md"] {
        let Ok(md) = std::fs::read_to_string(format!("{root}/{file}")) else {
            continue;
        };
        let runs: Vec<String> = markdown_text(&md)
            .iter()
            .flat_map(|t| typable_runs(t))
            .collect();
        type_runs(file, &runs, if quiet { 8 } else { 40 });
    }
    if let Ok(md) = std::fs::read_to_string(format!("{root}/README.ja.md")) {
        println!("README.ja.md:");
        let text = markdown_text(&md);
        let lines: Vec<&str> = text.iter().map(String::as_str).collect();
        insert_japanese(&lines, 1, usize::MAX, quiet);
    }
}

/// The folder of Vim's tutor files: the one given, or the newest installed.
fn tutor_dir(given: Option<&str>) -> Option<std::path::PathBuf> {
    if let Some(dir) = given {
        return Some(dir.into());
    }
    let mut found: Vec<std::path::PathBuf> = ["/usr/share/vim", "/usr/local/share/vim"]
        .iter()
        .filter_map(|root| std::fs::read_dir(root).ok())
        .flat_map(|dir| dir.flatten().map(|e| e.path().join("tutor")))
        .filter(|p| p.is_dir())
        .collect();
    found.sort();
    found.pop()
}

/// Types vimtutor as installed with Vim (its files are read where they
/// are, never copied here: the Vim license is not one data may come from),
/// in English, Korean, and Japanese, without watching the mode. Its lines
/// mix prose with key names, commands, and words misspelled on purpose.
/// Returns false when no tutor is installed.
fn tutor(dir: Option<&str>, quiet: bool) -> bool {
    let Some(dir) = tutor_dir(dir) else {
        return false;
    };
    // Vim 9.1 and later, then the names before it.
    let read = |names: &[&str]| -> Option<(String, String)> {
        names.iter().find_map(|name| {
            let text = std::fs::read_to_string(dir.join(name)).ok()?;
            Some((name.to_string(), text))
        })
    };
    let files: Vec<(String, String)> = [
        &["tutor1", "tutor"][..],
        &["tutor2"],
        &["tutor1.ko", "tutor.ko.utf-8"],
        &["tutor2.ko"],
    ]
    .iter()
    .filter_map(|names| read(names))
    .collect();
    let japanese: Vec<(String, String)> = [&["tutor1.ja", "tutor.ja.utf-8"][..], &["tutor2.ja"]]
        .iter()
        .filter_map(|names| read(names))
        .collect();
    if files.is_empty() && japanese.is_empty() {
        return false;
    }
    for (name, text) in &files {
        let runs: Vec<String> = text.lines().flat_map(typable_runs).collect();
        type_runs(name, &runs, if quiet { 8 } else { 40 });
    }
    for (name, text) in &japanese {
        println!("{name}:");
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        insert_japanese(&lines, 1, usize::MAX, quiet);
    }
    true
}

/// Whether `EVAL_LATIN` or `EVAL_KOREAN` picks the layouts every benchmark types with.
fn layouts_chosen() -> bool {
    [
        "EVAL_LATIN",
        "EVAL_KOREAN",
        "EVAL_HANGUL_BASE",
        "EVAL_KANA_BASE",
    ]
    .iter()
    .any(|v| std::env::var_os(v).is_some())
}

/// The layouts benchmarks type with: QWERTY and 두벌식 unless `EVAL_LATIN`
/// or `EVAL_KOREAN` names a layout id (`dvorak`, `sebeolsik-390`).
/// `EVAL_HANGUL_BASE` names the layout fcitx5 gives fcitx5-hangul, when the
/// group's layout is not QWERTY (`gallium_rowstag`), `EVAL_KANA_BASE` the one it
/// gives mozc.
fn eval_layouts() -> Layouts {
    let pick = |name| std::env::var(name).ok();
    let base = pick("EVAL_HANGUL_BASE")
        .and_then(|id| latin_by_name(&id))
        .unwrap_or_default();
    Layouts {
        kana: pick("EVAL_KANA_BASE").and_then(|id| latin_by_name(&id)),
        latin: pick("EVAL_LATIN")
            .and_then(|id| latin_by_name(&id))
            .unwrap_or_default(),
        korean: pick("EVAL_KOREAN")
            .and_then(|id| korean_by_name(&id))
            .unwrap_or_default()
            .on(base),
    }
}

/// The keys that type romaji letters for a romaji engine.
fn kana_keys(layouts: &Layouts, text: &str) -> String {
    layouts.kana.unwrap_or(layouts.latin).keys_for(text)
}

/// A Latin layout by id (`dvorak`) or by XKB name (`gallium_rowstag`, `de(neo)`),
/// read from the user's maps or the system's.
fn latin_by_name(name: &str) -> Option<LatinLayout> {
    let layout = LatinLayout::from_id(name).or_else(|| {
        let config = std::env::var("XDG_CONFIG_HOME")
            .unwrap_or_else(|_| format!("{}/.config", std::env::var("HOME").unwrap_or_default()));
        let mut dirs = vec![format!("{config}/xkb")];
        // Layouts that packages add next to xkeyboard-config's own.
        let mut packages: Vec<String> = std::fs::read_dir("/usr/share/xkeyboard-config.d")
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path().to_string_lossy().into_owned())
            .collect();
        packages.sort();
        dirs.extend(packages);
        dirs.push("/usr/share/X11/xkb".into());
        let file = |n: &str| {
            dirs.iter()
                .find_map(|d| std::fs::read_to_string(format!("{d}/symbols/{n}")).ok())
        };
        prism_core::xkb::read(name, &file).map(LatinLayout::from_table)
    });
    // QWERTY in its place would look like a result.
    assert!(layout.is_some(), "no Latin layout is named {name}");
    layout
}
