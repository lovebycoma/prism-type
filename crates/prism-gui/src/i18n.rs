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
    (r#"AI"#, r#"AI"#),
    (r#"Added"#, r#"추가됨"#),
    (
        r#"Adds the selected text or the current line to ~/notes.md."#,
        r#"선택한 글이나 지금 줄을 ~/notes.md에 덧붙입니다."#,
    ),
    (r#"Ask AI anywhere"#, r#"어디서나 AI에게 묻기"#),
    (r#"Calculate"#, r#"계산"#),
    (
        r#"Cannot save the secrets: {}"#,
        r#"비밀 값을 저장할 수 없습니다: {}"#,
    ),
    (r#"Default model"#, r#"기본 모델"#),
    (r#"Home Assistant script"#, r#"Home Assistant 스크립트"#),
    (r#"Look up a word"#, r#"단어 찾기"#),
    (r#"Needs the secrets {}"#, r#"필요한 비밀 값: {}"#),
    (r#"Only run it"#, r#"실행만"#),
    (
        r#"Posts the selected text or the current line to the address in WEBHOOK_URL (Slack, Discord, ntfy, n8n)."#,
        r#"선택한 글이나 지금 줄을 WEBHOOK_URL 주소로 보냅니다 (Slack, Discord, ntfy, n8n)."#,
    ),
    (r#"Recipes"#, r#"레시피"#),
    (r#"Save to notes"#, r#"메모에 저장"#),
    (r#"Secrets"#, r#"비밀 값"#),
    (r#"Send to a webhook"#, r#"웹훅으로 보내기"#),
    (
        r#"Shows the dictionary entry of the selected word next to the cursor, with sdcv and a StarDict dictionary."#,
        r#"선택한 단어의 사전 항목을 커서 옆에 보여 줍니다. sdcv와 StarDict 사전이 필요합니다."#,
    ),
    (r#"Translate offline"#, r#"오프라인 번역"#),
    (
        r#"Translates Korean into English on this computer with argos-translate and its ko→en package; change -f and -t for other languages."#,
        r#"argos-translate와 ko→en 패키지로 이 컴퓨터에서 한국어를 영어로 번역합니다. 다른 언어는 -f와 -t를 바꾸세요."#,
    ),
    (r#"Typed"#, r#"입력"#),
    (
        r#"Values such as tokens and webhook addresses, kept apart from the settings in a file only you can read. Commands get them as environment variables ($NAME). Every profile shares them."#,
        r#"토큰이나 웹훅 주소 같은 값으로, 설정과 따로 나만 읽을 수 있는 파일에 둡니다. 명령은 환경 변수($NAME)로 받습니다. 모든 프로필이 함께 씁니다."#,
    ),
    (r#"value"#, r#"값"#),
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
    (r#"Background service"#, r#"백그라운드 서비스"#),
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
    (
        r#"Could not open the browser: {}"#,
        r#"브라우저를 열 수 없습니다: {}"#,
    ),
    (r#"Not saved: {}"#, r#"저장하지 못했습니다: {}"#),
    (r#"General"#, r#"일반"#),
    (r#"Enable Prism Type"#, r#"Prism Type 사용"#),
    (
        r#"Turns everything off inside fcitx5. Also in fcitx5's addon settings."#,
        r#"fcitx5 안에서 모든 기능을 끕니다. fcitx5 애드온 설정에서도 바꿀 수 있습니다."#,
    ),
    (r#"Profile"#, r#"프로필"#),
    (r#"Auto-conversion"#, r#"자동 변환"#),
    (
        r#"Fix words typed in the wrong input mode"#,
        r#"잘못된 입력 모드로 친 단어 고치기"#,
    ),
    (r#"Languages"#, r#"언어"#),
    (
        r#"Auto-conversion works between the input methods in your fcitx5 group. One shown in gray is not in the group, so its language is off and never loaded."#,
        r#"fcitx5 그룹에 있는 입력기 사이에서 자동 변환합니다. 회색으로 보이는 입력기는 그룹에 없어서 그 언어는 꺼져 있고 불러오지도 않습니다."#,
    ),
    (r#"Appearance"#, r#"화면"#),
    (r#"Language of this window"#, r#"이 창의 언어"#),
    (
        r#"Applies after reopening the window"#,
        r#"창을 다시 열면 적용됩니다"#,
    ),
    (r#"Automatic"#, r#"자동"#),
    (r#"Add"#, r#"추가"#),
    (r#"Local"#, r#"로컬"#),
    (r#"(sentence start)"#, r#"(문장 시작)"#),
    (r#"Forget all"#, r#"모두 지우기"#),
    (r#"Input method"#, r#"입력기"#),
    (r#"Show the input mode"#, r#"입력 모드 표시"#),
    (
        r#"A, 한, or あ at the cursor when you come into a field and when you type again after a long pause"#,
        r#"입력란에 들어올 때와 한참 쉬었다가 다시 칠 때 커서 옆에 A, 한, あ를 보여 줍니다"#,
    ),
    (
        r#"fcitx5 can show the mode itself when you switch or come into a field (fcitx5 settings, Global options, Behavior), for every program alike. This one also shows after a long pause and follows the profile. Use only one of the two: with both on, fcitx5's own label (en) shows instead of A."#,
        r#"fcitx5에도 전환하거나 입력란에 들어올 때 모드를 보여 주는 기능이 있습니다(fcitx5 설정 → 전역 옵션 → 동작). 그쪽은 모든 프로그램에 똑같이 적용됩니다. 이 옵션은 한참 쉰 뒤에도 보여 주고 프로필을 따릅니다. 둘 중 하나만 쓰세요. 둘 다 켜면 A 대신 fcitx5의 표시(en)가 나옵니다."#,
    ),
    (r#"Keys"#, r#"키"#),
    (
        r#"A terminal reports its own name, not the program running in it. To give one program rules of its own, start it in a window with its own name: foot --app-id=nvim nvim, kitty --class yazi yazi. That name is then the program here and under Keys."#,
        r#"터미널은 자기 이름만 알려 주고 그 안에서 도는 프로그램은 알려 주지 않습니다. 특정 프로그램에만 규칙을 주려면 창에 이름을 따로 붙여 띄우세요: foot --app-id=nvim nvim, kitty --class yazi yazi. 그러면 여기와 아래 "키"에서 그 이름이 프로그램 이름이 됩니다."#,
    ),
    (
        r#"A key here changes the profile of the matching programs and fields from then on, until another key changes it, and selects an input method if you pick one. The key still does its job. A key whose profile is already in use does nothing, not even to the input method, so one key in two rules switches back and forth."#,
        r#"여기 있는 키를 누르면, 맞는 프로그램과 입력란의 프로필이 그때부터 바뀌고 다른 키가 다시 바꿀 때까지 유지됩니다. 입력기를 골라 두면 함께 바꿉니다. 키는 원래 하던 일도 그대로 합니다. 이미 그 프로필을 쓰는 중이면 아무 일도 하지 않고 입력기도 그대로 둡니다. 그래서 같은 키를 두 규칙에 넣으면 누를 때마다 오갑니다."#,
    ),
    (
        r#"vim in a terminal: Esc turns Prism Type off and selects English for its commands; i, a, o turn it back on. A game: Enter turns it off and selects English; Enter again, or T, brings the usual profile back."#,
        r#"터미널의 vim: Esc를 누르면 Prism Type을 끄고 명령을 위해 영어로 바꾸며, i, a, o를 누르면 다시 켭니다. 게임: Enter를 누르면 끄고 영어로 바꾸며, 다시 Enter나 T를 누르면 평소 프로필로 돌아옵니다."#,
    ),
    (
        r#"fcitx5 sees the keys, not the program's mode, so the two can get out of step: a game's chat closed with the mouse, i inside a vim command. The next key of a rule sets it right."#,
        r#"fcitx5는 키만 볼 수 있고 프로그램의 모드는 볼 수 없어서 서로 어긋날 수 있습니다. 게임 채팅을 마우스로 닫거나, vim 명령 안에 i가 들어 있는 경우입니다. 규칙의 키를 다음에 누르면 다시 맞춰집니다."#,
    ),
    (r#"Add a key"#, r#"키 추가"#),
    (r#"The usual one"#, r#"평소 프로필"#),
    (r#"Add key rule"#, r#"키 규칙 추가"#),
    (r#"Add vim in a terminal"#, r#"터미널의 vim 추가"#),
    (r#"Add a game's chat"#, r#"게임 채팅 추가"#),
    (r#"Record Esc too"#, r#"Esc도 입력"#),
    (
        r#"While this is on, Esc pressed in "Add a key" is added as a key instead of ending the recording. Click elsewhere to end it."#,
        r#"켜 두면 "키 추가"에서 누른 Esc가 입력을 끝내지 않고 키로 추가됩니다. 끝내려면 다른 곳을 누르세요."#,
    ),
    (
        r#"Put the game's program name in both rules."#,
        r#"두 규칙 모두에 게임의 프로그램 이름을 넣으세요."#,
    ),
    (r#"Recently used"#, r#"최근 사용"#),
    (r#"Remember where you typed last"#, r#"최근 입력한 곳 기억"#),
    (
        r#"The last 8 programs and fields, as fcitx5 reports them, with the profile each gets now. Names only, gone when you log out; turning this off clears the list."#,
        r#"마지막으로 입력한 프로그램과 입력란 8개를 fcitx5가 알려 주는 이름 그대로, 지금 적용되는 프로필과 함께 보여 줍니다. 이름만 기록하고 로그아웃하면 사라지며, 끄면 목록도 지워집니다."#,
    ),
    (
        r#"Not recorded; it is turned on in Rules."#,
        r#"기록하지 않습니다. 규칙 화면에서 켭니다."#,
    ),
    (
        r#"Nothing yet. Type somewhere and come back."#,
        r#"아직 없습니다. 다른 곳에 입력한 뒤 다시 보세요."#,
    ),
    (r#"Programs you used"#, r#"사용한 프로그램"#),
    (r#"{} programs and fields"#, r#"프로그램과 입력란 {}개"#),
    (
        r#"Where you typed last, shown with the rules so one can be written for it. Names only, never text, and gone when you log out. Turned off in Rules."#,
        r#"마지막으로 입력한 곳입니다. 규칙을 쉽게 만들 수 있도록 규칙 화면에 보여 줍니다. 이름만 기록하고 입력한 글은 기록하지 않으며, 로그아웃하면 사라집니다. 규칙 화면에서 끌 수 있습니다."#,
    ),
    (r#"(no name)"#, r#"(이름 없음)"#),
    (r#"Refresh"#, r#"새로 고침"#),
    (r#"Convert when you pause"#, r#"기다리면 변환"#),
    (r#"days"#, r#"일"#),
    (
        r#"Forget what is still being learned"#,
        r#"학습 중인 것 잊기"#,
    ),
    (
        r#"After this many days without use. 0 keeps it."#,
        r#"이 일수만큼 쓰지 않으면 잊습니다. 0이면 잊지 않습니다."#,
    ),
    (r#"Forget what is learned"#, r#"학습한 것 잊기"#),
    (
        r#"After this many days without being typed or used. 0 keeps it."#,
        r#"이 일수만큼 입력하거나 쓰이지 않으면 잊습니다. 0이면 잊지 않습니다."#,
    ),
    (
        r#"A pause in typing counts like Space or a period"#,
        r#"입력을 잠시 멈추면 스페이스나 마침표를 친 것처럼 변환합니다"#,
    ),
    (r#"Download any GGUF model"#, r#"원하는 GGUF 모델 내려받기"#),
    (
        r#"A direct https:// link to a .gguf file."#,
        r#".gguf 파일로 바로 가는 https:// 링크를 넣으세요."#,
    ),
    (
        r#"Paused. Download it again to resume."#,
        r#"멈췄습니다. 다시 내려받으면 이어 받습니다."#,
    ),
    (r#"Learn after this many uses"#, r#"이만큼 쓰면 배우기"#),
    (r#"added"#, r#"직접 추가"#),
    (r#"chosen"#, r#"한/영으로 선택"#),
    (
        r#"What this profile does. Apps can each use a different profile."#,
        r#"이 프로필에서 쓸 기능입니다. 앱마다 다른 프로필을 쓸 수 있습니다."#,
    ),
    (r#"CLI tool"#, r#"CLI 도구"#),
    (
        r#"Use an AI tool you're signed in to, such as Vibe or Claude Code with your subscription, without an API key. {prompt} is replaced by the prompt; without it, the prompt goes to the tool's input."#,
        r#"로그인해 둔 AI 도구를 API 키 없이 씁니다(예: 구독으로 쓰는 Vibe, Claude Code). {prompt} 자리에 프롬프트가 들어가고, 없으면 도구의 입력으로 보냅니다."#,
    ),
    (r#"Command"#, r#"명령"#),
    (r#"Word"#, r#"단어"#),
    (r#"Word suggestions"#, r#"단어 추천"#),
    (
        r#"After a space and a pause, the words you often type next"#,
        r#"띄어쓰기 후 잠시 멈추면, 다음에 자주 쓰는 단어를 보여 줍니다"#,
    ),
    (r#"Suggestions"#, r#"추천 개수"#),
    (r#"Insert the first suggestion"#, r#"첫 추천 넣기"#),
    (
        r#"Alt+1 to Alt+9 pick any suggestion"#,
        r#"Alt+1~Alt+9로 원하는 추천을 고릅니다"#,
    ),
    (
        r#"Pairs conversion switches between, in both directions. A pair needs both input methods in your fcitx5 group."#,
        r#"서로 바꿔 줄 언어 쌍입니다(양방향). 두 입력기가 모두 fcitx5 그룹에 있어야 합니다."#,
    ),
    (r#"English ↔ Korean"#, r#"영어 ↔ 한국어"#),
    (r#"English ↔ Japanese"#, r#"영어 ↔ 일본어"#),
    (r#"Korean ↔ Japanese"#, r#"한국어 ↔ 일본어"#),
    (r#"Profile {}"#, r#"프로필 {}"#),
    (r#"Remove"#, r#"삭제"#),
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
    (r#"Learn words I type"#, r#"입력한 단어 배우기"#),
    (r#"Show what changed"#, r#"바뀐 내용 보여 주기"#),
    (
        r#"A brief note at the cursor after each conversion"#,
        r#"변환할 때마다 커서 옆에 잠깐 표시"#,
    ),
    (
        "{} is no placeholder: use {name}, {name:number}, {name:word}, or {name:text}",
        "{}는 placeholder가 아닙니다: {name}, {name:number}, {name:word}, {name:text} 중 하나를 쓰세요",
    ),
    (
        r#"yyyy year · M or MM month · d or dd day · H or HH hour · h or hh 12-hour hour · m or mm minutes after an hour, otherwise the month · s or ss seconds · AM/PM · 오전/오후 · ddd or dddd weekday · aaa or aaaa 요일. Text in 'single quotes' stays as written."#,
        r#"yyyy 연도 · M, MM 월 · d, dd 일 · H, HH 시(24시간) · h, hh 시(12시간) · m, mm 시 뒤에서는 분, 그 밖에는 월 · s, ss 초 · AM/PM · 오전/오후 · ddd, dddd 영어 요일 · aaa, aaaa 요일. '작은따옴표' 안의 글은 그대로 나옵니다."#,
    ),
    (r#"Show results"#, r#"결과 표시"#),
    (
        r#"Next to the cursor uses the input method's candidate window"#,
        r#"커서 옆은 입력기 후보 창을 씁니다"#,
    ),
    (r#"In a window"#, r#"창으로"#),
    (r#"Next to the cursor"#, r#"커서 옆에"#),
    (r#"Duplicate"#, r#"복제"#),
    (r#"{} copy"#, r#"{} 사본"#),
    (r#"Shortcut"#, r#"단축키"#),
    (r#"Model"#, r#"모델"#),
    (r#"Prompt"#, r#"프롬프트"#),
    (r#"Remember instructions I type"#, r#"입력한 지시문 기억"#),
    (r#"Instructions"#, r#"지시문"#),
    (r#"{} instructions"#, r#"지시문 {}개"#),
    (
        r#"What to do with the text, e.g. fix the spelling"#,
        r#"글에 할 일, 예: 맞춤법 고쳐 줘"#,
    ),
    (r#"Never change these terms"#, r#"바꾸지 않을 용어"#),
    (
        r#"One per line, such as product names"#,
        r#"한 줄에 하나씩, 예: 제품 이름"#,
    ),
    (r#"Common prompt"#, r#"공통 프롬프트"#),
    (r#"Restore default"#, r#"기본값으로"#),
    (r#"Models"#, r#"모델"#),
    (r#"Model files"#, r#"모델 파일"#),
    (r#"Type"#, r#"종류"#),
    (r#"File"#, r#"파일"#),
    (r#"model"#, r#"모델"#),
    (r#"No models yet"#, r#"아직 모델 없음"#),
    (
        r#"Download or copy .gguf files in Model files below."#,
        r#".gguf 파일은 아래 모델 파일에서 내려받거나 복사해 넣으면 됩니다."#,
    ),
    (r#"No model files yet."#, r#"아직 모델 파일이 없습니다."#),
    (r#"First model ({})"#, r#"첫 번째 모델 ({})"#),
    (r#"{} (missing)"#, r#"{} (없음)"#),
    (r#"llama.cpp server"#, r#"llama.cpp 서버"#),
    (r#"Server program"#, r#"서버 프로그램"#),
    (r#"Context size"#, r#"컨텍스트 크기"#),
    (r#"GPU layers"#, r#"GPU 레이어"#),
    (r#"Unload after idle (minutes)"#, r#"쉬면 내리기 (분)"#),
    (r#"Extra arguments"#, r#"추가 인자"#),
    (r#"None"#, r#"없음"#),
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
    (r#"Really delete"#, r#"정말 삭제"#),
    (r#"Keep"#, r#"유지"#),
    (r#"Delete"#, r#"삭제"#),
    (r#"Download"#, r#"내려받기"#),
    (r#"Pause/resume shortcut"#, r#"일시 정지·재개 단축키"#),
    (
        r#"Undos before a word is left alone"#,
        r#"이만큼 되돌리면 그 단어는 변환하지 않기"#,
    ),
    (
        r#"Words you add win when a word reads well in two languages, unless the words before or after it clearly say otherwise."#,
        r#"두 언어로 모두 읽히는 단어는 여기 추가한 언어를 우선합니다. 다만 앞뒤 단어가 분명히 다른 언어라면 그쪽을 따릅니다."#,
    ),
    (
        r#"Write the word the way it should end up: 뜸, github, ありがとう."#,
        r#"최종적으로 보일 모습대로 쓰세요: 뜸, github, ありがとう."#,
    ),
    (r#"Never convert these words"#, r#"변환하지 않을 단어"#),
    (r#"One per line"#, r#"한 줄에 하나씩"#),
    (r#"Program"#, r#"프로그램"#),
    (
        r#"Not a valid pattern; matching the exact name"#,
        r#"올바른 패턴이 아니라서 이름 그대로 비교합니다"#,
    ),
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
    (r#"Forgotten"#, r#"잊었습니다"#),
    (
        r#"{} is not in your fcitx5 group."#,
        r#"fcitx5 그룹에 {} 입력기가 없습니다."#,
    ),
    (r#"No feature is on yet"#, r#"아직 켠 기능이 없습니다"#),
    (
        r#"Turn on auto-conversion, automations, or word suggestions in the profile."#,
        r#"프로필에서 자동 변환, 자동화, 단어 추천을 켜세요."#,
    ),
    (r#"Choose features"#, r#"기능 고르기"#),
    (r#"Try it"#, r#"시험"#),
    (r#"Waiting for the answer"#, r#"답을 기다리는 중"#),
    (r#"It answered in {} s"#, r#"{}초 만에 답했습니다"#),
    (r#"Search"#, r#"검색"#),
    (r#"{} files"#, r#"파일 {}개"#),
    (
        r#"Never runs: the answer above ends the automation."#,
        r#"실행되지 않습니다: 위의 답변 블록에서 자동화가 끝납니다."#,
    ),
    (
        r#"No block before this one makes {}."#,
        r#"이 블록 앞에 {}을(를) 만드는 블록이 없습니다."#,
    ),
    (
        r#"Nothing starts it yet: add a trigger."#,
        r#"아직 시작할 방법이 없습니다. 트리거를 추가하세요."#,
    ),
    (
        r#"Nothing comes of it yet: add a block that gives the answer or runs a command."#,
        r#"아직 결과가 없습니다. 답변을 주거나 명령을 실행하는 블록을 추가하세요."#,
    ),
    (r#"Add the answer"#, r#"답변 블록 추가"#),
    (r#"No key yet."#, r#"아직 키가 없습니다."#),
    (r#"No shortcut yet."#, r#"아직 단축키가 없습니다."#),
    (
        r#"{} already has this shortcut."#,
        r#"{}이(가) 이미 이 단축키를 씁니다."#,
    ),
    (
        r#"Pausing auto-conversion already has this shortcut."#,
        r#"자동 변환 일시 정지가 이미 이 단축키를 씁니다."#,
    ),
    (
        r#"Programs use this shortcut themselves, and would no longer get it."#,
        r#"프로그램이 직접 쓰는 단축키라서, 프로그램에서 더는 동작하지 않게 됩니다."#,
    ),
    (
        r#"No model yet: add one on the Models page."#,
        r#"아직 모델이 없습니다. 모델 페이지에서 추가하세요."#,
    ),
    (
        r#"The model {} is gone: choose another."#,
        r#"{} 모델이 없어졌습니다. 다른 모델을 고르세요."#,
    ),
    (r#"Automation settings"#, r#"자동화 설정"#),
    (
        r#"When something happens and the conditions hold, the blocks run. Every profile shares the list."#,
        r#"무언가 일어났을 때 조건이 맞으면 블록을 실행합니다. 모든 프로필이 이 목록을 함께 씁니다."#,
    ),
    (r#"{} automations"#, r#"자동화 {}개"#),
    (r#"Nothing found."#, r#"찾은 것이 없습니다."#),
    (
        r#"Automations are off in every profile"#,
        r#"모든 프로필에서 자동화가 꺼져 있습니다"#,
    ),
    (
        r#"Only those that change the profile or the input method work until a profile turns them on."#,
        r#"프로필에서 켜기 전에는 프로필이나 입력기를 바꾸는 자동화만 동작합니다."#,
    ),
    (r#"Use a profile"#, r#"프로필 쓰기"#),
    (r#"Select an input method"#, r#"입력기 고르기"#),
    (r#"Conditions"#, r#"조건"#),
    (r#"Condition"#, r#"조건"#),
    (
        r#"All must hold, whichever trigger starts it."#,
        r#"어느 트리거로 시작하든 모두 맞아야 합니다."#,
    ),
    (
        r#"Only for this trigger. Conditions for all of them are in the list on the left."#,
        r#"이 트리거에만 적용됩니다. 모든 트리거에 적용할 조건은 목록의 조건에 추가하세요."#,
    ),
    (r#"Profiles"#, r#"프로필"#),
    (r#"Every profile"#, r#"모든 프로필"#),
    (
        r#"The profiles this automation runs in."#,
        r#"이 자동화가 실행되는 프로필입니다."#,
    ),
    (r#"only in {}"#, r#"{}에서만"#),
    (
        r#"Off turns Prism Type off there. The usual one is the profile the place has without this automation."#,
        r#"끄기는 그곳에서 Prism Type을 끕니다. 원래 프로필은 이 자동화가 없을 때 그곳에서 쓰는 프로필입니다."#,
    ),
    (
        r#"With a program trigger it applies when you come into the program. With a key trigger it applies from that key on, until another key changes it."#,
        r#"프로그램 트리거에서는 그 프로그램으로 들어올 때 적용됩니다. 키 트리거에서는 그 키를 누른 뒤부터 다른 키가 바꿀 때까지 적용됩니다."#,
    ),
    (
        r#"Starts when you come into the program from another one. Empty is any program. A pattern such as firefox|chromium names several."#,
        r#"다른 프로그램에서 이 프로그램으로 들어올 때 시작합니다. 비워 두면 모든 프로그램입니다. firefox|chromium 같은 패턴으로 여러 개를 적을 수 있습니다."#,
    ),
    (
        r#"Type something in the program and come back: its name will be here to pick."#,
        r#"그 프로그램에서 무언가 입력한 뒤 돌아오면 여기서 이름을 고를 수 있습니다."#,
    ),
    (
        r#"Remember where I typed last"#,
        r#"최근 입력한 곳 기억하기"#,
    ),
    (
        r#"Prism Type can keep the names of the last 8 programs you typed in, to pick from here. Names only, never text, and gone when you log out."#,
        r#"최근에 입력한 프로그램 8개의 이름을 기억해 두고 여기서 고를 수 있습니다. 이름만 기억하고 글은 기억하지 않으며, 로그아웃하면 사라집니다."#,
    ),
    (
        r#"Where you typed last, to pick a program from when you write an automation. Names only, never text, and gone when you log out."#,
        r#"최근에 입력한 곳입니다. 자동화를 만들 때 프로그램을 고르는 데 씁니다. 이름만 기억하고 글은 기억하지 않으며, 로그아웃하면 사라집니다."#,
    ),
    (r#"Not recorded."#, r#"기록하지 않습니다."#),
    (
        r#"The last 8 programs and fields, as fcitx5 reports them. Turning this off clears the list."#,
        r#"fcitx5가 알려 주는 최근 프로그램과 입력란 8개입니다. 끄면 목록이 지워집니다."#,
    ),
    (r#"Off in a program"#, r#"프로그램에서 끄기"#),
    (
        r#"Turns Prism Type off while you are in one program, such as a game. Put the program's name in the trigger."#,
        r#"게임처럼 특정 프로그램 안에서는 Prism Type을 끕니다. 트리거에 프로그램 이름을 넣으세요."#,
    ),
    (r#"Vim in a terminal"#, r#"터미널의 Vim"#),
    (
        r#"Esc turns Prism Type off and selects English for Vim's commands; i, a, and o turn it back on."#,
        r#"Esc를 누르면 Vim 명령을 위해 Prism Type을 끄고 영어로 바꾸고, i, a, o를 누르면 다시 켭니다."#,
    ),
    (r#"Vim commands"#, r#"Vim 명령 모드"#),
    (r#"Vim insert mode"#, r#"Vim 입력 모드"#),
    (r#"A game's chat"#, r#"게임 채팅"#),
    (
        r#"Enter turns Prism Type off and selects English in a game; Enter again, or T, brings the usual profile back. Put the game's program name in both automations."#,
        r#"게임에서 Enter를 누르면 Prism Type을 끄고 영어로 바꾸며, 다시 Enter나 T를 누르면 원래 프로필로 돌아옵니다. 두 자동화에 게임의 프로그램 이름을 넣으세요."#,
    ),
    (r#"Game"#, r#"게임"#),
    (r#"Game chat"#, r#"게임 채팅 열기"#),
    (r#"Ask a CLI tool"#, r#"CLI 도구에 묻기"#),
    (
        r#"Asks a tool you are signed in to, such as Claude Code, about the selected text or the current line. For another tool, change the command: codex exec {prompt}, vibe -p {prompt}, agy -p {prompt}, opencode run {prompt}."#,
        r#"Claude Code처럼 로그인해 둔 도구에 선택한 글이나 지금 줄을 맡깁니다. 다른 도구는 명령을 바꾸세요: codex exec {prompt}, vibe -p {prompt}, agy -p {prompt}, opencode run {prompt}."#,
    ),
    (
        r#"Changing the profile or the input method doesn't work together with other actions yet."#,
        r#"프로필이나 입력기를 바꾸는 블록은 아직 다른 블록과 함께 쓸 수 없습니다."#,
    ),
    (
        r#"Add a trigger: a program or a key."#,
        r#"트리거를 추가하세요: 프로그램이나 키."#,
    ),
    (
        r#"Only a program or a key can change the profile or the input method."#,
        r#"프로필이나 입력기는 프로그램 트리거나 키 트리거로만 바꿀 수 있습니다."#,
    ),
    (
        r#"Press the keys of the trigger."#,
        r#"트리거의 키를 눌러 넣으세요."#,
    ),
    (
        r#"Name a program, or add a condition on the field."#,
        r#"프로그램 이름을 넣거나 입력란 조건을 추가하세요."#,
    ),
    (
        r#"Only a program or a field that "is" or "matches" something can be a condition here."#,
        r#"여기서는 프로그램이나 입력란이 무엇과 "같음" 또는 "패턴과 일치"인 조건만 쓸 수 있습니다."#,
    ),
    (
        r#"A condition has nothing to compare with."#,
        r#"조건에 비교할 값이 없습니다."#,
    ),
    (
        r#"Name the program once, in the trigger or in one condition."#,
        r#"프로그램은 트리거나 조건 하나에 한 번만 적으세요."#,
    ),
    (
        r#"Only one condition can be on the field."#,
        r#"입력란 조건은 하나만 쓸 수 있습니다."#,
    ),
    (
        r#"Text you type in any field, such as ;sig"#,
        r#";sig처럼 어느 입력란에서나 입력하는 글"#,
    ),
    (
        r#"A key combination that only Prism Type gets"#,
        r#"Prism Type만 받는 키 조합"#,
    ),
    (
        r#"A key that also does its usual job in the program"#,
        r#"프로그램에서도 원래 하던 일을 그대로 하는 키"#,
    ),
    (
        r#"Picked from the list next to the cursor"#,
        r#"커서 옆 목록에서 고르기"#,
    ),
    (
        r#"Coming into a program from another one"#,
        r#"다른 프로그램에서 이 프로그램으로 들어올 때"#,
    ),
    (r#"Give a result"#, r#"결과 주기"#),
    (r#"Ask and run"#, r#"묻기와 실행"#),
    (r#"Make a value"#, r#"값 만들기"#),
    (r#"Decide"#, r#"판단"#),
    (r#"Profile and input method"#, r#"프로필과 입력기"#),
    (
        r#"Keeps a text under a name for the blocks after it"#,
        r#"글에 이름을 붙여 다음 블록에서 쓸 수 있게 합니다"#,
    ),
    (
        r#"Today's date, in a format you choose"#,
        r#"오늘 날짜를 원하는 형식으로"#,
    ),
    (
        r#"The time now, in a format you choose"#,
        r#"지금 시각을 원하는 형식으로"#,
    ),
    (
        r#"Random letters and digits, such as a password"#,
        r#"비밀번호 같은 무작위 글자와 숫자"#,
    ),
    (
        r#"Asks you for a line of text before the rest runs"#,
        r#"나머지를 실행하기 전에 글 한 줄을 물어봅니다"#,
    ),
    (
        r#"Sends a prompt to a model on this computer and keeps its answer"#,
        r#"이 컴퓨터의 모델에 프롬프트를 보내고 답을 받아 둡니다"#,
    ),
    (
        r#"Runs a shell command and keeps what it prints"#,
        r#"셸 명령을 실행하고 출력을 받아 둡니다"#,
    ),
    (
        r#"Goes on only when a variable is as you say"#,
        r#"변수가 정한 대로일 때만 계속합니다"#,
    ),
    (
        r#"Opens the list of automations next to the cursor"#,
        r#"커서 옆에 자동화 목록을 엽니다"#,
    ),
    (
        r#"Changes the profile where you are, or turns Prism Type off there"#,
        r#"지금 있는 곳의 프로필을 바꾸거나 Prism Type을 끕니다"#,
    ),
    (
        r#"Switches to English, Korean, or Japanese input"#,
        r#"영어, 한국어, 일본어 입력으로 바꿉니다"#,
    ),
    (
        r#"Types the answer at the cursor, replaces the text, or shows it first"#,
        r#"답을 커서 자리에 입력하거나, 글을 바꾸거나, 먼저 보여 줍니다"#,
    ),
    (r#"More"#, r#"더 보기"#),
    (
        r#"Used where no automation picks another. The other profiles follow its settings."#,
        r#"다른 프로필을 고르는 자동화가 없는 곳에서 씁니다. 다른 프로필은 이 프로필의 설정을 따릅니다."#,
    ),
    (
        r#"For every automation, in every profile."#,
        r#"모든 프로필의 모든 자동화에 적용됩니다."#,
    ),
    (r#"How models are asked"#, r#"모델에 묻는 방식"#),
    (
        r#"For every automation; a block has its own prompt and can pick its own model."#,
        r#"모든 자동화에 적용됩니다. 블록마다 프롬프트가 따로 있고 모델도 따로 고를 수 있습니다."#,
    ),
    (
        r#"This automation picks the profile itself, so it runs whatever the profile is."#,
        r#"이 자동화는 프로필을 직접 정하므로 어느 프로필에서든 실행됩니다."#,
    ),
    (r#"Hide the menu"#, r#"메뉴 숨기기"#),
    (r#"Show the menu"#, r#"메뉴 보이기"#),
    (r#"Copied"#, r#"복사했습니다"#),
    (r#"Not saved yet"#, r#"아직 저장하지 않았습니다"#),
    (r#"Undone"#, r#"되돌렸습니다"#),
    (r#"Redone"#, r#"다시 적용했습니다"#),
    (r#"Save"#, r#"저장"#),
    (r#"Revert"#, r#"되돌리기"#),
    (r#"Error"#, r#"오류"#),
    (r#"Working…"#, r#"작업 중…"#),
    (
        r#"Click a change to accept or reject it."#,
        r#"바뀐 부분을 눌러 받아들이거나 거절하세요."#,
    ),
    (r#"Apply"#, r#"적용"#),
    (r#"Copy"#, r#"복사"#),
    (r#"Explain changes"#, r#"변경 설명"#),
    (r#"Close"#, r#"닫기"#),
    (r#"Run"#, r#"실행"#),
    (r#"Original"#, r#"원문"#),
    (r#"Press keys…"#, r#"키를 누르세요…"#),
    (r#"Not set"#, r#"지정 안 함"#),
    (r#"About"#, r#"정보"#),
    (r#"Show changes"#, r#"변경 표시"#),
    (r#"Replace text"#, r#"글 바꾸기"#),
    (r#"Answer only"#, r#"답변만"#),
    (r#"a keyboard layout"#, r#"키보드 자판"#),
    (r#"fcitx5-hangul"#, r#"fcitx5-hangul"#),
    (r#"profile"#, r#"프로필"#),
    (r#"Rules"#, r#"규칙"#),
    (
        r#"Which profile and input method each program and field starts with, and the keys that change them."#,
        r#"프로그램과 입력란마다 어떤 프로필과 입력기로 시작할지, 어떤 키가 그것을 바꿀지 정합니다."#,
    ),
    (
        r#"Used where no rule picks another. The other profiles follow its settings."#,
        r#"다른 프로필을 고르는 규칙이 없는 곳에서 씁니다. 다른 프로필은 이 프로필의 설정을 따릅니다."#,
    ),
    (
        r#"Rules decide where each profile is used."#,
        r#"각 프로필을 어디에 쓸지는 규칙에서 정합니다."#,
    ),
    (r#"Changed here"#, r#"여기서 바꿈"#),
    (
        r#"This profile sets this itself. Click to follow the default profile again."#,
        r#"이 프로필에서 직접 정한 설정입니다. 누르면 기본 프로필을 다시 따릅니다."#,
    ),
    (r#"First word only"#, r#"첫 단어만"#),
    (
        r#"Only the first word after you come into a field converts, where the mode is unknown; after that 한/영 is up to you"#,
        r#"입력란에 들어온 뒤 첫 단어만 바꿉니다. 그때는 입력 모드를 알 수 없기 때문입니다. 그다음부터는 직접 한/영으로 바꿉니다"#,
    ),
    (
        r#"Keep the mode you switch to"#,
        r#"직접 바꾼 입력 모드 유지"#,
    ),
    (
        r#"The first letter typed after 한/영 or another switch key is taken as meant, so that word stays in its mode; a Korean particle after it still converts (Code를)"#,
        r#"한/영 등 전환 키를 누른 뒤 처음 친 글자는 그 모드가 맞다고 보고 그 단어를 바꾸지 않습니다. 뒤에 붙는 한국어 조사는 그대로 변환됩니다(Code를)"#,
    ),
    (r#"Programs and fields"#, r#"프로그램과 입력란"#),
    (
        r#"A rule applies where its program and field both match; an empty one matches all. Both are regular expressions over the whole name, ignoring case. Programs go by the name fcitx5 reports: firefox, org\.gnome\..*, code|codium. Some Wayland apps report none."#,
        r#"규칙은 프로그램과 입력란이 모두 맞는 곳에 적용되며, 비워 두면 전부에 맞습니다. 둘 다 이름 전체에 대한 정규식이고 대소문자를 구분하지 않습니다. 프로그램은 fcitx5가 알려 주는 이름으로 찾습니다: firefox, org\.gnome\..*, code|codium. 일부 Wayland 앱은 이름을 알려 주지 않습니다."#,
    ),
    (
        r#"Fields go by what the app says they are for: {}. number also covers phone numbers, dates, and times; text is any other field."#,
        r#"입력란은 앱이 알려 주는 용도로 찾습니다: {}. number는 전화번호, 날짜, 시간도 포함하고, text는 그 밖의 모든 입력란입니다."#,
    ),
    (
        r#"The first matching rule that sets a profile decides the profile, and likewise for the input method, which is selected when focus arrives from another program or field kind."#,
        r#"프로필은 프로필을 정한 규칙 중 처음 맞는 것이 정하고, 입력기도 마찬가지입니다. 입력기는 다른 프로그램이나 다른 종류의 입력란에서 넘어올 때 선택됩니다."#,
    ),
    (r#"Field"#, r#"입력란"#),
    (r#"Starts in"#, r#"시작 입력기"#),
    (r#"any program"#, r#"모든 프로그램"#),
    (r#"any field"#, r#"모든 입력란"#),
    (r#"Add rule"#, r#"규칙 추가"#),
    (r#"No change"#, r#"그대로"#),
    (r#"Random text"#, r#"무작위 문자열"#),
    (r#"Length"#, r#"길이"#),
    (r#"Characters"#, r#"문자"#),
    (r#"Symbols"#, r#"특수문자"#),
    (r#"Digits"#, r#"숫자"#),
    (r#"Small letters"#, r#"소문자"#),
    (r#"Capitals"#, r#"대문자"#),
    (r#"Digits at least"#, r#"숫자 최소 개수"#),
    (r#"Symbols at least"#, r#"특수문자 최소 개수"#),
    (
        r#"Leave out look-alike characters"#,
        r#"모호한 문자 사용 안 함"#,
    ),
    (r#"0 is automatic"#, r#"0이면 자동"#),
    (r#"0 keeps the model loaded"#, r#"0이면 계속 올려 둡니다"#),
    (
        r#"A word you undo several times is left alone from then on."#,
        r#"여러 번 되돌린 단어는 그 뒤로 바꾸지 않습니다."#,
    ),
    (r#"All profiles"#, r#"모든 프로필"#),
    (r#"Conversions you undid"#, r#"되돌린 변환"#),
    (
        r#"How long a pause counts as the end of a word"#,
        r#"이만큼 멈추면 단어가 끝난 것으로 봅니다"#,
    ),
    (
        r#"How often you undid the conversion of a word; undone often enough, it is left alone."#,
        r#"단어마다 변환을 되돌린 횟수입니다. 충분히 되돌리면 그 단어는 바꾸지 않습니다."#,
    ),
    (
        r#"Keys and actions recorded to find a bug. It contains what you typed and is removed when you log out."#,
        r#"버그를 찾으려고 기록한 키와 동작입니다. 입력한 내용이 담겨 있고, 로그아웃하면 사라집니다."#,
    ),
    (
        r#"Learn from conversions I undo"#,
        r#"되돌린 변환에서 배우기"#,
    ),
    (r#"Learn word pairs I type"#, r#"입력한 단어 쌍 배우기"#),
    (r#"Learned data"#, r#"학습 데이터"#),
    (r#"Learning"#, r#"학습"#),
    (
        r#"Learning is off in every profile."#,
        r#"모든 프로필에서 학습이 꺼져 있습니다."#,
    ),
    (r#"Learning is on in: {}"#, r#"학습이 켜진 프로필: {}"#),
    (
        r#"Names and terms in no dictionary that you keep typing, and the reading you choose with the switch key for keys that are a word in two languages."#,
        r#"사전에 없는 이름이나 용어를 계속 쓰면 배웁니다. 두 언어 모두 단어가 되는 키를 한/영 등 전환 키로 골라 쓴 쪽도 기억합니다."#,
    ),
    (
        r#"Recording is off; it is turned on in About."#,
        r#"지금은 기록하지 않습니다. 정보 페이지에서 켭니다."#,
    ),
    (
        r#"Recording is on; turn it off in About when done."#,
        r#"지금 기록 중입니다. 다 쓰면 정보 페이지에서 끄세요."#,
    ),
    (r#"Threads"#, r#"스레드"#),
    (r#"Undo"#, r#"되돌리기"#),
    (
        r#"What Prism Type learned from your typing. It stays in files on this computer and is never sent anywhere."#,
        r#"Prism Type이 입력에서 배운 내용입니다. 이 컴퓨터의 파일에만 있고 어디로도 보내지 않습니다."#,
    ),
    (
        r#"What is learned from your typing stays in files on this computer. See and remove it under Learned data."#,
        r#"입력에서 배운 내용은 이 컴퓨터의 파일에만 저장됩니다. 학습 데이터에서 보고 지울 수 있습니다."#,
    ),
    (r#"When to convert"#, r#"변환 시점"#),
    (
        r#"Which word you type after which. With this off, suggestions come only from pairs learned before."#,
        r#"어떤 단어 뒤에 어떤 단어를 쓰는지 배웁니다. 끄면 이미 배운 쌍으로만 추천합니다."#,
    ),
    (
        r#"Which word you typed after which, for word suggestions."#,
        r#"어떤 단어 뒤에 어떤 단어를 썼는지입니다. 단어 추천에 씁니다."#,
    ),
    (r#"Word pairs"#, r#"단어 쌍"#),
    (
        r#"Words in no dictionary that you typed and kept; once known, they count as dictionary words."#,
        r#"사전에 없지만 입력하고 그대로 둔 단어입니다. 아는 단어가 되면 사전 단어처럼 다룹니다."#,
    ),
    (r#"Words you type"#, r#"입력한 단어"#),
    (r#"Your words"#, r#"내 단어"#),
    (r#"counting"#, r#"세는 중"#),
    (r#"known"#, r#"아는 단어"#),
    (r#"learning"#, r#"배우는 중"#),
    (r#"left alone"#, r#"바꾸지 않음"#),
    (r#"{} KB"#, r#"{} KB"#),
    (r#"{} pairs"#, r#"{}쌍"#),
    (r#"{} words"#, r#"단어 {}개"#),
    (
        r#".gguf files in this folder show up here, downloaded or copied in."#,
        r#"이 폴더의 .gguf 파일이 여기에 나옵니다. 내려받은 것도, 복사해 넣은 것도 됩니다."#,
    ),
    (
        r#"A new profile with this one's settings"#,
        r#"이 프로필의 설정으로 새 프로필을 만듭니다"#,
    ),
    (
        r#"Each feature that is on gets a page of its own in the menu."#,
        r#"켠 기능마다 메뉴에 페이지가 생깁니다."#,
    ),
    (r#"Examples"#, r#"예"#),
    (
        r#"Follow the default profile again"#,
        r#"다시 기본 프로필 따르기"#,
    ),
    (
        r#"Follows {}. Settings marked "Changed here" are this profile's own; click a mark to follow again."#,
        r#"{} 프로필을 따릅니다. "여기서 바꿈" 표시는 이 프로필만의 설정이며, 표시를 누르면 다시 따릅니다."#,
    ),
    (
        r#"How long after a space the suggestions appear"#,
        r#"스페이스 뒤 추천이 나올 때까지의 시간"#,
    ),
    (
        r#"How many words are offered at once"#,
        r#"한 번에 보여 주는 단어 수"#,
    ),
    (r#"In the {} profile."#, r#"{} 프로필의 설정입니다."#),
    (
        r#"Keys that change the profile and input method of the field you are typing in."#,
        r#"입력 중인 입력란의 프로필과 입력기를 바꾸는 키입니다."#,
    ),
    (r#"Kinds of fields"#, r#"입력란 종류"#),
    (r#"Move down"#, r#"아래로"#),
    (r#"Move up"#, r#"위로"#),
    (r#"No rules yet."#, r#"아직 규칙이 없습니다."#),
    (r#"Pause length"#, r#"멈춤 길이"#),
    (r#"Program and field patterns"#, r#"프로그램과 입력란 패턴"#),
    (r#"Programs in a terminal"#, r#"터미널 안의 프로그램"#),
    (r#"Rule {}"#, r#"규칙 {}"#),
    (
        r#"Rules that pick it go back to the default profile"#,
        r#"이 프로필을 고르던 규칙은 기본 프로필로 돌아갑니다"#,
    ),
    (r#"This profile"#, r#"이 프로필"#),
    (
        r#"Turns auto-conversion off and on again while you type"#,
        r#"입력하는 동안 자동 변환을 껐다 켭니다"#,
    ),
    (r#"Wait before suggesting"#, r#"추천 전 대기 시간"#),
    (r#"What a key does"#, r#"키가 하는 일"#),
    (r#"When it gets out of step"#, r#"상태가 어긋났을 때"#),
    (r#"default"#, r#"기본"#),
    (r#"Done"#, r#"완료"#),
    (r#"No changes needed"#, r#"고칠 곳이 없습니다"#),
    (r#"Overview"#, r#"개요"#),
    (r#"Start over"#, r#"처음으로"#),
    (r#"Automation"#, r#"자동화"#),
    (r#"Automations"#, r#"자동화"#),
    (r#"automation"#, r#"자동화"#),
    (r#"New automation"#, r#"새 자동화"#),
    (r#"Back"#, r#"뒤로"#),
    (r#"Empty automation"#, r#"빈 자동화"#),
    (
        r#"Pick what starts it and what it does yourself."#,
        r#"무엇으로 시작해 무엇을 할지 직접 정합니다."#,
    ),
    (r#"Shared by automations"#, r#"자동화가 함께 쓰는 설정"#),
    (
        r#"The default model, the common prompt, and how models answer"#,
        r#"기본 모델, 공통 프롬프트, 모델이 답하는 방식"#,
    ),
    (
        r#"Tokens and addresses that commands read"#,
        r#"명령이 읽는 토큰과 주소"#,
    ),
    (
        r#"Add a trigger that starts it, and blocks for what it does."#,
        r#"시작할 트리거와 할 일을 정하는 블록을 추가하세요."#,
    ),
    (
        r#"Pick a trigger or a block to see its settings."#,
        r#"트리거나 블록을 고르면 설정이 여기에 나옵니다."#,
    ),
    (r#"Key"#, r#"키"#),
    (r#"Started by"#, r#"시작 방법"#),
    (r#"Only when {}"#, r#"조건: {}"#),
    (r#"and"#, r#"그리고"#),
    (r#"My own"#, r#"직접 쓰기"#),
    (r#"Looks like"#, r#"모양"#),
    (r#"Pick the options again"#, r#"옵션 다시 고르기"#),
    (
        r#"These options can't be read."#,
        r#"이 옵션은 읽을 수 없습니다."#,
    ),
    (
        r#"A number, or a variable such as {n}."#,
        r#"숫자를 쓰거나 {n} 같은 변수를 씁니다."#,
    ),
    (r#"Add to the answer"#, r#"답변에 넣기"#),
    (r#"Old Hangul: no conversion"#, r#"옛한글: 변환 안 함"#),
    (r#"List the automations"#, r#"자동화 목록 열기"#),
    (
        r#"Opens the list of automations with an Input panel trigger next to the cursor, to pick one. It stands alone: other blocks of the same automation don't run."#,
        r#"입력창 트리거가 있는 자동화의 목록을 커서 옆에 열어 하나를 고르게 합니다. 이 블록은 혼자 씁니다. 같은 자동화의 다른 블록은 실행되지 않습니다."#,
    ),
    (
        r#"The other blocks of this automation don't run."#,
        r#"이 자동화의 다른 블록은 실행되지 않습니다."#,
    ),
    (r#"Run as soon as it is typed"#, r#"다 치면 바로 실행"#),
    (r#"at once"#, r#"바로"#),
    (
        r#"Without Space or Enter."#,
        r#"스페이스나 Enter 없이 실행합니다."#,
    ),
    (
        r#"Only for one word without {name} parts: longer text needs its end."#,
        r#"{name} 자리가 없는 한 단어에만 쓸 수 있습니다. 더 긴 글은 끝을 알려야 합니다."#,
    ),
    (r#"No automations yet."#, r#"아직 자동화가 없습니다."#),
    (r#"Nothing starts it"#, r#"시작하는 것 없음"#),
    (
        r#"Typed text, a shortcut, or a program starts blocks that ask AI, run commands, or type text"#,
        r#"입력한 글, 단축키, 프로그램으로 시작해 AI에 묻거나 명령을 실행하거나 글을 입력하는 블록을 실행합니다"#,
    ),
    (
        r#"Pause auto-conversion in typed triggers"#,
        r#"입력 트리거 안에서 자동 변환 멈춤"#,
    ),
    (
        r#"Words after a trigger's first word stay as typed until it ends"#,
        r#"트리거의 첫 단어 뒤로는 끝날 때까지 입력한 그대로 둡니다"#,
    ),
    (r#"When"#, r#"언제"#),
    (
        r#"Any one of these starts it."#,
        r#"이 중 하나라도 맞으면 시작합니다."#,
    ),
    (r#"Add trigger"#, r#"트리거 추가"#),
    (r#"Do"#, r#"실행"#),
    (
        r#"Blocks run from top to bottom and pass values on in variables."#,
        r#"블록은 위에서 아래로 실행되고, 값은 변수로 다음 블록에 넘어갑니다."#,
    ),
    (r#"Add block"#, r#"블록 추가"#),
    (r#"Typed text"#, r#"입력한 글"#),
    (
        r#"Key (still reaches the program)"#,
        r#"키 (프로그램에도 전달)"#,
    ),
    (r#"Input panel"#, r#"입력창"#),
    (
        r#"Start it with a mark such as ; or !, not a letter, digit, or space."#,
        r#"글자, 숫자, 공백이 아니라 ;나 ! 같은 기호로 시작하세요."#,
    ),
    (
        r#"Put a name after the mark, such as ;sig"#,
        r#"기호 뒤에 이름을 넣으세요 (예: ;sig)"#,
    ),
    (
        r#"This never starts: {name:text} needs text after it, such as ;ai {prompt:text} !"#,
        r#"시작되지 않습니다: {name:text} 뒤에 끝을 알리는 글이 있어야 합니다. 예: ;ai {prompt:text} !"#,
    ),
    (
        r#"This takes one word before the end. For a whole sentence, use {name:text}, such as ;ai {prompt:text};"#,
        r#"끝 글자 앞에 단어 하나만 받습니다. 문장 전체를 받으려면 {name:text}를 쓰세요. 예: ;ai {prompt:text};"#,
    ),
    (
        r#"Another trigger has the same text."#,
        r#"같은 글을 쓰는 트리거가 이미 있습니다."#,
    ),
    (
        r#"Type it in any field, then Space or Enter. Its first character opens it, so it is no letter or digit. {name} takes one word, {name:number} a number, {name:word} letters and digits, and {name:text} a sentence, which needs text after it to end it. Each becomes a variable."#,
        r#"아무 입력란에서나 입력하고 스페이스나 Enter를 누릅니다. 첫 글자가 트리거를 여는 글자라서 글자나 숫자는 쓸 수 없습니다. {name}은 단어 하나, {name:number}는 숫자, {name:word}는 글자와 숫자, {name:text}는 문장을 받으며, {name:text} 뒤에는 문장을 끝내는 글이 있어야 합니다. 받은 값은 각각 변수가 됩니다."#,
    ),
    (
        r#"The program never sees these keys."#,
        r#"이 키는 프로그램에 전달되지 않습니다."#,
    ),
    (
        r#"The keys still reach the program. Esc is added like any key; click elsewhere to stop adding."#,
        r#"키는 프로그램에도 그대로 전달됩니다. Esc도 다른 키처럼 추가되며, 그만두려면 다른 곳을 누르세요."#,
    ),
    (
        r#"Listed in the input panel and in the result window."#,
        r#"입력창과 결과 창의 목록에 나옵니다."#,
    ),
    (
        r#"Starts when you come into the program from another one. Empty is any program."#,
        r#"다른 프로그램에서 이 프로그램으로 넘어올 때 시작합니다. 비워 두면 모든 프로그램입니다."#,
    ),
    (r#"Only when"#, r#"조건"#),
    (r#"Add condition"#, r#"조건 추가"#),
    (r#"All must hold."#, r#"모두 맞아야 합니다."#),
    (r#"Input mode"#, r#"입력 모드"#),
    (
        r#"Typed text can only test the program and the field."#,
        r#"입력한 글은 프로그램과 입력란만 조건으로 쓸 수 있습니다."#,
    ),
    (r#"is"#, r#"같음"#),
    (r#"is not"#, r#"같지 않음"#),
    (r#"contains"#, r#"포함"#),
    (r#"matches"#, r#"패턴과 일치"#),
    (r#"is empty"#, r#"비어 있음"#),
    (r#"is not empty"#, r#"비어 있지 않음"#),
    (r#"Set a variable"#, r#"변수 정하기"#),
    (r#"Date"#, r#"날짜"#),
    (r#"Time"#, r#"시간"#),
    (r#"Ask for text"#, r#"글 물어보기"#),
    (r#"Ask a model"#, r#"모델에 묻기"#),
    (r#"Run a command"#, r#"명령 실행"#),
    (r#"Only if"#, r#"조건 확인"#),
    (r#"Give the answer"#, r#"답변 주기"#),
    (r#"Variable"#, r#"변수"#),
    (r#"Value"#, r#"값"#),
    (r#"name"#, r#"이름"#),
    (
        r#"Only letters, digits, - and _."#,
        r#"글자, 숫자, -, _만 쓸 수 있습니다."#,
    ),
    (r#"Format"#, r#"형식"#),
    (r#"Save as"#, r#"저장할 변수"#),
    (r#"Options"#, r#"옵션"#),
    (r#"Hint"#, r#"안내 문구"#),
    (
        r#"Asked in the input panel before the rest runs. A typed trigger's {instruction:text} answers it already."#,
        r#"나머지를 실행하기 전에 입력창에서 물어봅니다. 입력 트리거의 {instruction:text}에 값을 넣었다면 묻지 않습니다."#,
    ),
    (
        r#"Without {text} in it, the selected text or the current line is added at the end."#,
        r#"{text}가 없으면 선택한 글이나 지금 줄을 끝에 붙입니다."#,
    ),
    (
        r#"Runs with /bin/sh, with the text on its input. Variables reach it as arguments, never as code, and secrets as $NAME. notify-send, curl, and the like work."#,
        r#"/bin/sh로 실행하고 글은 표준 입력으로 받습니다. 변수는 코드가 아니라 인자로만 전달되고, 비밀 값은 $NAME으로 받습니다. notify-send, curl 같은 명령을 쓸 수 있습니다."#,
    ),
    (r#"Save output as"#, r#"출력을 저장할 변수"#),
    (
        r#"Empty runs it without waiting for its output."#,
        r#"비워 두면 출력을 기다리지 않고 실행만 합니다."#,
    ),
    (
        r#"Stop after (0 is no limit)"#,
        r#"최대 실행 시간 (0이면 제한 없음)"#,
    ),
    (r#"s"#, r#"초"#),
    (
        r#"Run as root (asks with polkit)"#,
        r#"root로 실행 (polkit으로 확인)"#,
    ),
    (r#"Test"#, r#"비교"#),
    (
        r#"The automation ends here when it doesn't hold."#,
        r#"맞지 않으면 자동화가 여기서 끝납니다."#,
    ),
    (r#"Answer"#, r#"답변"#),
    (r#"How it is given"#, r#"주는 방법"#),
    (r#"Type it at the cursor"#, r#"커서 위치에 입력"#),
    (
        r#"This ends the automation."#,
        r#"여기서 자동화가 끝납니다."#,
    ),
    (
        r#"Variables (click to put one in)"#,
        r#"변수 (누르면 커서 자리에 들어갑니다)"#,
    ),
    (
        r#"Ready automations made of the same blocks as yours; change them as you like. Tools they run must be installed."#,
        r#"내 자동화와 같은 블록으로 만든 완성품입니다. 원하는 대로 고쳐 쓰세요. 실행하는 도구는 설치되어 있어야 합니다."#,
    ),
    (
        r#"Type ;ai, what you want, and ! to ask a model, about the text on the line or for new text, such as ;ai write a short thank-you note !"#,
        r#";ai, 원하는 것, !를 입력하면 줄에 있는 글이나 새로 쓸 글을 모델에 맡깁니다. 예: ;ai 짧은 감사 인사 써 줘 !"#,
    ),
    (
        r#"Type ;calc and a sum or a conversion ending in ? to type its result, such as ;calc 12*7.5? or ;calc 1 GiB to MB?. Needs qalc (libqalculate)."#,
        r#";calc 뒤에 ?로 끝나는 계산식이나 단위 변환을 입력하면 결과가 입력됩니다 (예: ;calc 12*7.5?, ;calc 1 GiB to MB?). qalc(libqalculate)가 필요합니다."#,
    ),
    (
        r#"Type ;ha and a script's name to run it, such as ;ha lights_off. Needs HA_URL and a long-lived HA_TOKEN."#,
        r#";ha와 스크립트 이름을 입력하면 실행합니다 (예: ;ha lights_off). HA_URL과 장기 HA_TOKEN이 필요합니다."#,
    ),
    (r#"Notify"#, r#"알림 보내기"#),
    (
        r#"Type ;notify, a message, and ! to show it as a desktop notification."#,
        r#";notify, 내용, !를 입력하면 데스크톱 알림으로 보여 줍니다."#,
    ),
    (r#"Date stamp"#, r#"오늘 날짜"#),
    (
        r#"Type ;today to type today's date."#,
        r#";today를 입력하면 오늘 날짜가 입력됩니다."#,
    ),
    (
        r#"A block can pick its own model"#,
        r#"블록마다 모델을 따로 고를 수 있습니다"#,
    ),
    (
        r#"Sent with every block that asks a model, before the block's own prompt."#,
        r#"모델에 묻는 모든 블록에서 블록의 프롬프트보다 먼저 함께 보냅니다."#,
    ),
    (
        r#"{original} is the text before the change, and {text} the text after it."#,
        r#"{original}은 바뀌기 전의 글, {text}는 바뀐 뒤의 글입니다."#,
    ),
    (
        r#"No models yet. Add one for automations to ask."#,
        r#"아직 모델이 없습니다. 자동화가 쓸 모델을 추가하세요."#,
    ),
    (
        r#"The models automations ask. Every profile shares them."#,
        r#"자동화가 쓰는 모델입니다. 모든 프로필이 함께 씁니다."#,
    ),
    (
        r#"Prism Type fixes text typed in the wrong input mode and runs automations."#,
        r#"Prism Type은 잘못된 입력 모드로 친 글을 고치고 자동화를 실행합니다."#,
    ),
    (
        r#"Type or paste text, then pick an automation"#,
        r#"글을 입력하거나 붙여 넣고 자동화를 고르세요"#,
    ),
    (
        r#"Pick an automation above (Alt+1…9)."#,
        r#"위에서 자동화를 고르세요 (Alt+1…9)."#,
    ),
    (
        r#"What you told automations such as Instruction to do, for ↑. Gone when you log out."#,
        r#"Instruction 같은 자동화에 입력한 지시문으로, ↑로 불러옵니다. 로그아웃하면 사라집니다."#,
    ),
    (
        r#"↑ brings back instructions typed for automations such as Instruction. Kept until you log out."#,
        r#"Instruction 같은 자동화에 입력한 지시문을 ↑로 다시 불러옵니다. 로그아웃하면 사라집니다."#,
    ),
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
