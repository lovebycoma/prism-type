> [!WARNING]
> Prism Type is a personal vibe-coded project, and updates may stop at any time. [Sponsoring](https://litt.ly/itsinhachae) helps keep it going and growing.

<div align="center">

**English** | [한국어](README.ko.md)

![Prism Type](docs/cover.webp)

# Prism Type

A writing assistant for fcitx5

</div>

&nbsp;

## Contents

- [Introduction](#introduction)
- [Quick start](#quick-start)
- [Usage](#usage)
  - [Auto-conversion](#auto-conversion) · [AI](#ai) · [Word suggestions](#word-suggestions) · [Snippets](#snippets) · [Profiles](#profiles) · [Terminal](#terminal)
- [How it works](#how-it-works)
  - [How does auto-conversion work?](#how-does-auto-conversion-work) · [How fast is it?](#how-fast-is-it)
- [Troubleshooting](#troubleshooting)
- [Privacy](#privacy)
- [Uninstall](#uninstall)
- [Build from source](#build-from-source)
- [License](#license)

## Introduction

Prism Type is a writing assistant for fcitx5 that works offline. Turn on only the features you need.

| Feature | What it does | Example |
| --- | --- | --- |
| Auto Korean/English/Japanese | Fixes words typed in the wrong input mode. | `dkssud` → `안녕`, `arigatou` → `ありがとう` |
| AI assistant | Corrects, polishes, or translates a sentence with one hotkey. You can write your own prompt presets. | `I has a apple` → `I have an apple` |
| Snippets | Saves text you type often under a name and brings it back with a few keys. | `;sig` + Space → your signature |
| Word suggestions | Learns from what you write and suggests the next word. | `meeting` → `notes` |

Auto-conversion, snippets, and word suggestions run only on your computer. The AI assistant can use a local model too, and a CLI tool you're signed in to (Claude Code, Codex, ...) only if you set one up.

## Quick start

**Prepare:** You need fcitx5. Auto-conversion works between the input methods in your fcitx5 group, so add the ones you use.

| Language | Input method | Package (Arch, Fedora, Debian/Ubuntu) |
| --- | --- | --- |
| English | a keyboard layout such as `keyboard-us` | `fcitx5` |
| Korean | `hangul` | `fcitx5-hangul` |
| Japanese | `mozc` (romaji input) | `fcitx5-mozc` |

With only one input method, auto-conversion stays off. With two, it converts between those two.

**Install:** Building needs Rust 1.88 or newer and fcitx5 5.1 or newer with its development files.

```sh
curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh
```

This gets the source with git, builds it, and installs it in your home directory. If a tool is missing, it tells you how to install it. Run it again to update, or use `| sh -s -- uninstall` to remove it. Restart fcitx5 when it's done (`fcitx5 -rd`).

<details>
<summary>Install from a package</summary>

- Arch: `cd packaging/arch && makepkg -si`
- Fedora: `packaging/fedora/build.sh`
- Debian 13, Ubuntu 24.04 or newer: `packaging/debian/build.sh`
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
    pkgs.fcitx5-hangul   # if you write Korean
    pkgs.fcitx5-mozc     # if you write Japanese
  ];
};
```

</details>

**Options:** Everything starts off. Open the settings with `prism-type-gui` and, on your profile's page, turn on what you need: the AI assistant, auto-conversion per language, snippets, and word suggestions.

**AI (if you want it):** In the model list under Settings → AI, press Add and pick a local model or a CLI tool. Models have names, and each preset can use a different one. There is no default model.

For a local model, install llama.cpp and download the model's GGUF file. Paste the link under Model files in Settings → AI, or put a .gguf file you already have in `~/.local/share/prism-type/models`.

## Usage

Open the settings with `prism-type-gui`. Turn on a feature in your profile and its menu shows up.

### Auto-conversion

Words typed in the wrong input mode get fixed for you. `dkssud` becomes `안녕`, `ㅗ디ㅣㅐ` becomes `hello`, and `arigatou` becomes `ありがとう`. If it gets one wrong, press 한/영 to undo it, right away or while you type the next word. If you pressed 한/영 only to switch modes for what comes next and the word went back by mistake, press it once more: the conversion returns and you keep typing in the mode you asked for. The word you type right after pressing 한/영 yourself stays as typed: to write `wlsWk` as it is, press 한/영 and type it; checking starts again with the next word (the "Keep the mode you switch to" setting, on by default).

- Words that work in both languages, like `to` and `새`, wait for the next word and get fixed together.
- Korean and Japanese particles after English words work too, like `keyboard가` and `kitchenから`.
- Korean chat written in jamo, like `ㅇㅇ`, `ㄱㅅ`, `ㅋㅋㅋ`, and stretched words like `아녀ㅕㅕㅕ` stay as typed.
- Words mixed with digits or symbols, like `100마리`, `#태그`, `K-팝`, `S26U`, are read part by part.
- A typo still shows in the language you meant: `thakn` typed in Korean mode becomes `thakn`, not `소마ㅜ`, and `dkdsud` typed in English mode becomes `앙녕`, so you see what went wrong and fix it there. If you then type something that isn't that language, it converts back like any other word.
- When you insert a word in the middle of a sentence, a short pause or an arrow key converts it.
- In Japanese mode (mozc), Korean or English sentences get plain spaces and punctuation, and Japanese text gets Japanese punctuation such as `。` and `、`.
- Names and new words that aren't in the dictionary are learned as you keep typing them, and you can add them yourself in the Auto-conversion menu.
- Keys that are a word in two languages follow what you are writing about: `sns` after 블로그 stays English and 눈 after 겨울 stays Korean, and `ai` after 人工知能 stays English in Japanese text. After `cmd` is on the page, `cmd에` stays English instead of turning into `층에`. Switch modes once to type such a word and it is remembered; undo a conversion and it is forgotten.
- Each language pair (Korean↔English, English↔Japanese, Korean↔Japanese) can be turned on or off.
- If words that only change at Space or a period bother you, turn on "Convert when you pause". A short pause then counts like Space.

The details are in [How it works](#how-does-auto-conversion-work).

### AI

Select a sentence, or finish a line, and press the hotkey (`Ctrl+Alt+Space` by default) to open the preset list. Pick one and the AI's rewrite shows up in the candidate window next to the cursor: Enter applies, Esc cancels. Enter pressed while the result is still being written applies it as soon as it is done. With nothing selected, it works on the current line.

Grammar, polish, rewrite, translate, and explain come as default presets. You can make your own in Settings → AI; your text goes where `{{text}}` is in the prompt.

| Model type | What it is | How to add |
| --- | --- | --- |
| Local | Runs on your computer with no internet. | Pick Local and choose a .gguf file you downloaded. |
| CLI tool | Uses an AI tool you're signed in to, in its headless mode. Your personal subscription works, no API key needed. | Pick CLI tool and enter its command (by default `vibe -p {prompt}`). |

Example commands for CLI tools. The prompt goes where `{prompt}` is, and the command runs without a shell. Install the tool and sign in once.

| Tool | Command |
| --- | --- |
| Mistral Vibe | `vibe -p {prompt}` |
| Claude Code | `claude -p {prompt}` |
| Codex | `codex exec {prompt}` |
| Antigravity CLI | `agy -p {prompt}` |
| opencode | `opencode run {prompt}` |

### Word suggestions

Pause for a moment after a space and the words you often type next show up. Press Tab to insert one, or Alt+number to pick. It learns from what you write, so it starts empty and gets better over time. You can see and delete the learned pairs in the Word suggestions menu.

### Snippets

Type the prefix and a name, like `;sig`, then Space, and it turns into your saved text. `{date}` and `{time}` insert the date and time, and `{random}` inserts random text that is new each time, such as a password: 32 characters with capitals, small letters, digits, and symbols by default. The Snippets page builds variants such as `{random:16 lower digits}` or `{random:20 digits=3 clear}` (`clear` leaves out look-alike characters).

### Profiles

Use these when you want different settings per app, for example turning auto-conversion off in your code editor only. Every profile follows the default profile and keeps only what you change in it; changed settings are marked, and a click on the mark follows the default again.

### Rules

Settings → Rules decides where each profile is used: by program name, by what a field is for (`email`, `number`, `url`, `terminal`, `name`, or `text` for the rest), or both, as regular expressions. A rule can also set the input method a program or field starts in (English, Korean, or Japanese), or turn Prism Type off there. A new setup has an Input fields profile, without auto-conversion, for email and number fields.

### Terminal

```sh
echo "I has a apple" | prism-type grammar
prism-type run "To English" "오늘 회의는 3시에 시작합니다"
prism-type grammar -r Vibe "I has a apple"   # with another model
prism-type convert "dkssudgktpdy"    # 안녕하세요
```

## How it works

### How does auto-conversion work?

There is no AI here, only word lists and word frequencies, so it's fast and works offline.

```mermaid
flowchart LR
    A[Key] --> B[Read in three languages]
    B --> C[Compare with word lists]
    C -->|One language fits| D[Convert]
    C -->|Both fit| E[Wait]
    E -->|Next word decides| D
```

**1. Read the same keys in three languages:** Prism Type records physical key positions, not the letters on screen, so one key sequence can be read as English, Korean, and romaji (Japanese) at once, with any Latin and Korean layout.

| Keys | Read as English | Read as Korean | Read as romaji |
| --- | --- | --- | --- |
| `dkssud` | dkssud | **안녕** | (no word) |
| `hello` | **hello** | ㅗ디ㅣㅐ | (no word) |
| `arigatou` | arigatou | (no word) | **ありがとう** |

**2. Look up and compare:** Each reading is looked up in a word list per language (about 250,000 English, about 260,000 Korean, and about 60,000 Japanese words), and how common each word is decides. If the reading in the current mode is a word, it stays; it converts only when just the other language makes sense. The Korean list holds whole words with particles (`밥을`), so a listed word followed by a fitting particle (이/가, 을/를, ...) counts as Korean too.

Korean chat written in jamo is told apart without a list, by how common the English reading is. One jamo repeated (`ㅋㅋㅋ`, `ㅠㅠ`) or consonants whose English reading is no common word (`ㄱㅅ` is rt, `ㅇㅋㅇㅋ`) stay as chat; keys that read as common English, like `test` or `css`, become English. A capital on a key that Shift doesn't change in Korean (ㅁ, ㄴ) means English (`AF`, `S26U`).

**3. Decide when:** Usually at the end of a word (Space, a period, Enter). In the middle of a word it converts as soon as only one language is possible. For example, `the` typed in Hangul mode waits, since it could become `소다`, but `ther` converts to English because no Korean word starts that way.

**4. Look at the words around it:** Words that are common in both languages, like `to`/`새`, stay as typed for now (up to six in a row). When the next word clearly belongs to one language, the waiting words are fixed with it.

- `rm dork` → `그 애가`: fixed the moment the next word turns Korean, even mid-word.
- `so github, gitlab 에서` → `내 github, gitlab 에서`: English nouns like `github` appear in Korean sentences too, so waiting words keep waiting past them (up to eight, commas included). Common words that only appear in English sentences, like `the`, `is`, or `think`, mean an English sentence, and the waiting words stay.
- When you start typing somewhere you clicked, the text before the cursor stands in for the previous word.
- After an acronym like `CLI`, it follows the language of most recent words, lines above included.
- A Korean particle after an English word (`keyboard가`) converts only the particle.

**5. Learn as you type:**

- A word that is in no list and that you keep as typed is remembered as your own word from the second time on.
- A word you undo with the language key several times (3 by default) stops converting.
- In the Auto-conversion menu you can set the language of any word yourself.

**6. Digits and symbols:** Digits or symbols before a word stand apart from it (`100마리`, `#태그`). A word with digits or a hyphen between letters is judged part by part at Space: single letters and capitalized parts stay English, the rest are read as words (`ㅏ-vkq` → `K-팝`, `ㄴㄴS26U`). Symbols used in code, as in `build.sh` or `a/b`, keep it as typed. An address typed in Hangul mode (`ㅈㅈㅈ.해해디.채ㅡ`) becomes English as a whole.

**7. Japanese:** Text typed in Japanese mode (mozc) converts only when it can't be Japanese. A particle after English (`kitchenkara`) keeps the English and sends only the particle to mozc, and romaji typed right after kana counts as Japanese. When it switches away from mozc, Japanese you haven't confirmed yet is committed, not lost.

**8. Typos:** A word that is no word in either language is compared with the words one typo away (two keys swapped, a neighboring key, one key missing or one too many). When a common word of the other language is that close and nothing as common in the current mode is, the word is shown in that language with the typo still in it, since that is where you will fix it. A typo made in the right mode stays as typed, and an English typo is never taken for Japanese. This works on QWERTY.

**9. Fix safely:** Prism Type counts the characters to delete itself and deletes through the app only when the text the app reports shows them; otherwise it sends BackSpace. A conversion spanning several words doesn't happen at all when the reported text differs from what it expects. After you fix a typo with BackSpace, it drops the deleted keys and keeps going.

### How fast is it?

Auto-conversion adds nothing you can feel to a key press, and it is measured so it stays that way.

| What | Time |
| --- | --- |
| Handling one key | about 3 µs on average, 10 µs for 99% of keys, under 0.5 ms at worst |
| Reading the text before the cursor when a word starts | about 15 µs |
| Loading the word lists (once, when fcitx5 starts, in the background) | about 70 ms, 41 MB of memory for all three languages |
| Starting the `prism-type` command | under 1 ms |

Measured on a Ryzen desktop with `cargo run --release -p prism-core --example bench` and `--example loads`; a key on a keyboard takes tens of milliseconds to travel, thousands of times longer.

- **No waiting on the first word.** The word lists load on background threads as soon as fcitx5 starts, one thread per language, and a language you don't use is never loaded.
- **No disk on the key path.** Learned words and word pairs are saved by a separate thread. A safe write to disk takes about 5 ms on a fast SSD and far longer on a slow or busy disk, and no key waits for it.
- **No extra processes.** Detection runs inside fcitx5 itself, with no AI and no network. The AI daemon starts only when you run a preset and exits when idle.
- **Compact data.** Word ranks sit in one flat table of 24 bytes a word with a fast hash, and the lists are part of the program, so nothing is read from disk while you type.
- **Nothing when off.** In apps where a rule turns Prism Type off, keys pass straight through.

## Troubleshooting

| Problem | What to check |
| --- | --- |
| No conversion at all | Check that your fcitx5 group has two or more input methods and that auto-conversion is on in your profile. Restart fcitx5 after installing or updating (`fcitx5 -rd`). |
| A word converts wrongly | Press 한/영 to undo it, right away or while you type the next word; press it again to take the undo back. A word you undo several times stops converting, and you can also add words in the Auto-conversion menu. |
| Problems in one app only | Turn auto-conversion off for that app, or give it another profile, in Settings → Rules. |
| The AI result went to the clipboard | The text changed while the result was on its way, so it wasn't overwritten. Paste it in. |

### Why apps behave differently

Prism Type checks the text around the cursor that apps report to the input method (surrounding text) to see what to delete and what is selected. Some apps don't send it or send something else: VS Code reports a hidden buffer instead of the document, and Zen doesn't report the selection. Prism Type works around these apps where it can, but what an app doesn't send, an input method can't know, so full support is often not possible.

### Send a debug log

1. Turn on the debug log in Settings → About. Press Clear first so older lines don't mix in.
2. Do the same thing again in the app where it goes wrong.
3. Press Copy under "Recorded log" in Settings → About. The version and desktop are copied with it (the file is `$XDG_RUNTIME_DIR/prism-type/debug.log`).
4. Paste it into an [issue](https://github.com/lovebycoma/prism-type/issues) with the app's name and what you did.

The log holds the keys you typed and the text around them, so check it for private details before you post it, and turn the debug log off when you're done.

## Privacy

Auto-conversion and word suggestions stay on your computer. Text only goes out when you set the AI assistant to use a CLI tool, and then only through that tool to its service. What Prism Type learns from your typing (words in no dictionary, conversions you undid, and word pairs for suggestions) is kept in `~/.local/share/prism-type` and nowhere else. Settings → Learned data shows all of it and removes one entry or everything, and each kind of learning has its own switch on the feature's page. To help you write rules, you can turn on a list of where you typed last in Settings → Rules (`recent_fields = true`, off by default): the last 8 programs and field kinds you typed in (names only, never text) are then listed there with the profile each gets; that list lives in `$XDG_RUNTIME_DIR/prism-type`, is gone when you log out, and can be cleared in Learned data.

## Uninstall

```sh
curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh -s -- uninstall --purge
```

If you installed a package, remove it with your package manager and run `prism-type purge` to clear your settings.

## Build from source

```sh
cargo build --release
make test
```

See [AGENTS.md](AGENTS.md) for the structure and [TODO.md](TODO.md) for the feature list.

## License

The code is MIT, the word lists are CC BY-SA 4.0, the context tables are CC BY-SA 3.0, and the Korean web word list is CC BY. See [data/LICENSE](data/LICENSE) for details.
