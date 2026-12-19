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
    (
        r#"A shortcut or a typed name runs AI, a command, or inserts text"#,
        r#"단축키나 입력한 이름으로 AI나 명령을 실행하거나 글을 넣습니다"#,
    ),
    (r#"AI"#, r#"AI"#),
    (r#"AI model"#, r#"AI 모델"#),
    (r#"Actions"#, r#"동작"#),
    (r#"Add an action"#, r#"동작 추가"#),
    (r#"Added"#, r#"추가됨"#),
    (
        r#"Adds the selected text or the current line to ~/notes.md."#,
        r#"선택한 글이나 지금 줄을 ~/notes.md에 덧붙입니다."#,
    ),
    (r#"All"#, r#"전체"#),
    (
        r#"An action can pick its own model"#,
        r#"동작마다 모델을 따로 고를 수 있습니다"#,
    ),
    (r#"Ask AI anywhere"#, r#"어디서나 AI에게 묻기"#),
    (r#"Calculate"#, r#"계산"#),
    (
        r#"Cannot save the secrets: {}"#,
        r#"비밀 값을 저장할 수 없습니다: {}"#,
    ),
    (r#"Default model"#, r#"기본 모델"#),
    (r#"Home Assistant script"#, r#"Home Assistant 스크립트"#),
    (r#"How it starts"#, r#"시작 방법"#),
    (
        r#"It is always in the palette too."#,
        r#"팔레트에도 항상 나옵니다."#,
    ),
    (
        r#"Lists the actions that start with a shortcut"#,
        r#"단축키로 시작하는 동작을 보여 줍니다"#,
    ),
    (r#"Look up a word"#, r#"단어 찾기"#),
    (r#"NAME"#, r#"이름"#),
    (r#"Name, such as Summarize"#, r#"이름 (예: 요약)"#),
    (r#"Needs the secrets {}"#, r#"필요한 비밀 값: {}"#),
    (r#"No actions"#, r#"동작 없음"#),
    (r#"Nothing here yet."#, r#"아직 없습니다."#),
    (r#"Nothing: the name alone."#, r#"없음: 이름만 입력합니다."#),
    (r#"Only run it"#, r#"실행만"#),
    (r#"Palette"#, r#"팔레트"#),
    (
        r#"Pause auto-conversion in typed names"#,
        r#"입력한 이름 안에서 자동 변환 멈춤"#,
    ),
    (
        r#"Posts the selected text or the current line to the address in WEBHOOK_URL (Slack, Discord, ntfy, n8n)."#,
        r#"선택한 글이나 지금 줄을 WEBHOOK_URL 주소로 보냅니다 (Slack, Discord, ntfy, n8n)."#,
    ),
    (r#"Preset"#, r#"프리셋"#),
    (r#"Recipes"#, r#"레시피"#),
    (r#"Restore the default presets"#, r#"기본 프리셋 되돌리기"#),
    (
        r#"Runs with /bin/sh as you, or as root when asked. What you type for a placeholder reaches the command as an argument, never as shell code, and a value that starts with - is refused, since the command could read it as an option. Secrets are its environment variables."#,
        r#"/bin/sh로 내 권한으로, 요청하면 root로 실행합니다. 자리표시자에 입력한 값은 셸 코드가 아니라 인자로만 전달되며, 명령이 옵션으로 읽을 수 있으므로 -로 시작하는 값은 거부합니다. 비밀 값은 환경 변수로 받습니다."#,
    ),
    (
        r#"Runs with /bin/sh. The text arrives on its input; {text}, {instruction}, {date}, and {random} reach it as arguments, never as shell code. Secrets are its environment variables, such as $WEBHOOK_URL."#,
        r#"/bin/sh로 실행합니다. 글은 표준 입력으로 받고, {text}, {instruction}, {date}, {random}은 셸 코드가 아니라 인자로만 전달됩니다. 비밀 값은 $WEBHOOK_URL 같은 환경 변수로 받습니다."#,
    ),
    (r#"Save to notes"#, r#"메모에 저장"#),
    (r#"Secrets"#, r#"비밀 값"#),
    (r#"Secrets saved"#, r#"비밀 값을 저장했습니다"#),
    (r#"Send to a webhook"#, r#"웹훅으로 보내기"#),
    (r#"Shortcut or palette"#, r#"단축키나 팔레트"#),
    (
        r#"Shows the dictionary entry of the selected word next to the cursor, with sdcv and a StarDict dictionary."#,
        r#"선택한 단어의 사전 항목을 커서 옆에 보여 줍니다. sdcv와 StarDict 사전이 필요합니다."#,
    ),
    (
        r#"Starting points made of the same presets and typed names as yours; change them as you like. Tools they run must be installed."#,
        r#"내 동작과 같은 프리셋과 입력 이름으로 만든 출발점입니다. 원하는 대로 고쳐 쓰세요. 실행하는 도구는 설치되어 있어야 합니다."#,
    ),
    (
        r#"Starts the preset as its shortcut would. What is typed for {instruction:text} is its instruction, and other placeholders fill the preset's of the same names."#,
        r#"단축키처럼 프리셋을 시작합니다. {instruction:text}에 입력한 내용이 지시문이 되고, 다른 자리표시자는 프리셋의 같은 이름 자리표시자를 채웁니다."#,
    ),
    (r#"Stop after"#, r#"최대 실행 시간"#),
    (r#"Text"#, r#"글"#),
    (
        r#"The selected text or the current line, and an instruction you type when it starts. On an empty line, the instruction alone."#,
        r#"선택한 글이나 지금 줄, 그리고 시작할 때 입력하는 지시문. 빈 줄에서는 지시문만."#,
    ),
    (
        r#"The selected text or the current line, on the command's input and as {text}. It may take none."#,
        r#"선택한 글이나 지금 줄을 명령의 표준 입력과 {text}로 받습니다. 없어도 됩니다."#,
    ),
    (
        r#"The selected text, or the current line."#,
        r#"선택한 글, 또는 지금 줄."#,
    ),
    (
        r#"The text is typed in place of the name."#,
        r#"이름 자리에 글이 입력됩니다."#,
    ),
    (r#"This name is taken."#, r#"이미 있는 이름입니다."#),
    (r#"Translate offline"#, r#"오프라인 번역"#),
    (
        r#"Translates Korean into English on this computer with argos-translate and its ko→en package; change -f and -t for other languages."#,
        r#"argos-translate와 ko→en 패키지로 이 컴퓨터에서 한국어를 영어로 번역합니다. 다른 언어는 -f와 -t를 바꾸세요."#,
    ),
    (
        r#"Type {p}ai, what you want, and ! to have the Instruction preset write it at the cursor."#,
        r#"{p}ai, 원하는 것, !를 입력하면 Instruction 프리셋이 커서 위치에 써 줍니다."#,
    ),
    (
        r#"Type {p}calc and a sum or a conversion ending in ? to type its result, such as {p}calc 12*7.5? or {p}calc 1 GiB to MB?. Needs qalc (libqalculate)."#,
        r#"{p}calc 뒤에 ?로 끝나는 계산식이나 단위 변환을 입력하면 결과가 입력됩니다 (예: {p}calc 12*7.5?, {p}calc 1 GiB to MB?). qalc(libqalculate)가 필요합니다."#,
    ),
    (
        r#"Type {p}ha and a script's name to run it, such as {p}ha lights_off. Needs HA_URL and a long-lived HA_TOKEN."#,
        r#"{p}ha와 스크립트 이름을 입력하면 실행합니다 (예: {p}ha lights_off). HA_URL과 장기 HA_TOKEN이 필요합니다."#,
    ),
    (r#"Typed"#, r#"입력"#),
    (
        r#"Typed as {}, then Space or Enter."#,
        r#"{}를 입력하고 Space나 Enter."#,
    ),
    (r#"Typed name"#, r#"입력한 이름"#),
    (r#"Typed names"#, r#"입력 이름"#),
    (r#"Typed names start with"#, r#"입력 이름 앞 글자"#),
    (
        r#"Values such as tokens and webhook addresses, kept apart from the settings in a file only you can read. Commands get them as environment variables ($NAME). Every profile shares them."#,
        r#"토큰이나 웹훅 주소 같은 값으로, 설정과 따로 나만 읽을 수 있는 파일에 둡니다. 명령은 환경 변수($NAME)로 받습니다. 모든 프로필이 함께 씁니다."#,
    ),
    (r#"What happens with the result"#, r#"결과 처리"#),
    (
        r#"What is typed for {} in the name."#,
        r#"이름의 {} 자리에 입력한 값."#,
    ),
    (r#"What it runs"#, r#"실행하는 것"#),
    (r#"What it takes"#, r#"받는 것"#),
    (r#"What the preset says."#, r#"프리셋 설정을 따릅니다."#),
    (
        r#"Words after a name's first word stay as typed until it ends"#,
        r#"이름의 첫 단어 뒤로는 끝날 때까지 입력한 그대로 둡니다"#,
    ),
    (r#"Your actions"#, r#"내 동작"#),
    (r#"name, such as fix"#, r#"이름 (예: fix)"#),
    (r#"value"#, r#"값"#),
    (r#"✓ Done"#, r#"✓ 완료"#),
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
        r#"Lists this profile's presets"#,
        r#"이 프로필의 프리셋을 보여 줍니다"#,
    ),
    (
        r#"A preset can pick its own model"#,
        r#"프리셋마다 다른 모델을 고를 수도 있습니다"#,
    ),
    (r#"Shared by all profiles"#, r#"모든 프로필 공통"#),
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
    (r#"Features in this profile"#, r#"이 프로필의 기능"#),
    (r#"AI assistant"#, r#"AI 도우미"#),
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
    (r#"Learn after this many uses"#, r#"이만큼 쓰면 배우기"#),
    (r#"added"#, r#"직접 추가"#),
    (r#"chosen"#, r#"한/영으로 선택"#),
    (
        r#"What this profile does. Apps can each use a different profile."#,
        r#"이 프로필에서 쓸 기능입니다. 앱마다 다른 프로필을 쓸 수 있습니다."#,
    ),
    (r#"In the {} profile"#, r#"{} 프로필"#),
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
    (r#"Wait before suggesting (ms)"#, r#"추천 전 대기 시간(ms)"#),
    (r#"Suggestions"#, r#"추천 개수"#),
    (r#"Insert the first suggestion"#, r#"첫 추천 넣기"#),
    (
        r#"Alt+1 to Alt+9 pick any suggestion"#,
        r#"Alt+1~Alt+9로 원하는 추천을 고릅니다"#,
    ),
    (
        r#"Learned from your typing; they stay on this computer"#,
        r#"입력에서 배우며, 이 컴퓨터에만 저장됩니다"#,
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
    (r#"Learn words I type"#, r#"입력한 단어 배우기"#),
    (r#"Show what changed"#, r#"바뀐 내용 보여 주기"#),
    (
        r#"A brief note at the cursor after each conversion"#,
        r#"변환할 때마다 커서 옆에 잠깐 표시"#,
    ),
    (
        r#"Short names that expand to saved text"#,
        r#"짧은 이름을 저장한 글로 펼치기"#,
    ),
    (
        r#"Pause auto-conversion in snippets"#,
        r#"스니펫에서 자동 변환 멈추기"#,
    ),
    (
        r#"Words after a snippet's first word stay as typed until it ends"#,
        r#"스니펫의 첫 단어 뒤에 치는 단어는 스니펫이 끝날 때까지 친 그대로 둡니다"#,
    ),
    (
        r#"name, such as sig or today date {format}"#,
        r#"이름, 예: sig 또는 today date {format}"#,
    ),
    (r#"Runs a command"#, r#"명령 실행"#),
    (r#"Command, such as date +%F"#, r#"명령, 예: date +%F"#),
    (r#"Only run it, type nothing"#, r#"실행만 하고 쓰지 않기"#),
    (
        r#"Run as administrator (asks with polkit)"#,
        r#"관리자 권한으로 실행 (polkit으로 확인)"#,
    ),
    (
        r#"Runs with /bin/sh as you, or as root when asked. What you type for a placeholder reaches the command as an argument, never as shell code, and a value that starts with - is refused, since the command could read it as an option. Without "Only run it", the output is typed where the snippet was."#,
        r#"/bin/sh로 내 계정에서 실행하고, 관리자 권한을 켜면 root로 실행합니다. placeholder에 친 값은 셸 코드가 아니라 인자로만 명령에 전달되고, 명령이 옵션으로 읽을 수 있으므로 -로 시작하는 값은 거부합니다. "실행만 하고 쓰지 않기"가 꺼져 있으면 출력이 스니펫 자리에 입력됩니다."#,
    ),
    (r#"Placeholders"#, r#"Placeholder"#),
    (
        r#"A word in braces in a name takes the word typed there, and the same braces in the text or command put it in. {name:number} takes only a number, {name:word} only letters and digits, and {name:text} a whole sentence, which needs a word after it that ends the sentence."#,
        r#"이름에서 중괄호로 감싼 단어는 그 자리에 친 단어를 받고, 글이나 명령의 같은 중괄호에 그 값이 들어갑니다. {name:number}는 숫자만, {name:word}는 글자와 숫자만, {name:text}는 문장 전체를 받으며, {name:text} 뒤에는 문장을 끝내는 단어가 있어야 합니다."#,
    ),
    (r#"You type"#, r#"입력"#),
    (r#"Stop typing its output after"#, r#"출력을 기다리는 시간"#),
    (
        r#"0 waits as long as it takes"#,
        r#"0이면 끝날 때까지 기다림"#,
    ),
    (
        "{} is no placeholder: use {name}, {name:number}, {name:word}, or {name:text}",
        "{}는 placeholder가 아닙니다: {name}, {name:number}, {name:word}, {name:text} 중 하나를 쓰세요",
    ),
    (
        r#"This never expands: a {name:text} placeholder needs a word after it, such as AI {prompt:text} !"#,
        r#"펼쳐지지 않습니다: {name:text} placeholder 뒤에는 단어가 있어야 합니다. 예: AI {prompt:text} !"#,
    ),
    (
        r#"This takes one word before the end. For a whole sentence, use {name:text}, such as claude {prompt:text};"#,
        r#"끝 글자 앞에 단어 하나만 받습니다. 문장 전체를 받으려면 {name:text}를 쓰세요. 예: claude {prompt:text};"#,
    ),
    (r#"Prefix"#, r#"접두사"#),
    (
        r#"Before a name, such as {}sig or {}today date yyyymmdd, then Space or Enter"#,
        r#"이름 앞에 칩니다. 예: {}sig, {}today date yyyymmdd 다음 스페이스나 엔터"#,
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
        r#"Placeholders: {{text}}, {{instruction}} (asked for when the preset runs), {{your_language}} (your system's language, for answers such as Explain)"#,
        r#"자리표시자: {{text}}, {{instruction}} (프리셋을 실행할 때 물어봄), {{your_language}} (시스템 언어, Explain 같은 답변용)"#,
    ),
    (r#"Remember instructions I type"#, r#"입력한 지시문 기억"#),
    (
        r#"↑ brings back instructions typed for presets such as Instruction. Kept until you log out."#,
        r#"Instruction 같은 프리셋에 입력한 지시문을 ↑로 다시 불러옵니다. 로그아웃하면 사라집니다."#,
    ),
    (r#"Instructions"#, r#"지시문"#),
    (r#"{} instructions"#, r#"지시문 {}개"#),
    (
        r#"What you told presets such as Instruction to do, for ↑. Gone when you log out."#,
        r#"Instruction 같은 프리셋에 입력한 지시문으로, ↑로 불러옵니다. 로그아웃하면 사라집니다."#,
    ),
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
    (
        r#"Sent with every preset, before the preset's own prompt."#,
        r#"모든 프리셋에 프리셋 프롬프트보다 먼저 함께 보냅니다."#,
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
    (r#"Korean layout"#, r#"한글 자판"#),
    (
        r#"Follows the keyboard set in fcitx5-hangul, and English follows the keyboard of the fcitx5 group. Japanese uses romaji on the English layout."#,
        r#"fcitx5-hangul에서 고른 자판을 따르고, 영문은 fcitx5 그룹의 키보드를 따릅니다. 일본어는 영문 자판의 로마자 입력을 씁니다."#,
    ),
    (r#"Snippets"#, r#"스니펫"#),
    (r#"Rename"#, r#"이름 바꾸기"#),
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
    (
        r#"Follows {}. Settings marked ● are changed here; click a mark to follow again."#,
        r#"{} 프로필을 따릅니다. ● 표시는 여기서 바꾼 설정이며, 표시를 누르면 다시 따릅니다."#,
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
    (
        r#"New at every use, such as a password. Pick the options, then put the variable in a snippet's text."#,
        r#"쓸 때마다 새로 만들어집니다(예: 비밀번호). 옵션을 고른 뒤 변수를 스니펫 글에 넣으세요."#,
    ),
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
    (r#"Add to the new snippet"#, r#"새 스니펫에 넣기"#),
    (r#"0 is automatic"#, r#"0이면 자동"#),
    (r#"0 keeps the model loaded"#, r#"0이면 계속 올려 둡니다"#),
    (
        r#"A word you add is known at once."#,
        r#"직접 추가한 단어는 바로 아는 단어가 됩니다."#,
    ),
    (
        r#"A word you undo several times is left alone from then on."#,
        r#"여러 번 되돌린 단어는 그 뒤로 바꾸지 않습니다."#,
    ),
    (r#"All profiles"#, r#"모든 프로필"#),
    (r#"Conversions you undid"#, r#"되돌린 변환"#),
    (r#"Detection"#, r#"판단"#),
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
    (
        r#"The models presets run on. Every profile shares them."#,
        r#"프리셋을 실행하는 모델입니다. 모든 프로필이 함께 씁니다."#,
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
    (
        r#"{{original}} is the text before the change."#,
        r#"{{original}}은 바뀌기 전의 글입니다."#,
    ),
    (r#"{} KB"#, r#"{} KB"#),
    (r#"{} pairs"#, r#"{}쌍"#),
    (r#"{} words"#, r#"단어 {}개"#),
    (r#"Start over"#, r#"처음으로"#),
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
