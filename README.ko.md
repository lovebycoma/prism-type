> [!WARNING]
> 본 프로젝트는 개인이 만든 바이브 코딩 프로젝트로 일부 사람의 검수를 거쳐 배포되지만 업데이트가 중단될 위험이 있으므로 의존성을 높이지 않는 것을 추천합니다. 이 프로젝트를 포함하여 인터넷에서 코드를 내려받을 때는 코드를 꼼꼼히 살펴보시기를 권합니다.

<div align="center">

[English](README.md) | **한국어**

![Prism Type](docs/cover.webp)

# Prism Type

fcitx5 작성 도우미

</div>

Prism Type은 fcitx5 환경에서 오프라인으로 동작하는 작성 도우미입니다. 

- 자동 한/영/일: 자동으로 한국어, 영어, 일본어를 오갑니다.
- AI 도우미: 프롬프트 프리셋을 통해 빠르게 문장을 다시 쓸 수 있습니다.
- 스니펫: 반복적으로 입력하는 단어와 문장을 보관하고 스니펫으로 빠르게 작성합니다.
- 단어 추천: 평소 작성 습관을 학습하여 다음 문장을 예측하고 추천합니다.

모든 행동은 개인정보 보호를 위해 오프라인으로 동작하며 원하는 경우 외부 AI를 사용할 수 있습니다.

## 빠른 설치

fcitx5가 필요합니다. 자동 변환은 fcitx5 입력기 그룹에 있는 입력기 사이에서 동작하므로, 쓰는 입력기를 그룹에 추가하면 됩니다.

| 언어 | 입력기 | 패키지 (Arch, Fedora, Debian/Ubuntu) |
| --- | --- | --- |
| 영어 | `keyboard-us` 같은 키보드 자판 | `fcitx5` |
| 한국어 | `hangul` | `fcitx5-hangul` |
| 일본어 | `mozc` (로마자 입력) | `fcitx5-mozc` |

입력기가 하나뿐이면 자동 변환은 꺼지게 되며, 두 개라면 두 언어끼리만 자동 변환이 됩니다.

모든 기능은 꺼진 채로 시작합니다. 설정의 프로필 페이지에서 글쓰기 도우미, 언어별 자동 변환, 스니펫, 단어 추천 중 필요한 것을 켜세요.

빌드하려면 Rust 1.88 이상과 fcitx5 5.1 이상의 개발 파일이 필요합니다.

```sh
curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh
```

git으로 소스를 받아 빌드하고 홈 디렉터리에 설치합니다. 필요한 도구가 없으면 설치 명령을 알려줍니다. 다시 실행하면 업데이트되고, `| sh -s -- uninstall`로 지울 수 있습니다. 설치 후에는 fcitx5를 재시작해주세요(`fcitx5 -rd`).

### 패키지로 설치

- Arch: `cd packaging/arch && makepkg -si`
- Fedora: `packaging/fedora/build.sh`
- Debian 13, Ubuntu 24.04 이상: `packaging/debian/build.sh`
- NixOS:

```nix
# flake.nix inputs
prism-type.url = "github:lovebycoma/prism-type";

# configuration.nix
i18n.inputMethod = {
  enable = true;
  type = "fcitx5";
  fcitx5.addons = [
    inputs.prism-type.packages.${pkgs.system}.default
    pkgs.fcitx5-hangul   # 한국어를 쓴다면
    pkgs.fcitx5-mozc     # 일본어를 쓴다면
  ];
};
```

### 모델

AI 기능을 쓰려면 모델을 하나 이상 추가해야 합니다. 설정 → AI의 모델 목록에서 추가를 누르고 로컬, CLI 도구, API 중에 고르면 됩니다. 프리셋처럼 이름을 붙여 두고 프리셋마다 다른 모델을 쓸 수도 있습니다.

로컬 모델은 llama.cpp를 설치하고 원하는 모델의 GGUF 파일을 받으면 됩니다.

```sh
prism-type model pull https://example.com/model.gguf
```

설정 → AI의 모델 파일에 링크를 넣어도 되고, 이미 가진 gguf 파일을 `~/.local/share/prism-type/models`에 넣어도 됩니다.

## 사용법

설정은 `prism-type-gui`로 엽니다. 프로필에서 쓸 기능을 켜면 그 기능의 메뉴가 생깁니다.

### AI

문장을 선택하거나, 문장을 모두 작성하면 설정된 단축키(기본값 `Ctrl+Alt+Space`)를 눌러 기능을 사용할 수 있습니다.

등록된 프롬프트 프리셋 중 하나를 선택하여 AI가 다시 작성해준 문장으로 대체합니다.

결과는 커서 옆 후보 창에 뜨고 Enter로 적용, Esc로 취소합니다. 선택한 글이 없으면 지금 줄에 적용됩니다. 프리셋은 설정 → AI에서 만들 수 있고, 프롬프트의 `{{text}}` 자리에 글이 들어갑니다.

