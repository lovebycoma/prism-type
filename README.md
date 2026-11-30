# Prism Type

Korean/English auto-conversion and an offline AI writing assistant for fcitx5
on Linux.

- **Type without the 한/영 key.** Words typed in the wrong mode are fixed as
  you type: `dkssud` becomes `안녕`, and `ㅗ디ㅣㅐ` becomes `hello`. The input
  method switches with them. Detection uses word lists and statistics on your
  machine, so it is instant and private.
- **Write better anywhere.** Select text in any app and press a hotkey to check
  grammar, improve fluency, rewrite, translate, or explain. Accept or reject
  each change with a click.
- **Offline first.** Writing tools run on a local Gemma 4 model through
  llama.cpp. You can also route a task to OpenAI, Claude, Mistral, or Gemini
  with your own API key.
- **Free software** under the MIT license. No telemetry, no account.

Works with any Latin layout (QWERTY, Dvorak, Colemak, Colemak-DH, Workman) and
any Korean layout (두벌식, 세벌식 390, 세벌식 최종, 세벌식 순아래).

## Install

You need fcitx5 with fcitx5-hangul, and both `keyboard-us` (or another
keyboard layout) and `hangul` in your input method group.

### Arch Linux and Artix

Per-user install, nothing outside your home directory:

```sh
sudo pacman -S --needed rust cmake fcitx5 fcitx5-hangul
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
  fcitx5.addons = [ pkgs.fcitx5-hangul inputs.prism-type.packages.${pkgs.system}.default ];
};
```

### Local model

Writing tools use a local model by default. Install llama.cpp (Arch: the
`llama.cpp`, `llama.cpp-vulkan`, or `llama.cpp-cuda` AUR package; NixOS:
`llama-cpp`) and download a model once:

```sh
prism-type model list
prism-type model pull gemma-4-e4b-it-q4_0     # 4.6 GB, recommended
```

Or download it from the AI tab in settings. After that, nothing goes online.

## Use

| Hotkey | Action |
| --- | --- |
| Ctrl+Alt+W | Pause or resume auto-conversion |
| 한/영 right after a conversion | Undo it (3 undos teach Prism Type to leave the word alone) |
| Ctrl+Alt+G | Grammar |
| Ctrl+Alt+F | Fluency |
| Ctrl+Alt+R | Rewrite |
| Ctrl+Alt+N | Translate |
| Ctrl+Alt+E | Explain |
| Ctrl+Alt+Space | Task palette |

Hotkeys act on the selection, or on the whole text field when nothing is
selected. In the popup: Enter applies, Esc closes, Alt+1…6 switches tasks.

Settings and a floating editor: run `prism-type-gui` (also in your app menu).

From a terminal:

```sh
echo "I has a apple" | prism-type grammar
prism-type translate "오늘 회의는 3시에 시작합니다"
prism-type rewrite -p Formal < draft.txt
prism-type convert "dkssudgktpdy"          # 안녕하세요
```

## Privacy

Conversion runs in the fcitx5 addon and never leaves your machine. Writing
tools use the local model unless you route a task to a cloud provider. Then
only that task's text is sent, directly to that provider. Prism Type collects
nothing.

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

MIT. The bundled word lists are CC BY-SA 4.0; see [data/LICENSE](data/LICENSE).
