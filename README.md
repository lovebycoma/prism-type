> [!WARNING]
> Prism Type is a personal vibe-coded project. Releases get some human review, but updates may stop at any time, so try not to depend on it too much. As with any code you download from the internet, this one included, look through it before running it.

<div align="center">

**English** | [한국어](README.ko.md)

![Prism Type](docs/cover.webp)

# Prism Type

A writing assistant for fcitx5

</div>

Prism Type is a writing assistant for fcitx5 that works offline.

- Auto Korean/English/Japanese: switches between Korean, English, and Japanese on its own.
- AI assistant: rewrite sentences quickly with prompt presets.
- Snippets: keep words and sentences you type often, and write them fast with snippets.
- Word suggestions: learns how you usually write, then predicts and suggests what comes next.

Everything runs offline for privacy, and you can use an external AI if you want.

## Quick install

You need fcitx5. Auto-conversion works between the input methods in your fcitx5 group, so add the ones you use.

| Language | Input method | Package (Arch, Fedora, Debian/Ubuntu) |
| --- | --- | --- |
| English | a keyboard layout such as `keyboard-us` | `fcitx5` |
| Korean | `hangul` | `fcitx5-hangul` |
| Japanese | `mozc` (romaji input) | `fcitx5-mozc` |

With only one input method, auto-conversion stays off. With two, it converts between those two.

Everything starts off. Turn on what you need on your profile's page in the settings: writing assistant, auto-conversion per language, snippets, and word suggestions.

Building needs Rust 1.88 or newer and fcitx5 5.1 or newer with its development files.

```sh
curl -fsSL https://raw.githubusercontent.com/lovebycoma/prism-type/main/install.sh | sh
```

This gets the source with git, builds it, and installs it in your home directory. If a tool is missing, it tells you how to install it. Run it again to update, or use `| sh -s -- uninstall` to remove it. Restart fcitx5 afterwards (`fcitx5 -rd`).

### Packages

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

### Models

To use AI, add at least one model. In the model list under Settings → AI, press Add and pick a local model, a CLI tool, or an API. Models have names like presets, and each preset can use a different one.

For a local model, install llama.cpp and download any model you like by its GGUF file link.

```sh
prism-type model pull https://example.com/model.gguf
```

You can also paste the link under Model files in Settings → AI, or put a .gguf file you already have in `~/.local/share/prism-type/models`.

## Usage

Open the settings with `prism-type-gui`. Turn on a feature in your profile and its menu shows up.

### AI

Select a sentence, or finish writing one, and press the hotkey (`Ctrl+Alt+Space` by default).

Pick one of your prompt presets and the AI's rewrite replaces your text.

The result shows up in the candidate window next to the cursor: Enter applies, Esc cancels. With nothing selected, it works on the current line. You can make your own presets in Settings → AI; your text goes where `{{text}}` is in the prompt.

**With a local model:**
It runs on your computer with no internet. Add a local model and pick a .gguf file you downloaded.

**With a CLI tool:**
If you have a CLI tool such as Codex (ChatGPT), Claude Code, Antigravity (Google), or Vibe (Mistral) installed, you can use it in headless mode for fast answers. Add a model, pick CLI tool, and enter its command (by default `vibe -p {prompt}`). No API key needed; your personal subscription works.

**With an API:**
OpenAI-, Anthropic-, and Google-compatible APIs work. Change the base URL to use places like Mistral or OpenRouter. Each model has its own key and URL, so you can add as many services as you like.

### Auto-conversion

Words typed in the wrong input mode get fixed for you. `dkssud` becomes `안녕`, `ㅗ디ㅣㅐ` becomes `hello`, and `arigatou` becomes `ありがとう`. If it gets one wrong, press 한/영 right away to undo it.

There's no AI here, just word lists and statistics, so it's fast. Every key is read as English, Korean, and romaji at once, and the reading that makes sense wins. Once only one language fits, it switches even before you press Space.

Words that work in both languages, like `to` and `새`, wait for the next word and get fixed together, even with English in between (`내 github에서`, `나 Chat GPT 등을`), and after an acronym like `CLI` it also looks at the lines above. It also knows Korean particles after English words, like `keyboard가`. You can turn each language pair on or off.

Names and new words that aren't in the dictionary are learned as you keep typing them, and you can add them yourself in the Auto-conversion menu.

If words that only change after Space or a period bother you, turn on "Convert when you pause". A short pause then counts like Space.

### Word suggestions

Pause for a moment after a space and the words you often type next show up. Press Tab to insert one, or Alt+number to pick. It learns from what you write, so it starts empty and gets better over time. You can see and delete the learned pairs in the Word suggestions menu.

### Snippets

Type the prefix and a name, like `;sig`, then Space, and it turns into your saved text. `{date}` and `{time}` work too.

### Profiles

Use these when you want different settings per app, like turning auto-conversion off in your code editor. Set them by program name in Settings → Apps.

### Terminal

```sh
echo "I has a apple" | prism-type grammar
prism-type run "To English" "오늘 회의는 3시에 시작합니다"
prism-type grammar -r Vibe "I has a apple"   # with another model
prism-type convert "dkssudgktpdy"    # 안녕하세요
```

## Troubleshooting

If conversion acts up in one app, turn on the debug log in Settings → About and check `$XDG_RUNTIME_DIR/prism-type/debug.log`. It records your keys, so turn it off when you're done.

## Privacy

Auto-conversion and word suggestions stay on your computer. Text only goes out when you set a preset to use an external AI, and then only to that service. Learned words are kept in `~/.local/share/prism-type`.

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

The code is MIT and the word lists are CC BY-SA 4.0. See [data/LICENSE](data/LICENSE) for details.
