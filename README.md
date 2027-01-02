> [!WARNING]
> Prism Type is a personal vibe-coded project, and updates may stop at any time. [Sponsoring](https://litt.ly/itsinhachae) helps keep it going and growing.

<div align="center">

**English** | [한국어](README.ko.md) | [日本語](README.ja.md)

![Prism Type](docs/cover.avif)

# Prism Type

A typing assistant that helps while you write. For fcitx5.

</div>

&nbsp;

Prism Type takes the small chores of writing off your hands, inside the input method: a word typed in the wrong input mode, the same address typed once more, a sentence pasted into a translator to check it.

| Feature | What it does | Example |
| --- | --- | --- |
| Auto-conversion | Fixes words typed in the wrong input mode, between English, Korean, and Japanese. | `qhrh tlvek` → `보고 싶다`, `oyasumi` → `おやすみ` |
| Automation | Types text you use often, runs commands, or asks AI, put together from blocks. | `;sig` + Space → your signature |
| AI assistant | Corrects, polishes, or translates a sentence with one shortcut, with a local model or a CLI tool you are signed in to. | `I am miss you` → `I miss you` |
| Word suggestions | Learns from what you write and suggests the next word. | `good` → `night` |

Everything starts off, so turn on only what you need. Nothing uses the network except a model you download and a command you put in an automation that does.

## Contents

- [What to expect](#what-to-expect)
- [Quick start](#quick-start)
- [Usage](#usage)
  - [Auto-conversion](#auto-conversion) · [When it gets in the way](#when-it-gets-in-the-way) · [Automation](#automation) · [Typed triggers](#typed-triggers) · [AI](#ai) · [Word suggestions](#word-suggestions) · [Profiles](#profiles) · [Command line](#command-line)
- [How it works](#how-it-works)
  - [How does auto-conversion work?](#how-does-auto-conversion-work) · [How fast is it?](#how-fast-is-it)
- [When something goes wrong](#when-something-goes-wrong)
- [Privacy](#privacy)
- [Uninstall](#uninstall)
- [Build from source](#build-from-source)
- [License](#license)

## What to expect

- **It guesses from word lists and statistics, not AI.** That makes it fast and offline, and sometimes wrong: `cmd` and `층` are the same three keys, and only the sentence around them can tell.
- **A wrong guess takes one key.** The switch key (한/영), pressed once or twice, brings the word back as typed, and a word you take back a few times stops converting.
- **For now it fits everyday writing:** chat, notes, posts. Games, vim, and code editors need one setting each ([When it gets in the way](#when-it-gets-in-the-way)).

If something converts strangely, please [send a debug log](#send-a-debug-log). Fixing one case usually fixes many like it.

## Quick start

**1. Prepare.** You need fcitx5 with the input methods you use in its group. Auto-conversion works between them, and stays off with only one.

| Language | Input method | Package |
| --- | --- | --- |
| English | a keyboard layout such as `keyboard-us` | `fcitx5` |
| Korean | `hangul` | `fcitx5-hangul` |
| Japanese | `mozc` (romaji input) | `fcitx5-mozc` |

![The General page: the input methods of your fcitx5 group](docs/screens/en/general.avif)

**2. Install.** Copy the lines for your system, then restart fcitx5 (`fcitx5 -rd`). Run them again to update; your settings and learned words stay.

```sh
# Debian 13
curl -fLO https://github.com/lovebycoma/prism-type/releases/latest/download/prism-type-debian13-amd64.deb
sudo apt install ./prism-type-debian13-amd64.deb

# Ubuntu 24.04 or newer
curl -fLO https://github.com/lovebycoma/prism-type/releases/latest/download/prism-type-ubuntu2404-amd64.deb
sudo apt install ./prism-type-ubuntu2404-amd64.deb

# Fedora (the current release)
sudo dnf install https://github.com/lovebycoma/prism-type/releases/latest/download/prism-type-fedora-x86_64.rpm

# Arch, Artix
sudo pacman -U https://github.com/lovebycoma/prism-type/releases/latest/download/prism-type-arch-x86_64.pkg.tar.zst

# FreeBSD (built from source into your home directory; tested in a VM only)
pkg install git rust cmake fcitx5
fetch -o - https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh

# OpenBSD (the same)
pkg_add git rust cmake fcitx
ftp -o - https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh
```

The packages are x86_64; older ones are on the [releases page](https://github.com/lovebycoma/prism-type/releases). For another distribution or architecture, see [Build from source](#build-from-source). On NixOS, add the flake:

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

**3. Turn it on.** Open the settings with `prism-type-gui` and turn on what you need on your profile's page. Settings are saved as you change them, and Ctrl+Z takes a change back.

**4. AI, if you want it.** Install llama.cpp, then add a model's GGUF file by its link under Settings → Models. There is no default model. A CLI tool you are signed in to works too ([AI](#ai)).

## Usage

### Auto-conversion

Type as usual. A word typed in the wrong mode is fixed at its end (Space, a period, Enter), or earlier, as soon as only one language is possible.

![The Auto-conversion page](docs/screens/en/conversion.avif)

| It understands | Example |
| --- | --- |
| Words that work in both languages wait for the next word | `rm tkfka` → `그 사람` |
| What you are writing about | `sns` stays English after 블로그, 눈 stays Korean after 겨울 |
| Particles after English | `playlist를`, `kitchenから`, `A씨는` |
| Korean chat in jamo | `ㅇㅇ`, `ㄱㅅ`, `ㅋㅋㅋ` stay as typed |
| Digits and symbols in a word | `100마리`, `#태그`, `K-팝`, `S26U` |
| Typos, shown in the language you meant | `dkdsud` → `앙녕` |
| A word put into the middle of a sentence | a short pause or an arrow key converts it |

**Taking it back.** Press the switch key (한/영) twice quickly right after a conversion, or while you type the next word, to undo it. One press is enough when the keys were a word in both languages (`so`, 내). After a sure conversion (`dkssud` → 안녕), one press only switches the mode, for what you type next. Pressed again after an undo, it brings the conversion back. Pressed after a word that stayed in the wrong mode (`dkssud`), it converts that word. The word you type right after switching yourself is never converted.

**Teaching it.** A new word is learned once you have typed and kept it twice, and a word you take back 3 times stops converting. Settings → Learned data shows everything learned, removes it, and takes words you add yourself.

**Settings worth knowing.** Each language pair has its own switch. "Convert when you pause" (on by default) counts a short pause like Space. "First word only" converts just the first word after you come into a field, for those who trust their own switch key.

### When it gets in the way

An input method sees keys, not what you are doing. Where keys are commands, one setting keeps Prism Type out of the way.

| Where | What to do |
| --- | --- |
| Games | Settings → Automations → New automation → "Off in a program", with the game's name (or `steam_.*`) in its Program trigger. |
| A game with chat | The recipe "A game's chat": Enter turns Prism Type on for the chat, and Enter again or Esc turns it off. |
| vim, neovim, helix in a terminal | Works out of the box: Esc turns Prism Type off and selects English, and i, a, o turn it back on (the "Vim commands" and "Vim insert mode" automations). |
| One program in a terminal | Give its window a name (`foot --app-id=nvim nvim`, `kitty --class yazi yazi`) and use that name as the program. |
| Code editors | Give the editor a profile with auto-conversion off ([Profiles](#profiles)). Code-like words (`build.sh`, `a/b`, `x_y`) are left alone anyway. |
| Email and number fields | Already off, through the "Input fields" profile. |
| Not sure which mode you are in | "Show the input mode" on the Input method page shows A, 한, or あ at the cursor. |

Not sure what a program is called? Turn on "Remember where you typed last" under Settings → Learned data, and pick it from the last 8 programs.

### Automation

An automation does something for you when you start it: types a signature, asks an AI model, runs a command. You put it together from blocks, as in Tasker or Shortcuts. Each has three lists: **When** (the triggers), **Conditions**, and **Do** (the blocks, run from top to bottom).

![The list of automations](docs/screens/en/automations.avif)

**When.** Any one trigger starts it.

| Trigger | When it starts |
| --- | --- |
| Typed text | You type its text, such as `;sig` ([Typed triggers](#typed-triggers)). |
| Shortcut | You press it. The program never sees the keys. |
| Key | You press it, and the key still reaches the program. |
| Combo | You press two or more keys at the same time, such as `r` and `t` for "thank you" ([Combos](#combos)). |
| Input panel | You pick it from the list that opens next to the cursor (`Ctrl+Alt+Space`). |
| Program | You come into that program from another one. |

![A typed trigger of an automation](docs/screens/en/trigger.avif)

**Conditions.** All must hold. They test the program's name, the kind of field (`email`, `number`, `url`, `terminal`, `name`, `text`), and the input mode (`en`, `ko`, `ja`), and here you also pick the profiles the automation runs in. When two automations share a shortcut, the first in the list whose conditions hold runs.

![A condition of an automation](docs/screens/en/condition.avif)

**Do.** A block can save what it makes in a variable, and the blocks after it use that as `{name}`. Every automation starts with `{text}` (the selected text or the current line), `{program}`, `{field}`, `{mode}`, `{your_language}`, `{date}`, and `{time}`.

![The blocks to choose from](docs/screens/en/blocks.avif)

| Block | What it does |
| --- | --- |
| Set a variable | Saves text. |
| Date, Time | Saves the date or time in a format you choose. |
| Random text | Saves new random text, such as a password. |
| Ask for text | Asks you in a line next to the cursor first. |
| Ask a model | Sends a prompt to a local model ([AI](#ai)). |
| Run a command | Runs a shell command with `{text}` on its input, and saves its output. It is written for `sh`, or for your own shell (bash, zsh, fish) when you pick it. |
| Only if | Ends the automation when its condition doesn't hold. |
| List the automations | Opens the list of automations next to the cursor. |
| Press the switch key | Does what 한/영 does, so a combo or a shortcut can be your switch key. |
| Use a profile, Select an input method | Changes the profile or the input mode where you are ([Profiles](#profiles)). |
| Give the answer | Ends with its text: typed at the cursor, or shown first as changes, a replacement, or an answer. |
| Show a note | Ends with a line shown next to the cursor for a moment. It types nothing. |

![An Ask a model block](docs/screens/en/ask.avif)

![A Give the answer block](docs/screens/en/reply.avif)

**Examples.**

| Trigger | Blocks | What happens |
| --- | --- | --- |
| `;sig` | Give the answer `Best, Alex` | `;sig` + Space turns into your signature. |
| `;pw {length:number}` | Random text of `{length}` characters, saved as `password` → Give the answer `{password}` | `;pw 16` + Enter turns into a new password. |
| Shortcut `Ctrl+Alt+N` | Run a command `notify-send "Prism Type" {text}` | The selected text shows as a notification. |
| Shortcut `Ctrl+Alt+E`, only in `foot` or `kitty` | Ask for text → Ask a model `Write one shell command for this: {instruction}` → Give the answer `{result}` | In a terminal, it writes a command from your description. |

**Recipes.** "New automation" has some ready to add: off in a program, Vim, a game's chat, ask a CLI tool, ask AI anywhere (`;ai … !`), a webhook, Home Assistant, offline translation, a dictionary, a calculator (`;calc 12*7.5?`), notes, a notification, a reminder (`!remind 30m`), today's date. The tools they run must be installed.

**Secrets.** Tokens that commands need (`WEBHOOK_URL`, `HA_TOKEN`) go under Secrets on the Automations page. They are kept in `~/.config/prism-type/secrets.env`, which only you can read, and reach commands as environment variables.

Presets, snippets, and rules of an older version turn into automations by themselves.

#### Combos

Press the keys of a combo together, in any order, and its automation runs. They are the same keys in every input mode: `r` and `t` are ㄱ and ㅅ in Korean. With the block "Press the switch key", a combo such as `f` and `j` works as 한/영.

While a combo is on, each of its keys waits a moment for the others before it is typed: 50 ms at most, or what you set under Options on the Automations page. When another key comes first, or you let go, everything is typed as you pressed it. A longer delay makes combos easier to hit, but quick typing may then start one; keys you rarely type one after the other work best.

#### Typed triggers

Type the trigger's text, then Space or Enter, and the automation takes its place. The first character can be any mark (not a letter, digit, or space), so `;sig` and `!calc` work side by side. A one-word trigger can also run as soon as it is typed, without Space.

A trigger can have more words and placeholders, which become variables: `;today date {format}`. Space starts it once no longer trigger could follow, and Enter at any time. Words that match no trigger stay as typed.

| Placeholder | Takes |
| --- | --- |
| `{name}` | one word |
| `{name:number}` | one number, such as `16` or `2.5` |
| `{name:word}` | one word of letters, digits, `_`, `.`, and `-` |
| `{name:text}` | a whole sentence, which needs something after it to end it: `;ai {instruction:text} !` |

**Commands** are built to stay safe:

- **Values are never code.** Every placeholder and variable reaches the command only as a quoted argument. With `echo {x}`, typing `a; rm -rf ~` prints `a; rm -rf ~`.
- **No surprise options.** A typed value that starts with `-` is refused in `{x}` and `{x:text}`.
- **Only your own config runs commands.** If others can write to `config.toml`, commands are off until you fix it.
- **Root asks every time,** through polkit (`pkexec`).

| Trigger | Run a command | You type | You get |
| --- | --- | --- | --- |
| `;up` | `uptime -p` | `;up` + Space | `up 3 hours, 12 minutes` |
| `;ko {sentence:text} .` | `trans -b :ko {sentence}` | `;ko see you tomorrow.` + Enter | `내일 봐요` |
| `;restart {unit:word}` | `systemctl restart {unit}` (as root) | `;restart bluetooth` + Enter | the service restarts after polkit asks |

A command whose output is saved stops after 30 seconds unless you set another time in the block.

#### AI

Select a sentence, or finish a line, and press `Ctrl+Alt+Space`. Pick an automation and the result shows next to the cursor: Enter applies it, Esc cancels. Grammar, polish, rewrite, translate, and explain come ready, and an Ask a model block makes your own.

**Tell it what to do.** `Ctrl+Alt+I` asks first: type what you want (`make it shorter and polite`) and press Enter. On an empty line it writes new text. ↑ brings back earlier instructions, which are kept only until you log out.

**Local models.** A model is a .gguf file that runs on your computer with no internet. Add it under Settings → Models; "Try it" shows whether it answers.

**CLI tools.** An AI tool you are signed in to answers through a Run a command block, with your own subscription and no API key. The recipe "Ask a CLI tool" has the blocks; change the command for another tool.

| Tool | Command |
| --- | --- |
| Claude Code | `claude -p {prompt} < /dev/null` |
| Codex | `codex exec {prompt} < /dev/null` |
| Mistral Vibe | `vibe -p {prompt} < /dev/null` |
| Antigravity CLI | `agy -p {prompt} < /dev/null` |
| opencode | `opencode run {prompt} < /dev/null` |

### Word suggestions

Pause for a moment after a space and the words you often type next show up. Tab inserts one, Alt+number picks. It learns from what you write, so it starts empty.

### Profiles

A profile is a set of settings, for different behavior per app: auto-conversion off in your code editor only, for example. Every profile follows the default one and keeps only what you change in it. Automations, models, and learned data are shared.

Automations decide where a profile is used, with the blocks **Use a profile** and **Select an input method**: behind a Program trigger they apply in that program, and behind a Key trigger from that key on.

### Command line

```sh
echo "I am miss you" | prism-type grammar
prism-type run "To English" "오늘 저녁에 뭐 먹을래?"
prism-type grammar -r Gemma "I am miss you"   # with another model
prism-type run instruction -i "make it polite" "send me the file"
prism-type automations               # list them
prism-type convert "dkssudgktpdy"    # 안녕하세요
```

## How it works

### How does auto-conversion work?

```mermaid
flowchart LR
    A[Key] --> B[Read in three languages]
    B --> C[Compare with word lists]
    C -->|One language fits| D[Convert]
    C -->|Both fit| E[Wait]
    E -->|The sentence decides| D
```

**1. One key sequence, three readings.** Prism Type records physical key positions, so the same keys are read as English, Korean, and romaji at once.

| Keys | Read as English | Read as Korean | Read as romaji |
| --- | --- | --- | --- |
| `dkssud` | dkssud | **안녕** | (no word) |
| `hello` | **hello** | ㅗ디ㅣㅐ | (no word) |
| `arigatou` | arigatou | (no word) | **ありがとう** |

It follows the layouts you chose in fcitx5, with nothing to set: any English keyboard, your own XKB map included (Gallium, for one), every keyboard of fcitx5-hangul (두벌식, 세벌식 390, 최종, 순아래, 옛글, Romaja, 안마태), and [fcitx5-semoe](https://github.com/lovebycoma/fcitx5-semoe).

**2. Word lists decide.** Each reading is looked up in a list per language (about 260,000 English, 260,000 Korean, and 60,000 Japanese words). A word of the current mode stays; it converts only when just the other language makes sense.

**3. As early as it is sure.** Usually at the end of a word, and mid-word once only one language is possible: `the` typed in Hangul mode waits, since it could become `소다`, but `ther` turns English.

**4. The sentence decides the rest.** Words common in both languages, like `to` and `새`, wait (up to six in a row) and are fixed with the next clear word. The text already written counts too: once the page uses `cmd`, it stays English, and tables built from real sentences say that `sns` follows 블로그 and 눈 follows 겨울.

**5. It learns.** Words you keep, conversions you undo, and words you type right after switching yourself are remembered, and can be forgotten after a number of days without use.

**6. It fixes safely.** It deletes through the app only when the text the app reports shows what it expects, and sends BackSpace otherwise.

### How fast is it?

| What | Time |
| --- | --- |
| Handling one key | about 4 µs on average, 17 µs for 99% of keys, about 1 ms at worst |
| Reading the text before the cursor when a word starts | about 30 µs |
| Loading the word lists (once, when fcitx5 starts, in the background) | about 70 ms, 46 MB of memory for all three languages |
| Starting the `prism-type` command | under 1 ms |

Measured on a Ryzen desktop with `cargo run --release -p prism-core --example bench` and `--example loads`. Detection runs inside fcitx5 with no extra process, nothing is read from or written to disk while a key is handled, and a language you don't use is never loaded.

## When something goes wrong

| Problem | What to do |
| --- | --- |
| No conversion at all | Check that your fcitx5 group has two or more input methods and that auto-conversion is on in your profile. Restart fcitx5 after installing (`fcitx5 -rd`). |
| A word converts wrongly | Press the switch key (한/영) twice quickly to undo it. If others would hit it too, [send a debug log](#send-a-debug-log). |
| Keys stop working in a game, or vim commands come out in Korean | See [When it gets in the way](#when-it-gets-in-the-way). |
| Problems in one app only | Turn auto-conversion or Prism Type off there with an automation ([Profiles](#profiles)). |
| The AI result went to the clipboard | The text changed while the result was on its way, so it wasn't overwritten. Paste it in. |

### Why apps behave differently

Prism Type reads the text around the cursor that apps report to the input method. Some report little or something else (VS Code reports a hidden buffer, Zen no selection), so the same sentence can come out a little differently in two apps.

### Send a debug log

1. Turn on the debug log in Settings → About, and press Clear.
2. Type the same thing again in the app where it went wrong.
3. Press Copy under "Recorded log".
4. Paste it into an [issue](https://github.com/lovebycoma/prism-type/issues) with the app's name and what you expected.

The log holds the keys you typed and the text around them, so check it for private details first, and turn it off when you're done.

## Privacy

Auto-conversion, word suggestions, and local models stay on your computer. Text only goes out when a command you added sends it: a webhook, or a CLI tool, which sends it to its own service.

What Prism Type learns from your typing is kept in `~/.local/share/prism-type` and nowhere else; instructions typed for automations and the list of programs you typed in last (off by default, names only) are gone when you log out. Settings → Learned data shows all of it and removes it, and each kind of learning has its own switch.

## Uninstall

```sh
curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh -s -- uninstall --purge
```

That is for an install made with `install.sh`. With a package, run `prism-type purge` to clear your settings, then remove the package.

## Build from source

```sh
curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh
```

This gets the source with git, builds it, and installs it in your home directory, without root. It needs git, Rust 1.88 or newer, cmake, a C++ compiler, and fcitx5 5.1 or newer with its development files. Run it again to update.

To make a package from a checkout: `cd packaging/arch && makepkg -si` (Arch), `packaging/fedora/build.sh` (Fedora), or `packaging/debian/build.sh` (Debian 13, Ubuntu 24.04 or newer). To work on the code, `cargo build --release` and `make test`; see [AGENTS.md](AGENTS.md) for the structure and [TODO.md](TODO.md) for the feature list.

## License

The code is MIT, the word lists are CC BY-SA 4.0 (the technical terms come from Stack Overflow tags), and the context tables and the Korean web word list are CC BY-SA 4.0 too (from Wikipedia, Wikinews, Tatoeba, Global Voices, VOA, korea.kr, KLUE, and two Korean review and comment sets). More Korean words come from the National Institute of Korean Language (its graded vocabulary, KOGL type 1, and its [Basic Korean Dictionary](https://krdict.korean.go.kr), CC BY-SA 2.0 KR), and more Japanese ones from [JMdict](https://www.edrdg.org/jmdict/j_jmdict.html) of the Electronic Dictionary Research and Development Group and from [Jiten](https://jiten.moe) (both CC BY-SA 4.0). See [data/LICENSE](data/LICENSE) for details. The icons are Microsoft's [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (MIT); the licenses of the icons and of every library built into the programs are in [packaging/THIRD-PARTY-LICENSES](packaging/THIRD-PARTY-LICENSES).
