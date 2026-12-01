# Prism Type

Linux의 fcitx5에서 쓰는 AI 글쓰기 도우미와, 오프라인으로 동작하는
영어·한국어·일본어 자동 변환기입니다. [English](README.md)

- **어디서나 더 나은 글쓰기.** 아무 앱에서나 글을 선택하고 단축키를 누르세요.
  프리셋이 글을 프롬프트로 만들어 모델에 보내고, 받은 결과를 바로 적용할 수
  있습니다. 문법, 다듬기, 다시 쓰기, 번역, 설명이 기본 프리셋으로 들어
  있습니다. 프리셋은 원하는 만큼 추가할 수 있고, 프리셋마다 단축키와 모델을
  따로 정할 수 있습니다.
- **입력 모드를 바꾸지 않고 타이핑.** 잘못된 모드로 친 단어를 치는 동안
  고칩니다. `dkssud`는 `안녕`, `ㅗ디ㅣㅐ`는 `hello`가 되고, `arigatou`는
  mozc에서 `ありがとう`가 됩니다. 입력기도 함께 바뀝니다. 판단은 컴퓨터 안의
  단어 목록과 통계로 하므로 즉시 끝나고, 입력한 내용이 밖으로 나가지 않습니다.
  한 언어로만 읽히는 순간 스페이스를 기다리지 않고 바뀌고, 영어 단어 뒤의
  조사도 함께 바뀝니다(`keyboardrk` → `keyboard가`).
  분명한 단어가 나오면 그 앞의 애매한 단어들도 함께 고칩니다. 한글 모드에서
  `to the`를 치면 처음에는 `새`로 보이다가 둘 다 `to the`가 되고, 영어
  모드에서 `so vhs ans`를 치면 `내 폰 문`이 됩니다.
- **오프라인 우선.** 프리셋은 llama.cpp로 로컬 Gemma 4 모델에서 실행됩니다.
  본인 API 키로 OpenAI, Claude, Mistral, Gemini도 쓸 수 있고, 모델은 계정에서
  쓸 수 있는 목록에서 고릅니다.
- **필요한 기능만.** 프로필이 어디서 무엇을 할지 정합니다. 글쓰기 도우미,
  자동 변환, 쓸 프리셋을 고르고, 앱마다 다른 프로필을 쓰거나 아예 끌 수
  있습니다. 입력기가 없는 언어는 불러오지 않으므로, 한 언어만 쓴다면 글쓰기
  도우미만 써도 됩니다.
- **자유 소프트웨어.** MIT 라이선스입니다. 사용 정보 수집도, 계정도 없습니다.

자동 변환은 모든 라틴 자판(QWERTY, Dvorak, Colemak, Colemak-DH, Workman)과
모든 한글 자판(두벌식, 세벌식 390, 세벌식 최종, 세벌식 순아래)에서 동작합니다.
일본어는 로마자 입력을 씁니다.

## 설치

fcitx5가 필요합니다. 자동 변환은 fcitx5 입력기 그룹에 있는 입력기 사이에서
동작하므로, 쓰는 입력기를 그룹에 추가하세요.

| 언어 | 입력기 | Arch 패키지 |
| --- | --- | --- |
| 영어 | `keyboard-us` 같은 키보드 자판 | `fcitx5` |
| 한국어 | `hangul` | `fcitx5-hangul` |
| 일본어 | `mozc` (로마자 입력) | `fcitx5-mozc` |

입력기가 하나뿐이면 자동 변환은 꺼진 채로 있고, 글쓰기 도우미는 그대로
동작합니다.

### Arch Linux, Artix

홈 디렉터리 밖은 건드리지 않는 사용자 단위 설치입니다.

```sh
sudo pacman -S --needed rust cmake fcitx5
./install.sh
```

패키지로 만들 수도 있습니다.

```sh
cd packaging/arch && makepkg -si
```

설치한 뒤 fcitx5를 다시 시작하세요. 로그아웃했다가 다시 로그인하거나
`fcitx5 -rd`를 실행하면 됩니다.

