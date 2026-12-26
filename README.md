> [!WARNING]
> Prism Type is a personal vibe-coded project, and updates may stop at any time. [Sponsoring](https://litt.ly/itsinhachae) helps keep it going and growing.

<div align="center">

**English** | [한국어](README.ko.md) | [日本語](README.ja.md)

![Prism Type](docs/cover.avif)

# Prism Type

A typing assistant that helps while you write. For fcitx5.

</div>

&nbsp;

Writing takes more than writing. You find the input mode was wrong, delete the word, and type it again; you type the same address one more time; you paste the English sentence you just wrote into a translator to check it. Prism Type is a tool, still in the making, that takes some of that off your hands inside the input method.

| Feature | What it does | Example |
| --- | --- | --- |
| Auto-conversion | Fixes words typed in the wrong input mode, between English, Korean, and Japanese. | `qhrh tlvek` → `보고 싶다`, `oyasumi` → `おやすみ` |
| Automation | Types text you use often, runs commands, or asks AI, put together from blocks. | `;sig` + Space → your signature, `;rand32` → a new 32-character password, a shortcut → a desktop notification |
| AI assistant | Corrects, polishes, or translates a sentence with one shortcut, with a local model or a CLI tool you are signed in to. | `I am miss you` → `I miss you` |
| Word suggestions | Learns from what you write and suggests the next word. | `good` → `night` |

Everything starts off, so turn on only what you need. Auto-conversion and word suggestions run only on your computer, with no network at all, and an automation goes online only when a command you put in it does.

The goal is a typing assistant that knows what you meant to write. It is still far from that, and where it stands now is written down honestly below.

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

Some honest notes before you install it.

Auto-conversion uses word lists and statistics, not AI. That makes it fast (about 3 millionths of a second a key), it works offline, and it sends nothing anywhere. It also means there is a limit to how accurate it can be.

It does look at context: the words before and after, the text already on the page, the particle that follows a word. That is why the same three keys stay as they are in `ㅃㅃㅃ 안녕` and become `QQQ` in `QQQ는 ETF 중 하나다`.

Still, a word list can't know everything you mean, because some keys are a good word in two languages. `cmd` and `층` are the same three keys, and so are `to` and `새`. Those are decided by the sentence around them, and sometimes the answer is wrong. `다음 층에 올라가` works; `cmd에 이거 치셈` typed first on an empty page comes out as `층에`.

When it is wrong:

- Press the switch key (한/영) and the word comes back as typed, right away or while you type the next word.
- It learns a little as you go. A word you take back a few times stops converting, and a word you type right after switching modes yourself is remembered as your choice. Once `cmd` is on the page, `cmd에` stays English too. This takes some patience at first.
- If you'd rather not wait, you can set a word's language yourself in the settings.

Right now it is usable for simple everyday writing such as chat, notes, and posts, and it is not perfect. Games, vim, and code editors need one setting each ([When it gets in the way](#when-it-gets-in-the-way)), and in apps that tell the input method little about their text the results can differ a little ([why](#why-apps-behave-differently)).

The other features are simple. Automations do what their blocks say, the AI assistant is as good as the model you connect, and word suggestions so far only show words seen in your own writing.

If something converts strangely, please [send a debug log](#send-a-debug-log). Language is regular, so fixing one case usually fixes many like it. It really helps.

## Quick start

**Prepare:** You need fcitx5. Auto-conversion works between the input methods in your fcitx5 group, so add the ones you use.

| Language | Input method | Package (Arch, Fedora, Debian/Ubuntu) |
| --- | --- | --- |
| English | a keyboard layout such as `keyboard-us` | `fcitx5` |
| Korean | `hangul` | `fcitx5-hangul` |
| Japanese | `mozc` (romaji input) | `fcitx5-mozc` |

With only one input method, auto-conversion stays off. With two, it converts between those two.

![The General page: the input methods of your fcitx5 group](docs/screens/en/general.avif)

**Install:** Each release comes with packages built for it (x86_64). Copy the lines for your distribution:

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
```

Then restart fcitx5 (`fcitx5 -rd`, or log out and back in).

To download a file yourself, these links always give the latest release; older ones are on the [releases page](https://github.com/lovebycoma/prism-type/releases).

| System | File |
| --- | --- |
| Debian 13 | [prism-type-debian13-amd64.deb](https://github.com/lovebycoma/prism-type/releases/latest/download/prism-type-debian13-amd64.deb) |
| Ubuntu 24.04 or newer | [prism-type-ubuntu2404-amd64.deb](https://github.com/lovebycoma/prism-type/releases/latest/download/prism-type-ubuntu2404-amd64.deb) |
| Fedora (the current release) | [prism-type-fedora-x86_64.rpm](https://github.com/lovebycoma/prism-type/releases/latest/download/prism-type-fedora-x86_64.rpm) |
| Arch, Artix | [prism-type-arch-x86_64.pkg.tar.zst](https://github.com/lovebycoma/prism-type/releases/latest/download/prism-type-arch-x86_64.pkg.tar.zst) |

**NixOS:** Add the flake to your inputs and the package to fcitx5's addons.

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

**FreeBSD, OpenBSD:** There is no package yet, so this builds Prism Type and installs it in your home directory, without root. Each release is built and tested on both in a VM, but it has not been tried on a real BSD desktop yet.

```sh
# FreeBSD
pkg install git rust cmake fcitx5
fetch -o - https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh

# OpenBSD
pkg_add git rust cmake fcitx
ftp -o - https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh
```

**Anything else** (another distribution or architecture): see [Build from source](#build-from-source).

**Update:** The same way as installing. Run the lines for your system again and restart fcitx5: the package commands fetch and install the latest release, and the FreeBSD, OpenBSD, and build-from-source lines fetch the newest source and build it. On NixOS, run `nix flake update prism-type` and rebuild. Your settings and learned words stay.

**Turn it on:** Everything starts off. Open the settings with `prism-type-gui` and, on your profile's page, turn on what you need: auto-conversion per language, automation (text you type often, commands, and AI), and word suggestions. Each feature you turn on gets its own menu. Settings are saved as you change them, and Ctrl+Z takes a change back; only an automation you are editing waits until you press Save or leave its screen, so a half-typed command never runs.

**AI (if you want it):** For a model on your computer, install llama.cpp and get the model's GGUF file: paste its link under Settings → Models → Model files, or put a .gguf file you already have in `~/.local/share/prism-type/models`. Then press Add and choose the file. Models have names, and each automation can use a different one. There is no default model. To use a CLI tool you are signed in to instead, add the "Ask a CLI tool" recipe ([AI](#ai)).

## Usage

### Auto-conversion

Type as usual. A word typed in the wrong mode is fixed at its end (Space, a period, Enter), or earlier, as soon as only one language is possible.

![The Auto-conversion page](docs/screens/en/conversion.avif)

**Taking it back**

- The switch key (한/영) right after a conversion undoes it. So does pressing it while you type the next word. A word that changed while you were typing it can be undone until you finish it.
- If you pressed the switch key only to change modes for what comes next and the previous word went back by mistake, press it once more: the conversion returns and you keep typing in the mode you asked for.
- A word that stayed as typed in the wrong mode (`dkssud`) converts when you press the switch key right after it, and so do several such words in a row. This happens only when the word as typed is no word and the other reading is one, so after `hello` the key just switches. Press it again to get the words back as typed, in the new mode.
- The word you type right after pressing the switch key yourself is taken as meant. To write `wlsWk` as it is, switch and type it; checking starts again with the next word ("Keep the mode you switch to", on by default).

**What it understands**

- Words that work in both languages, like `to` and `새`, wait for the next word and are fixed together with it: `rm tkfka` → `그 사람`.
- Keys that are a word in two languages follow what you are writing about: `sns` after 블로그 stays English and 눈 after 겨울 stays Korean, and `ai` after 人工知能 stays English in Japanese text.
- Particles after English words: `playlist를`, `kitchenから`, `SNS를`, `A씨는`.
- Korean chat written in jamo (`ㅇㅇ`, `ㄱㅅ`, `ㅋㅋㅋ`) and stretched words (`아녀ㅕㅕㅕ`) stay as typed.
- Words mixed with digits or symbols are read part by part: `100마리`, `#태그`, `K-팝`, `S26U`.
- A typo still shows in the language you meant: `thakn` typed in Korean mode becomes `thakn`, not `소마ㅜ`, and `dkdsud` typed in English mode becomes `앙녕`, so you see what went wrong and fix it there.
- In Japanese mode (mozc), Korean or English sentences get plain spaces and punctuation, and Japanese text gets Japanese punctuation such as `。` and `、`. A wide space typed after Japanese turns into a plain one when the next word is converted to Korean or English.

**Editing text that is already there**

- A word put into the middle of a sentence has no space to end it, so a short pause or an arrow key converts it, judged by the text on both sides.
- Finishing or starting a word that is already on screen follows that word: `he` typed after `T` stays English whatever else it could be, and `tk` typed in front of `회적` becomes `사`.

**Teaching it**

- Names and new words that are in no list are learned once you have typed and kept them twice.
- A word you take back several times (3 by default) stops converting.
- Under Learned data you can add a word with its language, or list words that must never convert.
- Each kind of learning has its own switch, and Settings → Learned data shows everything it has learned and removes one entry or all of it.

**Settings worth knowing**

- Each language pair (Korean↔English, English↔Japanese, Korean↔Japanese) can be turned on or off.
- "Convert when you pause" (on by default): a short pause counts like Space, so a word that only its end can decide converts as soon as you stop typing.
- "First word only": only the first word after you come into a field converts, since that is where the mode is unknown; after that the switch key is up to you and nothing converts until you come back. A first word that reads well both ways waits for the second word, which converts only to settle it. For those who trust their own switch key and want wrong conversions to be rare.

The details are in [How it works](#how-does-auto-conversion-work).

### When it gets in the way

An input method sees keys, not what you are doing. In a game or in vim's normal mode, keys are commands, and a switch to Korean in the middle of them breaks your controls. fcitx5 cannot tell these moments apart for us, so they take one setting each. Profiles other than the default one only store what you change in them, so there is nothing to set up twice.

| Where | What to do |
| --- | --- |
| Games | Settings → Automations → New automation: add the recipe "Off in a program" and put the game's name (or `steam_.*` for Steam games) in its Program trigger. To start in English there too, add a Select an input method block. |
| vim, neovim, helix in a terminal | Works out of the box through two automations, "Vim commands" and "Vim insert mode": in a terminal, Esc or Ctrl+[ turns Prism Type off and selects English, so `jjjj` and `dd` are letters and nothing converts them; i, a, o and the other keys that start insert mode turn it back on, with the input method left as it is. Change the keys in their triggers, or turn the two off. fcitx5 sees keys, not vim's mode, so an `i` inside a command (`ciw`) turns it on early; the next Esc sets it right. |
| One program in a terminal (nvim, yazi) | fcitx5 reports the terminal's name, not what runs in it, so give the window a name of its own when you start it: `foot --app-id=nvim nvim`, `kitty --class yazi yazi`. Automations then see that name as the program: the vim keys only for `nvim` (a Program condition), Prism Type off for `yazi`, each window keeping its own state. A program started by typing its name in a shell keeps the terminal's name. |
| A game with chat | The recipe "A game's chat" adds two automations; put the game's program name in the Program condition of both. Enter turns Prism Type off and selects English, so the movement keys are letters; Enter again brings the usual profile back for the chat. Each has its own keys, profile, and input method. A chat closed with the mouse is not seen, and the next Enter sets it right. |
| Not sure which mode you are in | Turn on "Show the input mode" on the Input method page: A, 한, or あ shows at the cursor when you enter a field and when you type again after a while. fcitx5 has a display of its own for switching and focus (Global options, Behavior); use only one of the two, since with both on fcitx5's label (en) shows instead of A. |
| Code editors | Give the editor a profile with auto-conversion off, or only start it in English, with an automation ([Profiles](#profiles)). Code-like words (`build.sh`, `a/b`, `x_y`) are left alone in any case. |
| Email and number fields | A new setup already has an "Input fields" profile without auto-conversion for these. |

Not sure what a program is called? Turn on "Remember where you typed last" in Settings → Learned data: the last 8 programs you typed in then show under a Program trigger or condition, to pick with a click.

### Automation

An automation does something for you when you start it: types a signature, asks an AI model, runs a command. You put it together from blocks, as in Tasker on Android or Shortcuts on the iPhone. Settings → Automations lists them all, for every profile. Each has a name, a switch, and three lists: **When**, the triggers that start it; **Conditions**; and **Do**, the blocks that run from top to bottom. "Add trigger" and "Add block" show every kind with what it is for, and the list says what an automation still lacks, such as a trigger or a model.

![The list of automations](docs/screens/en/automations.avif)

**Triggers.** Any one of them starts the automation.

| Trigger | When it starts |
| --- | --- |
| Typed text | You type its text, such as `;sig`, in any field ([Typed triggers](#typed-triggers)). |
| Shortcut | You press it. The program never sees the keys. |
| Key | You press it, and the key still reaches the program. |
| Input panel | You pick it from the list of automations that opens next to the cursor (the Palette automation, `Ctrl+Alt+Space`). |
| Program | You come into that program from another one. |

![A typed trigger of an automation](docs/screens/en/trigger.avif)

**Conditions.** They hold for every trigger of the automation, and a trigger can have more of its own; all of them must hold. Here you also pick the profiles the automation runs in (every profile unless you choose). Conditions test `program` (the program's name), `field` (the kind of field: `email`, `number`, `url`, `terminal`, `name`, or `text` for the rest), and `mode` (the input mode: `en`, `ko`, or `ja`; not for typed text). The tests are is, is not, contains, matches (a regular expression), is empty, and is not empty. When two automations share a shortcut, the first in the list whose conditions hold runs.

![A condition of an automation](docs/screens/en/condition.avif)

**Blocks.** Each block can save what it makes in a variable, and the blocks after it use that as `{name}`.

![The blocks to choose from](docs/screens/en/blocks.avif)

| Block | What it does |
| --- | --- |
| Set a variable | Saves text, which may hold other variables. |
| Date, Time | Saves the date or time in a format such as `yyyy-MM-dd` or `HH:mm`. |
| Random text | Saves new random text, such as a password, by options such as `16 lower digits` or `20 digits=3 clear` (`clear` leaves out look-alike characters). On the page you pick the length and the kinds of characters with controls; the options are only how the file writes them. |
| Ask for text | Asks you in a line next to the cursor before the rest runs. |
| Ask a model | Sends a prompt to a local model ([AI](#ai)). Each block can use its own model. |
| Run a command | Runs a command such as `notify-send` or `curl`, with `{text}` on its input, and saves its output, or just runs it when no variable is named ([Commands](#typed-triggers)). |
| Only if | Ends the automation here when its condition doesn't hold. |
| List the automations | Opens the list of the automations with an Input panel trigger next to the cursor. The default Palette automation is this block with a shortcut; give it another shortcut or trigger like any other. |
| Use a profile | Changes the profile where you are, or turns Prism Type off there ([Profiles](#profiles)). |
| Select an input method | Switches to English, Korean, or Japanese input ([Profiles](#profiles)). |
| Give the answer | Ends the automation with its text: typed at the cursor at once, shown as changes to accept, shown as replacement text, or shown as an answer only. |

Every automation starts with `{text}` (the selected text or the current line), `{program}`, `{field}`, `{mode}`, `{your_language}`, `{date}`, and `{time}`.

![An Ask a model block](docs/screens/en/ask.avif)

![A Give the answer block](docs/screens/en/reply.avif)

**Examples.**

| Trigger | Blocks | What happens |
| --- | --- | --- |
| `;sig` | Give the answer `Best, Alex`, typed at the cursor | `;sig` + Space turns into your signature. |
| `;pw {length:number}` | Random text `{length} clear`, saved as `password` → Give the answer `{password}`, typed at the cursor | `;pw 16` + Enter turns into a new 16-character password. |
| `;ai {instruction:text} !` | Ask for text, saved as `instruction` → Ask a model `Do this: {instruction}`, saved as `result` → Give the answer `{result}`, shown as changes | `;ai make it shorter !` + Enter works on the rest of the line. The question is already answered by what you typed; add a shortcut as a second trigger and it asks. |
| Shortcut `Ctrl+Alt+N` | Run a command `notify-send "Prism Type" {text}`, output not saved | The selected text shows as a desktop notification, and nothing is typed. |
| Shortcut `Ctrl+Alt+E`, only when `program` matches `foot\|kitty` | Ask for text, saved as `instruction` → Ask a model `Write one shell command for this: {instruction}` → Give the answer `{result}`, typed at the cursor | In a terminal, it writes a command from your description. |
| Shortcut `Ctrl+Alt+E`, no condition, lower in the list | Ask a model `Make this politer: {text}` → Give the answer `{result}`, shown as changes | Everywhere else, the same shortcut makes your sentence politer. |

**Recipes.** "New automation" has a few ready to add: turn Prism Type off in a program, Vim in a terminal, a game's chat, ask a CLI tool, ask AI anywhere (`;ai … !`), send to a webhook, run a Home Assistant script (`;ha lights_off`), translate offline with `argos-translate`, look up a word with `sdcv`, calculate with `qalc` (`;calc 12*7.5?`, or a conversion such as `;calc 1 GiB to MB?`), save to notes, show a notification (`;notify call back at 3 !`), and type today's date (`;today`). They are ordinary automations you can change, and the tools they run must be installed.

**Secrets.** Tokens and addresses that commands need (`WEBHOOK_URL`, `HA_TOKEN`) go under Secrets on the Automations page, not in `config.toml`. They are kept in `~/.config/prism-type/secrets.env`, a file only you can read, and commands get them as environment variables (`"$WEBHOOK_URL"`). If others can read the file, commands don't run until you fix it (`chmod 600`).

**Coming from an older version?** Your presets, snippets, rules, and key rules turn into automations by themselves, with the same shortcuts, typed names, and keys, and the automations of each profile join the one list. A CLI tool that was a model becomes a Run a command block.

#### Typed triggers

Type the trigger's text, then Space or Enter, and the automation takes its place: `;sig` → your signature. The first character opens the trigger and can be any mark, but not a letter, digit, or space, so `;sig` and `!calc` work side by side. A trigger of one word can also run as soon as it is typed, without Space or Enter (a switch on the trigger): the last letter of `!bk` starts it, no space is added, and a longer trigger that starts the same can then no longer be typed. For text you type often, a Give the answer block is enough, with a Date, Time, or Random text block before it for a value made at that moment:

| Trigger | Blocks | You type | You get |
| --- | --- | --- | --- |
| `;date` | Give the answer `{date}` | `;date` | today's date |
| `;rand32` | Random text saved as `key`, then Give the answer `{key}` | `;rand32` | `eE2qdftZ7=ZF.1)hjOQI$!pUF;n7Ihfq` (new each time) |
| `;id` | Random text of 16 small letters and digits saved as `id`, then Give the answer `{id}` | `;id` | 16 small letters and digits |
| `;today date {format}` | Date with the format `{format}` saved as `day`, then Give the answer `{day}` | `;today date yyyymmdd` + Enter | `20261217` |

A Random text block gives 32 characters with capitals, small letters, digits, and symbols until you set it otherwise.

**Triggers of more words.** A trigger can have spaces and placeholders. Space starts it once its text is typed in full and no longer trigger could still follow (with `;today date {format} utc` also saved, it waits for the next word); Enter starts it at any time. A word in braces takes the word you type there and becomes a variable for the blocks. Words that match no trigger stay as typed, and Enter goes on as usual. Text typed by Space keeps the space after it. Auto-conversion pauses after the first word (the switch under Options on the Automations page), so the words stay as typed; letters typed in Hangul mode for a placeholder (ㅛㅛㅛㅛ for yyyy) count as the letters.

| Placeholder | Takes |
| --- | --- |
| `{name}` | one word |
| `{name:number}` | one number, such as `16` or `2.5` |
| `{name:word}` | one word of letters, digits, `_`, `.`, and `-` after the start |
| `{name:text}` | a whole sentence; the trigger needs something after it that ends the sentence, such as `;ai {instruction:text} !` or `;claude {prompt:text};`, and the end may join the last word (`…make it shorter!`). A trigger without one never starts, and the Automations page says so. |

**Commands.** While a command runs, a note at the cursor says so, and an error shows there too. A command whose output is saved stops after 30 seconds by default; set the time in the block (0 waits as long as it takes, for slow tools such as AI).

Commands work this way to stay safe:

- **Values are never code.** A command runs with `/bin/sh` as you, from your home folder, and every placeholder and variable reaches it only as an argument (`"$1"`), quoted for where it sits. With `echo {x}`, typing `a; rm -rf ~` prints `a; rm -rf ~`.
- **No surprise options.** A typed value that starts with `-` is refused in `{x}` and `{x:text}`, since the command could read it as an option (`rm {x}` with `-rf`), and the text stays as typed with a note why. Options belong in the command itself; use `{x:number}` or `{x:word}` to accept only those.
- **Only your own config runs commands.** If `config.toml` or its folder belongs to someone else or others can write to it, commands are off until you fix it (`chmod go-w`), checked again right before each command runs; the automation's page shows why.
- **Root asks every time.** "Run as root" runs the command through polkit (`pkexec`), which asks for your password each time.
- **A miss sends nothing.** Words that match no trigger stay as typed, and a sentence placeholder needs its end, so a half-typed sentence never runs.

A command is still a program you wrote, so write it to take only what you mean it to.

| Trigger | Run a command | Then | You type | You get |
| --- | --- | --- | --- | --- |
| `;up` | `uptime -p` | type the output | `;up` + Space | `up 3 hours, 12 minutes` |
| `;claude {prompt:text};` | `claude -p {prompt} < /dev/null` (time 0) | type the output | `;claude write a two-line thank-you note for the gift;` + Enter | the AI's answer, typed in place |
| `;ko {sentence:text} .` | `trans -b :ko {sentence}` | type the output | `;ko see you tomorrow.` + Enter | `내일 봐요` |
| `;restart {unit:word}` | `systemctl restart {unit}` (as root) | nothing | `;restart bluetooth` + Enter | the service restarts after polkit asks |

To type the output, save it as `result` and add Give the answer `{result}`. Other uses: an AI tool's headless mode for quick answers (`codex exec`, `gemini -p`, `vibe -p`, `opencode run`), today's commit hash (`git -C ~/project rev-parse --short HEAD`), a unit conversion (`units`), a random UUID (`uuidgen`), or a script of your own that prints what you want to type.

#### AI

Select a sentence, or finish a line, and press `Ctrl+Alt+Space` (the shortcut of the Palette automation) to open the list of automations. Pick one and the rewrite shows up in the candidate window next to the cursor: Enter applies it, Esc cancels. Enter pressed while the result is still being written applies it as soon as it is done. With nothing selected, it works on the current line.

Grammar, polish, rewrite, translate, and explain come as default automations. To make your own, add an Ask a model block; your text goes where `{text}` is in the prompt, or at the end when the prompt doesn't name it.

**Tell it what to do.** The Instruction automation (`Ctrl+Alt+I`) asks first: type what you want (`fix the spelling`, `make it shorter and polite`) in the line that opens next to the cursor, with your input method as usual, Korean and Japanese kanji conversion included, and press Enter. On an empty line the instruction alone writes new text at the cursor (`a two-line thank-you note`). ↑ brings back earlier instructions. The last 20 are kept in the runtime folder (`$XDG_RUNTIME_DIR/prism-type/instructions.txt`), which is gone when you log out; the profile's Learning page turns this off, and Settings → Learned data removes them. Tab opens the window with what you typed. Any automation with an Ask for text block asks the same way.

**Local models.** A model is a .gguf file that runs on your computer with no internet. Add it under Settings → Models, where "Try it" shows whether it answers. A block that names no model uses the default model set on that page.

**CLI tools.** An AI tool you're signed in to answers through a Run a command block, in its headless mode. Your personal subscription works, no API key needed. The recipe "Ask a CLI tool" has the blocks: it asks what to do, puts that and your text into `{prompt}`, runs `claude -p {prompt} < /dev/null`, and shows the answer. For another tool, change the command. Install the tool and sign in once.

| Tool | Command |
| --- | --- |
| Claude Code | `claude -p {prompt} < /dev/null` |
| Codex | `codex exec {prompt} < /dev/null` |
| Mistral Vibe | `vibe -p {prompt} < /dev/null` |
| Antigravity CLI | `agy -p {prompt} < /dev/null` |
| opencode | `opencode run {prompt} < /dev/null` |

A tool's answer shows once it is complete, not while it is written, and "Explain changes" in the result window needs a local model.

### Word suggestions

Pause for a moment after a space and the words you often type next show up. Press Tab to insert one, or Alt+number to pick. It learns from what you write, so it starts empty and gets better over time. The learned pairs are in Settings → Learned data.

### Profiles

A profile is a set of settings. Use more than one when you want different behavior per app, for example auto-conversion off in your code editor only. Every profile follows the default profile and keeps only what you change in it; changed settings are marked, and a click on the mark follows the default again. Automations, models, and learned data are shared by all profiles.

Automations decide where each profile is used. Two blocks do this: **Use a profile** (a profile, Off, or the usual one) and **Select an input method** (English, Korean, or Japanese). With a Program trigger, the profile applies in that program (with no name, in any, as long as a condition gives the field) and the input method is selected when you come into it; the first automation in the list that fits decides. With a Key trigger, they apply from that key on, until another key changes it. Conditions can limit them to a program or a kind of field, such as `email` or `terminal`, with is or matches. They work even in a profile with automation off. They can't be mixed with other blocks yet, or started by a shortcut or typed text.

### Command line

```sh
echo "I am miss you" | prism-type grammar
prism-type run "To English" "오늘 저녁에 뭐 먹을래?"
prism-type grammar -r Gemma "I am miss you"   # with another model
prism-type run instruction -i "make it polite" "send me the file"
prism-type run "My reply" -v tone=casual "See you at 3."   # your own automation, with {tone} set
prism-type automations               # list them
prism-type convert "dkssudgktpdy"    # 안녕하세요
```

## How it works

### How does auto-conversion work?

There is no AI here, only word lists and word frequencies, so it is fast and works offline.

```mermaid
flowchart LR
    A[Key] --> B[Read in three languages]
    B --> C[Compare with word lists]
    C -->|One language fits| D[Convert]
    C -->|Both fit| E[Wait]
    E -->|The sentence decides| D
```

**1. Read the same keys in three languages:** Prism Type records physical key positions, not the letters on screen, so one key sequence can be read as English, Korean, and romaji (Japanese) at once, with any Latin and Korean layout. It follows the layouts you chose in fcitx5 and fcitx5-hangul, so there is nothing to set: any English keyboard fcitx5 offers, your own XKB map in `~/.config/xkb` included (Gallium, for one), and every Korean keyboard fcitx5-hangul offers (두벌식, 세벌식 390, 최종, 순아래, 두벌 배열, 옛글, Romaja, 안마태). fcitx5-hangul and mozc read the letters of the layout fcitx5 gives them (the group's layout, or the one set for the input method), and Prism Type follows that too: with Gallium as the group's layout the Korean keys move with Gallium's letters, and with `us` for Hangul (Gallium only for `keyboard-gallium`) 두벌식 stays where it is on QWERTY. In the second case digits and punctuation type different characters in English and Korean mode; typed alone in the wrong mode (`1/` for `1.`), they change with the next word when that word converts. Korean can also come from [fcitx5-semoe](https://github.com/lovebycoma/fcitx5-semoe) (the Semoe chord keyboard), in both of its input styles: conversion reads its installed layout file and settings, and stays off for Korean while its Old Hangul mode is on.

| Keys | Read as English | Read as Korean | Read as romaji |
| --- | --- | --- | --- |
| `dkssud` | dkssud | **안녕** | (no word) |
| `hello` | **hello** | ㅗ디ㅣㅐ | (no word) |
| `arigatou` | arigatou | (no word) | **ありがとう** |

**2. Look up and compare:** Each reading is looked up in a word list per language (about 260,000 English, about 260,000 Korean, and about 60,000 Japanese words), and how common each word is decides. If the reading in the current mode is a word, it stays; it converts only when just the other language makes sense. The Korean list holds whole words with particles (`밥을`), so a listed word followed by a fitting particle (이/가, 을/를, ...) counts as Korean too.

Korean chat written in jamo is told apart without a list, by how common the English reading is. One jamo repeated (`ㅋㅋㅋ`, `ㅠㅠ`) or consonants whose English reading is no common word (`ㄱㅅ` is rt, `ㅇㅋㅇㅋ`) stay as chat; keys that read as common English, like `test` or `css`, become English. Two consonants typed in Korean mode stay unless the English is one of the most common words: `ㄱㄷ`, `ㅇㄷ`, and `ㅁㅊ` are sent on their own, though the keys also spell re, de, and ac. Typed in English mode inside Korean text, such letters become chat (`release rr` → `release ㄱㄱ`). A capital on a key that Shift doesn't change in Korean (ㅁ, ㄴ) means English (`AF`, `S26U`).

**3. Decide when:** Usually at the end of a word (Space, a period, Enter). In the middle of a word it converts as soon as only one language is possible. For example, `the` typed in Hangul mode waits, since it could become `소다`, but `ther` converts to English because no Korean word starts that way.

**4. Look at the words around it:** Words that are common in both languages, like `to`/`새`, stay as typed for now (up to six in a row). When the next word clearly belongs to one language, the waiting words are fixed with it.

- `rm tkfka` → `그 사람`: fixed the moment the next word turns Korean, even mid-word.
- `so github, gitlab 에서` → `내 github, gitlab 에서`: English nouns like `github` appear in Korean sentences too, so waiting words keep waiting past them (up to eight, commas included). Common words that only appear in English sentences, like `the`, `is`, or `think`, mean an English sentence, and the waiting words stay.
- `ㅃㅃㅃ 안녕` and `QQQ는`: three of one jamo are chat, but with a particle right after them, or English words after them, they were letters.
- When you start typing somewhere you clicked, the text before the cursor stands in for the previous word.
- After an acronym like `CLI`, it follows the language of most recent words, lines above included.
- A Korean particle after an English word (`playlist를`) converts only the particle.

**5. Look at the page:** Keys that are a good word in two languages follow the text already written. An English word the page uses (`cmd`) stays English when it comes again, alone or with a particle, and tables built from real sentences say which words tend to come before each reading: `sns` after 블로그, 눈 after 겨울, `ai` after 人工知能.

**6. Learn as you type:**

- A word that is in no list and that you keep as typed is remembered as your own word from the second time on.
- A word you undo with the switch key several times (3 by default) stops converting.
- A word typed right after you switch modes yourself, whose keys are a word in the other mode too, is remembered as your choice (`cmd` over `층`), and forgotten when you undo a conversion of those keys.
- Under Learned data you can set the language of any word yourself.
- Learned data can be forgotten when it goes unused: each kind (words you type, conversions you undid, word pairs) has two numbers of days under Learned data, one for what is still being learned and one for what is learned. 0, the default, keeps everything.

**7. Digits and symbols:** Digits or symbols before a word stand apart from it (`100마리`, `#태그`, `"ㅃㅃㅃ`). A word with digits or a hyphen between letters is judged part by part at Space: single letters and capitalized parts stay English, the rest are read as words (`ㅏ-vkq` → `K-팝`, `ㄴㄴS26U`). Symbols used in code, as in `build.sh` or `a/b`, keep it as typed. An address typed in Hangul mode (`ㅈㅈㅈ.해해디.채ㅡ`) becomes English as a whole.

**8. Japanese:** Text typed in Japanese mode (mozc) converts only when it can't be Japanese. A particle after English (`kitchenkara`) keeps the English and sends only the particle to mozc, and romaji typed right next to kana or kanji counts as Japanese. When it switches away from mozc, Japanese you haven't confirmed yet is committed, not lost.

**9. Typos:** A word that is no word in either language is compared with the words one typo away (two keys swapped, a neighboring key, one key missing or one too many). When a common word of the other language is that close and nothing as common in the current mode is, the word is shown in that language with the typo still in it, since that is where you will fix it. A typo made in the right mode stays as typed, and an English typo is never taken for Japanese. This works on every layout.

**10. Edits inside text:** With text after the cursor, a pause is the end of the word and gets the same judgement as Space. A pause may also come in the middle of a word, so it waits while the keys could still become a word of the mode you are in or of the language around them. Letters that touch the cursor decide first: the end of an English word stays English, and the start of a word follows its end.

**11. Fix safely:** Prism Type counts the characters to delete itself and deletes through the app only when the text the app reports shows them; otherwise it sends BackSpace. A conversion spanning several words doesn't happen at all when the reported text differs from what it expects. After you fix a typo with BackSpace, it drops the deleted keys and keeps going.

### How fast is it?

Auto-conversion adds no delay you can feel to a key press, and the numbers below are measured to keep it so.

| What | Time |
| --- | --- |
| Handling one key | about 3 µs on average, 12 µs for 99% of keys, about 1 ms at worst |
| Reading the text before the cursor when a word starts | about 16 µs |
| Loading the word lists (once, when fcitx5 starts, in the background) | about 70 ms, 43 MB of memory for all three languages |
| Starting the `prism-type` command | under 1 ms |

Measured on a Ryzen desktop with `cargo run --release -p prism-core --example bench` and `--example loads`; a key on a keyboard takes tens of milliseconds to travel, thousands of times longer.

- **No waiting on the first word.** The word lists load on background threads as soon as fcitx5 starts, one thread per language, and a language you don't use is never loaded.
- **No disk on the key path.** Learned words and word pairs are saved by a separate thread. A safe write to disk takes about 5 ms on a fast SSD and far longer on a slow or busy disk, and no key waits for it.
- **No extra processes.** Detection runs inside fcitx5 itself, with no AI and no network. The AI daemon starts only when an automation needs it and exits when idle.
- **Compact data.** Word ranks sit in one flat table of 24 bytes a word with a fast hash, and the lists are part of the program, so nothing is read from disk while you type.
- **Nothing when off.** In apps where an automation turns Prism Type off, keys pass straight through.

## When something goes wrong

| Problem | What to do |
| --- | --- |
| No conversion at all | Check that your fcitx5 group has two or more input methods and that auto-conversion is on in your profile. Restart fcitx5 after installing or updating (`fcitx5 -rd`). |
| A word converts wrongly | Press the switch key (한/영) to undo it, right away or while you type the next word; press it again to take the undo back. A word you undo several times stops converting, and you can add words under Learned data. If it looks like a mistake others would hit too, [send a debug log](#send-a-debug-log). |
| Keys stop working in a game, or vim commands come out in Korean | See [When it gets in the way](#when-it-gets-in-the-way). |
| Problems in one app only | Give that app a profile with auto-conversion off, or turn Prism Type off there, with an automation ([Profiles](#profiles)). |
| The AI result went to the clipboard | The text changed while the result was on its way, so it wasn't overwritten. Paste it in. |

### Why apps behave differently

Prism Type checks the text around the cursor that apps report to the input method (surrounding text) to see what to delete, what is selected, and what the sentence is about. Some apps don't send it or send something else: VS Code and VSCodium report a hidden buffer instead of the document, and Zen doesn't report the selection. Prism Type works around these apps where it can, but what an app doesn't send, an input method can't know, so the same sentence can come out a little differently in two apps.

### Send a debug log

1. Turn on the debug log in Settings → About. Press Clear first so older lines don't mix in.
2. Type the same thing again in the app where it went wrong.
3. Press Copy under "Recorded log" in Settings → About. The version and desktop are copied with it (the file is `$XDG_RUNTIME_DIR/prism-type/debug.log`).
4. Paste it into an [issue](https://github.com/lovebycoma/prism-type/issues) with the app's name and what you expected.

The log holds the keys you typed and the text around them, so check it for private details before you post it, and turn the debug log off when you're done.

## Privacy

Auto-conversion and word suggestions stay on your computer, and so do automations that only type text. So does text you give a local model. Text only goes out when a command you added sends it: a webhook, or a CLI tool, which sends it to its own service.

What Prism Type learns from your typing (words in no dictionary, conversions you undid, and word pairs for suggestions) is kept in `~/.local/share/prism-type` and nowhere else. Instructions typed for automations are kept only until you log out, in `$XDG_RUNTIME_DIR/prism-type`, and not at all with Remember instructions I type off. Settings → Learned data shows all of it and removes one entry or everything (Undo brings it back right after), and each kind of learning has its own switch on the profile's Learning page.

So that you can pick a program instead of typing its name, you can turn on a list of where you typed last under Settings → Learned data (`recent_fields = true`, off by default): the last 8 programs and field kinds you typed in (names only, never text). That list lives in `$XDG_RUNTIME_DIR/prism-type`, is gone when you log out, and can be cleared on the same page.

## Uninstall

```sh
curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh -s -- uninstall --purge
```

That is for an install made with `install.sh`. If you installed a package, run `prism-type purge` to clear your settings, then remove the package: `sudo apt remove prism-type`, `sudo dnf remove prism-type`, or `sudo pacman -R prism-type`.

## Build from source

One line gets the source with git, builds it, and installs it in your home directory, without root. Run it again to update, or use `| sh -s -- uninstall` to remove it. Restart fcitx5 when it's done.

```sh
curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh
```

It needs git, Rust 1.88 or newer, cmake, a C++ compiler, and fcitx5 5.1 or newer with its development files. If one is missing, it tells you how to install it on your system.

To make a package from a checkout instead: `cd packaging/arch && makepkg -si` (Arch), `packaging/fedora/build.sh` (Fedora), or `packaging/debian/build.sh` (Debian 13, Ubuntu 24.04 or newer).

To work on the code:

```sh
cargo build --release
make test
```

See [AGENTS.md](AGENTS.md) for the structure and [TODO.md](TODO.md) for the feature list.

## License

The code is MIT, the word lists are CC BY-SA 4.0 (the technical terms come from Stack Overflow tags), and the context tables and the Korean web word list are CC BY-SA 4.0 too (from Wikipedia, Wikinews, Tatoeba, Global Voices, VOA, korea.kr, KLUE, and two Korean review and comment sets). See [data/LICENSE](data/LICENSE) for details.
