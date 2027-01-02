# AGENTS.md

Guidance for coding agents working on Prism Type.

## What this is

Prism Type combines two tools for Linux desktops. Each one turns on and off
on its own (`assistant.enabled`, `conversion.enabled`).

1. **Automations** (the writing assistant among them). Everything is an
   **automation**: triggers that start it (typed text, a shortcut, a key,
   the input panel, a program) and blocks it then runs in order (ask a
   model, run a command, the date, random text, a condition, give the
   answer), which pass values on in variables. Grammar, fluency, rewrite,
   translate, and explain are only default automations, not code paths.
   Models are a global list (`[[models]]`,
   `Model`): each is a local GGUF file the user downloads by link. There
   are no cloud API clients and no default models. A CLI tool the user is
   signed in to (Vibe, Claude Code, Codex, Antigravity CLI, opencode)
   answers through a command block, in its headless mode.
2. **Auto-conversion.** An fcitx5 addon watches keystrokes and
   fixes words typed in the wrong input mode, between English (keyboard
   layout), Korean (fcitx5-hangul), and Japanese (mozc, romaji), e.g.
   `dkssud` → `안녕`, `arigatou` → mozc. Detection is dictionary and
   statistics based, never AI, so it is fast and works offline.

## Goal: read the typist's mind

The goal of everything here is to know what the person meant to write: which
language a word was meant in, what a typo was meant to be, what the key they
just pressed was for, and, in the word suggestions still to be built
properly, what they will write next. Judge every change by that.

- For everyone out of the box, not tuned to one person's words or history.
- Every language counts the same. Whatever you build, measure, or fix,
  do it for English, Korean, and Japanese alike, in every mode a word can
  be typed in, and test them together: a benchmark or a rule that covers
  only one or two of them is not done.
- Native speakers of every language use it, also those who write English all
  day and Korean or Japanese now and then. English typed in Latin mode, typos
  included, is not the price of a gain elsewhere: keep its `--slips` rows
  from rising.
- Improve the engine in general (the document, the context, frequencies),
  never a rule for one word.
- Text typed the way it was meant must never be damaged; that comes before
  fixing more of the rest.
- Real use comes before typos: a rule for typos that costs real text
  (the mixed sentences, the READMEs, the tutor, a typing history, common
  English in Korean text) goes, whatever it gains in `--slips` and
  `--typos`.
- When the guess is wrong, one obvious key takes it back, and taking that
  back is as easy.

Targets: Arch, Artix, NixOS, Fedora, Debian 13+/Ubuntu 24.04+ (packaging in
`packaging/`; Rust 1.88+, fcitx5 5.1+), and FreeBSD and OpenBSD from source
(`gmake`; keep shell and install commands POSIX, nothing read from /proc
without a fallback). Input method: fcitx5. fcitx5-hangul and mozc are
optional: conversion uses whichever input methods are in the fcitx5 group and
stays off with fewer than two, while the writing assistant works for any
language. Keep languages pluggable.

## Principles (do not break)

- **Offline and private.** No telemetry, no network calls except model
  downloads the user starts. Cloud AI only runs through CLI tools the user
  installs and signs in to.
- **Data licenses.** Word lists, tables, and anything else built from
  outside text may only come from sources under CC0, CC BY, or CC BY-SA,
  the public domain, or KOGL type 0 or 1 (공공누리; never its AI type alone);
  never a non-commercial (NC) or no-derivatives (ND) license, not even for
  a benchmark. Read the license on the source's own page, quote the line
  to the user before building on it, and record the source in
  `data/LICENSE`, `data/README.md`, and the READMEs. (The Leipzig Corpora
  Collection is CC BY-NC; 0.3.1 to 0.3.6 used it by mistake.) Words that
  only the comment corpus supplies are marked in `ko-web.txt`
  (`Lexicon::ko_chat`): they convert, but word suggestions leave them out.
- **Code licenses.** The code is MIT. Libraries under permissive licenses
  (MIT, BSD, Apache 2.0, ISC) may be linked; code under the GPL or LGPL
  (libhangul, fcitx5-hangul, fcitx5) is never copied, translated, or ported,
  and not read while writing what does the same. Match what such a program
  does by its output: keys in, text out.
- **Never touch system settings.** Don't edit fcitx5 profiles, environment
  variables, systemd/OpenRC/dinit services, or autostart entries. fcitx5-hangul's
  config may be *read* to detect the layout, never written. The daemon starts
  on demand and exits when idle.
- **Clean removal.** Every file the app writes lives under the directories in
  `crates/prism-config/src/paths.rs` (`owned_dirs()`). If you add a new file
  location, add it there so `prism-type purge` removes it. Installed files must
  be listed in the install manifest (`install.sh`) or the package.
  `install.sh` also runs from a pipe (`curl … | sh`): it then fetches the
  source with git into `~/.cache/prism-type/src` (`paths::cache_dir`).
- **Light and fast.** Rust everywhere except the thin C++ fcitx5 shim. Avoid
  heavy dependencies (no async runtime, no web views). The GUI uses iced
  (drawn in software by tiny-skia, so it needs no GPU and builds on the
  BSDs) through Nokmagi, a component library in a repository of its own
  that other programs share (github.com/lovebycoma/nokmagi, its own
  `AGENTS.md`), pinned to a tag in `Cargo.toml`. To try a change made in
  `../nokmagi` before it has one, add `--config
  'patch."https://github.com/lovebycoma/nokmagi".nokmagi.path="../nokmagi"'`
  to cargo, and don't commit the `Cargo.lock` that leaves. A new tag also
  needs its hash in `packaging/nix/package.nix`. Only the
  GUI binary links them; the daemon, the CLI, and the addon stay free of it.
  A key is handled in microseconds on fcitx5's main thread, which serves
  every app: never read or write a file there. The addon's files go through
  `saver::Saver` (prism-fcitx), a thread that writes them, and
  `prism_engine_reload_if_changed` tells its writes from other programs'.
  The READMEs quote the numbers of the `bench` and `loads` examples; update
  them when they change.
- **Simple UI.** Expert settings are allowed, but keep screens clear and avoid
  features without a real use.

## Layout

```
crates/prism-core    Hangul composition, romaji, layouts, detector, per-field session (no deps)
crates/prism-config  Config schema (TOML), XDG paths, automations and rules
crates/prism-diff    Word diff of an automation's result and line layout for the panel
crates/prism-ai      Automation runs, prompts, the local llama.cpp client, model catalog
crates/prism-ipc     JSON-lines protocol over a Unix socket; spawns the daemon on demand
crates/prism-type    `prism-type` binary: daemon + CLI
crates/prism-gui     `prism-type-gui` binary: popup and settings (iced); its texts in i18n/
crates/prism-fcitx   C ABI static library linked into the addon (header in include/)
fcitx5/              C++ addon shim, CMake, integration test
data/dict            Frequency word lists (CC BY-SA 4.0) and context tables (CC BY), see data/LICENSE
scripts/             gen-layouts.py regenerates prism-core/src/layout_tables.rs; gen-context.py the context tables
packaging/           PKGBUILD, Nix package, desktop entry, licenses of the libraries
```

### How conversion works