### NixOS

```nix
# flake.nix inputs
prism-type.url = "github:lovebycoma/prism-type";

# configuration.nix
i18n.inputMethod = {
  enable = true;
  type = "fcitx5";
  fcitx5.addons = [
    inputs.prism-type.packages.${pkgs.system}.default
    pkgs.fcitx5-hangul   # 선택, 한국어
    pkgs.fcitx5-mozc     # 선택, 일본어
  ];
};
```

### 모델

프리셋은 기본으로 로컬 모델을 씁니다. llama.cpp를 설치하고(Arch는 AUR의
`llama.cpp`, `llama.cpp-vulkan`, `llama.cpp-cuda` 중 하나, NixOS는
`llama-cpp`) 모델을 한 번 내려받으세요.

```sh
prism-type model list
prism-type model pull gemma-4-e4b-it-q4_0     # 4.6 GB, 권장
```

설정 → Models에서도 모든 모델을 내려받고, 이어 받고, 멈추고, 지울 수
있습니다. 그다음부터는 인터넷에 연결하지 않습니다. **Show uncensored
models**를 켜면 요청을 거절하지 않도록 만든 Gemma 4 모델(huihui-ai의
abliterated 판)도 고를 수 있습니다.

클라우드 제공자를 쓰려면 설정 → Models에서 API 키를 넣고 **Fetch models**를
누른 뒤 모델을 고르세요. 클라우드 모델은 미리 정해 두지 않습니다.

모델은 각 제공자의 구조화 출력 기능으로 정해진 JSON 형식(`{"result": "..."}`)
으로만 답합니다. llama.cpp는 문법으로 이를 강제합니다. 그래서 헷갈린 모델이
덧붙인 말이 글에 섞이지 않습니다. 지원하지 않는 모델이라면 설정 → 모델에서
**엄격한 응답 형식**을 끄세요.

## 사용법

| 단축키 | 동작 |
| --- | --- |
| Ctrl+Alt+G | 문법 프리셋 |
| Ctrl+Alt+F | 다듬기 프리셋 |
| Ctrl+Alt+R | 다시 쓰기 프리셋 |
| Ctrl+Alt+N | 번역 프리셋 |
| Ctrl+Alt+E | 설명 프리셋 |
| Ctrl+Alt+Space | 모든 프리셋을 고르는 팔레트 |
| Ctrl+Alt+W | 자동 변환 일시 정지·재개 |
| 변환 직후 한/영 키(또는 언어 전환 키) | 변환 되돌리기 (세 번 되돌린 단어는 다시 변환하지 않음) |

변환할 때마다 커서 옆에 `dkssud → 안녕 ↶ 한/영`처럼 바뀐 내용이 다음 키를 칠
때까지 잠깐 보입니다.

단축키는 선택한 글에 적용되고, 선택한 글이 없으면 커서가 있는 줄에 적용됩니다.
팔레트, 진행 상황, 결과는 커서 옆 입력기 후보 창(한자 후보가 뜨는 그 창)에
나옵니다. Enter로 적용, Tab으로 큰 창 열기, Esc로 취소합니다. 바뀐 부분은
지운 글에 취소선, 더한 글에 밑줄로 표시합니다.

따로 창을 띄우고 싶다면 설정 → Presets에서 **Show results → In a window**를
고르세요. 창에서는 Enter로 적용, Esc로 닫기, Alt+1…9로 프리셋을 바꿉니다.
창의 app id는 `prism-type-popup`이라서, 타일링 창 관리자에서 떠 있는 창으로
띄울 수 있습니다. 예를 들면 다음과 같습니다.

```kdl
// niri: ~/.config/niri/config.kdl
window-rule {
    match app-id="^prism-type-popup$"
    open-floating true
}
```

```
# sway: for_window [app_id="prism-type-popup"] floating enable
# Hyprland: windowrulev2 = float, class:^(prism-type-popup)$
```

