# Prism Type

An AI writing assistant and offline English/Korean/Japanese auto-conversion
for fcitx5 on Linux. [한국어](README.ko.md)

- **Write better anywhere.** Select text in any app and press a hotkey. A
  preset turns your text into a prompt, a model answers, and you apply the
  result. Grammar, fluency, rewrite, translate, and explain come as presets;
  add as many of your own as you like, each with its own hotkey and model.
- **Type without switching input modes.** Words typed in the wrong mode are
  fixed as you type: `dkssud` becomes `안녕`, `ㅗ디ㅣㅐ` becomes `hello`, and
  `arigatou` becomes `ありがとう` in mozc. The input method switches with them.
  A word switches as soon as only one language fits, without waiting for
  Space, and a Korean particle after an English word switches too
  (`keyboardrk` → `keyboard가`). A clear word can fix the ambiguous words
  before it: typing `to the` in Korean mode first shows `새`, then both become
  `to the`, and `so vhs ans` in English mode becomes `내 폰 문`.
  Detection uses word lists and statistics on your machine, so it is instant
  and private.
- **Offline first.** Presets run on a local Gemma 4 model through llama.cpp.
  You can also use OpenAI, Claude, Mistral, or Gemini with your own API key;
  pick from the models your account offers.
- **Use only what you need.** Profiles decide what runs where: the writing
  assistant, auto-conversion, and which presets, with a different profile (or
  nothing) per app. Languages without an input method are never loaded, so
  if you write in one language, the writing assistant works on its own.
- **Free software** under the MIT license. No telemetry, no account.

Auto-conversion works with any Latin layout (QWERTY, Dvorak, Colemak,
Colemak-DH, Workman) and any Korean layout (두벌식, 세벌식 390, 세벌식 최종,
세벌식 순아래). Japanese uses romaji input.

## Install

You need fcitx5. Auto-conversion works between the input methods in your
fcitx5 group, so add the ones you use:

| Language | Input method | Arch package |
| --- | --- | --- |
| English | a keyboard layout such as `keyboard-us` | `fcitx5` |
| Korean | `hangul` | `fcitx5-hangul` |
| Japanese | `mozc` (romaji input) | `fcitx5-mozc` |

With a single input method, auto-conversion stays off and the writing
assistant still works.

### Arch Linux and Artix

Per-user install, nothing outside your home directory:

```sh
sudo pacman -S --needed rust cmake fcitx5
./install.sh
```

Or build a package:

```sh
cd packaging/arch && makepkg -si
```