- The addon identifies keys by **physical position** (evdev keycode, named by
  the US QWERTY character), so any Latin layout combines with any Korean layout.
  `prism_core::layout` maps physical keys to Latin text and Hangul; Japanese
  reads the Latin text as romaji (`prism_core::romaji`, mozc's table).
  There is no layout setting: the Latin layout follows the fcitx5 group's
  keyboard, the Korean one fcitx5-hangul's `Keyboard` (every keyboard it
  offers, `KoreanLayout`). Keyboards with a built-in table are known by
  name (`LatinLayout::from_input_method`); any other one, a user's own map
  in `~/.config/xkb` included, is read from its XKB symbols on a thread
  (`prism_core::xkb`, `prism_config::latin_layout`, libxkbcommon's folders
  in its order) into `LatinLayout::Custom`; until then, and when it can't
  be read, QWERTY. fcitx5-hangul and mozc read the characters of the
  layout fcitx5 gives them (`InputMethodGroup::layoutFor`: the entry's,
  else the group's), which the addon reports (`prism_engine_set_im_layout`):
  a Korean keyboard read through another layout is `KoreanLayout::on`
  (`Remapped`, its keys translated first), romaji is read through
  `Layouts::kana` (`Layouts::romaji`), and replays and a key passed on
  after a switch are sent with the character of the input method they
  reach (`PrismType::keyFor`), since fcitx5 translates a key once, with
  the layout of the input method it came to. When mozc reads other
  letters than the Latin layout types (`kana_differs`), Korean typed in
  Kana mode waits like in Hangul mode while a Korean word starts with
  the keys, since their English reading is chance. 두벌식 composes through `hangul`; the rest
  through `composer` (three slots a syllable, a `Style` per kind of
  keyboard), which shows what fcitx5-hangul does in compatibility jamo,
  never fillers. The detector and session use only a
  layout's properties (`is_jamo_key`, `word_keys`, `shift_matters`), never
  its name. `eval`, `--dict`, `--typos`, and `trace` read `EVAL_LATIN` and
  `EVAL_KOREAN` (layout ids; `EVAL_LATIN` also takes an XKB name such as
  `gallium_rowstag`), and `EVAL_HANGUL_BASE` and `EVAL_KANA_BASE` the layouts
  fcitx5 gives fcitx5-hangul and mozc; run every change on several combinations
  (QWERTY with 두벌식, 세벌식 390 and 최종, Romaja; Dvorak, Colemak, Workman
  with 두벌식), not only QWERTY and 두벌식, and Gallium both ways: English
  on Gallium with `us` for Hangul and mozc (`EVAL_KANA_BASE=qwerty`), and
  Gallium for all (`EVAL_HANGUL_BASE=gallium_rowstag`; fcitx5-gallium has several, see its
  `symbols` folder; an unknown name ends the run). `trace` reads an argument
  that starts with `@` as Hangul to type with the Korean layout (`@16자`),
  and one that starts with `%` as Latin text typed with the Latin layout.
- fcitx5-semoe (`semoe`) is a Hangul input method too: its keyboard is
  `KoreanLayout::Semoe`, read at run time from `semoe/semoe.layout` in
  fcitx5's data folders with the options of `conf/semoe.conf`
  (`prism_config::semoe_layout`, on a thread; never copied into the repo,
  the data is CC BY-SA), and without the file or with Old Hangul on,
  Hangul stays out of conversion. The Korean layout follows the first of
  `hangul` and `semoe` in the group. `prism_core::semoe` models its
  engine: chords in any order, abbreviations, the `/` alias, waiting
  symbols. A syllable's keys are a chord: the addon reports presses and
  releases (`prism_session_press`, `semoe::Chords`), the session keeps
  how the last keys were pressed (`semoe::set_stream`), only whole chords
  are judged mid-word, and replays carry `semoe::JOIN` before a key
  pressed in the chord of the key before (`PrismType::replayChords`; the
  last chord stays down while its keys are). Semoe commits everything it
  types, so in its Hangul mode the screen is its commits
  (`Session::engine_committed`): a commit the keys don't explain leaves
  the word alone, Space inside a chord or an abbreviation that ends in a
  space ends the word unjudged. Token rules (`finish_token`,
  `hold_symbols`) are off there; the trail does their work.
- In the chord style, how keys were pressed tells what they are: a chord
  is Korean, and keys that went down one by one are mostly letters. The
  trail (`prism_core::trail`, `Session::with_trail`) keeps the keys pressed
  one by one with what they show, across the symbol extension too (Shift+J,
  the capital of Just, and Gallium's of Hold). At a token's end they are
  letters when `Detector::lone_letters` says so (NOTE:, `:wq`, Hold), also
  next to chords (`Session::lone_token`: GS리테일, 가PC); a word that turns
  English takes the marks and tokens before it along
  (`Session::take_trail`: `1/ ` → `1. ` on Gallium), but not after Korean
  on the line or the switch key. One sign repeated (영화;;) and brackets
  stay signs. A listed word pressed in chords stays Korean before capitals
  (`Detector::chords_then_capitals`). A pause judges capitals pressed one by
  one like Space (`Session::lone_acronym`: KTX, Y2K; two of one sign wait,
  ○○고등학교), and the trail keeps them (`Trail::name`), so that the X of
  KT⏸X, a sign there, is a letter too. The sequential style tells nothing of
  this, so the trail is off there, and single letters (`c`, `2w`) can't be
  told either way.
- Run every change with `EVAL_KOREAN=semoe` too
  (`EVAL_SEMOE_STYLE=sequential`, `EVAL_SEMOE_ORDER=plain`; chords are
  typed last key first by default; in `trace`, `‿` joins keys into a
  chord), and with hands that aren't exact: `EVAL_SEMOE_ROLL=10` presses
  one letter in ten of English before the last is up, `EVAL_SEMOE_MISS=5`
  one key in twenty of a syllable too late for its chord. The ctests
  `prismtype-semoe` and `prismtype-semoe-sequential` run the real addon
  when it is installed.
- XKB layouts are also looked up in `/usr/share/xkeyboard-config.d/*/`
  (`prism_config::xkb_dirs`), where packages such as fcitx5-gallium put
  theirs.
- `Lang` is Latin, Hangul, or Kana. The addon reports which ones the fcitx5
  group has (`prism_engine_set_langs`); the detector only proposes those.
  Input method names map to languages in `prism_engine_lang_of_im`.
- Japanese typed in Kana mode stays unless it can't be Japanese (a listed
  word with a particle counts as the word, two-kana stems only within
  `JA_SHORT_STEM_RANK`; kana one short of a listed word counts as it,
  `ja_one_longer_rank`: まって of まってい, whose keys type 창이 on Gallium
  with 두벌식; such derived Japanese gives way to a Korean word within
  `KO_OVER_DERIVED_JA`): loanword
  spellings (thi, je, wi) count as romaji when the kana is a dictionary word,
  a Korean reading must be far more common than the Japanese one, and only
  common English leaves romaji mid-word. Outside Kana mode, `-` after
  complete romaji is the long vowel mark (`ko-hi-`); such a word converts
  only when it isn't English without the marks (`to-do`). In Hangul mode a
  far more common Japanese word beats rare English (`kono`). Letters typed
  in Hangul mode that still read as romaji switch to English mid-word once
  the best English word they start is `EN_OVER_ROMAJI` times more common
  than the best Japanese word their romaji may start (`english_over_romaji`,
  `Lexicon::ja_romaji_best_rank`: `amaz` for amazing over 甘酒, while `ima`
  waits), but not right after Japanese (`romaji_after_japanese`). The same
  rule inside a romaji engine and its mirror (Japanese first) were tried
  and lost own-mode Japanese and English. Mid-word, a
  weak romaji split switches to Kana only while some Japanese word starts
  with the kana (`kakaota` waits, so `kakaotalk` stays English).
- A romaji engine keeps the whole word in its preedit until Space converts or
  Enter commits, so Kana words count nothing as on screen, and the addon
  resets (discards) that preedit before switching away. Kana replays send
  typed characters, not physical keys.
- `Session` (prism-core) tracks the current word and returns `Action`s. The C++
  side only applies them: switch input method, delete, commit or replay keys.
- Deletion counts come from the session (`on_screen`) plus the preedit text,
  never from commit-callback timing, because fcitx5 frontends may defer events.
  A key that types an archaic jamo (ᅀ on the 옛글 keyboards, ᅌ on 안마태) is
  composed by the engine like a jamo (`KoreanLayout::composes`), so it
  counts only once committed, as conjoining jamo (`hangul::is_composed`);
  the eval's engine model keeps the syllable in progress in the preedit
  (`Composition::pending`).
- fcitx5-hangul's AutoReorder option (on by default) corrects jamo typed out
  of order within a syllable (`kgsrnr` shows 한국). The detector judges the
  strict composition (`KoreanLayout::compose`), while `compose_reordered`
  gives what the engine displays. In Hangul mode, out-of-order keys stay
  Korean when only one syllable is affected and the result is a listed word
  (`Detector::korean_out_of_order`). If the text on screen matches neither
  composition, the word is left alone.
  The addon ignores its own commits through a per-field queue.
- Mid-word, Hangul mode switches to English once the keys spell English and
  no Korean word is typed with keys starting that way (`Lexicon::ko_keys_alive`,
  so `the` waits for 소다 but `ther` switches). A capital first that is
  also Shift for ㅆ or ㄸ holds this back until the letters are a known
  English word (`capitalized_english`: `Text`, not only at a pause). A complete particle after an
  English word switches only the particle's keys, even in a locked word.
  In Latin mode, romaji waits while an English word is followed by the start
  of a particle (`dataf` on the way to data를), unless the stem is also a
  Japanese word (`you` in yougo).
  Odds from word use shares across the two languages were tried and lost on
  the full lists: they overrate common English starts (`the` over 소다) and
  rare English words have too little share to switch early.
- Words added by hand (`words` at the top of the config, shared by every
  profile like the learned data; `Config::share_words`) map a word to a language. They beat the
  dictionaries; a clear previous word in another language beats them, and
  they are held so a clear next word can flip them. One typed in the
  mode it is registered for is held only as the lists alone would hold it
  (`Session::hold`), so learning a choice never makes it easier to flip (a
  learned 에 before English is not dp).
- Words in no dictionary that the user types and keeps (confirmed when the
  next word starts) are counted in `typed.tsv` (`TypedWords`); after two they
  join `Settings::user_words`, which the detector treats as dictionary words.
  Neither these nor undone conversions (`learned.tsv`) keep keys that are no
  word in the mode they were typed in and a very common word or a particle
  in another (`Detector::meant_elsewhere`: `fmf` is 를): a switch key pressed
  twice too fast is likelier than such a name, and three of them once turned
  를 off for good. They are not recorded, and entries from before are
  ignored. Words added by hand still win.
- Each language's word lists load on first use (`Lexicon`), and the detector
  only touches languages in `Langs`, so unused languages cost nothing. A test
  checks this.
- Context: a word left as typed whose other reading is also a common word is
  held (`Session::held`), ended by a space or by sentence punctuation
  (`SENTENCE_PUNCTUATION`: 내... what → so... what; not in a romaji
  engine). In Latin mode the punctuation stays in the token, which is
  judged whole at the space: a hold made inside it (`Held::in_token`) is
  dropped when the token converts, or `dud,` would come out as 영,영,. Up to six such words in a row are held together
  (`Held::then`). If the next word clearly belongs to that other language, one
  action fixes them all (`rm dork` → `그 애가`). English that Korean
  sentences borrow (nouns, not the top 100 words, `Detector::sentence_english`)
  doesn't decide held words: up to eight such words, commas included, may sit
  between held words and the word that decides them (`Held::bridge`,
  `so github, gitlab 에서` → `내 github, gitlab 에서`), and held Korean words
  (`Held::awaits_english`, not rare syllables like 버) flip only on common
  English (`내 github` stays, `내 is` → `so is`), also when the English
  reading is a word of its own, as long as the Korean one is among the
  100 most common (`Detector::sentence_korean`: 내 is `hr` on 세벌식 390). A bridged word flips too only
  when its Korean reading is a word and it is not common English (`vhs` → `폰`). Held words wait past
  a number too (`Session::hold_past_digit`: `eh 400 dmfh` → `도 400 으로`),
  when its keys type the same digits in both modes and they aren't common
  English that goes before a noun (`of 10`) and no English is bridged yet. A mid-word
  switch to English doesn't decide held words; the word's end does, since a
  Korean particle may follow (`github에서`), and a word switched mid-word
  still splits off a particle at its end (`mac에서는`). Enter and clicks end
  the context; a manual switch ends it only in the middle of a word. A fresh
  session (after a click or focus change) takes the previous word's language
  from the text before the cursor (`Session::seed_context`), so `so` typed
  after `회의 끝나고 ` becomes `내`. An acronym (CLI, API) sets no previous
  language; the word after one follows the language most of the last words
  before the cursor are in, lines above included (`text_majority`, CLI 모드).
- A word inserted into a sentence (text follows the cursor,
  `Session::inserting`) has no space to end it, so the pause conversion runs
  for it even with `convert_on_pause` off, and a movement key (arrows, Home,
  End, PageUp/Down) ends the word through `prism_session_pause` before the
  cursor moves. Letters joined to kana or kanji on screen that read as
  complete romaji are Japanese (の|kara), and a particle joined to English
  is too (Kitchen|kara). Romaji there doesn't switch to Hangul or split off
  a Korean particle mid-word (Romaja reads gotoni as 고토니), a pause
  waits while its romaji is unfinished (iteir), small letters typed in
  Kana mode stay kana whatever else they read as
  (`Session::kana_after_japanese`: 続|けて, not the scarce 케테), and a
  letter key that types a mark in Hangul mode stays a letter
  (`hangul_symbol_meant`: 合|wanai on Gallium, whose i is the ; key). A click can't be seen in time; only the pause helps.
  The addon passes the rest of the line after the cursor; a word that reads
  well in two languages (would be held) follows its first word that isn't
  borrowed English (`Session::following_alternative`, `Rust alc| Unreal
  Engine 서버를` → 및), at the space or the pause. When those words tell
  nothing and End then skips them, the word stays held for the next word
  typed (`Session::end_of_line`, `Held::open`: `db eh| doop`, End,
  `이렇게` → `db 도 doop 이렇게`): every skipped word must be one held words
  wait past (borrowed English) or in no list, or the hold ends like at
  any other move.
- Pasting (Ctrl+V, Ctrl+Shift+V, Shift+Insert) keeps held words waiting
  past the pasted text (`Session::paste`, `Claude Code fh`, a pasted
  command, `이거` → 로): the next report of the text before the cursor
  must continue the text before the paste, which ended with the held
  words, and what it adds is one line of at most `MAX_PASTED` characters,
  left as it is when they flip. Without such a report the hold ends.
- Editing inside text is judged by the text on both sides. A pause while
  text follows on the line (`Session::midline`, a space before it or not)
  is the word's end: `pause_end` runs the whole word-end judgement (the
  context, particles, acronyms) and commits without a space, or replays
  the whole word so typing can go on. A pause may also fall in the middle
  of a word, so it waits (`may_go_on`) while the keys still start a word
  of their own mode or of the language around them (`Detector::starts_word`:
  경ㅎ for 경향, `to` in Japanese text), unless letters of the target
  language touch the cursor, the other reading is common
  (`PAUSE_COMMON_RANK`) and the word before is in another language, or the
  words after the cursor say so. A movement key ends the word for sure
  (`Session::leave`, `sure` in `prism_session_pause`). The start of a word
  typed in front of its end follows the end (`joins_after`: 사|회적,
  Bo|ston, romaji before kana or kanji), and the end of an English word
  typed after its start stays English in every mode
  (`continues_english`: T|he is never へ). `eval --insert FILE [N]` takes a
  word out of real sentences and types it back in every mode: ended by a
  space, by a pause, with a pause halfway, only its end, only its start;
  Japanese sentences give runs of hiragana and of Latin letters between
  kana and kanji. Run it on English, Korean, and Japanese text; the
  own-mode rows are the ones to protect.
- A mid-word switch to English is a guess, and the rest of the word may
  take it back: letters that start no English word any more and read as
  romaji go on to the romaji engine (`left_english_for_romaji`: abo, then
  kado), and at the word's end or a pause a word that is no English word
  goes where its first mode would have sent it (`Session::midword_retake`:
  moshi → もし, and back to Hangul for a Korean typo that began like
  English, `looks_like_korean_typo`). Decide early and correct, instead of
  waiting for Space.
- With `convert_on_pause` (on by default), the addon calls `prism_session_pause` after
  `pause_ms` without a key; `Session::pause` judges the word as Space would
  and converts it like a mid-word switch, so typing goes on in the new mode.
  Unless text follows on the line, keys typed in Latin or Kana mode wait as
  long as they could become a word in that mode that is far more common than
  what they already spell in another language
  (`Detector::starts_more_common`: `wor` for work over 잭, `made` for まで).
- In Kana mode, a word doesn't switch to English midway while its kana could
  still become a Japanese word (`webusaito`). The end of the word decides.
