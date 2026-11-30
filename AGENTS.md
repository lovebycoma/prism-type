# AGENTS.md

Guidance for coding agents working on Prism Type.

## What this is

Prism Type combines two tools for Linux desktops:

1. **Korean/English auto-conversion** (like Catchtype). An fcitx5 addon watches
   keystrokes and fixes words typed in the wrong input mode, e.g. `dkssud` →
   `안녕`. Detection is dictionary and statistics based, never AI, so it is fast
   and works offline.
2. **AI writing tools** (like Refine): grammar, fluency, rewrite, translate,
   explain, and custom prompts, on a local Gemma 4 model by default or on a
   cloud provider chosen per task.

Targets: Arch, Artix, NixOS. Input method: fcitx5 (+ fcitx5-hangul).
Languages: English and Korean. More may come, so keep these pluggable.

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
crates/prism-core    Hangul composition, layouts, detector, per-field session (no deps)
crates/prism-config  Config schema (TOML), XDG paths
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
  `prism_core::layout` maps physical keys to Latin text and Hangul.
- `Session` (prism-core) tracks the current word and returns `Action`s. The C++
  side only applies them: switch input method, delete, commit or replay keys.
- Deletion counts come from the session (`on_screen`) plus the preedit text,
  never from commit-callback timing, because fcitx5 frontends may defer events.
  The addon ignores its own commits through a per-field queue.
- `fcitx5/prismtype.cpp` must stay a thin translation layer. Put logic in Rust.

### How AI works

- Hotkeys in the addon open `prism-type-gui popup` with the text on stdin; the
  popup prints `{"action":"apply","text":...}` or `{"action":"cancel"}`.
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
instance with the test frontend and the real fcitx5-hangul engine. Never restart
or reconfigure the user's running fcitx5 to test.

GUI screenshots for review: `cargo build --release -p prism-gui --features screenshot`,
then `PRISM_GUI_SCREENSHOT=out.ppm target/release/prism-type-gui`.

When you change conversion logic, run the eval example and the integration test
and make sure no previously correct case regresses.

## Conventions

- Comments: natural American English, short and clear. Write a comment only
  when the code can't say it; no comments that restate the code.
- User-facing text: English, plain and brief. Korean only where it names Korean
  concepts (한/영, 두벌식).
- Errors: return `Result<_, String>` with a message a user can act on.
- FFI: every exported function guards against panics (`catch_unwind`).
- Don't edit `layout_tables.rs` by hand; change `scripts/gen-layouts.py`.
- Keep `TODO.md` current: check items off when done, add new ones as found.
- Default model IDs live in `crates/prism-config/src/lib.rs` and
  `crates/prism-ai/src/catalog.rs`; verify names against the provider before
  changing them.
