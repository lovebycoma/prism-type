//! Translations for the settings window and popup. English text is the key,
//! so untranslated text falls back to English.

use std::collections::HashMap;
use std::sync::OnceLock;

static KOREAN: OnceLock<bool> = OnceLock::new();

/// Picks the language: `auto` follows the locale, or `en` / `ko`.
pub fn init(setting: &str) {
    let korean = match setting.trim() {
        "ko" => true,
        "en" => false,
        _ => ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|v| std::env::var(v).ok())
            .find(|v| !v.is_empty())
            .is_some_and(|v| v.starts_with("ko")),
    };
    let _ = KOREAN.set(korean);
}

fn table() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| KO.iter().copied().collect())
}

/// Translates a piece of interface text.
pub fn t(text: &str) -> &str {
    if !KOREAN.get().copied().unwrap_or(false) {
        return text;
    }
    table().get(text).copied().unwrap_or(text)
}

/// Translates a template and fills its `{}` with `arg`.
pub fn tf(template: &str, arg: &str) -> String {
    t(template).replacen("{}", arg, 1)
}

const KO: &[(&str, &str)] = &[
    (r#"Troubleshooting"#, r#"문제 해결"#),
    (r#"Debug log"#, r#"디버그 기록"#),
    (
        r#"Records keys and actions in {}. It contains what you type; turn it off when done."#,
        r#"키와 동작을 {}에 기록합니다. 입력한 내용이 담기므로 다 쓰면 끄세요."#,
    ),
    (r#"Recorded log"#, r#"기록된 내용"#),
    (r#"Empty."#, r#"비어 있습니다."#),
    (
        r#"{} KB. Copy adds the version and desktop, for an issue report."#,
        r#"{} KB. 복사하면 버전과 데스크톱 정보가 함께 담겨 이슈에 바로 붙일 수 있습니다."#,
    ),
    (r#"Clear"#, r#"지우기"#),
    (r#"Debug log copied"#, r#"디버그 기록을 복사했습니다"#),
    (r#"Debug log cleared"#, r#"디버그 기록을 지웠습니다"#),
    (
        r#"Could not clear the debug log: {}"#,
        r#"디버그 기록을 지우지 못했습니다: {}"#,
    ),
    (
        r#"Could not read the debug log: {}"#,
        r#"디버그 기록을 읽지 못했습니다: {}"#,
    ),
    (r#"Reset settings"#, r#"설정 초기화"#),
    (
        r#"Puts every setting back to its default. Models, downloaded files, and learned words stay. Takes effect when you save."#,
        r#"모든 설정을 기본값으로 되돌립니다. 모델, 내려받은 파일, 학습한 단어는 그대로 둡니다. 저장하면 적용됩니다."#,
    ),
    (r#"Add profile"#, r#"프로필 추가"#),
    (r#"Default profile"#, r#"기본 프로필"#),
    (r#"Features"#, r#"기능"#),
    (r#"Delete profile"#, r#"프로필 삭제"#),
    (
        r#"Apps use profiles in Apps."#,
        r#"앱별 프로필은 앱별 설정에서 정합니다."#,
    ),
    (
        r#"Lists this profile's presets"#,
        r#"이 프로필의 프리셋을 보여 줍니다"#,
    ),
    (
        r#"A preset can pick its own model"#,
        r#"프리셋마다 다른 모델을 고를 수도 있습니다"#,
    ),
    (r#"Shared by all profiles"#, r#"모든 프로필 공통"#),
    (r#"Background service"#, r#"백그라운드 서비스"#),
    (
        r#"Programs are matched by the name fcitx5 reports, as a regular expression over the whole name, ignoring case: firefox, org\.gnome\..*, code|codium. Some Wayland apps report no name; for those, the default profile applies."#,
        r#"프로그램은 fcitx5가 알려 주는 이름 전체를 대소문자 구분 없이 정규 표현식으로 비교합니다: firefox, org\.gnome\..*, code|codium. 이름을 알려 주지 않는 일부 Wayland 앱에는 기본 프로필이 적용됩니다."#,
    ),
    (r#"English"#, r#"영어"#),
    (r#"Korean"#, r#"한국어"#),
    (r#"Japanese"#, r#"일본어"#),
    (
        r#"Config error, showing defaults: {}"#,
        r#"설정 파일 오류로 기본값을 보여 줍니다: {}"#,
    ),
    (
        r#"Every {} needs a name."#,
        r#"모든 {}에 이름이 필요합니다."#,
    ),
    (r#"Two are named "{}"."#, r#""{}" 이름이 두 개 있습니다."#),
    (
        r#""off" is reserved; pick another profile name."#,
        r#""off"는 예약된 이름입니다. 다른 프로필 이름을 고르세요."#,
    ),
    (r#"Saved"#, r#"저장했습니다"#),
    (r#"Not saved: {}"#, r#"저장하지 못했습니다: {}"#),
    (r#"General"#, r#"일반"#),
    (
        r#"Prism Type fixes text typed in the wrong input mode and runs writing presets."#,
        r#"Prism Type은 잘못된 입력 모드로 친 글을 고치고, 글쓰기 프리셋을 실행합니다."#,
    ),
    (r#"Enable Prism Type"#, r#"Prism Type 사용"#),
    (
        r#"Turns everything off inside fcitx5. Also in fcitx5's addon settings."#,
        r#"fcitx5 안에서 모든 기능을 끕니다. fcitx5 애드온 설정에서도 바꿀 수 있습니다."#,
    ),
    (r#"Profile"#, r#"프로필"#),
    (
        r#"Used everywhere, unless an app has its own"#,
        r#"앱별 설정이 없는 모든 곳에 쓰입니다"#,
    ),
    (r#"Features in this profile"#, r#"이 프로필의 기능"#),
    (r#"Writing assistant"#, r#"글쓰기 도우미"#),
    (
        r#"Presets on selected text, with hotkeys"#,
        r#"선택한 글에 단축키로 프리셋 실행"#,
    ),
    (r#"Auto-conversion"#, r#"자동 변환"#),
    (
        r#"Fix words typed in the wrong input mode"#,
        r#"잘못된 입력 모드로 친 단어 고치기"#,
    ),
    (r#"Languages"#, r#"언어"#),
    (
        r#"Auto-conversion works between the input methods in your fcitx5 group. Languages without one are never loaded."#,
        r#"자동 변환은 fcitx5 입력기 그룹에 있는 입력기 사이에서 동작합니다. 입력기가 없는 언어는 불러오지 않습니다."#,
    ),
    (r#"in use"#, r#"사용 중"#),
    (r#"off: add {}"#, r#"꺼짐: {}을(를) 추가하세요"#),
    (r#"Appearance"#, r#"화면"#),
    (r#"Language of this window"#, r#"이 창의 언어"#),
    (
        r#"Applies after reopening the window"#,
        r#"창을 다시 열면 적용됩니다"#,
    ),
    (r#"Automatic"#, r#"자동"#),
    (r#"Profiles"#, r#"프로필"#),
    (
        r#"A profile decides what Prism Type does. Pick one for everything, and others for single apps."#,
        r#"프로필은 Prism Type이 무엇을 할지 정합니다. 전체에 쓸 프로필 하나와, 앱마다 쓸 프로필을 고를 수 있습니다."#,
    ),
    (r#"Add"#, r#"추가"#),
    (r#"Local"#, r#"로컬"#),
    (r#"OpenAI-compatible API"#, r#"OpenAI 호환 API"#),
    (r#"Claude-compatible API"#, r#"Claude 호환 API"#),
    (r#"Gemini-compatible API"#, r#"Gemini 호환 API"#),
    (
        r#"Each API works with any service that speaks it: change the base URL, for example to Mistral or OpenRouter for the OpenAI-compatible API."#,
        r#"각 API는 같은 방식을 쓰는 서비스라면 어디든 쓸 수 있습니다. Base URL만 바꾸세요. 예: OpenAI 호환 API로 Mistral, OpenRouter 사용."#,
    ),
    (
        r#"Learned from your typing and kept only in {}."#,
        r#"입력한 글에서 배우며 {}에만 저장됩니다."#,
    ),
    (r#"(sentence start)"#, r#"(문장 시작)"#),
    (r#"Forget all"#, r#"모두 지우기"#),
    (r#"Refresh"#, r#"새로 고침"#),
    (r#"Convert when you pause"#, r#"기다리면 변환"#),
    (
        r#"A pause in typing counts like Space or a period"#,
        r#"입력을 잠시 멈추면 스페이스나 마침표를 친 것처럼 변환합니다"#,
    ),
    (r#"Pause (ms)"#, r#"기다리는 시간(ms)"#),
    (r#"Download any GGUF model"#, r#"원하는 GGUF 모델 내려받기"#),
    (
        r#"A direct https:// link to a .gguf file."#,
        r#".gguf 파일로 바로 가는 https:// 링크를 넣으세요."#,
    ),
    (
        r#"Paused. Download it again to resume."#,
        r#"멈췄습니다. 다시 내려받으면 이어 받습니다."#,
    ),
    (
        r#"Names and terms in no dictionary that you keep typing. Stored only on this computer."#,
        r#"사전에 없는 이름이나 용어를 계속 쓰면 배웁니다. 이 컴퓨터에만 저장됩니다."#,
    ),
    (r#"Learn after this many uses"#, r#"이만큼 쓰면 배우기"#),
    (r#"Add a word"#, r#"단어 추가"#),
    (
        r#"Known at once, in the language you pick"#,
        r#"고른 언어의 단어로 바로 인식합니다"#,
    ),
    (r#"added"#, r#"직접 추가"#),
    (
        r#"What this profile does. Apps can each use a different profile."#,
        r#"이 프로필에서 쓸 기능입니다. 앱마다 다른 프로필을 쓸 수 있습니다."#,
    ),
    (r#"In the {} profile"#, r#"{} 프로필"#),
    (
        r#"Models, model files, and the background service, shared by all profiles."#,
        r#"모델, 모델 파일, 백그라운드 서비스입니다. 모든 프로필이 함께 씁니다."#,
    ),
    (r#"Learning ({})"#, r#"배우는 중 ({})"#),
    (r#"None yet."#, r#"아직 없습니다."#),
    (r#"CLI tool"#, r#"CLI 도구"#),
    (
        r#"Use an AI tool you're signed in to, such as Vibe or Claude Code with your subscription, without an API key. {prompt} is replaced by the prompt; without it, the prompt goes to the tool's input."#,
        r#"로그인해 둔 AI 도구를 API 키 없이 씁니다(예: 구독으로 쓰는 Vibe, Claude Code). {prompt} 자리에 프롬프트가 들어가고, 없으면 도구의 입력으로 보냅니다."#,
    ),
    (r#"Command"#, r#"명령"#),
    (r#"Word"#, r#"단어"#),
    (r#"AI"#, r#"AI"#),
    (r#"Word suggestions"#, r#"단어 추천"#),
    (
        r#"After a space and a pause, the words you often type next"#,
        r#"띄어쓰기 후 잠시 멈추면, 다음에 자주 쓰는 단어를 보여 줍니다"#,
    ),
    (r#"Wait before suggesting (ms)"#, r#"추천 전 대기 시간(ms)"#),
    (r#"Suggestions"#, r#"추천 개수"#),
    (r#"Insert the first suggestion"#, r#"첫 추천 넣기"#),
    (
        r#"Alt+1 to Alt+9 pick any suggestion"#,
        r#"Alt+1~Alt+9로 원하는 추천을 고릅니다"#,
    ),
    (r#"Learned word pairs"#, r#"학습한 단어 쌍"#),
    (
        r#"Learned from your typing; they stay on this computer"#,
        r#"입력에서 배우며, 이 컴퓨터에만 저장됩니다"#,
    ),
    (r#"Forget"#, r#"지우기"#),
    (
        r#"Pairs conversion switches between, in both directions. A pair needs both input methods in your fcitx5 group."#,
        r#"서로 바꿔 줄 언어 쌍입니다(양방향). 두 입력기가 모두 fcitx5 그룹에 있어야 합니다."#,
    ),
    (r#"English ↔ Korean"#, r#"영어 ↔ 한국어"#),
    (r#"English ↔ Japanese"#, r#"영어 ↔ 일본어"#),
    (r#"Korean ↔ Japanese"#, r#"한국어 ↔ 일본어"#),
    (r#"Profile {}"#, r#"프로필 {}"#),
    (r#"Remove"#, r#"삭제"#),
    (r#"★ is used everywhere"#, r#"★ 표시는 전체에 쓰는 프로필"#),
    (r#"Name"#, r#"이름"#),
    (r#"On"#, r#"켜기"#),
    (r#"Convert while typing"#, r#"치는 중에 변환"#),
    (
        r#"Before the word ends, once the other language is clear"#,
        r#"다른 언어가 분명해지면 단어가 끝나기 전에"#,
    ),
    (
        r#"Keys before converting mid-word"#,
        r#"단어 중간 변환 전 최소 키 수"#,
    ),
    (r#"Convert when pressing Enter"#, r#"Enter를 누를 때 변환"#),
    (r#"Leave code alone"#, r#"코드는 건드리지 않기"#),
    (r#"build.sh, v2, URLs"#, r#"build.sh, v2, URL"#),
    (r#"Undo with the language key"#, r#"언어 키로 되돌리기"#),
    (
        r#"한/영 or your fcitx5 trigger key right after a conversion"#,
        r#"변환 직후 한/영 키나 fcitx5 전환 키"#,
    ),
    (r#"Expand snippets"#, r#"스니펫 펼치기"#),
    (r#"Fields"#, r#"입력란"#),
    (r#"Learned from typing"#, r#"입력에서 배운 단어"#),
    (r#"Learn words I type"#, r#"입력한 단어 배우기"#),
    (r#"Known words ({})"#, r#"아는 단어 ({})"#),
    (r#"Nothing learned yet."#, r#"아직 배운 단어가 없습니다."#),
    (r#"Show what changed"#, r#"바뀐 내용 보여 주기"#),
    (
        r#"A brief note at the cursor after each conversion"#,
        r#"변환할 때마다 커서 옆에 잠깐 표시"#,
    ),
    (
        r#"Turn conversion off in these fields. Apps say what a field is for; snippets still work."#,
        r#"이런 입력란에서는 변환하지 않습니다. 입력란 종류는 앱이 알려 주며, 스니펫은 그대로 동작합니다."#,
    ),
    (r#"Email addresses"#, r#"이메일 주소"#),
    (
        r#"Numbers, phone numbers, dates, and times"#,
        r#"숫자, 전화번호, 날짜, 시간"#,
    ),
    (r#"Web addresses"#, r#"웹 주소"#),
    (r#"Terminals"#, r#"터미널"#),
    (r#"Names"#, r#"이름"#),
    (
        r#"Short names that expand to saved text"#,
        r#"짧은 이름을 저장한 글로 펼치기"#,
    ),
    (
        r#"Type {}name, then Space or Enter"#,
        r#"{}이름을 치고 스페이스나 엔터"#,
    ),
    (
        r#"One character typed before the name"#,
        r#"이름 앞에 치는 글자 하나"#,
    ),
    (r#"Your snippets"#, r#"내 스니펫"#),
    (r#"No snippets yet."#, r#"아직 스니펫이 없습니다."#),
    (r#"Add a snippet"#, r#"스니펫 추가"#),
    (r#"name, such as sig"#, r#"이름 (예: sig, 서명)"#),
    (r#"Text to insert"#, r#"넣을 글"#),
    (
        r#"A snippet with this name exists."#,
        r#"같은 이름의 스니펫이 있습니다."#,
    ),
    (r#"Date and time"#, r#"날짜와 시간"#),
    (
        r#"Put these in a snippet's text:"#,
        r#"스니펫 글에 넣으면 바뀝니다:"#,
    ),
    (
        r#"yyyy year · M or MM month · d or dd day · H or HH hour · h or hh 12-hour hour · m or mm minutes after an hour, otherwise the month · s or ss seconds · AM/PM · 오전/오후 · ddd or dddd weekday · aaa or aaaa 요일. Text in 'single quotes' stays as written."#,
        r#"yyyy 연도 · M, MM 월 · d, dd 일 · H, HH 시(24시간) · h, hh 시(12시간) · m, mm 시 뒤에서는 분, 그 밖에는 월 · s, ss 초 · AM/PM · 오전/오후 · ddd, dddd 영어 요일 · aaa, aaaa 요일. '작은따옴표' 안의 글은 그대로 나옵니다."#,
    ),
    (r#"Offer every preset"#, r#"모든 프리셋 사용"#),
    (r#"Presets"#, r#"프리셋"#),
    (
        r#"A preset fills its prompt with your text and sends it to a model."#,
        r#"프리셋은 프롬프트에 글을 채워 모델에 보냅니다."#,
    ),
    (r#"Palette shortcut"#, r#"팔레트 단축키"#),
    (
        r#"Lists the presets the app's profile offers"#,
        r#"앱의 프로필에서 쓸 수 있는 프리셋을 보여 줍니다"#,
    ),
    (r#"Show results"#, r#"결과 표시"#),
    (
        r#"Next to the cursor uses the input method's candidate window"#,
        r#"커서 옆은 입력기 후보 창을 씁니다"#,
    ),
    (r#"In a window"#, r#"창으로"#),
    (r#"Next to the cursor"#, r#"커서 옆에"#),
    (r#"Now {}"#, r#"현재 {}"#),
    (r#"Your presets"#, r#"내 프리셋"#),
    (r#"Preset {}"#, r#"프리셋 {}"#),
    (r#"Duplicate"#, r#"복제"#),
    (r#"{} copy"#, r#"{} 사본"#),
    (r#"Restore defaults"#, r#"기본값으로 되돌리기"#),
    (r#"No presets"#, r#"프리셋이 없습니다"#),
    (r#"Result"#, r#"결과"#),
    (r#"Shortcut"#, r#"단축키"#),
    (r#"Model"#, r#"모델"#),
    (r#"Prompt"#, r#"프롬프트"#),
    (
        r#"Placeholders: {{text}}, {{language}} (of the text), {{your_language}}"#,
        r#"자리표시자: {{text}}, {{language}} (글의 언어), {{your_language}}"#,
    ),
    (r#"Never change these terms"#, r#"바꾸지 않을 용어"#),
    (
        r#"One per line, such as product names"#,
        r#"한 줄에 하나씩, 예: 제품 이름"#,
    ),
    (r#"Advanced"#, r#"고급"#),
    (r#"Common prompt"#, r#"공통 프롬프트"#),
    (r#"Restore default"#, r#"기본값으로"#),
    (
        r#"Sent with every preset, before the preset's own prompt."#,
        r#"모든 프리셋에 프리셋 프롬프트보다 먼저 함께 보냅니다."#,
    ),
    (
        r#"Explain changes ({{original}} is the text before the change)"#,
        r#"변경 설명 ({{original}}은 바뀌기 전 글)"#,
    ),
    (r#"Models"#, r#"모델"#),
    (r#"Model files"#, r#"모델 파일"#),
    (r#"Type"#, r#"종류"#),
    (r#"File"#, r#"파일"#),
    (r#"model"#, r#"모델"#),
    (r#"No models yet"#, r#"아직 모델 없음"#),
    (
        r#"No models yet. Add one for presets to use."#,
        r#"아직 모델이 없습니다. 프리셋이 쓸 모델을 추가하세요."#,
    ),
    (
        r#"Download or copy .gguf files in Model files below."#,
        r#".gguf 파일은 아래 모델 파일에서 내려받거나 복사해 넣으면 됩니다."#,
    ),
    (r#"No model files yet."#, r#"아직 모델 파일이 없습니다."#),
    (r#"First model ({})"#, r#"첫 번째 모델 ({})"#),
    (r#"{} (missing)"#, r#"{} (없음)"#),
    (r#"Default model for presets"#, r#"프리셋 기본 모델"#),
    (
        r#".gguf files in {} show up here, downloaded or copied in."#,
        r#"{}에 있는 .gguf 파일이 여기 나옵니다. 내려받거나 직접 넣어도 됩니다."#,
    ),
    (r#"llama.cpp server"#, r#"llama.cpp 서버"#),
    (r#"Server program"#, r#"서버 프로그램"#),
    (r#"Context size"#, r#"컨텍스트 크기"#),
    (r#"GPU layers"#, r#"GPU 레이어"#),
    (r#"Threads (0 = automatic)"#, r#"스레드 (0 = 자동)"#),
    (r#"Unload after idle (minutes)"#, r#"쉬면 내리기 (분)"#),
    (r#"Extra arguments"#, r#"추가 인자"#),
    (r#"API key"#, r#"API 키"#),
    (r#"or set ${}"#, r#"또는 ${} 설정"#),
    (r#"Base URL"#, r#"기본 URL"#),
    (r#"None"#, r#"없음"#),
    (r#"Fetch the list first."#, r#"먼저 목록을 받아 오세요."#),
    (r#"Fetch models"#, r#"모델 목록 받기"#),
    (r#"Enter an API key first"#, r#"먼저 API 키를 넣으세요"#),
    (r#"Extra request JSON"#, r#"요청에 더할 JSON"#),
    (r#"Generation"#, r#"생성"#),
    (r#"Strict reply format"#, r#"엄격한 응답 형식"#),
    (
        r#"Models must answer as JSON, so a confused model can't add chatter. Turn off for models that reject it."#,
        r#"모델이 JSON으로만 답하게 해서 헷갈린 모델이 군말을 붙이지 못하게 합니다. 지원하지 않는 모델이면 끄세요."#,
    ),
    (r#"Temperature"#, r#"온도"#),
    (r#"Max output tokens"#, r#"최대 출력 토큰"#),
    (r#"Max input characters"#, r#"최대 입력 글자 수"#),
    (
        r#"Stop the background service after idle (minutes)"#,
        r#"쉬면 백그라운드 서비스 끄기 (분)"#,
    ),
    (r#"0 keeps it running"#, r#"0이면 계속 실행"#),
    (r#"Retry"#, r#"다시 시도"#),
    (r#"Cancel"#, r#"취소"#),
    (r#"Downloaded"#, r#"받음"#),
    (r#"Really delete"#, r#"정말 삭제"#),
    (r#"Keep"#, r#"유지"#),
    (r#"Delete"#, r#"삭제"#),
    (r#"{} so far"#, r#"{} 받음"#),
    (r#"Resume"#, r#"이어 받기"#),
    (r#"Download"#, r#"내려받기"#),
    (r#"Using a custom file: {}"#, r#"직접 지정한 파일 사용: {}"#),
    (
        r#"Paused. Resume later."#,
        r#"멈췄습니다. 나중에 이어 받을 수 있습니다."#,
    ),
    (
        r#"Words typed in the wrong input mode are fixed as you type. Profiles decide where it runs and how."#,
        r#"잘못된 입력 모드로 친 단어를 치는 동안 고칩니다. 어디서 어떻게 동작할지는 프로필이 정합니다."#,
    ),
    (r#"Pause/resume shortcut"#, r#"일시 정지·재개 단축키"#),
    (
        r#"Undos before a word is left alone"#,
        r#"이만큼 되돌리면 그 단어는 변환하지 않기"#,
    ),
    (r#"Keyboard layouts"#, r#"자판"#),
    (r#"English layout"#, r#"영문 자판"#),
    (r#"Korean layout"#, r#"한글 자판"#),
    (
        r#"Japanese uses romaji on the English layout."#,
        r#"일본어는 영문 자판의 로마자 입력을 씁니다."#,
    ),
    (r#"Try it"#, r#"시험해 보기"#),
    (
        r#"Type keys as if in English mode"#,
        r#"영문 모드에서 치듯이 입력하세요"#,
    ),
    (r#"Snippets"#, r#"스니펫"#),
    (r#"Prefix"#, r#"접두사"#),
    (r#"Learned words"#, r#"학습한 단어"#),
    (
        r#"Words you add win when a word reads well in two languages, unless the words before or after it clearly say otherwise."#,
        r#"두 언어로 모두 읽히는 단어는 여기 추가한 언어를 우선합니다. 다만 앞뒤 단어가 분명히 다른 언어라면 그쪽을 따릅니다."#,
    ),
    (
        r#"Write the word the way it should end up: 뜸, github, ありがとう."#,
        r#"최종적으로 보일 모습대로 쓰세요: 뜸, github, ありがとう."#,
    ),
    (
        r#"Left alone after undos ({})"#,
        r#"되돌려서 변환하지 않는 단어 ({})"#,
    ),
    (r#"Never convert these words"#, r#"변환하지 않을 단어"#),
    (r#"One per line"#, r#"한 줄에 하나씩"#),
    (r#"Apps"#, r#"앱별 설정"#),
    (
        r#"Matching programs use their own profile, or nothing at all."#,
        r#"일치하는 프로그램은 자기 프로필을 쓰거나, 아무것도 하지 않습니다."#,
    ),
    (
        r#"Programs are matched by the name fcitx5 reports, as a regular expression over the whole name, ignoring case: firefox, org\.gnome\..*, code|codium. Some Wayland apps report no name; for those, the global profile applies."#,
        r#"프로그램은 fcitx5가 알려 주는 이름 전체를 대소문자 구분 없이 정규 표현식으로 비교합니다: firefox, org\.gnome\..*, code|codium. 이름을 알려 주지 않는 일부 Wayland 앱에는 전체 프로필이 적용됩니다."#,
    ),
    (r#"Program"#, r#"프로그램"#),
    (r#"program or pattern"#, r#"프로그램 이름이나 패턴"#),
    (
        r#"Not a valid pattern; matching the exact name"#,
        r#"올바른 패턴이 아니라서 이름 그대로 비교합니다"#,
    ),
    (r#"Add program"#, r#"프로그램 추가"#),
    (
        r#"Free and open source under the MIT license."#,
        r#"MIT 라이선스의 자유 오픈 소스 소프트웨어입니다."#,
    ),
    (
        r#"Conversion and local models run entirely on this computer. Nothing is collected."#,
        r#"변환과 로컬 모델은 모두 이 컴퓨터에서 동작합니다. 아무것도 수집하지 않습니다."#,
    ),
    (r#"Files"#, r#"파일"#),
    (r#"Settings"#, r#"설정"#),
    (r#"Data"#, r#"데이터"#),
    (r#"Runtime"#, r#"실행 중 파일"#),
    (r#"Remove everything"#, r#"모두 지우기"#),
    (
        r#"Deletes settings, learned words, and downloaded models. Program files are removed by your package manager or `prism-type uninstall`."#,
        r#"설정, 학습한 단어, 내려받은 모델을 지웁니다. 프로그램 파일은 패키지 관리자나 `prism-type uninstall`로 지웁니다."#,
    ),
    (r#"I understand"#, r#"이해했습니다"#),
    (
        r#"Delete all Prism Type data"#,
        r#"Prism Type 데이터 모두 지우기"#,
    ),
    (r#"All data deleted."#, r#"모든 데이터를 지웠습니다."#),
    (r#"Off"#, r#"끄기"#),
    (r#"Default"#, r#"기본"#),
    (r#"Automatic (from fcitx5)"#, r#"자동 (fcitx5 설정)"#),
    (r#"Unsaved changes"#, r#"저장하지 않은 변경"#),
    (r#"Save"#, r#"저장"#),
    (r#"Revert"#, r#"되돌리기"#),
    (r#"Error"#, r#"오류"#),
    (r#"Working…"#, r#"작업 중…"#),
    (r#"✓ No changes needed"#, r#"✓ 고칠 것이 없습니다"#),
    (
        r#"Click a change to accept or reject it."#,
        r#"바뀐 부분을 눌러 받아들이거나 거절하세요."#,
    ),
    (r#"Click to keep the original"#, r#"눌러서 원래대로"#),
    (r#"Click to accept"#, r#"눌러서 받아들이기"#),
    (r#"Apply"#, r#"적용"#),
    (r#"Copy"#, r#"복사"#),
    (r#"Explain changes"#, r#"변경 설명"#),
    (r#"Close"#, r#"닫기"#),
    (
        r#"Type or paste text, then pick a preset"#,
        r#"글을 입력하거나 붙여 넣고 프리셋을 고르세요"#,
    ),
    (r#"Run"#, r#"실행"#),
    (
        r#"Pick a preset above (Alt+1…9)."#,
        r#"위에서 프리셋을 고르세요 (Alt+1…9)."#,
    ),
    (r#"Original"#, r#"원문"#),
    (r#"Press keys…"#, r#"키를 누르세요…"#),
    (r#"Not set"#, r#"지정 안 함"#),
    (r#"About"#, r#"정보"#),
    (r#"Show changes"#, r#"변경 표시"#),
    (r#"Replace text"#, r#"글 바꾸기"#),
    (r#"Answer only"#, r#"답변만"#),
    (r#"a keyboard layout"#, r#"키보드 자판"#),
    (r#"fcitx5-hangul"#, r#"fcitx5-hangul"#),
    (r#"preset"#, r#"프리셋"#),
    (r#"profile"#, r#"프로필"#),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for (en, _) in KO {
            assert!(seen.insert(en), "{en}");
        }
    }
}