- One-syllable words that are common on the web but missing from the other
  lists (뭐, 헐; `Lexicon::ko_web_common`) also convert from Latin mode,
  except after an English word.
- A name in no list (one capital, then small letters: Aspakta) takes a
  particle at its end when the particle's keys don't go on like English
  (`Detector::name_stem`, `particle_odds`: log10 of the letters as a name
  and a particle over one longer name), so a name is never cut where its
  end types a particle by chance (Persoted, whose end types 읻 with
  Gallium), and a pause in the middle of one doesn't take it back to Hangul
  as a typo (`Session::midword_retake`). Capitals that type a digit or a
  mark before Korean are no name (5년차 as Khesof on 세벌식 390).
  `eval --names [N]` types such names in both modes, with a particle and
  with pauses; run it on every layout combination.
- Letters typed in Latin mode that spell a Korean or Japanese word stay when
  a far more common English word is one typo away (`Detector::english_typo`:
  `anf` is and, `rhe` is the; 100 times more common than the Korean word, 300
  than the Japanese one, 30 right after an English word), at the word's end
  and mid-word. Not after Korean or Japanese, for listed words of five keys
  or more, or for chat (ㅋㅋ). The Korean word is held
  (`Detector::korean_or_typo`), so Korean after it turns both (`anf aktu` →
  물 마셔); a Japanese one can't be put back, hence its higher ratio.
- A word typed in Hangul mode that is also valid English follows the English
  word before it only if the surrounding text is English
  (`Session::borrowed_before`). On a Korean line it stays Korean, and so does
  chat or a particle after a single English word (`main 도`, not eh).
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
  moves the cursor back and forth after every key. When busy, it may
  take longer than that, so a move in the middle of a word only takes effect
  at the next key or pause (`State::moved`, `settleMove`), and only if the
  text before the cursor no longer ends with the word (`Session::in_place`).
- If the Hangul engine is already composing a syllable at the first key of a
  word, the session was reset mid-syllable and only sees the remaining keys
  (변 leaves `us`, 는 leaves `ms`), so the word is left alone
  (`Session::set_hangul_composing`). `kana_composing` does the same for a romaji
  engine.
- Deletions of non-ASCII text always use BackSpace: Chromium turns Wayland's
  byte counts into a different count for multibyte text and deletes too much.
  A deletion right after the addon dropped a preedit uses BackSpace too:
  Chromium ignores a surrounding-text deletion in that batch (held words
  flipped by 를 typed in Hangul mode stayed on screen).
- GTK (Firefox, Zen) queues forwarded keys but applies commits at once, so a
  commit sent right after BackSpaces lands first. After a BackSpace deletion
  the commit or replay, and the key that caused it, wait (`AfterKeys`) until a
  surrounding report shows the deletion, or 400 ms pass (a busy client is
  slow to delete, and text committed before that lands in the word it
  replaces, so both stay). Keys queued during a wait are typed all at once
  and may trigger another conversion before the client reports them. The
  addon therefore tracks text committed since the last report
  (`State::unreported`), so the next deletion knows what it removes
  (`AfterKeys::ahead`), and only a report without that text ends the wait.
  While keys are queued, new ones join the queue, even right after the
  report. The addon tells whether the client deleted by the text
  (`prism_deletion`), never by the cursor's position alone: many clients
  report only what is near the cursor of a long text, where it stays the
  same, and every conversion there once took the full 400 ms. A report with
  unchanged text is only a cursor move and is ignored
  (`AfterKeys::reported`). One that doesn't match shortens the wait
  (`AfterKeys::doubted`), and a later report that confirms the deletion still
  ends it. A client that
  reports nothing, or something else, waits until that same key is
  released, or 100 ms, and so do the next waits of one that let the 400 ms
  pass (`AfterKeys::hasty`). A terminal in an editor (xterm.js) reports a
  hidden text that BackSpace never changes: when a report 400 ms after a
  deletion still shows the deleted text before what was committed after it
  (`prism_deletion_shown`), waits there take 25 ms until focus leaves
  (`AfterKeys::mute`), and deletions always use BackSpace. On Wayland, GTK
  reports only after a commit or a new preedit, so a web view (WebKitGTK:
  Tauri apps, Epiphany) never says that forwarded BackSpaces were applied:
  12 ms after them, and every 8 ms from then on, the addon commits nothing
  (`askForReport`), which such a client answers with a report and others
  ignore (Chromium, Firefox, Qt) or never need. `prismtype-busy` measures how long each kind
  takes; the debug log ends each wait with why and its length. Keys pressed meanwhile wait too
  (`State::waiting`) and are typed after it in order. The integration test's `gtk` field models this order. A
  report ends the wait only on the dispatcher: fcitx5's Wayland frontend
  reports surrounding text before the `done` that raises its serial, and
  wlroots drops a commit sent with the old serial.
- Enter that follows a commit may send the text away (a web form), and on
  Wayland it can reach the client before the commit (Chromium). It waits
  (`afterCommit`) until a report shows the commit before the cursor, the
  next key, or 100 ms; a key release doesn't end that wait. The test's
  `lateCommits` field models this order.
- When an automation starts, the preedit is committed first and counts as
  part of the line (`commitPreedit`), unless the key that started it is also
  passed on to the program.
- Without a selection, automations work on the current line (an answer typed at the cursor, `Output::Insert`, replaces nothing). The addon checks the
  line is unchanged before replacing it, deletes it with keys (or surrounding
  text for ASCII), then commits. Some clients (Zen) report no selection
  (anchor = cursor) while one exists; deleting the line with keys there would
  delete the selection and then the next line. So when the last key could
  select (Shift+movement, Ctrl+A, `State::selecting`) or the primary
  selection sits right next to the cursor (`prism_hidden_selection`), the
  addon uses the primary selection and only commits, which replaces it.
- Where an input method reads another layout than the group's, fcitx5
  translates each key again with the Shift that is down at that moment, so
  a key the addon sends (a replay, one that waited) once lost its own (갔는데
  came out as 갓는데). Send keys through `PrismType::send` or `typeKey`, which
  put the meant key back (`State::sent`).
- `debug_log = true` makes the addon log keys (every press as it arrives,
  Shift too, with the preedit), commits, actions, and deletions to
  `$XDG_RUNTIME_DIR/prism-type/debug.log`: a letter that got lost shows
  whether its key ever came. Ask users for it when a bug only
  shows in one app.
- The daemon exits when its program file is replaced (a package update), and
  clients retry once, so an old daemon never misreads a newer config.
- The addon drops the engine's preedit (`ic->reset()`) before switching input
  methods instead of letting the switch commit it. On Wayland, text-input-v3
  applies deletions before commits, so deleting a same-batch commit fails. The
  integration test models that order; keep it.
- `fcitx5/prismtype.cpp` must stay a thin translation layer. Put logic in Rust.

- `Pairs` (detector) limits conversion to the language pairs the profile
  allows (`english_korean`, `english_japanese`, `korean_japanese`). Use
  `Detector::can(from, to)`, not `langs.has`, for anything that converts.
- A particle stem that is in no list but joins two common English words
  (`readme`, `username`) counts as English (`en_compound`), but only for
  splitting off a complete particle, not for making romaji wait.
- `en-more.txt` (the rest of wordfreq's English, filtered by the `en-more`
  example) only counts for complete words: it stays out of the prefix index
  and the letter model, and `Lexicon::en_main_rank` leaves it out.
- `en-tech.txt` (Stack Overflow tags used 50 times or more that the other
  lists lack, `scripts/gen-en-tech.py`, four letters or more, filtered by `en-more 4`) ranks last
  and counts for complete words like `en-more.txt`; `Lexicon::en_tech` lets
  such a term of four letters or more take a particle at a word's end
  (xlsx로, unless the word is one typo from a Korean word); mid-word it
  switches nothing (`korean_typo_prefix`: flac on the way to 림책), and one
  that types consonants alone is still jamo chat (zstd, and asdf must stay
  ㅁㄴㅇㄹ). Three-letter tags are
  left out: they read as Korean typos and syllables too often (wql, 택).
- `en.txt` and `ja.txt` come from wordfreq; `ko.txt` stays on subtitle
  eojeol (밥을), since wordfreq counts Korean morphemes, and `ko-more.txt`
  adds wordfreq's Korean words that it lacks, ranked last. `ko-web.txt`
  (`scripts/gen-ko-web.py`: Wikipedia, Wikinews, reviews, comments) adds the words both
  lack (밝혔다, 맘), ranked after them by count; those seen under 100 times
  are scarce (`Lexicon::ko_scarce`): English within rank 10000 beats them
  at a word's end and doesn't wait for them mid-word (`english_over`,
  `ko_keys_alive_common`: flavor over 림팩, torn over 새구장). `ko-basic.txt`
  (`scripts/gen-ko-basic.py`: the National Institute of Korean Language's
  graded vocabulary and the examples of its Basic Korean Dictionary) and
  `ja-more.txt` (`scripts/gen-ja-more.py`: JMdict's common words and Jiten's
  frequency list) add what the lists of their language lack, without a count
  of their use (`Lexicon::ko_uncounted`, `ja_uncounted`): they come last,
  count only for complete words, and give way to any listed word of another
  language on the same keys (`works`, not 재간), which on Romaja means
  always. English needs no such list: `en.txt` and `en-more.txt` have all but
  57 of the 20,000 most used words of Google Books. Each language then loads the hand-kept `-extra.txt` (ranked at 5000). Rank thresholds in
  `detect.rs` were tuned on these lists; recheck them when a list changes.
- The Korean list holds whole words (밥을), so a known word followed by a
  particle that fits it (`particle_fits`: 이/가, 을/를, ...) counts as Korean
  too (`Detector::ko_particle_rank`, 밈이 for a hand-kept 밈), and mid-word a
  known word plus the start of a particle keeps Korean alive
  (`particle_alive`). One-syllable stems must rank ≤ 5000.
- Hand-kept Korean entries with letters or jamo (T야, L을가져가, ㄹㅇㅋㅋ) are
  phrases: `Detector::phrase` matches them whole by the keys that type them,
  in any mode, at a word's end. Entries with digits or punctuation (몰?루,
  10UBD) can't match yet, since those keys end a word.
- Letters right after a `-` or `--` that starts a token are a command
  line option (`Session::option`, `option_letters`): letters after an
  English word (`ls -al`), and whatever came before when their Hangul is
  no Korean word (`rm -rf`, not `-ㄱㄹ`; `tar -xzf`). Such a word skips the
  token judgement and is not held, so Korean after it changes nothing. A
  listed Korean word after a hyphen still converts (`-안녕` in a list), one
  jamo repeated stays chat (`-ㅋㅋ`), and hyphens inside a token
  (`부산-울산-경남권`) are not options.
- Letters joined by hyphens are judged part by part at the space
  (`Detector::hyphen_parts`): a single letter or English-case part stays
  English, other parts are words (`K-팝`, `ㅖ-스팟` → `P-스팟`), and the last
  part may end in a particle (`particle_split`: fcitx5-hangul에서). Held words wait
  across the token (`Session::token_held`) and flip with a Korean part
  (`rm T-tmvkt` → `그 T-스팟`).
- An address or path typed in Hangul mode (ㅈㅈㅈ.해해디.채ㅡ) turns into
  English as a whole at the space (`Detector::latin_address`): parts joined by
  `.`, `/`, `:`, or `@` (keys that type no jamo), none a Korean word, all
  plausible English, one a known word of three letters or more. A part
  whose Hangul Korean typing doesn't leave (a syllable with a stray jamo,
  lone vowels; not chat or a typo: 홏ㄱ, ㅑㅐ) counts as letters though its
  English is unknown, and two such parts are enough alone and outweigh a
  Korean word ranked past `ALT_KO_RANK` among the rest (홏ㄱ.ㅑㅐ/소냐 →
  ghcr.io/thsi; ghcr.io/안녕 stays).
  It doesn't wait for the space: the key that joins the next part
  (`Session::address_at_join`: the `/` of ghcr.io/) or a pause
  (`address_at_pause`) turns the address so far into letters and switches
  to English, and the next part is protected like the part after
  `AGENTS.` (`latin_dot`). Korean text goes on around an address, so the
  part after it is not in an English sentence (`after_english`) and takes
  a particle (www.naver.com에서).
