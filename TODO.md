# Feature list

Every feature of the two products Prism Type combines, plus the platform
goals. Checked items work today; unchecked items are planned or open.

## Korean/English auto-conversion (Catchtype)

### Conversion
- [x] Convert English typed in Korean mode, and Korean typed in English mode
- [x] Switch the fcitx5 input method along with the text
- [x] Convert mid-word once the other language is clearly right
- [x] Split an English stem from a Korean particle or ending (`GitHub에`)
- [x] Handle Korean attached directly to an English word
- [x] Leave code alone: `v2`, `build.sh`, URLs, ALL-CAPS acronyms
- [x] Convert on Enter (configurable)
- [ ] Retroactive correction: hold ambiguous words (`to`/새, `is`/지) and fix them once the next word decides
- [ ] Don't touch earlier words after a click or Enter (needs retroactive correction first)

### Detection
- [x] Read each keystroke both as English and as Korean, pick the reading that makes sense
- [x] Built-in word lists with frequency statistics, fully on-device
- [x] Character models for words missing from the lists
- [x] Accuracy evaluation tool (`cargo run -p prism-core --example eval`)
- [ ] Larger evaluation corpus and published accuracy numbers

### Keyboard layouts
- [x] Physical-key based, so Latin and Korean layouts combine freely
- [x] Korean: 두벌식, 세벌식 390, 세벌식 최종, 세벌식 순아래
- [x] Latin: QWERTY, Dvorak, Programmer Dvorak, Colemak, Colemak-DH, Colemak-DH Wide, Workman
- [x] Detect layouts automatically from fcitx5 and fcitx5-hangul
- [x] Tolerate a late Shift release (`RJwnj` → 꺼줘)
- [ ] 두벌식 옛글, 세벌식 옛글, Romaja, 안마태
- [ ] Other Latin layouts (AZERTY-based setups, custom XKB maps)

### Undo and learning
- [x] Undo the last conversion with the 한/영 key, also right after the space
- [x] Learn words reverted N times (default 3) and stop converting them
- [x] View and edit learned words in settings
- [x] User list of words never to convert
- [ ] Undo with Ctrl+Z before a click or Enter
- [ ] Double-press 한/영 within 0.6 s to revert the previous word after more typing

### Control
- [x] Pause/resume hotkey (Ctrl+Alt+W)
- [x] Turn auto-conversion on or off in settings
- [x] Disable per program
- [x] Never act in password or sensitive fields (also `sudo` prompts that set the flag)
- [ ] Preset exclusions (games, remote desktop clients)
- [ ] Per-program disable on compositors that report no program name (e.g. some Wayland clients)
- [ ] Status indicator for the paused state in the tray

### Tools
- [x] Text converter for text typed in the wrong mode (`prism-type convert`)
- [x] Try-it box in settings
- [x] Snippets (`;name` + space expands)
- [ ] Hanja and symbol input: provided by fcitx5-hangul, nothing to add

## Writing assistant (Refine)

### Checks
- [x] Grammar, spelling, punctuation, and spacing, including Korean 띄어쓰기 and particles
- [x] Fluency check
- [x] Apply suggestions selectively: click each change to accept or reject it
- [x] Explanations of each change, in a chosen language
- [ ] Inline checks while typing with underlines (needs a fcitx5 preedit or overlay design)
- [ ] Alternatives: several candidate rewrites to choose from

### Rewrite and prompts
- [x] Rewrite presets (formal, casual, concise, friendly, professional, simple)
- [x] Custom presets and custom prompts, editable in settings
- [x] One-off instruction from the CLI (`prism-type rewrite -i "..."`)

### Translation and explanation
- [x] Translation, auto Korean ↔ English or any named target language
- [x] Explain a text: meaning, nuance, grammar points
- [ ] Language and regional variant settings (e.g. US/UK English)

### Where it works
- [x] Any app through fcitx5 hotkeys: selection, whole field, or primary selection
- [x] Popup result window that applies the result back into the app
- [x] Floating editor (Write tab) for apps without surrounding text
- [x] CLI for scripts and editors (`prism-type grammar < file`)
- [ ] Editor plugins (Neovim, Obsidian, Sublime Text)
- [ ] Per-app and per-website filters for AI hotkeys

### Models
- [x] Local models by default: Gemma 4 E2B, E4B, 12B, 26B A4B, 31B in Q4_0/Q8_0 (BF16 for small ones)
- [x] One-command model download with resume (`prism-type model pull`)
- [x] Local server via llama.cpp, started on demand, unloaded when idle
- [x] Bring your own provider per task: OpenAI, Anthropic (Claude), Mistral, Gemini
- [x] Per-task model override (`openai:gpt-5`)
- [x] Fetch model lists from providers
- [x] Streaming results
- [x] Expert knobs: extra request JSON per provider, llama.cpp arguments, context, GPU layers

### Beta features in Refine
- [ ] Autocomplete: next-word suggestions with the local model
- [ ] Insights: categories of applied suggestions and common mistakes, stored locally
- [ ] Text-to-speech (offline engine such as Piper)

### Out of scope
- Cloud sync, licensing, crash reports, auto-update: Prism Type is offline and installed through package managers.

## Platform

- [x] Arch Linux and Artix (PKGBUILD, user-local `install.sh`)
- [x] NixOS (flake package; needs testing on a NixOS machine)
- [x] fcitx5 addon
- [x] English and Korean
- [x] No system settings changed; per-user install under `~/.local`
- [x] Clean removal: manifest-based uninstall plus `prism-type purge`
- [x] fcitx5 integration test with a private instance (`make test`)
- [ ] IBus support
- [ ] More languages (Japanese, Chinese)
- [ ] CI (GitHub Actions) once the repository is public