**로컬 AI 사용 시:**
인터넷 없이 컴퓨터 안에서 돌아갑니다. 모델을 추가할 때 로컬을 고르고 받아둔 gguf 파일을 선택하면 됩니다.

**CLI 사용 시:**
Codex(ChatGPT), Claude Code, Antigravity(Google), Vibe(Mistral) 등 CLI 도구가 깔려있다면, Headless 모드로 빠르게 AI를 이용할 수 있습니다. 모델을 추가할 때 CLI 도구를 고르고 명령을 넣으면 됩니다(기본값 `vibe -p {prompt}`). API 키 없이 개인 구독으로 쓸 수 있습니다.

**API 사용 시:**
OpenAI, Anthropic, Google 호환 API를 사용할 수 있습니다. Base URL만 바꾸면 Mistral이나 OpenRouter 같은 곳도 쓸 수 있습니다. 모델마다 키와 주소를 따로 두니 여러 서비스를 함께 넣어도 됩니다.

### 자동 변환

잘못된 입력 모드로 친 단어를 알아서 바꿔줍니다. `dkssud`는 `안녕`, `ㅗ디ㅣㅐ`는 `hello`, `arigatou`는 `ありがとう`가 됩니다. 잘못 바뀌었다면 바로 한/영 키를 누르면 되돌아갑니다.

AI 없이 사전과 통계로만 판단해서 빠릅니다. 키를 누를 때마다 영어, 한글, 로마자로 동시에 읽어 보고 말이 되는 쪽을 고르는데, 한 언어로만 읽히는 순간에는 스페이스 전에도 바로 바뀝니다.

`to`와 `새`처럼 둘 다 말이 되는 단어는 일단 두었다가 다음 단어를 보고 같이 고칩니다. `내 github에서`, `나 Chat GPT 등을`처럼 사이에 영어가 끼어 있어도 괜찮고, `CLI` 같은 약어 뒤에서는 위쪽 줄의 글도 참고합니다. `keyboard가`처럼 영어 뒤에 붙은 조사도 알아봅니다. 언어 쌍마다 켜고 끌 수도 있습니다.

사전에 없는 이름이나 신조어는 계속 쓰다 보면 배우고, 자동 변환 메뉴에서 직접 추가할 수도 있습니다.

스페이스나 마침표를 치기 전까지 바뀌지 않는 단어가 신경 쓰인다면 "기다리면 변환"을 켜 보세요. 잠깐 멈추면 스페이스를 친 것처럼 바꿔줍니다.

### 단어 추천

띄어쓰기 후 잠깐 멈추면 다음에 자주 쓰는 단어가 뜹니다. Tab으로 넣거나 Alt+숫자로 고르면 됩니다. 직접 쓴 글에서 배우기 때문에 처음에는 비어 있다가 쓸수록 늘어납니다. 배운 단어 쌍은 단어 추천 메뉴에서 보고 지울 수 있습니다.

### 스니펫

`;sig`처럼 접두사와 이름을 치고 스페이스를 누르면 저장해둔 글로 바뀝니다. `{date}`, `{time}`으로 날짜와 시간도 넣을 수 있습니다.

### 프로필

앱마다 설정을 다르게 쓰고 싶을 때 씁니다. 예를 들어 코드 편집기에서는 자동 변환을 끄는 식입니다. 설정 → 앱별 설정에서 프로그램 이름으로 지정합니다.

### 터미널

```sh
echo "I has a apple" | prism-type grammar
prism-type run "To English" "오늘 회의는 3시에 시작합니다"
prism-type grammar -r Vibe "I has a apple"   # 다른 모델로
prism-type convert "dkssudgktpdy"    # 안녕하세요
```

## 문제 해결

특정 앱에서 변환이 이상하면 설정 → 정보에서 디버그 기록을 켜고 `$XDG_RUNTIME_DIR/prism-type/debug.log`를 확인해주세요. 입력한 키가 기록되니 확인 후에는 꺼주세요.

## 개인정보

자동 변환과 단어 추천은 컴퓨터 안에서만 처리됩니다. 외부 AI를 쓰도록 설정한 경우에만 해당 글이 그 서비스로 전송됩니다. 배운 단어는 `~/.local/share/prism-type`에 저장됩니다.

## 제거

```sh
curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh -s -- uninstall --purge
```

패키지로 설치했다면 패키지 관리자로 지운 뒤 `prism-type purge`로 설정을 지워주세요.

## 소스에서 빌드

```sh
cargo build --release
make test
```

구조는 [AGENTS.md](AGENTS.md), 기능 목록은 [TODO.md](TODO.md)에 있습니다.

## 라이선스

코드는 MIT, 단어 목록은 CC BY-SA 4.0입니다. 자세한 내용은 [data/LICENSE](data/LICENSE)를 참고해주세요.