- A number or punctuation that leads a word stands apart from it: `100마리`,
  `3時`, `#태그`, `@민수`, `-안녕` judge the letters alone. Punctuation joins
  code (`a.b`, `x_y`) only after a letter or digit, and digits after letters
  (`v2`, `mp3`) still protect the word. Punctuation that leads such a
  protected token stands apart too (`;rand32`, `(v2)`: `token_parts` skips
  it, and `finish_token` leaves on screen what was typed before the word
  began, digits too: `3D` typed in Hangul mode once became `33D`).
- A word switching to Korean mid-word flips held words meant in Korean at
  once, in the same replay (`rm tkf` → `그 살`), instead of at its end. Held
  words with bridged English go in `Action::prefix`, committed before the
  replay, since the Hangul engine would turn the English into Hangul
  (`main dp merge gkwk` → `main 에 merge 하자`). The undo of the word brings
  them back too (`Session::midword_flipped`), mid-word or at its end.
- After a clearly English word, English typed in Hangul mode switches
  mid-word once its keys spell a common English word whose Hangul reading is
  no word (`Detector::context_prefix`).
- BackSpace drops the keys of what it deleted, so a corrected typo still
  converts: a committed syllable's keys (`decompose`, when they end the
  keys) or one kana or pending letter of romaji. Otherwise the word is
  marked dirty. BackSpace into earlier text makes the next word read its
  context from the field again. BackSpace into English that held words
  wait past (the bridged words) keeps them waiting (`Held::erase`: the
  space, then the letters, back to the hold before that word), so the
  words typed again still decide them (`flatpak dp local translate`,
  BackSpace, `translate 깔아놨는데` → 에); letters left of a word typed on
  from are typed again in a copy of the session (`resume_bridged`), and
  BackSpace into the held words ends the wait. The token loses the deleted keys too, and
  a word switched mid-word is judged again after a BackSpace, since a typo
  often caused the switch.
- After Korean (the word before, the page, or the last words typed in the
  field: `Session::detector`, `Session::wrote`), a short word that is one
  typo from a common Korean word stays Korean when its letters are no
  English word or one only `en-more.txt` has (`Detector::hangul_slip`,
  `slip_over`; `rdi`). English that people write always changes (`sdk`,
  `cpu`, `gif`): a rule that kept it Korean when it was rarer than the
  Korean word next to it cost up to 230 such words a layout.
  Letters after a number, a mark, or letters on screen (`mi|ght`,
  `mid_english`) are no slips. `eval --slips` counts the typos that leave
  Hangul mode; keep its rows from rising. It is slow to tell, so it runs
  mid-word only for short keys or English words.
- Chat in initial consonants that people type more than the letters on its
  keys (`ko-chat.txt`, `Lexicon::ko_jamo_chat`, `Detector::known_chat`: ㄱㅅ
  over rt) stays whatever the page or the word before says; a page that
  shows `rt` must not turn the next ㄱㅅ. Capitals are letters (RT). On other
  layouts than QWERTY with 두벌식 the list decides only when the letters
  are in no list.
- Shift let go late after a double consonant (있어 as dlTDj) is Korean
  typing (`Detector::late_shift`), at a space, before punctuation
  (`token_parts`), and mid-word while a Korean word starts with the keys
  (`late_shift_alive`: EKF for 딸이 is no acronym yet). `eval --late-shift
  [N]` types common words that way; one key late must stay at 0.
- An acronym typed in Hangul mode turns into letters at its third capital
  or a later one, without a pause (`Session::sure_acronym`: KTX, PRIS of
  PRISM), once Hangul would not be typed with those keys, and undo takes all
  of it back. Not when its first key types a mark in Hangul mode (`<` of
  `<ESC>` on Dvorak), nor on chord keyboards. What follows letters made
  that way is read with them: more capitals, a last capital Hangul needs
  Shift for and a particle (`Detector::acronym_rest`: README는, not KTX까지),
  and a mark that key types otherwise (`Session::mark_after_acronym`:
  NOTE: on 최종).
- A pause turns capitals typed in Hangul mode into letters (AS), and the
  capitals after it are letters at once, each with its key
  (`Session::acronym_goes_on`: AS⏸DF), so an acronym never changes piece by
  piece; one that Hangul needs Shift for waits, and undo takes the whole
  acronym back. So do capitals with digits after the first
  (`Session::code_name_at_pause`: Y2K, MP3, S26U, `is_code_name`), judged by
  the whole token as at Space. Small letters (mp3), a number first (3D, on
  the way to 3시), a capital Hangul needs Shift for after a digit (the R of
  MP3까지), and capitals that type digits (26 as KU on 최종) wait for Space.
  What a pause converted leaves the token (`forget_token`), or Space would
  write it again. Where digits are jamo keys, the ones after such a name
  are digits (`digits_as_jamo`: S2⏸6U).
- Broken Hangul with one stray jamo among common syllables (암ㅎ아 for a
  typo of 않아) is a typo, not English, unless the letters are a listed
  English word (`Detector::korean_typo`). Mid-word, Hangul mode doesn't
  switch to English when one neighboring or extra key would make the keys
  start a Korean word and the letters are no English word and start no
  common one (`Detector::korean_typo_prefix`, abj for 뭐); the word's end
  decides.
- A word of neither language that is one typo away (two keys swapped, a
  neighbor, one key missing or one too many: `typo_variants`) from a common
  word of the other language, and from nothing as common in its own mode,
  converts with the typo in it (`Detector::typo_of`: thakn, dkdsud → 앙녕),
  so the typo shows where it will be fixed. The same check keeps a Korean
  typo in Hangul mode from turning English and an English typo from turning
  into kana. Only at a word's end, on every layout (neighbors are physical
  keys, kept to the keys that type letters or jamo, `Layouts::word_keys`),
  never for a Japanese word in romaji. Turning Latin into Hangul needs every
  key after leading symbols to type a jamo (`typo_to_hangul`). `eval --typos` types common words with one typo in each mode;
  keep its two own-mode rows from falling.
- After a sure conversion (what was typed is no word: `dkssud`), one press of
  the switch key only switches the mode, and letters of the next word typed
  meanwhile move to the new mode (`Session::switch_after_sure`,
  `prism_session_sure`, `prism_session_switch`); pressed twice within 300 ms
  it undoes. The first press switches at once, and the second brings back
  the session and the mode from before it (`State::switchedAt`,
  `prism_session_before_switch`). Only when letters of the next word are
  there does the addon hold the first press for that long
  (`prism_session_switch_waits`, `finishSwitch`), or until another key. A
  conversion that was a guess (both readings are words) is undone by the
  first press. A modifier-only switch key (such as right Alt) acts on
  release, as in fcitx5 (`switchesOnRelease`). If the field doesn't show the
  text to be replaced, the key just switches the mode (`PrismType::refused`).
  The next items describe the undo.
- The switch key undoes the conversion at the end of the previous word while the
  next word is typed (`Session::late`): the previous word comes back and
  the current one is typed again in the original mode. The note at the
  cursor comes back after each key meanwhile (`prism_session_undo_hint`),
  since the engine's panel redraw hides it. The key again right after an
  undo, with no key between, takes it back (`Session::undone`, `redo`): the
  key was meant for the text to come, so the conversion returns, typing
  goes on in the mode the undo left, and the revert is unlearned
  (`take_unlearned`, `Learned::unrecord`). Not for Kana, a mid-word undo,
  or a word typed again through the Hangul engine.
  The key right after words left as typed (ended by a space, no
  conversion since) converts them, the mirror of an undo
  (`Session::convert_missed`, up to `MAX_MISSED` in a row, Latin and
  Hangul only): only words that are no word as typed and a word in the
  other mode, so after `hello` the key just switches. A particle typed
  alone stays though no list has it (에 is not dp), and jamo before it
  still turn into letters (ㅇ 에 → d 에). The key again takes
  it back without unlearning anything, and the mode stays switched.
  A word converted mid-word stays undoable until it ends
  (`Session::midword_undo`, shared with the word end), not only until the
  next key, even while the Hangul engine composes its last syllable.
- Keys typed in Hangul mode right before English letters on screen that
  complete a more common English word with them are English
  (`Detector::joins_following`, c|ode; not s|me).
- The first letter typed after the user's switch key is taken as
  meant (`Session::fixed`, with `lock_after_switch`, on by default): the word
  never converts as a whole and held words are dropped, but a Korean
  particle after English still converts (Code를), and punctuation typed
  before the word doesn't use the key up ("cmd에); the next word is checked
  again. A switch by a program (fcitx5-remote, the tray: the reason Other)
  doesn't count (`Session::keyed`).
- A romaji engine types 　 (U+3000) for Space with nothing to convert. When
  the sentence being written is mostly Korean or English
  (`prism_core::half_width_space`; earlier sentences, then lines above,
  count only while what is counted is too short to tell), the addon commits
  a plain space instead (彼女 라고); in Japanese text the engine's space stays,
  but the addon tells the session (`prism_session_wide_space`), and when the
  word after it leaves Kana, the action deletes the 　 and commits a plain
  space first (`Session::narrow_space`, in `Action::prefix`: 大冒険 꼭). A
  word typed after a manual switch keeps the wide space: it may be meant.
- One real Hangul syllable that is no listed word (덤) never turns into kana
  that is no Japanese word (えじゃ), from either Hangul or Latin mode.