설정은 `prism-type-gui`로 엽니다(앱 메뉴에도 있습니다). 시스템 글꼴과
테마를 따르고, 좁은 화면에 맞춰 배치가 바뀌며, 로캘이 한국어면 한국어로
나옵니다. 단축키는 칸을 누른 뒤 원하는 키를 누르면 지정됩니다. fcitx5 자체
애드온 설정(fcitx5-configtool → 애드온 → Prism Type)에서도 Prism Type을 켜고
끌 수 있습니다.

### 프로필과 앱별 설정

Prism Type이 하는 일은 모두 프로필 안에 있습니다. 자동 변환과 글쓰기 도우미를
쓸지, 그 프로필의 프리셋, 모델, 스니펫, 모든 자동 변환 설정(자판, 학습한
단어)을 프로필마다 정합니다. 설정 창 사이드바에서 프로필을 고르면 기능,
프리셋, 모델, 자동 변환, 스니펫이 하위 메뉴로 열립니다. 기본 프로필(★)이 전체에
적용되고, 설정 → 앱별 설정에서 일치하는 프로그램에 다른 프로필을 주거나
Prism Type을 끕니다. API 키와 내려받은 모델은 모든 프로필이 함께 씁니다.
프로그램은 fcitx5가 알려 주는 이름을 정규 표현식으로 비교합니다.

```toml
profile = "Default"            # the default profile

[[profiles]]
name = "Default"

[[profiles]]
name = "Code"
[profiles.conversion]
enabled = false
[profiles.assistant]
default_route = "anthropic"
[[profiles.presets]]
name = "Explain"
prompt = "Explain this code briefly.\n\n{{text}}"
output = "answer"

[[apps]]
program = "code|codium|.*terminal.*"
profile = "Code"

[[apps]]
program = "steam_app_.*"
profile = "off"
```

### 학습한 단어

두 언어로 모두 읽히는 단어는 프로필의 자동 변환 → 학습한 단어에 최종 언어와
함께 추가하세요. 예: `뜸` → 한국어, `github` → 영어. 사전보다 우선하지만
앞뒤 단어도 봅니다. 앞 단어가 분명한 한국어면 한국어를, 다음 단어가 분명한
영어면 다시 영어로 바꿉니다.

### 입력란

앱은 입력란이 어떤 용도인지 fcitx5에 알려 줍니다. 기본으로 이메일과 숫자
입력란(전화번호, 날짜, 시간 포함)에서는 자동 변환을 하지 않고, 프로필의 자동
변환 → 입력란에서 웹 주소, 터미널, 이름 입력란도 고를 수 있습니다. 비밀번호
입력란은 항상 건드리지 않습니다.

### 스니펫

접두사와 이름을 치고 스페이스나 엔터를 누르면 펼쳐집니다. 예: `;sig` → 서명.
스니펫은 프로필의 스니펫 화면에서 추가합니다. 이름은 어느 입력 모드로 쳐도
되고(`;서명`도 됩니다), 여러 줄로 쓸 수 있으며, 자동 변환을 꺼도 동작합니다.
펼친 직후 언어 전환 키를 누르면 되돌립니다.

스니펫 글에 날짜와 시간을 넣을 수 있습니다: `{date}`(2024-03-05),
`{time}`(14:07), 또는 `{date:yyyy mm dd}`, `{time:오전/오후 h:mm}`처럼 형식을
지정합니다. 형식은 스프레드시트 문자를 씁니다: `yyyy`, `M`/`MM`, `d`/`dd`,
`H`/`HH`, `h`/`hh`, `m`/`mm`(시 뒤에서는 분, 그 밖에는 월), `s`/`ss`, `AM/PM`,
`ddd`/`dddd`(Tue, Tuesday), `aaa`/`aaaa`(화, 화요일).

```toml
[profiles.snippets]
prefix = ";"
[profiles.snippets.items]
sig = "Best regards,\nMingyu"
today = "{date:yyyy.m.d (aaa)}"
```

