# AGENTS.md

Guidance for coding agents working on Prism Type.

## What this is

Prism Type combines two tools for Linux desktops. Each one turns on and off
on its own (`assistant.enabled`, `conversion.enabled`).

1. **AI writing assistant.** Everything is a **preset**: a prompt
   template, a result type (diff, replace, answer), a hotkey, and a
   `provider[:model]` route. Grammar, fluency, rewrite, translate, and explain
   are only default presets, not code paths. Local Gemma 4 by default; cloud
   providers have no default model and pick from the provider's model list.
2. **Auto-conversion.** An fcitx5 addon watches keystrokes and
   fixes words typed in the wrong input mode, between English (keyboard
   layout), Korean (fcitx5-hangul), and Japanese (mozc, romaji), e.g.
   `dkssud` → `안녕`, `arigatou` → mozc. Detection is dictionary and
   statistics based, never AI, so it is fast and works offline.

Targets: Arch, Artix, NixOS. Input method: fcitx5. fcitx5-hangul and mozc are
optional: conversion uses whichever input methods are in the fcitx5 group and
stays off with fewer than two, while the writing assistant works for any
language. Keep languages pluggable.

## Principles (do not break)

- **Offline and private.** No telemetry, no network calls except model
  downloads the user starts and cloud providers the user configures.
- **Never touch system settings.** Don't edit fcitx5 profiles, environment
  variables, systemd/OpenRC/dinit services, or autostart entries. fcitx5-hangul's
  config may be *read* to detect the layout, never written. The daemon starts
  on demand and exits when idle.
- **Clean removal.** Every file the app writes lives under the directories in
  `crates/prism-config/src/paths.rs` (`owned_dirs()`). If you add a new file
  location, add it there so `prism-type purge` removes it. Installed files must
  be listed in the install manifest (`install.sh`) or the package.
- **Light and fast.** Rust everywhere except the thin C++ fcitx5 shim. Avoid
  heavy dependencies (no async runtime, no web views). The GUI uses egui/glow.
- **Simple UI.** Expert settings are allowed, but keep screens clear and avoid
  features without a real use.

## Layout

```
crates/prism-core    Hangul composition, romaji, layouts, detector, per-field session (no deps)
crates/prism-config  Config schema (TOML), XDG paths, per-app rules
crates/prism-diff    Word diff of a preset result and line layout for the panel
crates/prism-ai      Prompts, providers (OpenAI, Anthropic, Mistral, Gemini, llama.cpp), model catalog
crates/prism-ipc     JSON-lines protocol over a Unix socket; spawns the daemon on demand
crates/prism-type    `prism-type` binary: daemon + CLI
crates/prism-gui     `prism-type-gui` binary: popup and settings (egui)
crates/prism-fcitx   C ABI static library linked into the addon (header in include/)
fcitx5/              C++ addon shim, CMake, integration test
data/dict            Frequency word lists (CC BY-SA 4.0, see data/LICENSE)
scripts/             gen-layouts.py regenerates prism-core/src/layout_tables.rs
packaging/           PKGBUILD, Nix package, desktop entry
```

### How conversion works