- The addon loads the word lists of the group's languages in a background
  thread when conversion is on (`Lexicon::warm`), so the first word after
  fcitx5 starts doesn't wait ~50 ms; the languages load on threads of
  their own. Ranks live in a compact table (`WordTable`: 24 bytes a word
  instead of a map's 50) with a fast hasher, since the lists are fixed data.
  `cargo run --release -p prism-core --example loads` prints each load's
  time and memory (about 150 ms and 46 MB for all three languages; keep
  them there), `--example bench` times keys (one-time loads and the steady cost), and
  `--example trace LANG KEYS...` prints the actions for raw keys (⏸ is a
  pause; romaji
  included, which `eval --sentence` can't type; `TRACE_STATE=1` adds state,
  `TRACE_BEFORE` and `TRACE_AFTER` set the text around the cursor).
- In a romaji engine, capitals after Japanese (sekainoKitchenkara) stay with
  the engine; only a word that is English from its start leaves romaji.
- An English word followed by a Japanese particle in romaji (`JA_PARTICLES`:
  kitchenkara, GitHubde) keeps the English and replays only the particle
  into the romaji engine at the word's end (`Detector::ja_particle_stem`),
  also right after English on screen (Kitchen|kara) and from a romaji engine
  holding both as letters (the English goes in `Action::prefix`). Stems need
  three letters and their capital at the start; Korean words never split.
- Switching away from a romaji engine commits what its preedit holds before
  the current word (`Session::preedit_before_word`: earlier Japanese not yet
  confirmed) instead of dropping it with the word.
- Punctuation follows the character before the cursor
  (`fitting_punctuation`): Japanese punctuation right after Japanese typed in
  Latin or Hangul mode (から。), plain punctuation right after Korean or
  English typed in a romaji engine (안녕.), only with Japanese in the group.
- Capitals alone typed in Hangul mode are an acronym when a capital sits
  on a key Shift doesn't change and no late Shift release explains it
  (`Detector::acronym`: QNA for 뿜, KTX), or when the letters are English.
  On 세벌식, where Shift changes nearly every key, capitals whose Hangul is
  no Korean typing count too: ASCII symbols among jamo, or a final
  consonant with no vowel before it in the word (`capitals_not_korean`:
  KTX as 5;ㅄ, OS as 9ㄶ on 390; not symbols alone, ZZZP for ---> on
  순아래, nor archaic jamo, nor 결과값 with Shift for its ㅄ). The Korean
  joined to an acronym may be typed with keys such as `;` and `/`
  (`small_jamo_key`: PC방 as PC;fa on 390). A mark that ends letters
  typed in Hangul mode that stay there is the one the key types in Latin
  mode, where the typist thought they were (`NOTE:` though Hangul mode
  types `>` on that key with Gallium and `us`, or `4` on 최종:
  `Session::latin_mark_meant` makes such a digit key end the word).
  The letters replace the jamo but typing stays in Hangul, since Korean
  mostly follows (KTX 탔음), except after an English word (open the CLI so);
  capitals never switch mid-word. A Korean word joined to an acronym splits
  off (`acronym_stem`: PC방, CPU온도, SK하이닉스), so does one before an
  acronym, a particle maybe after it (`korean_then_acronym`: 캐시OS,
  감사OS에; also after a mid-word switch to Hangul), English in small
  letters that ends in an acronym is a stem for a particle when the small
  letters alone are one (`english_then_acronym`: postmarketOS라고), and one
  capital labels a
  listed word unless the letters are or look English (A씨, B형; not Ago,
  Behr). `&` ends no word: the
  token is judged at the space, where single capitals are English (Q&A,
  R&D, AT&T). A hyphen after capitals that became letters joins the next
  part like the dot of a file name (`latin_dot`: BY-SA, CC-BY-SA), so it
  is judged instead of protected as code.
- A stem in no list takes a particle when it can only be letters
  (`broken_stem`: webp로, heic에서): its Hangul reading mixes syllables and
  stray jamo (ㅈ듀ㅔ), neither it nor the whole word is one typo away from a
  Korean word, the whole word is no English typo and no romaji, and
  the stem looks more English than the word with the particle's keys. Only
  at a word's end. Stems that read as jamo alone (srt, zfs) or as clean
  Hangul (zod, 캥) still need a list or the text before the cursor.
- A short English stem (three letters or fewer) takes a particle when it
  is common, or when the whole word's Hangul reading is no plausible Korean
  and the stem is no jamo chat (`stem_rank_ok`: dev에, git에 as 햣에; cmd에
  stays 층에). Rare consonant-only terms (src, csv) are lifted by
  `en-extra.txt`. Chat jamo before a Korean word typed in Hangul mode stay
  (`chat_then_korean`: ㄹㅇ임, ㅁㅊ놈), and two of one doubled consonant are
  chat (ㅉㅉ는), while three capitals that are a listed word are an acronym
  (QQQ는).
- Shift for a double consonant keeps a word Korean over rare English
  (뜸, not Ema) only while some Korean word starts with the Hangul
  (`ko_keys_alive`): none starts with 쌔애, so Todo is English.
- The particle's form decides between letters and the Hangul they type:
  를 can't follow 층, but follows cmd read aloud (`particle_misfit`, only
  for stems without a vowel letter, read by letter names: cmd를, dns를). In
  Hangul mode any listed word with a particle that fits it stays, however
  rare (`ko_word_with_particle`: 행을, not god을). With a neutral particle
  (에, 도) such a word stays Korean (층에); only context could tell.
- English typed right after the switch key takes a particle even when the
  keys type a Korean word (`Session::fixed_stem`: cmd에, not cmddp or 층에;
  stems of three letters or more that are English words), and the stem is
  learned as a choice.
- A word the user registered as English takes a particle even when the
  keys type a Korean word (`Session::user_stem`: cmd에 with `cmd = "en"`).
- The text before the cursor decides words that read well both ways
  (`Session::doc_text`, the last 3000 characters, read at each word's
  start): an English word of three letters or more that the text uses,
  while no word there has the Hangul its keys type, stays English, alone or
  with a particle (`known_stem`: cmd, cmd에 after `cmd 창을`; 층에 once 층
  is there too). Mid-word such a word waits instead of switching to Hangul.
  Latin letters joined to Hangul count as a word of the text (AWS에서 gives
  aws), and two letters do when they type jamo alone (tv as ㅅㅍ), so an
  acronym typed in small letters in Hangul mode follows the document.
  This is the general answer to neutral cases: follow the document, never a
  per-word rule.
- A common word typed in its own mode stays, whatever the text around it
  says (`Detector::common_own_word`, rank 5000 for Korean and Japanese):
  눈 on a page about sns, 문 after `ans`, あい after 人工知能. Only what the
  word itself shows turns it: a particle that can't follow it (sns를, not
  눈를), but not a casual ending (눈나, 손야, 은가:
  `Detector::casual_korean`). Rarer words follow the document (cmd, 층).
  `eval --own [N]` types the common words of both languages with particles
  on pages that speak for the English word and lists what turned; what is
  left should be forms nobody writes (내을).
- The word after a word is its context too: at a word's end, when the
  word before was left as typed and the tables know it (alone or before a
  particle), it is read again with the word just typed and may turn
  (`Session::fix_by_following`: 움에 유전자를 → dna에 유전자를; never a
  particle typed alone, 집 으로). Only Latin and Hangul: a romaji engine's
  text can't be put back. The tables count the three words after a word
  as features for this (`AFTER` in gen-context.py) and leave out words in
  more than one sentence in a hundred (`MAX_RATE`: 에서, 대한 only tell
  kinds of text apart).
- Keys that are an English word and a Korean or Japanese word too follow
  the text before the cursor (`prism_core::context`, `Session::context_lang`):
  dna after 단백질, sns typed in Latin mode after 블로그, 눈 after 겨울;
  ai after 人工知能, あい after 映画.
  `data/dict/context-ko.txt` and `context-ja.txt` hold, per pair, how often
  each is used and the words seen before one more than the other, as log
  odds (`scripts/gen-context.py`, from the sentence files of `data/README.md`; the pairs
  come from the `ambiguous` example). They describe English inside Korean
  or Japanese text, so they count only there (`text_in_language`), and
  turning a word typed in its own mode into English takes the most
  (`CONTEXT_TO_ENGLISH`, and words of the text that say so, unless English
  is far more common, `CONTEXT_COMMON`: frequency alone would lose 흐 to GM). A feature
  counts only when it shares three sentences with a word (`MIN_SUPPORT`),
  since every word of a sentence is seen once with its target. The
  `vectors` step adds the nearest words of each pair in fastText's vectors
  as features of at most 5, so that one of them alone never leaves a
  word's own mode, and lines for pairs the sentences never showed. One mechanism serves every language: a new
  language needs its table, not new rules. `eval --context FILE` types the
  held-out cases (`gen-context.py cases`) in each mode; keep "native typed
  in own mode" above 99% and raise the rest.
- Layouts that type digits and punctuation on other keys in Hangul mode
  (세벌식's number row types jamo and Shift+M is 1 on 390; Dvorak's comma
  is the ㅈ key) are read by what a key types in each mode, never by its
  name. In Hangul mode, digits (maybe ending in one mark: 2. as ㅆㅕ on
  390 with Dvorak) or one punctuation mark typed on jamo keys
  are those characters unless the jamo are a listed word (큐) or chat
  (`Detector::hangul_number`: 1. for ㅎ., ), for )ㅈ on Dvorak); a capital
  that types a digit is one only among numbers (`token_parts`: 1., 4.0,
  not the K of K-팝), and a digit key after a digit stays a digit
  (`Session::hangul_symbol_meant`: 26). A number with a point or comma
  inside is read whole at the space, a lone jamo among its digits too
  (`Detector::hangul_decimal`: 4.0 as ㅛ.ㅋ on 390, 4.0(기술), as long as
  one key is one character on screen. In Latin mode, such keys before a
  listed Korean word are the number (`Detector::hangul_number_word`:
  <Lifs as 26만, hh<Ljdz as ㄴㄴ26임), unless the letters are English (Our),
  and the word at the token's end waits for it (`Session::number_before_word`).
  A final consonant with no vowel before it in its syllable
  (`KoreanLayout::stray_final`: CC as ㄻㄻ on 390) is no Korean typing, so
  it is never jamo chat typed in Hangul mode; a typo before a Korean word
  (ㄴㄹ을), a word still being typed, and letters typed in Latin mode
  still count it (`jamo_chat_typed`), so Korean typos keep their mode.
- On 세벌식 digits sit on jamo keys and Shift letters type digits and
  marks, so words mix them. In Hangul mode, letters and digits whose
  Hangul is no Korean typing (a final with no vowel, or broken Hangul
  with an English word in it) are the letters, maybe with a particle
  (`Detector::hangul_letters_digits`: mp3는, rand32, S26U; not AIj8 for
  AI의, nor punctuation the Hangul shows, 비교:); digit keys whose jamo
  make no syllable before a listed Korean word are the number
  (`hangul_number_then_word`: 3시에 as ㅂ시에), and keys that type digits
  with letters in Latin mode (Shift+L is 3 on 최종) before a unit or one
  capital are a number (`unit_after_number`: 1km, 3D, not OR; it also
  reads jamo chat right after a digit, `Session::after_number`), before a
  Korean word they stay (26만 as KUifs), and mid-word they wait while the
  rest starts a Korean word. One capital whose Hangul is a final alone is
  a letter (D as ㄺ, `capital_key`). In Latin mode a word whose digits
  stayed in it (fcitx5j4a for fcitx5용) splits like a token
  (`digits_then_korean`), `;` leading Hangul is 봐's ㅂ (`;/f`) unless the
  letters after it start English (`hangul_prefix`, `;rand32`), and marks
  right before a word that switches to Hangul that type digits there are
  the number (`>시에` → 3시에 on 390, in `Action::prefix`, undone with the
  word through `Flipped`). Two or more finals alone (`stray_finals`: sns
  as ㄴㅅㄴ) are letters before a particle, not chat. A word turned
  English at a dot makes the next part letters (`latin_dot`: llama.cpp를),
  and that part typed in Hangul mode is letters too unless its Hangul is
  a common word (`letters_after_dot`: md에 as 히에, not TODO.안녕). On
  최종 `-` is Shift+N, so a word that starts with it is an option
  (`Session::dashed_option`: -rf, not No), and the `-` key, which types
  `)`, joins letters as a hyphen after a part that became letters
  (`token_parts`: K-팝, not 가)와).