### 프리셋

프리셋은 프롬프트 템플릿, 결과 형식, 단축키, 모델로 이루어집니다.
템플릿에는 다음 자리표시자를 쓸 수 있습니다.

| 자리표시자 | 값 |
| --- | --- |
| `{{text}}` | 선택한 글. 없으면 프롬프트 끝에 붙입니다. |
| `{{language}}` | 글의 언어(문자로 추측) |
| `{{your_language}}` | 내 언어(프로필의 프리셋 페이지, `auto`는 시스템 로캘을 따름) |
| `{{target_language}}` | 내 언어. 글이 이미 내 언어면 "번역할 언어" |

결과는 하나씩 고를 수 있는 변경 사항, 고칠 수 있는 대체 글, 읽기 전용 답변
중 하나로 보여 줍니다. 프리셋은 프로필마다 따로
`~/.config/prism-type/config.toml`에 저장됩니다.

```toml
[[profiles.presets]]          # [[profiles]] 항목 안에 씁니다
name = "존댓말"
prompt = "다음 글을 공손한 존댓말로 바꿔 주세요. 결과만 답하세요.\n\n{{text}}"
output = "replace"          # diff, replace, answer 중 하나
hotkey = "Control+Alt+j"
route = "anthropic"         # 제공자[:모델], 비우면 기본 모델
```

### 터미널

```sh
prism-type presets --profile Code
echo "I has a apple" | prism-type grammar
prism-type translate "오늘 회의는 3시에 시작합니다"
prism-type run formal < draft.txt
prism-type run -p "{{text}}에서 할 일만 뽑아 주세요" < notes.txt
prism-type convert "dkssudgktpdy"          # 안녕하세요
```

## 문제 해결

특정 앱에서 변환이 이상하면 설정 → 정보 → 디버그 기록을 켜고 문제를 다시
일으킨 뒤 `$XDG_RUNTIME_DIR/prism-type/debug.log`를 확인하세요. 입력한 키가
기록되므로 다 쓰면 끄세요. 이 파일은 재부팅하거나 `prism-type purge`를 하면
사라집니다.

## 개인정보

자동 변환은 fcitx5 애드온 안에서 처리되고, 입력한 내용이 컴퓨터 밖으로
나가지 않습니다. 프리셋은 클라우드 제공자로 보내도록 정하지 않는 한 로컬
모델을 씁니다. 클라우드로 정한 경우에도 그 프리셋의 글만 해당 제공자에게
직접 보냅니다. Prism Type은 아무것도 수집하지 않습니다.

이름이나 용어를 배우려고, 사전에 없는 단어를 그대로 쓰면 횟수와 함께
`~/.local/share/prism-type/typed.tsv`에 저장합니다. 비밀번호 입력란이나 변환을
끈 입력란에서는 저장하지 않습니다. 프로필의 자동 변환 → 입력에서 배운 단어에서
목록을 보고 지우거나 끌 수 있고, `prism-type purge`가 파일을 지웁니다.

## 제거

프로그램을 지운 뒤 데이터를 지우세요.

```sh
./install.sh uninstall --purge     # 사용자 단위 설치: 파일과 데이터 삭제
# 또는
prism-type purge                   # 설정, 학습한 단어, 모델 삭제
sudo pacman -R prism-type          # 패키지로 설치한 경우
```

모든 데이터는 `~/.config/prism-type`, `~/.local/share/prism-type`,
`$XDG_RUNTIME_DIR/prism-type`에 있습니다.

## 소스에서 빌드

```sh
cargo build --release
make test        # 단위 테스트와 fcitx5 통합 테스트
```

구조는 [AGENTS.md](AGENTS.md), 기능 목록은 [TODO.md](TODO.md)를 보세요.

## 라이선스

MIT입니다. 함께 들어 있는 단어 목록은 CC BY-SA 4.0이고, 일본어 읽기 데이터에는
IPAdic 고지가 붙습니다. [data/LICENSE](data/LICENSE)를 보세요.