- The addon identifies keys by **physical position** (evdev keycode, named by
  the US QWERTY character), so any Latin layout combines with any Korean layout.
  `prism_core::layout` maps physical keys to Latin text and Hangul; Japanese
  reads the Latin text as romaji (`prism_core::romaji`, mozc's table).
- `Lang` is Latin, Hangul, or Kana. The addon reports which ones the fcitx5
  group has (`prism_engine_set_langs`); the detector only proposes those.
  Input method names map to languages in `prism_engine_lang_of_im`.
- Japanese typed in Kana mode stays unless it can't be Japanese: loanword
  spellings (thi, je, wi) count as romaji when the kana is a dictionary word,
  a Korean reading must be far more common than the Japanese one, and only
  common English leaves romaji mid-word. Outside Kana mode, `-` after
  complete romaji is the long vowel mark (`ko-hi-`); such a word converts
  only when it isn't English without the marks (`to-do`). In Hangul mode a
  far more common Japanese word beats rare English (`kono`).
- A romaji engine keeps the whole word in its preedit until Space converts or
  Enter commits, so Kana words count nothing as on screen, and the addon
  resets (discards) that preedit before switching away. Kana replays send
  typed characters, not physical keys.
- `Session` (prism-core) tracks the current word and returns `Action`s. The C++
  side only applies them: switch input method, delete, commit or replay keys.
- Deletion counts come from the session (`on_screen`) plus the preedit text,
  never from commit-callback timing, because fcitx5 frontends may defer events.
  The addon ignores its own commits through a per-field queue.
- Mid-word, Hangul mode switches to English once the keys spell English and
  no Korean word is typed with keys starting that way (`Lexicon::ko_keys_alive`,
  so `the` waits for 소다 but `ther` switches). A complete particle after an
  English word switches only the particle's keys, even in a locked word.
  In Latin mode, romaji waits while an English word is followed by the start
  of a particle (`dataf` on the way to data를), unless the stem is also a
  Japanese word (`you` in yougo).
  Odds from word use shares across the two languages were tried and lost on
  the full lists: they overrate common English starts (`the` over 소다) and
  rare English words have too little share to switch early.
- Learned words (`conversion.words`) map a word to a language. They beat the
  dictionaries; a clear previous word in another language beats them, and
  they are held so a clear next word can flip them.
- Words in no dictionary that the user types and keeps (confirmed when the
  next word starts) are counted in `typed.tsv` (`TypedWords`); after two they
  join `Settings::user_words`, which the detector treats as dictionary words.
- Each language's word lists load on first use (`Lexicon`), and the detector
  only touches languages in `Langs`, so unused languages cost nothing. A test
  checks this.
- Context: a word left as typed whose other reading is also a common word is
  held (`Session::held`). Up to six such words in a row are held together
  (`Held::then`). If the next word clearly belongs to that other language, one
  action fixes them all (`so vhs ans` → `내 폰 문`). Enter, clicks, and manual
  switches end it.
- Actions carry `expect`, the exact text a deletion removes. The addon deletes
  through surrounding text only when the client's report shows `expect` right
  before the cursor; otherwise it forwards BackSpace. Reports lag behind fast
  typing (Wayland counts bytes from them), and editors such as VS Code report
  a hidden buffer instead of the document.
- A surrounding report with the same text and another cursor position means
  the user moved the cursor, and resets the context between words. Typing and
  our own edits change the text, so they never count; this works even for
  clients that report the cursor in the wrong unit. Moves within 100 ms of a
  key don't count either: VSCodium (EditContext) rewrites its text and then
  moves the cursor back and forth after every key.
- Deletions of non-ASCII text always use BackSpace: Chromium turns Wayland's
  byte counts into a different count for multibyte text and deletes too much.
- GTK (Firefox, Zen) queues forwarded keys but applies commits at once, so a
  commit sent right after BackSpaces lands first. After a BackSpace deletion
  the commit or replay, and the key that caused it, wait (`AfterKeys`) until a
  surrounding report shows the deletion, a key is pressed or released, or
  100 ms pass. The integration test's `gtk` field models this order.
- Without a selection, presets work on the current line. The addon checks the
  line is unchanged before replacing it, deletes it with keys (or surrounding
  text for ASCII), then commits.
- `debug_log = true` makes the addon log keys, actions, and deletions to
  `$XDG_RUNTIME_DIR/prism-type/debug.log`. Ask users for it when a bug only
  shows in one app.
- The daemon exits when its program file is replaced (a package update), and
  clients retry once, so an old daemon never misreads a newer config.
- The addon drops the engine's preedit (`ic->reset()`) before switching input
  methods instead of letting the switch commit it. On Wayland, text-input-v3
  applies deletions before commits, so deleting a same-batch commit fails. The
  integration test models that order; keep it.
- `fcitx5/prismtype.cpp` must stay a thin translation layer. Put logic in Rust.

### How AI works

- By default (`assistant.popup = "panel"`), preset hotkeys show the palette,
  progress, and result in the input method's candidate window, so they appear
  at the cursor on any compositor. The addon runs `prism-type run PRESET
  --events` (JSON lines) and draws the lines that `prism-fcitx` lays out.
- With `popup = "window"`, or Tab in the panel, the addon opens
  `prism-type-gui popup --preset NAME [--result TEXT]` with the text on stdin;
  it prints `{"action":"apply","text":...}` or `{"action":"cancel"}`. Its
  app id is `prism-type-popup`.
- Hotkey strings are normalized like fcitx5 key events (`Control+g` →
  `Control+G`) before matching.
- Everything Prism Type does lives in a **profile** (`[[profiles]]`, each with
  `conversion`, `assistant`, `snippets`, and its own `presets`). Only the master switch, UI
  language, default `profile`, `idle_exit_minutes`, `providers` (API keys,
  local models), and `[[apps]]` are global. App rules (regular expressions over
  the program name) pick a profile or `off`. `prism_engine_select(program)`
  selects the profile for the calls that follow; hotkeys belong to profiles.
  Requests name their profile (`TaskRequest::profile`, `--profile`). Put new
  behavior settings in the profile, not at the top level.
- Replies use structured output (`ChatRequest::structured`): JSON schema on
  OpenAI-compatible APIs and llama.cpp, a forced tool on Anthropic, a response
  schema on Gemini. `task::partial_result` streams the decoded `result`.
- `prism_ai::task::build_prompt` fills the template (`{{text}}`, `{{language}}`,
  `{{your_language}}`, `{{target_language}}`, `{{original}}` for "Explain
  changes"). Don't add task-specific code; add placeholders or preset fields.
- The popup, settings window, and CLI talk to the daemon (`prism-type daemon`)
  over `$XDG_RUNTIME_DIR/prism-type/daemon.sock`. The daemon runs `llama-server`
  for local models (localhost only, killed with the daemon).

## Build and test

```sh
cargo build --release                       # all Rust crates
cargo test --release --workspace            # unit tests
cargo run --release -p prism-core --example eval   # conversion accuracy report
make test                                   # unit tests + fcitx5 integration test
```

The integration test (`fcitx5/test/integration.cpp`) runs a **private** fcitx5
instance with the test frontend, the real fcitx5-hangul engine, and a stand-in
romaji engine registered as `mozc`. `prismtype-inline` also runs a mock
provider (`fcitx5/test/mock_provider.py`, needs python3) and a private daemon
socket. Never restart or reconfigure the user's running fcitx5 to test.

GUI screenshots for review: `cargo build --release -p prism-gui --features screenshot`,
then `PRISM_GUI_SCREENSHOT=out.ppm target/release/prism-type-gui` (add
`PRISM_GUI_TAB=presets` to pick a page, `PRISM_GUI_SIZE=420x900` to check a narrow
layout, `PRISM_GUI_SCROLL=1200` to scroll down, and a scratch `XDG_CONFIG_HOME`).

When you change conversion logic, run the eval example and the integration test
and make sure no previously correct case regresses. Words typed in their own
mode must never convert (the eval prints this count; keep it at 0).
`eval --dict 100000` types every dictionary word in each mode and Korean words
the lexicon has never seen; mid-word rules must not raise the "changed"
counts (a few rare entries predate this check) and keep the unseen count low.
Judge changes by its en+ko+ja rows, with all three languages on; the English
list holds many romaji words from subtitles (kono, manga), so its en+ko+ja
"changed" count is not zero. Rare words matter: a sample of common words alone hides
regressions such as 소다 typed as `the`.

## Conventions

- Comments: natural American English, short and clear. Write a comment only
  when the code can't say it; no comments that restate the code.
- User-facing text: English, plain and brief. Korean only where it names Korean
  concepts (한/영, 두벌식).
- Errors: return `Result<_, String>` with a message a user can act on.
- FFI: every exported function guards against panics (`catch_unwind`).
- Don't edit `layout_tables.rs` by hand; change `scripts/gen-layouts.py`.
  `data/dict/ja.txt` comes from `scripts/gen-ja-dict.py` (see `data/README.md`).
- Keep `TODO.md` current: check items off when done, add new ones as found.
- Cloud providers get no default model. Local model IDs live in
  `crates/prism-ai/src/catalog.rs`; verify repo, file name, and byte size
  against Hugging Face before changing them. Uncensored entries set
  `uncensored: true` and stay hidden unless the user asks for them.
- User docs exist in English (`README.md`) and Korean (`README.ko.md`); update
  both.
- GUI text goes through `i18n::t` / `tf` with the English text as the key. Add
  the Korean line to `KO` in `crates/prism-gui/src/i18n.rs` for new text.
- The GUI uses `theme::card`, `theme::row`, and `theme::toggle`, and must work
  from about 360 px wide: rows stack and split views use `theme::split_layout`.