- Digits and punctuation typed alone whose keys type other symbols in the
  other mode are held (`Session::hold_symbols`, `Held::symbols`: `1/` for
  `1.` typed in Hangul mode with Gallium's `.` key and `us` for Hangul,
  `---?` for `--->`, `M.` for `1.` typed in Latin mode on 세벌식 390), and
  change with the next word only when that word converts as a whole into
  a word (not 가 of Shift가, nor jamo chat) or is a number typed on jamo
  keys (`---3 1)` → `---> 1)` on 390); on 최종 the shown marks may be
  other characters (`””` for `**`): one typed in its own mode
  says nothing about the keys before it. After a word of the current mode
  on the line (`Session::word_before`, acronyms included: Lesson 1.1.1:,
  LESSON 1.1) they were meant as typed. One letter may end them when its
  key types a mark in the other mode: a capital (`---P` for `--->` typed
  in Latin mode on 390), or a small letter that ends a numbered item and
  is the only key that reads otherwise (`2v` for `2.` on Dvorak with `us`
  for Hangul; `2w` stays). Typed in Latin mode, they wait with held
  Korean words after them (`---P 이 줄의` → `---> 이 줄의`); held words
  never join them. In Hangul mode marks alone, capitals that type marks
  there among them, are the marks shown (`token_parts`: `--->` stays on
  390, though its `>` is Shift+P; not `U)` on 안마태, where the mark ends
  the word). A digit no key types in Hangul mode (세벌식 옛글's number row
  is jamo) stands for itself in what keys typed in Latin mode meant there
  (`1;` → `1.` with Gallium's `;` on the `.` key). Held text that the
  Hangul engine wouldn't type back (digits, marks, English) is committed
  in `Action::prefix` before a replay.
- A letter whose key types a mark in Hangul mode, before an English word
  in capitals or a common one, is that mark when the whole is no English
  word (`Detector::mark_then_english`: `<ESC>` typed as `WESC>` on Dvorak
  with `us` for Hangul, in Hangul mode or right after Korean; not Sunt as
  `:unt`). Jamo right after a colon that starts the token are a command
  (`Detector::colon_command`: `:wq` as `:ㅈㅂ`), unless they are a Korean
  word or one jamo repeated (`:ㅋㅋ`).
- A capital that starts the second word of a compound is English case
  (`en_compound`: fastText로, dataSet을), not a doubled consonant.
- A word typed right after the switch key whose keys are a word in the other
  mode too is a choice (`Session::take_chosen_word`, cmd over 층; not when
  the other reading ranks within 5000, so `rm` never costs 그). Choices live
  in `typed.tsv` (a fourth column, `chosen`), join `Settings::words` of
  profiles that learn typed words, and are forgotten when the user undoes a
  conversion of those keys. Korean around a learned English word decides
  nothing unless the Korean reading is common (`Session::borrowed`: 터미널에서
  cmd stays, 안녕 해 stays for `go`).
- In Kana mode a loanword with rare spellings stays Japanese with more
  romaji after it (`loanword_start`: めでぃあは, せきゅりてぃを).
- Snippet mode ends when no snippet name starts with the keys so far
  (`Session::leave_snippet`), so `!rand32` converts like `rand32`.
- Typed triggers live in `Settings::snippets`, one table per character
  that opens them (`prism_core::Snippets`; never a letter, a digit, or a
  space), names without that character; the session remembers the opener
  of the word (`Session::opener`) and looks only in its table. There is
  no prefix setting. An opener typed right after a word ends that word
  and opens a snippet like one typed alone (`prism!email`); a syllable
  the Hangul engine flushes at it is before it on screen
  (`Session::committed`).
- Snippet names of more words (`prism_core::sentence`,
  `Session::sentence_key`) open the same way: when Space ends a
  `;name` word that a longer name may continue
  (`Session::sentence_from_word`), the snippet goes on as a sentence, and
  it ends at Enter, or at Space once the words match a name in full and no longer
  name could still continue them (`snippet::may_continue`); they keep their own keys, split into words at spaces, read in
  Latin and Hangul (`snippet::Word`). Names match word by word
  (`snippet::match_name`): `{name}` one word, `{name:number}`,
  `{name:word}`, and `{name:text}` a sentence, which needs a
  literal after it to end it (`ai {prompt:text} !`, punctuation may join the
  last word; `snippet::open_sentence` names that never expand, and the
  GUI warns). Stray jamo typed for a placeholder count as letters. A value
  that doesn't fit leaves the snippet as typed with a note
  (`Session::take_notice`). With `pause_conversion` (on by default) the
  word session sees none of the keys; off, it converts as usual and the
  deletion comes from the field's text (`prism_session_wants_text`),
  never guessed. Kana mode has none: a romaji engine composes the prefix.
  At its end the field's text decides (`sentence_words`): what the line
  shows after the opener, when it still starts as it did when the prefix
  was typed (`Session::line_before`), so an editor's closed brackets,
  completions, and pastes count; the keys decide only while the report
  lags behind them or the field reports nothing. Left, Right, Home, and
  End keep the sentence going (`Session::sentence_move`,
  `prism_session_sentence_move`); after one only the field can end it,
  except Right over a bracket or quote the program closed after one typed
  in it (VS Code: `!calc sqrt(2|)`), which keeps the keys true.
- Commands of typed triggers (`Snippets::commands`) don't run in prism-core: the
  session hands a `snippet::Run` over (`take_run`), the action carries its
  id, and the addon starts it (`prism_command_start`) only after the
  deletion is applied, so output can't land before it. Values reach
  `sh -c` only as positional arguments (`command_script`, quoted for where
  they sit), and `{x}` and `{x:text}` refuse a value that starts with `-`
  (an unknown kind such as `{x:any}` stays a literal word, and the GUI
  warns: `snippet::unknown_kind`); `root` prefixes `pkexec`; `timeout` (seconds, 0
  none) limits commands whose output is typed. Commands are off while
  `config.toml` or its folder is someone else's or writable by others
  (`prism_config::commands_refused`, read at reload into
  `Settings::commands_blocked` and checked again before each run). Output
  and errors come back through the AI reply queue (`prism_ai_poll`).
  Every command of an automation runs through `prism_config::exec::run`,
  which checks `commands_refused` again and puts `secrets.env`
  (`paths::secrets_file`, refused while others can read it) in their
  environment, so tokens stay out of `config.toml`.
- A typed trigger whose automation is more than text or one command
  starts it by name (`snippet::Command::preset`, see How automations
  work): the `snippet::Run` carries the name and the typed values, and the
  addon takes them with `prism_command_preset` and starts it as its
  shortcut would. Blocked commands don't stop it; a command block checks
  for itself. The addon passes the instruction and values to
  `prism-type run` and the popup as one JSON line on stdin
  (`--input-line`), never as arguments.

### Word suggestions

- After a plain Space, the addon waits `prediction.delay_ms` and, if no key
  came, reads the text before the cursor (surrounding text) and shows
  `prism_core::predict` suggestions in the candidate window. Tab (the
  profile's `accept_key`), Alt+1…9, or a click commits `word `; any other key
  hides them. Kana mode is skipped (Space converts there).
- Pairs are learned from surrounding reports that end in a space after a
  Space key, deduplicated by the reported text, and kept in `pairs.tsv`
  (saved every 100 changes or 3 minutes, and on exit). Words are space-separated,
  so Korean pairs are eojeol. A word in no dictionary needs two uses before
  it is suggested. Nothing is learned while the session holds
  words (`prism_session_holding`): they may still flip (agent dp → agent 에).

### How automations work

- Automations are one global list (`Config::automations`,
  `prism_config::automation`; `[[automations]]` in the file), while a
  profile is a mode: the settings of the features. An `Automation` has a
  name (runs name it, so no two that run in one profile share one),
  `enabled`, `profiles` (the ones it runs in, empty for all), `triggers`
  (any one starts it), `conditions` (all must hold, whichever trigger
  started it), and `steps`, the blocks.
- The engine reads fields made from that list by `Config::distribute`,
  which `Config::parse` calls and every change of the list must:
  `Profile::automations` (those that run in the profile, with the
  automation's conditions added to every trigger's `when`), `Config::rules`,
  and `Config::key_rules`. They are never written.
- An automation whose blocks are all `profile` and `mode` is a **rule**
  (`Automation::rules`): with a `program` trigger it says what a program's
  fields use while they have focus (`Rule`), with a `key` trigger what a
  key changes from then on (`KeyRule`; without a `profile` block the key
  only selects the input method, `keep_profile`). It works without the
  assistant switch, for every profile (`profiles` is ignored, since it picks
  the profile), and its conditions are only `program` and `field`, each
  once, with `is` or `matches`. In any other automation those two blocks do
  nothing; `Automation::rule_problem` says why, for the settings.
- Older files are moved when parsed. The `automations` of each profile
  join the one list (`join_lists`: equal ones become one, and every
  profile keeps its order, since the first on a key wins), and `[[rules]]`
  (once `[[apps]]`) and `[[key_rules]]` follow as automations named for what
  they do. Before that, a file with `presets` or snippet names and no
  `automations` turns them into automations (`automation::from_older`; a
  snippet's name gets the prefix it was typed after, and a snippet that
  started a preset becomes one more trigger of it). The old keys are
  read only.
- Triggers (`On`): `combo` (keys pressed together, named by what they type
  and matched by place, so they are the same in every mode: `combo_keys`),
  `snippet` (the whole typed text, `;sig` or
  `;due {days:number}`; its `{name}` parts become variables), `hotkey`
  (the program never sees it), `key` (keys that still reach the program:
  the run starts in the background and the key goes its usual way,
  session included), `panel` (listed in the palette and the result
  window), and `program` (focus comes into a matching program from
  another one; not again within a second, and the answer goes only to
  that program's focused field). `assistant.enabled` gates all but typed
  triggers, which `snippets.enabled` gates.
- While a combo is on, its keys wait up to `assistant.combo_ms` (one value
  for every profile, under Options; the settings say so on the trigger).
  `prism_core::combo::Keys` decides what each key does: held, passed on, or
  the combo fires. The addon only applies it (`handleCombo`, `endCombo`):
  another key, a release, the timer, or a lost focus types the held keys in
  order through the usual path (`typeComboKeys`), the session included.
  Not with modifiers held, in private fields, or while the panel is open.
- A trigger's conditions (`Trigger::when`, all must hold,
  `Condition::holds`) read `program`, `field` (the field's kinds), and
  `mode` (`en`, `ko`, `ja`), in `prism-fcitx/src/triggers.rs` (`Place`).
  On one key the first automation in the list whose conditions hold wins.
  Typed triggers know only `program` and `field`: profiles that have such
  conditions get their tables per program and field
  (`Profile::typed_snippets`, cached; a `mode` condition there never
  holds), and of two triggers with the same text the first wins.
- Blocks (`Step`): `set`, `date`, `time`, `random`, `ask` (asked in the
  panel before the run; `task::run` only checks the answer is there),
  `ai` (a prompt to a model; without `{text}` the text is appended),
  `command` (`sh -c`, the text on stdin, every variable a positional
  argument, never code; without `into` it is not waited for; with
  `my_shell` it runs in the login shell, `exec::my_shell`, which must be
  one `snippet::Shell` knows how to quote for: sh, bash, zsh, ksh, or
  fish, whose arguments are `$argv`), `only_if`
  (ends the run when it doesn't hold), `palette` (opens the list of the
  automations with a `panel` trigger; the addon does it, and a run by
  name gives nothing: the default Palette automation,
  `automation::palette_automation`, is this block behind
  `PALETTE_HOTKEY`, and an older file's `assistant.palette_hotkey`
  becomes its shortcut), `note` (ends the run and shows its text at the
  cursor, typing nothing), and `reply` (ends the run and
  gives its text as `Output` says: `Insert` types it at the cursor at
  once, the others show it first). Variables are `{name}`
  (`automation::fill`; older prompts' `{{name}}` too), and a name without
  a value stays as written, so JSON in a prompt is safe. A run starts
  with `text`, `program`, `field`, `mode`, `your_language`, `date`,
  `time`, and what was typed with its trigger (`TaskRequest::values`),
  and a value is never read again as a template (`Vars::fill`).
- `prism_ai::task::run` runs the blocks in the daemon. Its `RunResult`
  says how the answer is given (`show`): `Output::None` when no reply ran,
  which must never change the user's text. A typed trigger skips all that
  when it can (`Automation::typed`): blocks that only build text become
  the text prism-core types itself, and one command whose output is typed,
  shown as a note, or dropped (`snippet::Printed`) runs as before without
  the panel; anything else runs by name.
- A note (`PrismType::showText`) stays 3 to 8 seconds by its length, or
  until the next key. fcitx5 takes its own away after a second, so the
  addon shows it again before that. Why a command failed is shown the
  same way.
- A typed trigger with `at_once` (one word, no `{…}` parts:
  `Automation::at_once`) puts its name in `Snippets::instant`, and
  `Session::expand_at_once` expands it at the key that completes it, read
  in Latin or Hangul as at Space. That key is swallowed, no space is
  added, and the mode stays. Only committed text is deleted, since the
  addon drops the Hangul engine's preedit. A longer name that starts the
  same can't be typed any more. The switch key brings the typed text
  back, and letters after that go on from it.
- A snippet that hands over a command resets the session
  (`Session::hand_over`): its output lands later, so no held word before
  it may still flip.
- The switch key block (`Step::SwitchKey`) does what the user's own switch key
  does, undo included: a combo such as f and j can be 한/영. The engine names
  it `PRISM_SWITCH_KEY` instead of the automation (`Automation::start_name`)
  and the addon presses it itself, so no run starts. Like the palette's
  block it stands alone (`Automation::stands_alone`).
- The palette's automation stands alone: its shortcut, key, or typed
  trigger opens the list, it is never listed itself, and program triggers
  skip it (`Automation::opens_palette`).
- Not built yet: `profile` and `mode` blocks among other blocks or behind
  other triggers (a shortcut, typed text), and typed triggers that start
  with a letter or a digit.

### How AI works

- By default (`assistant.popup = "panel"`), shortcuts show the palette,
  progress, and result in the input method's candidate window, so they appear
  at the cursor on any compositor. The addon runs `prism-type run NAME
  --events` (JSON lines) and draws the lines that `prism-fcitx` lays out.
- While the panel is open, Enter never goes on to the application: the
  text the preset works on may be selected there, and Enter would replace
  it. It applies a result, asks for it as soon as it is done while the
  preset runs (`InlineRun::takeWhenDone`; the panel's hint says which), and
  closes the panel after an error. The debug log says what the panel did (`ai: ...`).
- An automation with an `ask` block (`Automation::ask`; the default
  Instruction one) asks first, in the panel, with the block's hint
  (`InlineRun::Stage::Instruction`). Keys go on to the input method, so
  Hangul and mozc (kanji included) work as usual; the addon takes what it
  commits (an accepted `CommitStringEvent` never reaches the client) and
  shows it on the panel's first line, redrawn at each `InputContextUpdateUI`.
  The field's preedit is turned off meanwhile (`setEnablePreedit(false)`),
  since a preedit replaces the selection in many programs. A key the input
  method leaves alone comes back in a `PostInputMethod` watcher
  (`instructionKey`): a character is committed through `commitString`, so it
  stays in order with the input method's commits when a frontend holds them
  until the key is handled, and Enter, BackSpace, ↑↓, Tab, and Esc are
  handled on the dispatcher, after those commits. Cancelling resets the
  input method and drops what it still commits (`dropCommits_`, until the
  next key or focus). On an empty line (`PendingAi::emptyLine`) the
  instruction alone asks for new text, which lands at the cursor, never
  the primary selection from elsewhere. Auto-conversion runs on the
  instruction as on a field, with the instruction as the text before the
  cursor (`beforeCursor`). Instructions that ran are kept for ↑, the last
  20, in `instructions.txt` in the runtime folder (gone at logout,
  `prism_config::instructions`, written by the saver), while the profile's
  `assistant.learn_instructions` is on (`prism_engine_instruction_used`,
  `prism_engine_instruction`); the Learned data page lists and removes them.
  The instruction reaches `prism-type run` and the popup as the first line
  of stdin (`--input-line`, a JSON object with the values), never as an argument,
  which other users could read.
- With `popup = "window"`, or Tab in the panel, the addon opens
  `prism-type-gui popup --preset NAME [--result TEXT]` with the text on stdin;
  it prints `{"action":"apply","text":...}` or `{"action":"cancel"}`. Its
  app id is `prism-type-popup`. An automation that types its answer at the
  cursor uses the panel anyway (`prism_engine_popup_in_panel`).
- Hotkey strings are normalized like fcitx5 key events (`Control+g` →
  `Control+G`) before matching.
- Everything Prism Type does lives in a **profile** (`[[profiles]]`, each with
  `conversion`, `assistant`, `snippets`, `prediction`, and `input`). Only the
  master switch, UI language, default `profile`, `idle_exit_minutes`,
  `models`, `providers` (the llama.cpp server), and `[[automations]]` are
  global. Rules (automations, see above; regular expressions over
  the program name and the field kind, `FIELD_KINDS`, from fcitx5's capability
  flags) pick a profile or `off`, and a starting input method
  (`prism_engine_start_lang`, applied at focus-in when focus comes from another
  program or rule). Each comes from the first matching rule that sets it.
  With the global `recent_fields` switch (off by default) the
  addon keeps the last 8 programs and field kinds typed in
  (`prism_config::recent`, `recent.tsv` in the runtime folder, so gone at
  logout; names only), for the settings to offer when a rule is written;
  Learned data clears it.
  `prism_engine_select(program, caps)`
  selects the profile for the calls that follow; hotkeys belong to profiles.
  Profiles other than the default one inherit from it: `Profile::overrides`
  lists the keys a profile sets itself, the file holds only those
  (`Config::to_toml`, never `toml::to_string` on a `Config`), and
  `Config::parse` fills in the rest. A file with neither `automations` at
  the top nor `rules` is an older one, written in full. The GUI calls `Config::track_overrides` after each frame.
  Requests name their profile (`TaskRequest::profile`, `--profile`). Put new
  behavior settings in the profile, not at the top level.
- An `ai` block's `model` (and `assistant.default_route`) names a model; empty
  means the default, and an empty default means the first model.
  Without any model the error says to add one or to use a command block;
  nothing falls back to a CLI tool. `Config::resolve_model` also takes
  `local:file` for the CLI's `-r`. Renaming or removing a model in settings
  updates the blocks that use it.
- Older models (`prism_config::older_models`, read only) are moved when
  parsed: `[providers.*]` sections and `provider[:model]` routes become
  models (`move_providers_to_models`; `providers.local` stays for the
  llama.cpp server settings), cloud API models are dropped, so that blocks
  using them fall back to the default model, and a CLI tool that was a model
  becomes blocks (`tools_to_commands`): each `ai` block that used it, by
  name or by default, is a `set` with the prompt and a `command` with the
  tool's command line, its arguments quoted for the shell, stdin empty when
  the prompt is an argument. An `only_if` on `text` comes first when the
  prompt works on nothing else, which `Automation::needs_text` also reads.
- Local replies use structured output (`ChatRequest::structured`): a JSON
  schema llama.cpp turns into a grammar. `task::partial_result` streams the
  decoded `result`.
- A prompt is filled with the run's variables (`{text}`, `{instruction}`,
  `{your_language}`, `{original}` for "Explain changes"; `{language}` and
  `{target_language}` only for older prompts, not shown in the GUI). Don't
  add task-specific code; add variables or blocks.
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
romaji engine registered as `mozc`. `prismtype-inline` and `prismtype-automations` (triggers, conditions, and blocks in the new syntax; the other tests keep configs with presets and snippets, so they test the move too) also run a mock
CLI tool (`fcitx5/test/mock_tool.py`, needs python3) and a private daemon
socket. Never restart or reconfigure the user's running fcitx5 to test.
Its runtime folders live in the build folder, so keep that path short: Unix
socket paths are limited to 107 bytes.

`crates/prism-core/tests/field.rs` simulates a text field with an input method
and checks that every action deletes exactly the text it expects. It also
types random mixes of words, punctuation, pauses, BackSpace, and the switch
key. After changing the session, run a wider search than `cargo test` does,
such as `FIELD_RUNS=40000 FIELD_SEED=7` (about 10 s per seed; seeds can run in
parallel).

GUI screenshots for review: `cargo build --release -p prism-gui --features screenshot`,
then `NOKMAGI_SHOT=out.png target/release/prism-type-gui` (add
`PRISM_GUI_TAB=automation` to pick a page (the Automations page), `PRISM_GUI_PROFILE=Name` a profile, `NOKMAGI_SIZE=420x900` to check a narrow
layout, `NOKMAGI_SCROLL=1200` to scroll down, `NOKMAGI_FONT=Family` another font, `NOKMAGI_THEME=dark` the dark appearance,
`NOKMAGI_DO="click 300,200; click Add; drag 80,300 80,420; scroll 200; keys ctrl-alt-k; type hello"` clicks (at a point of the window, or on a text), drags (`hold` stops before the release), scrolls, and keys sent before the picture, `NOKMAGI_TIME=1` to hear how long a frame takes, and a scratch `XDG_CONFIG_HOME`;
with `popup --preset NAME --result TEXT` and the text on stdin it draws the result window).
The image is drawn without a display, at twice the size, by running the real program in `iced_test`'s emulator, so a click does what it does in the window: point `XDG_RUNTIME_DIR` and `XDG_CACHE_HOME` at scratch folders too before clicking a button that removes files. Fonts in
`~/.local/share/fonts` are found through `XDG_DATA_HOME`, so leave that alone or link the folder into a scratch one.

The eval also types mixed sentences straight through one session without
watching the mode (`SENTENCES`; `--sentence "..." [hangul]` with
`EVAL_TRACE=1` traces one), which is where context shows; keep them all
passing and add a sentence for every context bug.

When you change conversion logic, run the eval example and the integration test
and make sure no previously correct case regresses. Words typed in their own
mode must never convert (the eval prints this count; keep it at 0).
`eval --dict 100000` types every dictionary word in each mode, Korean words
the lexicon has never seen, and generated words (a listed word with a
particle that fits it, Korean and Japanese) in their own mode, which must not
change; `eval --history FILE` replays a typing history (`pairs.tsv`) in each
mode as a benchmark on real text (its short Latin entries include words that
failed to convert when they were typed, so read its misses before trusting
them); mid-word rules must not raise the "changed"
counts (a few rare entries predate this check) and keep the unseen count low.
Judge changes by its en+ko+ja rows, with all three languages on; the English
list holds romaji words and Japanese names (kimi, sasaki), so its en+ko+ja
"changed" count is not zero. Rare words matter: a sample of common words alone hides
regressions such as 소다 typed as `the`.
`eval --slips [N]` types the most common words of each language with every
one-key typo in their own mode, alone and after a word of that language,
ended by a space or with a pause inside, and counts those that leave it.
`eval --pauses [N]` types common words in their own mode, and names in
capitals in Hangul mode, with a pause after each key in turn and after every
key, and lists what a pause changed; it takes a second or two.
`eval --paused FILE [N]` does the same for the lines of a text file, starting
in Hangul and in Latin mode. `EVAL_USER=DIR` also loads learned words and
reverts from a folder, usually `~/.local/share/prism-type`.
`eval --readme` (also run at the end of the plain `eval`) types the three
READMEs as someone would write them, without watching the mode: their
text without code blocks, inline code (keys shown typed in the wrong mode),
or link targets, each paragraph from Latin and from Hangul mode, and the
Japanese one through `insert_japanese`. It is real mixed text; read its
wrong words after a change, and keep them from growing.
`eval --tutor [DIR]` (also at the end of the plain `eval` when Vim is
installed) types vimtutor in English, Korean, and Japanese the same way:
prose full of key names, commands (`:wq`, `dd`), and words misspelled on
purpose, the hardest text for single letters and short commands. Its files
are read from the installed Vim (`/usr/share/vim/vim*/tutor`, or `DIR`),
never copied into the repository: the Vim license is not one data may come
from. Read its wrong words like the README's; text typed in its own mode
comes first.
`eval --mixed FILE [N]` is the benchmark on public text: sentences with
everything in them (mixed scripts, digits, punctuation), the held-out tenth
of the sentence files by kind (`scripts/gen-bench.py`: en, ko, ko-mixed,
ja, ja-mixed, and reviews and comments as ko-chat; see `data/README.md`), typed from every mode, with the words right
by language (English, Korean, tokens of both) and the wrong ones listed.
Run every kind before and after a conversion change and compare; a
change that fixes one kind and costs another is not done.
`eval --text FILE [N]` types real sentences (a sentence file: its
all-English and all-Hangul lines) straight through in every mode and lists
the wrong words (`EVAL_TRACE=1` prints the sentences). Use English news and
the held-out Korean sentences of `gen-ko-web.py heldout`; text typed in its
own mode is the number to protect (English 99.98%, Korean 99.99%).
In an English sentence (Latin mode after an English word,
`Session::after_english`) only a sure stem (`sure_stem`: an acronym or a
listed word of four letters or more) takes a Korean or Japanese particle,
letters that start a rare English word (`rare_english_ahead`, en-more) wait
for the word's end, and a capitalized English word never splits (Mark, not
Ma가).

CI (`.github/workflows/build.yml`) runs only on main, which holds the
releases, and by hand: format, clippy with warnings
as errors, `make test`, the eval, the packages of each distribution
(installed in a clean container), and FreeBSD and OpenBSD in a VM. A
published release builds nothing: it attaches the packages of the passing
build of its commit on main, so publish it only after that build passed
(otherwise its run fails; publish it again). Nothing else builds on dev,
so run these locally before merging.

## Conventions

- Run `make tidy` (scripts/tidy-extra.py) before every commit: it sorts the
  hand-kept `-extra.txt` lists (가나다 / ABC order), drops duplicates, and
  drops words the main list already ranks within 5000 (a rarer one may
  stay: the extra list lifts it to rank 5000, like `src` or `csv`).
- Run `make licenses` (scripts/gen-licenses.py) after `Cargo.lock` changes.
  It collects the licenses of the icons, the font, and every library built
  into the programs in `packaging/THIRD-PARTY-LICENSES`, which each package
  and `install.sh` install; CI fails while it isn't current.
- Work on the `dev` branch; merge it into `main` at each major version.
- Commit messages follow Conventional Commits: `type(optional scope):
  summary`, with the types `feat`, `fix`, `docs`, `refactor`, `test`, `perf`,
  `build`, `ci`, `chore` (for example `fix: keep AI typed with Shift out of
  mozc`), and `!` or a `BREAKING CHANGE:` footer for breaking changes. Never
  add `Co-Authored-By` or other attribution trailers.
- The version lives in `Cargo.toml` (workspace), `fcitx5/CMakeLists.txt`, and
  `packaging/` (PKGBUILD, Fedora spec, Debian changelog, Nix). When a change
  adds features or fixes worth a release, suggest bumping it.

- Comments: natural American English, short and clear. Write a comment only
  when the code can't say it; no comments that restate the code.
- User-facing text: English, plain and brief. Korean only where it names Korean
  concepts (두벌식).
- Call the key that changes the input mode the **switch key**, and what it
  does a switch, in code, comments, and docs for agents: it is 한/영 on a
  Korean keyboard, 変換 or 半角/全角 on a Japanese one, and other languages
  will have their own. Only text shown to users may name a keyboard's key.
- Errors: return `Result<_, String>` with a message a user can act on.
- FFI: every exported function guards against panics (`catch_unwind`).
- Don't edit `layout_tables.rs` by hand; change `scripts/gen-layouts.py`.
  The word lists come from `scripts/gen-wordfreq.py` and
  `scripts/gen-ja-dict.py` (see `data/README.md`).
- Every feature (`assistant`, `conversion`, `snippets`, `prediction`) defaults
  to off; tests turn on what they need.
- Keep `TODO.md` current: check items off when done, add new ones as found.
- There are no default models: local models are GGUF files downloaded by link (`download::Link`, https only)
  into the models folder; `catalog` lists them and resolves the configured
  model (a path, a file name, or an old catalog id).
- User docs exist in English (`README.md`), Korean (`README.ko.md`), and
  Japanese (`README.ja.md`); update all three. Write each paragraph on one line, without hard wraps, so it is easy
  to edit.
- GUI text goes through `nokmagi::i18n::t` / `tf` with a key, `t("common.add")`. The
  texts are in `crates/prism-gui/i18n/`, one TOML file per language with the
  same sections and keys; add new text to `en.toml` and `ko.toml`. A line a
  language lacks shows in English. Tests fail on a key that `en.toml` lacks
  or code never uses, and on a translation with an unknown key or other
  `{}`. A section never has the name of a config table with settings of the
  same names (`conversion_page`, not `conversion`), since controls are
  named by their setting. A new language is one more file and its line in
  `LANGUAGES`. What a component says itself (Remove, Copy, More) is in the
  library.
- Settings: a profile's page turns features on and off; each feature that is
  on gets a page under it (Auto-conversion, Word suggestions), and pages
  of features that are off are hidden. The Automation switch sets
  `assistant.enabled` and `snippets.enabled` together and has no page
  under it: what automations share is set once for every profile, how
  models are asked (the default model, the common prompt, terms,
  generation) on the Models page and how results are shown and the pause
  of conversion in typed triggers under Options on the Automations page.
  The file still keeps these in each profile's `assistant` and
  `snippets`, so the GUI writes them to every profile (`shared` in
  `settings/automation.rs`) and shows the default profile's. A profile also has an
  Input method page (what follows the input method itself: the mode shown at
  the cursor) and a Learning page. What every profile
  shares has pages of its own (`SHARED`): Automations, Models, Learned data.
- The Automations page (`settings/automation.rs`) is a tree of screens
  (`automation::View`, `ui::subpage` with `ui::crumbs`, the path to the
  screen set where a page's title is and in its type; Esc and a level of
  the path go back): the list of all automations (with a search field past
  12), then one automation with three lists on the left (`Settings::flow`):
  When (the triggers), Conditions, and Do (the blocks), and the properties
  of the chosen entry on the right (`ui::split`, `ui::panel`), which stay in
  view while the page scrolls; when the page is too narrow for both, the
  properties are a screen of their own. Every list of things that are
  opened, picked, added, or put in order looks the same, here and on the
  Models page: `ui::tiles` of `ui::entry`, each with the icon of its kind
  (`trigger_icon`, `block_icon`, `tested_icon`; give a new kind its own) and
  its grip at the end, and `ui::add_button` for what adds one. Conditions holds one entry for the profiles it
  runs in (`List::Scope`, not shown for a rule) and one for each condition
  that counts for every trigger (`List::Conditions`); a trigger's own
  conditions are among its properties, and both are edited by the same
  code (`Tests` says whose they are). "Add trigger" and "Add block" open a
  screen (`View::Pick`) that lists every kind with what it is for, blocks
  by group (`BLOCK_GROUPS`): give a new kind its line there. Add (an empty
  automation and the recipes) and Secrets are screens too. Programs, field
  kinds, and input modes are picked with a click (`program_picks`,
  `FIELD_KINDS`), never known by heart: the programs come from
  `recent_fields`, which can be turned on right there. What an
  automation still lacks is said on its entry and in the list
  (`automation_problem`: `flow_problem`, `trigger_problem`,
  `hotkey_problem`, `model_problem`, and `Automation::rule_problem`). A
  date, time, or random text block picks its
  format or options with controls (`Settings::format_controls`,
  `random_controls`): nobody should have to write `16 lower digits`. A
  text takes them as variables of those blocks; `{date:…}`, `{time:…}`,
  and `{random:…}` written in a text still work, but the settings offer
  nothing for them. Triggers,
  conditions, blocks, automations, and models are reordered by dragging
  their grip (`Settings::draggable`, `Settings::landing`; the release comes from a
  subscription in a window and from the root `mouse_area` in the
  emulator). What is done to an automation or a model as a whole
  (Duplicate, Remove) is in a `ui::more` menu, never in a row of
  buttons. Don't build features around a name
  such as "AI" or "snippet"; add a trigger or a block.
- Settings save as they change (`Settings::autosave`, after every message):
  at once, or `SAVE_AFTER` after the last key while typing. Each save keeps
  the settings before it (`UNDO_STEPS`), for Ctrl+Z and Ctrl+Y
  (`Settings::step_back`) and the Undo of the notice that floats over the
  page's end (`Settings::notice`, `ui::floating`; `Settings::tell` puts a
  text there for a while). Every screen of the Automations page but the
  list is a draft (`Settings::drafting`), so that a command typed halfway
  never runs: Save, Ctrl+S, or going back to the list saves it, and Revert
  drops all of it. Closing the window saves what is left. Settings that
  can't be saved (`Settings::synced`: two of one name) say why there.
  Removing learned data writes its file at once and keeps the old one for
  Undo (`Settings::keep_file`).
- Every feature page runs in one order: the main card, then the feature's
  sections. There is no "Advanced" section, folded or not: a setting few people change
  sits with the settings it belongs to (the keyboard layouts after the
  language pairs, the llama.cpp server after the model files). A setting
  that only counts while a switch is on sits right under that switch as
  `ui::Row::when_on`: dimmed and locked while the switch is off, never
  hidden (the pause length under "Convert when you pause").
- Learning is handled the same way everywhere. Each kind has a switch in
  the profile (`conversion.learn_typed_words`, `conversion.learn_reverts`,
  `prediction.learn`, `assistant.learn_instructions`), shown on the profile's Learning page
  (`Settings::learning_page`, one card per feature that is on), never on a
  feature page. Its entries are seen and removed only on the Learned data
  page (`Settings::data_page`): one card per file with what it is, which
  profiles learn it, the file's path, a `ui::long_list` (with a search field
  past 12 entries), and Forget all, which asks once more. The card of the
  programs typed in last has their switch (`recent_fields`, global).
  Words added by hand (`words`, `never_convert`: global, not a profile's)
  are there too (`Settings::words_card`), and it is the only place a word is
  added by hand: the typed words card only lists what was learned. A new kind of
  learned data gets a switch on the Learning page and a card there; no page
  links to Learned data with a button, since the menu has it.
- Learned data can be forgotten when unused (`Config::forget`, global like
  the files; two numbers of days per kind on its card, for entries still
  being learned and for learned ones, 0 by default: never). Each file keeps
  the day an entry was last used in a last column (`session::Days`; a file
  from before starts counting when first read). prism-core has no clock:
  the addon sets the day (`set_today`) and calls `forget_unused` when the
  files are read and when the day changes. Using an entry counts, not only
  learning it: the session reports a learned revert that kept a word and a
  learned word typed again (`Session::take_used`, `Used`), and the addon
  marks them (`mark_used`, one save a day per entry). Words added by hand
  are never forgotten. A new kind of learned data keeps days the same way.
- The GUI is iced: `view` only reads the state and draws, and every
  change is a message (`settings/bind.rs`: `Msg::Do` carries a closure
  over `Settings`), so nothing is read from a file while drawing
  (`Settings::after` does that after a message). `after` also calls
  `Config::distribute` every time, so the lists made from the automations
  (each profile's, the rules, the key rules) follow any change. Nokmagi
  (`use nokmagi as ui`) is the design system and the only
  place a color, a size, or a component's look is set: change it there, for
  every program, never on a page. It has `Frame` (the window with its
  sidebar), `page`, `section` (a plate with a title), `row` (a setting:
  text on the left, its control on the right, stacked when they don't
  fit), `tiles` and `entry`, `list` and `list_row`, `path`, `callout`,
  `split`, `panel`, `field`. A list of many small things (words, files) is never drawn as setting rows: `list`, and
  `long_list` for thousands (it builds only the rows in view), put it in a
  box of its own with a caption line and smaller rows; text buttons in them
  are `ui::small`. Room between things is one of the
  `ui::GAP*` steps, picked by what the things are to each other, and
  padding is `PAD_X` or `PAD_Y`: no numbers in `.spacing`, `.padding`, or
  `.size` here. A component that knows what a profile or an automation is
  stays here, and one that doesn't belongs there.
- The software renderer draws the whole scene once for every part that
  changed since the last frame, with a clip mask over the rest
  (`iced_tiny_skia::Renderer::draw`), so a new page took 130 to 480 ms on
  a 4K screen. `Settings::style` (`ui::window_style`) gives the window a background a shade
  apart after each click, key, and scroll (`Settings::screens`,
  `Msg::Scrolled`), which makes the damage the whole window: one pass,
  about 10 ms. Keep it when touching the window's style, and never read a
  file in `view`.
- Buttons and pickers are `ui::button`, `primary_button`, `danger_button`,
  `add_button` (adds one more to a list),
  `icon_button` (one symbol, named by its tooltip), `remove_button`,
  `toggle`, `chip` (a value that a click removes), `segmented` (a few
  choices, all in view), `select` (a dropdown), `tab`, and `more` (a square
  button with a menu, a widget of its own, since a dropdown's menu is only
  as wide as the dropdown). They share one
  height (`ui::CONTROL`).
- Controls that show and write a setting go through `settings/bind.rs`:
  `Settings::switch`, `select`, `segmented`, `input`, `area`, `code`,
  `number`, and `shortcut` take a key and a closure over the config, and
  every change goes through `Settings::update`, which tracks what a profile
  sets itself. A one-line field keeps only the text being typed
  (`Typing`, by key), and a field of several lines its editor (`Areas`,
  by key, made while drawing and dropped at the next change elsewhere),
  so keys must be unique and stay with what they edit.
- The GUI must work from about 360 px wide: rows stack, and split views
  stack by the page's width. `ui::Frame` has the sidebar, which opens and
  closes with one button (`Settings::sidebar`): beside the page in a wide
  window, and over it under `ui::NARROW`,
  where it starts closed and a page picked, a click beside it, or Esc
  closes it. Every page has one width (`ui::PAGE_WIDTH`).
- The General page shows the input methods of the fcitx5 group in use
  (`Group`, read every second on a thread): the group fcitx5 names
  (`fcitx5-remote -q`), looked up in its profile, since the profile's
  `[GroupOrder]` is only as new as fcitx5's last save.