Restart fcitx5 afterwards (log out and back in, or `fcitx5 -rd`).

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
    pkgs.fcitx5-hangul   # optional, for Korean
    pkgs.fcitx5-mozc     # optional, for Japanese
  ];
};
```

### Models

Presets use a local model by default. Install llama.cpp (Arch: the
`llama.cpp`, `llama.cpp-vulkan`, or `llama.cpp-cuda` AUR package; NixOS:
`llama-cpp`) and download a model once:

```sh
prism-type model list
prism-type model pull gemma-4-e4b-it-q4_0     # 4.6 GB, recommended
```

Or use Settings → Models, which lists every model with download, resume,
cancel, and delete. After that, nothing goes online. Tick **Show uncensored
models** for abliterated Gemma 4 builds (by huihui-ai) that don't refuse
requests.

To use a cloud provider, enter its API key in Settings → Models, press
**Fetch models**, and pick one. Prism Type sets no default cloud model.

Models must reply in a fixed JSON shape (`{"result": "..."}`) through each
provider's structured output; llama.cpp enforces it with a grammar. A confused
model can't add chatter that ends up in your text. Turn **Strict reply
format** off under Settings → Models for a model that rejects it.

## Use

| Hotkey | Action |
| --- | --- |
| Ctrl+Alt+G | Grammar preset |
| Ctrl+Alt+F | Fluency preset |
| Ctrl+Alt+R | Rewrite preset |
| Ctrl+Alt+N | Translate preset |
| Ctrl+Alt+E | Explain preset |
| Ctrl+Alt+Space | Palette with every preset |
| Ctrl+Alt+W | Pause or resume auto-conversion |
| 한/영 or the language key right after a conversion | Undo it (3 undos teach Prism Type to leave the word alone) |

After each conversion, a brief note at the cursor shows what changed, such
as `dkssud → 안녕 ↶ 한/영`, until the next key.

Hotkeys act on the selection, or on the current line when nothing is
selected. The palette, progress, and result appear in the input method's
candidate window next to the cursor, the same box that shows Hanja or kanji
candidates: Enter applies, Tab opens the full window, Esc cancels. Changes
show as ~~removed~~ and underlined additions.

To use a separate window instead, set **Show results → In a window** in
Settings → Presets. In the window, Enter applies, Esc closes, and Alt+1…9
switches presets. The window's app id is `prism-type-popup`; tiling window
managers can float it, for example:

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

Settings: run `prism-type-gui` (also in your app menu). The window follows
your system font and theme, adapts to narrow screens, and speaks Korean when
your locale is Korean. Shortcuts are set by clicking the field and pressing
the keys. Prism Type can also be turned off and on from fcitx5's own addon
settings (fcitx5-configtool → Addons → Prism Type).

### Profiles and apps

Everything Prism Type does lives in a profile: whether auto-conversion and
the writing assistant run, the profile's presets, models, and snippets, and
all auto-conversion settings (layouts, learned words). In the settings
window, pick a profile in the sidebar; it opens into Features, Presets,
Models, Auto-conversion, and Snippets. The default profile (★) applies everywhere;
Settings → Apps gives matching programs another profile or turns Prism Type
off there. API keys and downloaded models are shared by all profiles.
Program patterns are regular expressions over the name fcitx5 reports:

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

### Learned words

When a word reads well in two languages, add it under the
profile's Auto-conversion → Learned words with the language it should end up in, such as
`뜸` → Korean or `github` → English. It wins over the dictionaries, but the
words around it still count: after a clearly Korean word, Korean wins, and a
clearly English next word flips it back.

### Fields

Apps tell fcitx5 what a field is for. Auto-conversion stays off in email and
number fields (phone numbers, dates, and times too) by default; the profile's
Auto-conversion → Fields also covers web addresses, terminals, and names.
Password fields are always left alone.

### Snippets

Type the prefix and a name, then Space or Enter: `;sig` becomes your
signature. Add snippets under the profile's Snippets page. Names work in
either input mode (`;서명` too), text can span lines, and snippets work even
with auto-conversion off. Right after a snippet, the language key undoes it.

Snippet text can hold the date and time: `{date}` (2024-03-05), `{time}`
(14:07), or a format such as `{date:yyyy mm dd}` or `{time:오전/오후 h:mm}`.
Formats use spreadsheet letters: `yyyy`, `M`/`MM`, `d`/`dd`, `H`/`HH`,
`h`/`hh`, `m`/`mm` (minutes after an hour, otherwise the month), `s`/`ss`,
`AM/PM`, `ddd`/`dddd` (Tue, Tuesday), and `aaa`/`aaaa` (화, 화요일).

```toml
[profiles.snippets]
prefix = ";"
[profiles.snippets.items]
sig = "Best regards,\nMingyu"
today = "{date:yyyy.m.d (aaa)}"
```

### Presets

A preset is a prompt template, a result type, a hotkey, and a model. The
template can use these placeholders:

| Placeholder | Value |
| --- | --- |
| `{{text}}` | The selected text. Appended at the end when missing. |
| `{{language}}` | The language of the text, guessed from its script |
| `{{your_language}}` | Your language (the profile's Presets page; `auto` follows the locale) |
| `{{target_language}}` | Your language, or the "translate to" language when the text is already in yours |

The result is shown as changes you accept one by one, as editable
replacement text, or as a read-only answer. Each profile has its own presets
in `~/.config/prism-type/config.toml`:

```toml
[[profiles.presets]]          # inside a [[profiles]] entry
name = "Pirate"
prompt = "Rewrite the text like a pirate. Reply with the result only.\n\n{{text}}"
output = "replace"          # diff, replace, or answer
hotkey = "Control+Alt+p"
route = "anthropic"         # provider[:model]; empty uses the default model
```

### Terminal

```sh
prism-type presets --profile Code
echo "I has a apple" | prism-type grammar
prism-type translate "오늘 회의는 3시에 시작합니다"
prism-type run formal < draft.txt
prism-type run -p "List the action items in {{text}}" < notes.txt
prism-type convert "dkssudgktpdy"          # 안녕하세요
```

## Troubleshooting

If conversion misbehaves in one app, turn on Settings → About → Debug log,
reproduce the problem, and look at `$XDG_RUNTIME_DIR/prism-type/debug.log`.
It records the keys you type, so turn it off afterwards; the file is gone
after a reboot or `prism-type purge`.

## Privacy

Conversion runs in the fcitx5 addon and never leaves your machine. Presets use
the local model unless you route them to a cloud provider. Then only that
preset's text is sent, directly to that provider. Prism Type collects nothing.

To learn names and terms, Prism Type keeps words in no dictionary that you
type and keep, with a count, in `~/.local/share/prism-type/typed.tsv`. Never
from password fields or fields where conversion is off. The profile's
Auto-conversion → Learned from typing lists them, removes them, or turns this
off; `prism-type purge` deletes the file.

## Uninstall

Remove the program, then your data:

```sh
./install.sh uninstall --purge     # per-user install: removes files and data
# or
prism-type purge                   # delete settings, learned words, and models
sudo pacman -R prism-type          # package install
```

All data lives in `~/.config/prism-type`, `~/.local/share/prism-type`, and
`$XDG_RUNTIME_DIR/prism-type`.

## Build from source

```sh
cargo build --release
make test        # unit tests and the fcitx5 integration test
```

See [AGENTS.md](AGENTS.md) for the architecture and [TODO.md](TODO.md) for the
feature list.

## License

MIT. The bundled word lists are CC BY-SA 4.0, and the Japanese readings carry
the IPAdic notice; see [data/LICENSE](data/LICENSE).
