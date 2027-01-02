# Feature list

Every feature of Prism Type, plus the platform goals. Checked items work
today; unchecked items are planned or open.

## Auto-conversion

### Conversion
- [x] Convert English typed in Korean mode, and Korean typed in English mode
- [x] Japanese: convert between English, Korean, and romaji input (mozc)
- [x] Load a language's word lists only when its input method is in use
- [x] Exact deletions on Wayland, where fcitx5 counts bytes from stale surrounding text
- [x] Work with any subset of input methods; stay off with only one
- [x] Switch the fcitx5 input method along with the text
- [x] Convert mid-word once the other language is clearly right
- [x] Switch to English mid-word once no Korean word starts with the keys (key-sequence index per layout)
- [x] Split an English stem from a Korean particle or ending (`GitHub에`)
- [x] Switch a particle as soon as it is complete, also after a mid-word switch (`keyboardrk` → `keyboard가`)
- [x] Leave short words with a rare one-syllable reading to context (`wm` stays, not 즈)
- [x] Zen (Firefox): a character to delete sometimes stays. GTK applies forwarded BackSpaces after commits, so the commit now waits until the client applied them
- [x] Don't switch to romaji while an English word is followed by the start of a particle (`dataf` on the way to `data를`)
- [x] VSCodium: its cursor echoes after every key read as cursor moves, so English words never converted to Korean
- [ ] VSCodium: confirm deleting ASCII through surrounding text works with EditContext
- [x] Handle Korean attached directly to an English word
- [x] Particles after English words missing from the list: compounds (`readme의`) and wordfreq words (`github에`)
- [x] Leave code alone: `v2`, `build.sh`, URLs, ALL-CAPS acronyms
- [x] Convert on Enter (configurable)
- [x] Convert when typing pauses, like Space (optional)
- [x] Keep an ambiguous word held across an English noun: `so github 에서` → `내 github 에서`, also with a manual 한/영 between words
- [x] A mid-word switch to English waits for the word's end before deciding held words (`내 github에서` typed in Hangul mode)
- [x] Sentence-level eval: mixed sentences typed straight through one session, and after existing text (100/100)
- [x] Seed the context from the text before the cursor (after a click, in an existing sentence)
- [x] Acronyms are neutral; the word after one follows the paragraph's language (CLI 모드)
- [ ] A held word at the end of a line, decided by the next line (needs deleting across the line break)
- [x] A known word with a particle is Korean (밈이 for a hand-kept 밈), also mid-word
- [x] Typing into a word already on screen (어 into 단만) takes the letters' language
- [x] An English word before a particle is not romaji (main에, main에도 not マイン), with Japanese on in the sentence eval
- [x] Hand-kept phrases with letters or jamo (T야, L을가져가, ㄹㅇㅋㅋ), matched whole
- [x] Phrases with digits or punctuation (몰?루, 10UBD, G-스팟): the whole token since the last space
- [x] Words that leave romaji mid-word go back (nodejs), hyphenated English from Hangul mode (en-extra), endings after English (GOAT네)
- [x] Held words wait across borrowed English nouns and commas, decided by common English or Korean (`내 github, gitlab 에서`), also for Korean typed in Hangul mode
- [x] Hyphenated terms judged part by part (`K-팝`, `T-스팟`, `P-스팟` typed in Hangul mode)
- [x] Jamo chat decided by English frequency, no list (ㅇㅇ, ㄱㅅ, ㅋㅋㅋ, ㅇㅋㅇㅋ stay; test, css convert); capitals on keys Shift doesn't change are English (AF, S26U)
- [x] Stretched words (아녀ㅕㅕㅕ, 리로이ㅣㅣㅣ) and tokens with digits judged part by part (ㄴㄴ26임., ㄴㄴS26U)
- [ ] `ssS26U dla` typed from Latin mode: nothing in it is clearly Korean
- [x] Addresses and paths typed in Hangul mode turn into English at the space (`www.google.com`, `user@gmail.com`)
- [x] Numbers and punctuation before a word stand apart (`100마리`, `#태그`, `@민수`)
- [x] Held words flip as soon as the next word switches to Korean mid-word
- [x] Also past bridged English (`main dp merge 하자`), and the undo of such a word brings the held words back
- [x] Presets with `{{instruction}}` (the Instruction preset) ask for an instruction typed through the input method; ↑ recalls earlier ones (the runtime folder, gone at logout; `learn_instructions` on the Learning page, removable on Learned data); an instruction alone writes new text on an empty line
- [x] Actions: presets and snippets on one GUI page (how it starts, what it takes, what it runs, what happens); presets may run commands ("Only run it" included), snippets may start presets, recipes (webhook, Home Assistant, argos-translate, sdcv, qalc, notes), and `secrets.env` for tokens
- [x] Automations instead of presets and snippets: one `automations` list per profile, each with triggers (typed text with its own opener, a shortcut, a key that still reaches the program, the input panel, a program) that may have conditions (`program`, `field`, `mode`), and blocks that pass variables on (set, date, time, random, ask, a model, a command, only if, give the answer); older files are converted when read
- [x] Automations: the palette is an automation (the block "List the automations" behind a shortcut) instead of a setting, typed triggers of one word can run as soon as they are typed, and the Automation page is a tree of screens (list, one automation with entries left and properties right, one screen each when narrow) with drag and drop
- [ ] Typed triggers: an opener whose key types a jamo on the Korean layout (`!`, `;`, `'`, `/` on 세벌식 390, similar on 최종, 순아래, 옛글, 안마태) never opens a trigger in Latin mode; warn on the Automations page, or open it while keeping Korean typed with those keys (`;/f` = 봐)
- [ ] Typed triggers at once: a Korean name fires as soon as its syllables match (`!가` on the way to `!각`), and a Space typed out of habit after one ends the chance to undo
- [ ] Automations page: try drag and drop in a real window (a release outside the page), and the long list of blocks beside the properties when it scrolls
- [x] Auto-conversion with fcitx5-semoe (the Semoe chord keyboard), chord and sequential style, read from its installed layout file and settings
- [x] A typo after Korean stays Korean instead of turning into rare English (`eval --slips`: 10.9% of typos left Hangul mode, now 3.5%)
- [x] ㄱㅅ and other consonant chat stays whatever the page says, and capitals (RT, ASDF) become letters as one, not piece by piece
- [x] Combo trigger: keys pressed together start an automation; the delay (`combo_ms`) is under Options on the Automations page
- [x] Block "Press the switch key" (`switch_key`): a combo such as f and j works as 한/영, undo included
- [x] A conversion in a long text waited the full 400 ms for a report that never showed it, and the keys typed meanwhile with it; 한/영 after a sure conversion switches at once
- [x] A pause turns names in capitals with digits (Y2K, MP3, S26U) into letters as Space does, on Semoe's chords too (KTX); what a pause converted was written twice when a digit or a hyphen followed (`MP`, a pause, `3 ` → MPMP3)
- [ ] 세벌식: a number typed in Hangul mode right before a space turns into capitals when it is all Shift keys (26 → KU on 최종, 10 → MN on 390); a pause leaves it alone
- [ ] Pauses in the middle of a word (`eval --pauses`): Japanese in Kana mode that spells an English word so far (`hit`, then o → hito) or Hangul (`so`, then u), and Korean on 세벌식 (`he`, then s → 년)
- [x] A particle or a very common word (`fmf` → 를) undone three times never converted again and was learned as an English word; such undos teach nothing now. Held words wait past a number (`eh 400 dmfh`)
- [x] Late cursor reports from a busy program reset the current word, so one syllable turned into English (이 변 → 이 us) or the word never converted. A plain cursor move was also mistaken for a completed deletion (`we ` → ㅈwe)
- [x] A pause converted the beginning of common words (`wor` → 재가, `made` for まで), and 도 after an English word became `eh`
- [x] 앱, 탭, 맵, and other words common on the web turned into letters before an English word when typed in Hangul mode (`앱 merge` → doq merge)
- [ ] 변, 폭, 톤, and 뷰 still have that problem: in subtitles they are as rare as 버 and 크, which usually stand for letters (qj, zm)
- [x] Independent review of the engine (composition, detector, session, addon). Fixed: a second conversion in a busy program left a letter behind (`watchtower d녕`), a new key overtook queued ones, conversion saw only 200 characters before the cursor instead of 3000, out-of-order jamo turned into English (`kgsrnr` for 한국), and wrong deletions around digits, punctuation, snippet openers, and undo
- [ ] Two rare inputs still delete the wrong text (found by `tests/field.rs`, about 1 in 500,000 random texts): kana followed by `'` and `/` right after a pause (`u ihon⏸'/ `), and a number with a comma between capitals and punctuation on 세벌식 390 (`I,0$ `)
- [ ] A word is still treated as code after its digit is deleted with BackSpace
- [ ] Measure conversions in real programs (Zen, VSCodium, Chromium, kitty): the debug log says how long each one waited for the client
- [ ] Combos: try them in real programs (Wayland, GTK, Chromium): so far only fcitx5's test frontend
- [x] Recipe: `!remind 30m` shows a notification later, and a note at the cursor that says so or that the time is wrong (the "Show a note" block)
- [ ] Reminders with a message, and ones that outlive a logout
- [ ] Semoe: try it in real programs (Wayland, GTK, Chromium): so far only fcitx5's test frontend; after a replay Semoe's chord window starts later than the model's (a mismatch leaves the word alone)
- [ ] Semoe: an abbreviation that ends in a space, typed in English mode, is not converted; Space pressed inside a chord in English mode splits the word
- [ ] Semoe: `;` can't open a typed trigger there (a jamo key); BackSpace into a chord typed out of order leaves the word unconverted
- [x] Semoe, chord style: keys pressed one by one are letters, marks and capitals too (`1.` typed as `1/` on Gallium, `NOTE:`, `Hold`, `가PC`). Vimtutor started in Hangul mode on Gallium: 348 → 63 of 5,316 words wrong, on QWERTY 54 → 44
- [ ] Semoe: what chords can't tell stays: single letters and short commands (`c`, `d$`, `2w`), marks before Korean (`2.` as `2/` on Gallium), two of one sign alone (`△△` turns into letters), and all of it in the sequential style; a word of one or two syllables with an acronym typed in English mode (`rkAI` for 거AI) stays too
- [ ] Semoe: Old Hangul mode (conversion is off for Korean while it is on); Caps Lock, and Semoe read through a layout other than `us`, are untested
- [ ] Semoe: report upstream that held keys survive reset and deactivate (the addon works around it)
- [ ] Marks typed on a Latin layout's letter keys after Korean (`고치기:` on Gallium) turn the word into letters, with 두벌식 too
- [x] Automations: one global list instead of one per profile, with conditions for every trigger and the profiles each runs in; blocks that change the profile or the input method, so rules and key rules are automations too and the Rules page is gone (older files are converted when read)
- [x] Automations page: triggers, conditions, and blocks in three lists, a screen that says what each trigger and block is for, programs and field kinds picked instead of typed, what an automation still lacks, and recipes for a program, Vim, a game's chat, and a CLI tool
- [ ] Automations: "Use a profile" and "Select an input method" can't be combined with other blocks yet, nor started by a shortcut or typed text
- [ ] Automation editor: try an automation from it, without leaving for a program
- [ ] Automation editor: undo of single steps (now Revert drops the whole draft)
- [ ] Automation editor: keep a trigger's values when its kind changes (they are lost)
- [ ] CLI tools as command blocks: the answer no longer streams into the panel, the `<result>` tags that cut notes around it are gone, and "Explain changes" needs a local model
- [ ] Automations: typed triggers that start with a letter or a digit, and a `mode` condition on typed triggers
- [ ] Automations: try in real programs, not only the private test instance: a key trigger on Enter with an `ask` block, a program trigger where a program has no text field, an answer typed at the cursor over a selection in programs that report no surrounding text (it may replace the selection), and the result window (`popup = "window"`) with an automation that types at the cursor
- [ ] Automations: branches (an `only_if` only ends the run), loops, and a block that starts another automation
- [x] BackSpace into English after held words keeps them waiting (`flatpak dp local translate`, delete, type again, `깔아놨는데` → 에)
- [x] Snippet sentences end by what the field shows after the prefix, and moves within the line keep them going (`!calc sqrt(2)*pi?` in VS Code, with its closed brackets)
- [x] A corrected typo still converts (BackSpace drops the keys of a committed syllable or a kana)
- [x] BackSpace drops deleted keys from the token too, so deleted text doesn't come back in a later phrase or part check
- [x] A word switched mid-word is judged again after BackSpace (the switch was often a typo)
- [x] Korean with a typo (one stray jamo among common syllables) stays Korean instead of turning into English that is no word
- [x] Korean typos that leave only a rare English prefix wait for the word's end instead of switching mid-word (뭐 typed as ㅁㅠㅓ → abj)
- [x] Common words typed in their own mode turned into English: 눈 → sns on a page about sns, 문 → ans, 눈나 → sns나 anywhere, あい → ai (`eval --own`)
- [ ] Korean typos whose letters are a listed English word still switch mid-word (문 typed as abs, 눈 as sbs); their ranks overlap real words such as curl and fork
- [x] A particle typed right after English on screen (Magisk|sms → Magisk는), and Hangul mode after English waits while the keys may be a particle
- [x] A manual 한/영 switch beats the letters next to the cursor
- [x] 한/영 undoes the previous word's conversion while the next word is typed, and the note stays while it can
- [ ] LibreOffice Writer: an `off` app rule for `libreoffice-writer` reportedly doesn't apply (fcitx5 reports that name; needs a debug log)
- [x] Word lists load in the background when the input method group is known
- [x] Space in mozc types a plain space in Korean or English text, 　 only in Japanese text
- [x] Japanese with an English word in a romaji engine stays there (世界のKitchenから)
- [x] English + Japanese particle (kitchenkara → kitchenから), also typed right after English
- [x] Switching away from mozc keeps earlier unconfirmed Japanese instead of dropping it
- [x] Japanese punctuation after Japanese, plain punctuation after Korean or English in mozc
- [x] Words inserted into a sentence convert on a pause or a movement key (世界の|から|Kitchen)
- [x] Edits inside text judged by the text on both sides: a pause before following text ends the word like a space, waits while the word may go on, and word starts and ends follow the word on screen (`eval --insert`, English, Korean, Japanese)
- [x] One capital before a Korean word (A씨, B형)
- [x] Key rules (automations with a key trigger since): a key changes the profile of matching programs and fields from then on and selects an input method; vim in a terminal by default (Esc → off and English, i/a/o → back on), a game's chat as an example
- [ ] Key rules by window: the state is kept by program and field kind, so two terminals share it
- [ ] Editing inside text, still open: a token of both languages typed in Hangul mode part by part (LG|디스플레이는, about half right), English between Japanese that reads as romaji (nano, mixi), `to` typed in Kana mode in English text (새), and a pause after one letter of romaji
- [ ] Clicking away right after typing an inserted word, before the pause
- [x] A particle after English in no list (`gitlab에서`, `vercel에서`) read the whole word as Korean; the larger English list knows them
- [x] A letter typed in Hangul mode right before English on screen (c|ode) is English
- [x] The word typed right after a switch key (한/영) stays as typed: `lock_after_switch` is on by default; a particle after English still converts (Code를), and a switch by a program doesn't count
- [x] `make tidy` sorts and dedupes the hand-kept lists
- [x] Context: hold an ambiguous word (`to`/새) and fix it when the next word decides (`새 the` → `to the`)
- [x] Don't touch earlier words after a click, Enter, or a manual input method switch
- [ ] Context for Japanese words held in a romaji engine (needs the engine's committed text)
- [x] Japanese: long vowel mark outside Kana mode (ko-hi-), loanword spellings in Kana mode, Japanese words that are also Korean (しゃ, not 놈)
- [x] Context: several ambiguous words in a row wait for one clear word (so vhs ans → 내 폰 문)
- [ ] Japanese in Latin mode: romaji that is also in the English list (kono, sore, kimi) needs the next word as context
- [x] Snippets: a manual 한/영 switch before Space no longer cancels the expansion
- [ ] Look further back than one word, e.g. a sentence started in the wrong mode
- [ ] Use the previous word's language to decide an ambiguous current word
- [x] A Korean word followed by an acronym in one token (`캐시OS`, `감사OS에`) converts in both modes
- [x] English that ends in an acronym takes a particle (`postmarketOS라고`, `webOS에`), also after a mid-word switch to English
- [x] A name in no list (`Aspakta`) stays in letters after a pause, takes a particle (`Prismtype에`), and is not cut where its end types a particle (`Persoted` with Gallium), on every layout (`eval --names`)
- [x] Acronyms (`PRISM`, `KTX`) turn into letters while they are typed, without a pause
- [x] Conversions in an editor's terminal, whose reports never show a deletion, wait 25 ms instead of 100 to 400
- [ ] Not on Romaja, where such a name with a particle still stays whole; on Semoe's sequential style one in five does; and names whose end types a particle are still cut now and then (about one in 25 on Dvorak and Colemak)
- [ ] The terminal's shorter wait and the acronyms were tried only in the integration test, not in VSCodium itself
- [x] Shift let go one key late keeps Korean before punctuation too (`있어.` typed `dlTDj.` turned into letters every time; `eval --late-shift`)
- [x] Keys typed again keep their Shift where an input method reads another layout than the group's (`갔는데` came out as `갓는데`)
- [ ] A user reports that very fast typing on 두벌식 now and then loses a Shift or a vowel; a test that types in real time (overlapping keys, late clients, pauses) lost nothing in plain Korean, so it waits for a debug log, which now has every press
- [x] Every conversion in a WebKitGTK program (Tauri apps) took 100 to 400 ms: GTK reports a deletion only when the input method sends something, so the addon now asks for the report (about 12 ms, measured in a real WebKitGTK page under niri and KWin)
- [x] `Text` typed in Hangul mode waited for a pause because its capital is also Shift for ㅆ
- [ ] With `GTK_IM_MODULE=fcitx` on Wayland, forwarded BackSpaces never reach WebKitGTK and GTK 4, so the word as typed stays before the converted one (`qkR바꾼`)
- [ ] A client that handles its keys 60 ms late but commits at once (a busy GTK program) still gets letters in the wrong order around a conversion
- [ ] Dvorak with `us` for Hangul: `?` types a letter in Latin mode, so `됐어?` turns into letters
- [x] Enter that sends a form (a web comment box) waits until the field shows the conversion, so `vusgoka` is no longer posted instead of 편함
- [x] An address typed in Hangul mode turns into letters at the key that joins its next part or at a pause (`ghcr.io/`), and takes a particle after it (`www.naver.com에서`)
- [ ] Later, low priority (addresses are mostly autocompleted, not typed): a list of top-level domains from Wikidata (CC0; not the Public Suffix List, MPL 2.0; IANA's CC0 covers only protocol registries). Country codes and the original gTLDs only, since new gTLDs are common words (run, love, app). Uses: a particle after a domain typed in Latin mode (`www.naver.comdptj` → `www.naver.com에서`, now left alone as code), and a two-letter TLD as evidence of an address in Hangul mode (`toss.im`, `abc.kr`). Also `github.com/user에서`, where a mid-word switch takes another path

### Accuracy plan
Right from the first day, with no learning period: people don't put up with the program while it learns. The two costs to drive to zero are a meant word being changed, and keys beyond the habit of pressing 한/영.
- [x] 1. Labeled data from public text: `scripts/gen-bench.py` takes the held-out tenth of the sentence files (Wikipedia, Wikinews, Tatoeba, reviews, comments; English, Korean, Korean with English in it, chat, Japanese, Japanese with English in it) and `eval --mixed FILE` types them from every mode, punctuation and mixed tokens included, with the words right by language. First numbers, 3000 sentences each, en+ko+ja: English typed in Latin mode 99.97%, from Hangul mode 99.0% (short Tatoeba sentences: `I'm`, `I`); Korean words 99.9% from Latin mode and 99.93 to 99.97% in Hangul mode, chat included; in Korean text with English, English words 93%, tokens of both (`API를`, `120mm`) 87%; hiragana 98.6 to 100%, English between Japanese 99% from Latin and Kana mode and 88% from Hangul mode
- [ ] 1a. Still to add to the benchmark: jamo in chat (ㅋㅋ, ㅇㅇ: the eval can't type them yet, so such runs are cut) and technical writing
- [ ] From the benchmark, own-mode text damaged (fix first): English in Latin mode `10ths` → `10손`, `Reks,` → `ㄲ단,`, `guddle?` → `형읻?`; Japanese in Kana mode `をご` → `재해`; Korean in Hangul mode `또` → `Eh`, `윤` → `dbs`, `약` → `dir` from Latin mode
- [ ] From the benchmark, tokens of both scripts in Korean text (87% right): units after digits (`120mm` → `120ㅡㅡ`, `10km이내`, `0.25%p씩`, `125t의`), a capital before Korean (`K리그1`, `E클래스의`, `S뱅킹에`), letters in brackets or quotes (`(G20)`, `(AD512년)`, `"적용(A)"`), Korean before capitals (`워싱턴DC에서`), a file ending (`뷔페.gif`), `SNS에` → `눈에`, `CU는` → `쳐는`, `SK의` → `나의`
- [ ] From the benchmark, English typed in Hangul mode at the start of a sentence: `I'm` → `ㅑ'm`, `I'll`, `I've`, `didn't` → `야우't` (an English ending after an apostrophe), `I` → `ㅑ`, `A` → `ㅁ`, `So` → `내`
- [ ] From the benchmark, Japanese: `しては` → `shit돔` and `までは` → `mad돔` from Latin mode, a pause halfway through long hiragana runs in Kana mode (`をはじめとする`), acronyms between Japanese typed in Hangul mode (`CM` → `츠`, `DB` → `유`, `DNA` → `움`), `au` → `あう`, `mini` → `みに`
- [ ] 2. A small classifier trained before shipping in place of rule thresholds: ranks of both readings, letter statistics, the words before and after, the words of the text, particles, Shift; a few MB, microseconds, statistics and not AI
- [ ] 3. Confidence tiers: convert alone only above a probability where a meant word is changed about once in 10,000, and leave the rest to 4 to 6
- [ ] 4. More of the field as context at once: the text after the cursor, the whole field, its language and tone (chat or prose)
- [ ] 5. Wait for the next words for every uncertain word, not only held ones, and fix it then (`de는 역시 kde`: a later word that starts or ends with the letters and is no common word decides them; alone, `ㅇㄷ임` stays)
- [ ] 6. 한/영 as "do what I meant": one judgement of "the word before looks wrong" behind undo and the conversion of words left as typed
- [ ] 7. Defaults by kind of program, shipped: terminals and editors lean English, messengers lean Korean chat
- [x] 8. Show the input mode at the cursor when focus comes in and after a long pause (Input method page)
- [ ] 9. Personal learning only on top of the above, never something they depend on
- [x] Forget learned data that goes unused: days per kind (typed words, undone conversions, word pairs), separate for what is still being learned and what is learned, on the Learned data page; off by default
- [x] 10. Decide before Space, and take a wrong early guess back: with Japanese in the group, English typed in Hangul mode waited for the word's end while it read as romaji (`amazing` as あまじんg); now the more common of the two starts wins mid-word, the rest of the word or its end takes the guess back (`abokado`, `moshi`, a Korean typo that began like English), and pause conversion is on by default. `eval --dict`, en+ko+ja: English converted before Space in Hangul mode 77% → 90%, no row less correct
- [ ] 10a. Still at Space only: words that stay alive in both languages to their last key (`world` as 재깅, `and` as 뭉) unless the typist pauses; English in a romaji engine that reads as romaji (68% before Space) and Japanese typed in Latin mode (75%), where an early switch damaged own-mode text when tried. `eval --dict` counts switches before Space; a count of keys typed before the switch would say more
- Left out: a faint preview of the conversion at the cursor (one more thing to watch), and switching the mode before typing (it turns the 한/영 habit around)

### Detection
- [ ] README misses (`eval --readme`): `fcitx5는` typed in Latin mode as the first word after English (a table cell: nothing before it says Korean), `jamo` → `じゃも` with Japanese on, `약` → `dir` in Latin mode (both are words; only context could tell, and people differ), single letters and pairs listed as keys (`i, a, o`, `de, re`: right as jamo in their own mode, so they stay)
- [ ] vimtutor misses (`eval --tutor`) that remain: a command behind punctuation with no English word before it (`<ESC> :wq` → `:ㅈㅂ`, `:w` → `:ㅈ`, `:q!` → `:ㅂ!`, `:!dir` → `:!약`), `oon` → `おおん` with Japanese on, small letters typed in Hangul mode with no particle typed alone after them (`c 대상`, `j 키를`, `d의`, `'c'를`, `(j)를`, `gg`, `dd`), capitals that need Shift in Hangul (`R` → `ㄲ`, `CTRL-R` → `CTRL-ㄲ`, `T`, `E`, `W`), `CTRL-G` → `CTRL-ㅎ` in some sentences, `<F1>` → `<ㄹ1>`, `cmd` → `층`, `xxx를` → `ㅌㅌㅌ를`; Korean words are 100% in both modes
- [x] An acronym typed in small letters in Hangul mode follows the text before the cursor: after English (`the old tv`), and when the text uses it (`AWS에서 … aws`, `TV가 … tv를`)
- [ ] Jamo chat or an acronym with no context (`tv로` alone, `ㅇㄷ야`): English frequency can't tell tv (613) from de (553); needs how often the letters are an acronym in Korean text against how often the jamo are chat (Leipzig Korean web text)
- [ ] Letters typed in Latin mode before a particle after Korean text read as chat (`어디야 ㅇㄷ야` typed as `ed` + `dk` becomes `de야`)
- [x] Read each keystroke both as English and as Korean, pick the reading that makes sense
- [x] Built-in word lists with frequency statistics, fully on-device
- [x] Character models for words missing from the lists
- [x] Accuracy evaluation tool (`cargo run -p prism-core --example eval`), with a dictionary stress test and unseen Korean words (`--dict N`)
- [ ] Larger evaluation corpus and published accuracy numbers
- [x] Dictionary words the lists lack, used only when complete: Korean from the National Institute of Korean Language (`ko-basic.txt`), Japanese from JMdict and Jiten (`ja-more.txt`); English lists already have all but 57 of the 20,000 most used words of Google Books
- [x] English and Japanese lists from wordfreq (web, social media, subtitles), Korean words wordfreq adds (`ko-more.txt`), and hand-kept lists (`-extra.txt`) for terms and slang (밈)
- [ ] Korean eojeol list from a newer, broader corpus than 2018 subtitles
- [x] `AI` typed with Shift in Hangul mode became Japanese, and the next Korean word dropped it from mozc's preedit
- [x] Tried: likelihood-ratio gates from word use shares for mid-word switching. On every dictionary word they lost to the current rules (they overrate `the` over 소다 and starve rare English words), so they were dropped

### Keyboard layouts
- [x] Physical-key based, so Latin and Korean layouts combine freely
- [x] Korean: 두벌식, 세벌식 390, 세벌식 최종, 세벌식 순아래, 두벌식 옛글, 세벌식 두벌 배열, 세벌식 옛글, Romaja, 안마태 (a composer of our own, which matches libhangul on random keys; its archaic clusters are not modeled)
- [x] Latin: QWERTY, Dvorak, Programmer Dvorak, Colemak, Colemak-DH, Colemak-DH Wide, Workman
- [x] Follow the layouts of fcitx5 and fcitx5-hangul always; the layout pickers are gone
- [x] Tolerate a late Shift release (`RJwnj` → 꺼줘)
- [x] 세벌식: English capitals typed in Hangul mode (CC → ㄻㄻ, BY-SA), and the 390 number row in English text (`1.` → `ㅎ.`)
- [x] Digits and punctuation on jamo keys (세벌식 number row, Dvorak's `,` `.` `'`) read by what the key types in each mode
- [x] 세벌식 390: `4.0` → `4.ㅋ` (a number with a point is read whole, `hangul_decimal`)
- [x] 세벌식 390: Latin-mode `M.` numbering in Korean text
- [x] Dvorak and Gallium: `--->`, `1v`, `1/` typed alone change with the next word when it converts
- [x] Follow the layout fcitx5 gives fcitx5-hangul and mozc (the group's or the entry's), not only the Latin input method's
- [x] Punctuation joined to an acronym typed in Hangul mode with another layout for Hangul (`NOTE>` for `NOTE:` on Gallium with `us` for Hangul, `NOTE4` on 최종)
- [x] A snippet prefix typed alone (`;`, which Gallium's `.` key types in Latin mode) no longer keeps digits and punctuation from changing with the next word (`1;` in tutor1.ko, 28 → 4)
- [x] 세벌식: acronyms whose capitals type symbols or finals alone (KTX as 5;ㅄ, OS, PC방 as PC;fa on 390), and `내 github` (내 is `hr` on 390); mixed sentences 390 625 → 661, 최종 592 → 628 of 728
- [x] 세벌식: letters and digits typed in Hangul mode (mp3는, rand32, S26U), units and one capital after a number (1km, 3D as LD on 최종, 3시에 as ㅂ시에), 봐 typed in Latin mode (`;/f`), sns에, fcitx5용 (`j4a`), llama.cpp를 and AGENTS.md에, `3시에` typed as `>시에` in Latin mode, options with `-` on Shift+N (최종 -rf), the hyphen key between letters on 최종 (K-팝, not `가)와`), 2개 and 26만 typed with Shift digits on 최종; mixed sentences 390 661 → 703, 최종 628 → 691, 순아래 620 → 652, 세벌식 옛글 625 → 667 of 728
- [ ] 세벌식 still open: `&` as `“` (Q&A on 최종), one capital before a mark (`Q:` as Q4 on 최종), `-` → `)` in vimtutor lists, `#` and `@` before a word on 최종 (no key types them in Hangul mode), `e-mail` on 최종 (the word switches to English mid-word, so the token skips `e`), 순아래 capitals (no Shift layer: OS, KTX, 3D), Latin-mode leftovers (`(-ㅋㅋ)` as `[N00-` on 최종, `<개` on 390 when 개 is held), and the eval's `ㄱㄱ`/`ㄷㄷㄷ`, which 세벌식 composes into ㄲ/ㄸ
- [ ] Colemak: `AI가` → `미가`, `Issue에` → `Issues;`
- [x] Romaja and Gallium with Japanese text: romaji joined to kana or kanji stays Japanese (ごとに not 고토니, けて not 케테, わない on Gallium's `;` key); README.ja 85% → 100% on Romaja
- [x] Marks typed with the other layout's keys: `--->` typed in Hangul mode on 세벌식 390 stays (was `---P`), `---P` and `2v` typed in Latin mode change with the Korean after them, `2.` and `--->` typed in Hangul mode on Dvorak with 390
- [x] `<ESC>` typed as `WESC>` (Dvorak), `YESC>` (390), and the like; `:wq` typed in Hangul mode as `:ㅈㅂ`; `1;` for `1.` on 세벌식 옛글 with Gallium
- [ ] `:help` as `{help` on Colemak-DH Wide (its `:` key types `{` in Hangul mode, which starts code and drops held words), held marks across a number (`---> 1)` as `ㅌㅌㅌㅋ 1)` on Dvorak with 390), and single letters typed in Hangul mode in vimtutor (`e` → ㅣ)
- [x] Any other Latin layout is read from its XKB symbols, a user's own map in `~/.config/xkb` included (Gallium, QWERTZ)
- [ ] Latin layouts that move letters to AltGr or type no Latin letters (AZERTY's digits on Shift, Cyrillic)
- [ ] Japanese kana input (JIS かな入力) and SKK-style engines
- [ ] Detect mozc's own direct-input mode (now assumed to be hiragana)
- [ ] Larger Japanese corpus with phrase-level text for the kana model

### Undo and learning
- [x] Undo the last conversion with the 한/영 key, also right after the space
- [x] Show what a conversion changed at the cursor (`dkssud → 안녕 ↶ 한/영`) until the next key
- [x] 한/영 again right after an undo takes it back (`안녕 ↷ 한/영`): the conversion returns, typing goes on in the mode the key chose, and the undo is not learned
- [x] Typos show in the language meant: a word of neither language one typo away from a common word of the other one converts with its typo (`thakn`, `dkdsud` → `앙녕`), a Korean typo in Hangul mode no longer turns English, and an English typo is no Japanese; `eval --typos` measures it (Korean typed in Latin mode 45.8% → 94.3%, English in Hangul mode 83.3% → 87.9%)
- [x] Typos on every Latin and Korean layout, not only QWERTY and 두벌식
- [ ] Typos: romaji typos, and switching mid-word before the word ends
- [x] Files typing changes (typed words, word pairs, learned reverts) are written on a thread of their own; a synced write no longer blocks a key (5 ms on a fast SSD)
- [x] Enter while a preset is still running applies the result as soon as it is done, and the panel's hint says so
- [x] 한/영 undoes a mid-word conversion until the word ends, not only until the next key (#1)
- [x] After a sure conversion (`dkssud`, no word as typed) one press of 한/영 only switches the mode, and two within 300 ms undo; a guess is still undone by the first press
- [x] Text replaced in a busy client waits until its BackSpaces are done, so fast typing no longer leaves both the old and the new word
- [x] Learn words reverted N times (default 3) and stop converting them
- [x] Learned-from-typing words: turn learning off, set how many uses it takes, add words by hand
- [x] Learn names and terms in no dictionary from typing (kept twice, confirmed by the next word), shown and removable in settings
- [x] View and edit learned words in settings
- [x] User list of words never to convert
- [x] Learned words you add with a language; they win over the dictionaries but yield to clear context
- [ ] Undo with Ctrl+Z before a click or Enter
- [ ] Double-press 한/영 within 0.6 s to revert the previous word after more typing
- [x] 한/영 right after words left as typed in the wrong mode converts them (several in a row too), the mirror of undo; only words that are no word as typed and a word in the other mode (user feedback, 2026-12-13)
- [ ] The same for Japanese: words left as romaji or kana before the switch key
- [ ] Learned reverts block a word's end but not a mid-word switch on its first keys (`dkssud` reverted three times still switches at `dks`)
- [ ] Forget words still being learned (`typed.tsv`, under the use count) when they go unused for a while since their last use, so typos kept once don't pile up

### Control
- [x] Pause/resume hotkey (Ctrl+Alt+W)
- [x] Turn auto-conversion on or off in settings, independently of the writing assistant
- [x] Profiles hold everything: conversion settings, learned words, snippets, assistant, presets, default model
- [x] Context from the next word also decides words in no dictionary (`roQkrcls dkssud` → `개빡친 안녕`)
- [x] Context from the previous word decides ambiguous words (`so` after Korean → 내)
- [x] Reset the word when the cursor moves (text after the cursor changes)
- [ ] Korean auto-correct: fix common spelling mistakes as you type (됬다 → 됐다, 할께요 → 할게요), with undo
- [ ] English auto-correct: proper noun capitals (korean → Korean), contractions (ive → I've, dont → don't), `i` → `I`, and common typos (teh → the), with undo
- [x] A profile or Off by program and field kind, with regular expressions (automations now)
- [x] Starting input method per program or field: one of the group's languages (Korean, English, Japanese)
- [x] An Input fields profile for email and number fields in a new setup, instead of the Fields list in Auto-conversion
- [x] Profiles follow the default profile; settings changed in a profile are marked and can follow again
- [x] Option "First word only": only the first word after focus comes in converts; a held first word is decided by the second word, which converts only with it (user feedback, 2026-12-13)
- [ ] Automations by window title or web address (needs more than fcitx5 reports)
- [x] Turn Prism Type off and on from fcitx5's addon settings
- [x] Turn each language pair on or off (English ↔ Korean, English ↔ Japanese, Korean ↔ Japanese)
- [x] Every feature starts off; the user turns on what they want
- [ ] Per-website overrides (fcitx5 gets no URL; needs browser support)
- [x] Never act in password or sensitive fields (also `sudo` prompts that set the flag)
- [x] Turn conversion off by field type the app reports: email, number/phone/date, URL, terminal, name
- [ ] Preset exclusions (games, remote desktop clients)
- [ ] Per-program disable on compositors that report no program name (e.g. some Wayland clients)
- [ ] Status indicator for the paused state in the tray

### Tools
- [x] Text converter for text typed in the wrong mode (`prism-type convert`)
- [x] Try-it box in settings
- [x] Snippets (`;name` + space expands), on their own page, independent of auto-conversion
- [x] Snippet names in either mode (`;서명`) and multi-line text
- [x] Snippet variables with formats: `{date}`, `{time}`, `{date:yyyy mm dd}`, `{time:오전/오후 h:mm}`
- [x] Snippet names with digits (`!rd4`) expand
- [x] Sentence snippets: names with spaces and placeholders (`;today date yyyymmdd` + Enter), kinds (`{n:number}`, `{x:word}`), sentence placeholders with an end word (`ai {prompt:text} !`), auto-conversion paused inside by default
- [x] Command snippets: output typed or only run, values passed as arguments, `-` refused at the start of a value, off while the config is writable by others, root through polkit, time limit per command
- [x] Command line options typed in either mode stay letters (`rm -rf`, `ls -al`, `tar -xzf`), not jamo or a syllable (-ㄱㄹ, -미)
- [ ] `rm` typed in Hangul mode before an option stays 그 (그 is too common to hold); an option after it could say it was a command
- [x] Acronyms typed in Hangul mode: QNA (not 뿜), KTX, Q&A, R&D, QnA, and Korean joined to one (PC방, CPU온도, SK하이닉스); typing stays in Hangul after them
- [x] One-letter labels typed in Hangul mode (Q. A: Q) and P.S.) are English; jamo labels (ㄱ. ㄴ.) no longer turn into r. s.
- [x] A converted token no longer leaves its text in the next token's deletion
- [x] Short lowercase English with a particle (dev에, git에, css를, src에) and endings after acronyms (ETF다, PC였다, QQQ는)
- [x] Chat jamo before a Korean word typed in Hangul mode no longer turn into letters (ㄹㅇ임, ㅁㅊ놈)
- [x] Mashed jamo before English at the start are letters (ㅁㄴㅇㄹ hello → asdf hello)
- [x] Layouts with jamo on digit keys (세벌식): words with such keys typed in Latin mode convert again
- [x] The particle's form decides ambiguous short stems (cmd를, dns를 vs 층을, 운이)
- [x] Rare Korean words with a fitting particle typed in Hangul mode no longer turn English (행을 → god을, 드를 → em를)
- [x] A word the text before the cursor already uses decides an ambiguous one (cmd, cmd에 after `cmd 창을`; 층에 when 층 is there)
- [x] One use of the switch key teaches the reading of keys that are a word in both modes (cmd over 층), and an undo takes it back
- [x] Keys that are a word in two languages follow the text before the cursor, Korean and Japanese (sns/눈, node/ので): tables from Leipzig sentences, `eval --context`
- [x] Context tables with fastText neighbors (`gen-context.py vectors`): technical words get features news text lacks (cmd: bash, prompt, 명령), and pairs the sentences never showed get a line (186 Korean, 588 Japanese pairs). Held-out cases: Korean typed in Latin mode 76.4 → 81.1%, Japanese 82.7 → 89.2%; English typed in Hangul mode 25.9 → 31.1%, in Kana mode 20.3 → 30.1%
- [ ] A technical word against a very common native word (cmd/층: the news prior is 2300 to 1) still needs more than three related words before it, or the word on the page, or a choice with 한/영; a prior from broader text than news would help
- [ ] English typed in the other mode inside Korean or Japanese text is still right only a third of the time when its keys are a native word too; short contexts give few features
- [x] Korean words of web and news text (`ko-web.txt`, 150,000 words from Leipzig): Korean typed in its own mode in held-out sentences goes from 14 to 4 wrong words in 40,898, English text unchanged
- [x] Faster, smaller word lists: a compact rank table, a fast hasher, one buffer for the key index, and a thread per language (loads 275 → 130 ms, 64 → 41 MB with all three languages; `--example loads`)
- [x] Enter pressed while a preset still runs in the panel, or after it failed, no longer reaches the application, where it replaced the selected text with a line break
- [x] A word with digits after leading punctuation converts (`;rand32`, `(v2)`, `#tag2` typed in Hangul mode)
- [x] `eval --text FILE [N]` types real English and Korean sentences straight through in every mode and lists the wrong words
- [x] English sentences: after an English word only a sure stem takes a particle, and letters that start a rare English word wait for the word's end (58 to 6 wrong words in 42,683, en+ko)
- [ ] English text typed in Hangul or Kana mode: the first word of a sentence has no context (`A` → ㅁ, あ; `man` → まん)
- [ ] Single Korean syllables that are English letters typed in Latin mode (윤/dbs, 현/gus, 모/ah) need context
- [ ] Context: held-out English inside Korean text typed in Hangul mode is right 26% of the time (2% before), inside Japanese in Kana mode 20% (5% before); raise without losing own-mode words (99.6% / 99.6%)
- [ ] Context for a stem with a Japanese particle (nodeで) and for capitals (the tables are lowercase only)
- [x] The Leipzig Corpora Collection is CC BY-NC, not CC BY: `ko-web.txt` and the context tables are rebuilt from Wikipedia, Wikinews, Tatoeba, NSMC, and news comments (CC0, CC BY, CC BY-SA), and so is the benchmark
- [x] News text for the lists and tables (VOA Korean, korea.kr policy news marked KOGL type 1, KLUE, Global Voices), and a news benchmark (`ko-news`: Korean typed in Hangul mode 99.99%)
- [x] The word after a word is context too: the word before is read again once the next is typed (`공식 sns에 사진을` works again), the tables count the three words after, drop words too common to be about a topic, keep 240 features a pair, and take 150 neighbors from the vectors
- [ ] The word after as context for Japanese too (a romaji engine's text can't be put back today), and two or three words after instead of one
- [ ] Japanese news text: government sites are under the Public Data License 1.0 (CC BY 4.0 terms), but 首相官邸 has no sitemap, so reading it needs its index pages; Korean ministry press releases on korea.kr mostly carry no KOGL mark and hold their text in attachments, so only its policy news is used
- [ ] The Japanese context table lost a little on held-out English (66% → 64% typed in Latin mode) when common words were dropped as features; tune `MAX_RATE` per language
- [ ] `Leipzigfh` stayed as typed once in the VS Code chat box although the engine converts it in every simulation; needs a debug log
- [x] A capital that starts the second word of a compound takes a particle (fastText로)
- [ ] Two-letter stems (db에) are left out of the document rule; check on the history before allowing them
- [x] Word pairs are not learned while words are held (agent dp was learned before it flipped to agent 에)
- [x] `eval --dict` types generated Korean and Japanese (listed word + particle) in their own mode; `eval --history` replays a typing history
- [x] Loanwords with a particle in Kana mode stay Japanese (めでぃあは)
- [x] A word after the snippet prefix that is no snippet converts (`!rand32`)
- [x] A registered English word takes a particle (cmd에)
- [ ] A particle or short word typed alone in Latin mode after English stays letters (agent dp for agent 에, re alc for re 및): the most common miss in a real typing history
- [ ] One model for a guest stem with a host language's affix (Korean particles and Japanese particles after English are separate code today)
- [ ] In Latin mode `dnsfmf` becomes 운를: the mid-word switch to Hangul comes before the particle rule
- [ ] Lowercase stems don't take 다 (dev다)
- [ ] Flags after English in Hangul mode stay jamo (`rm -rf` → `-ㄱㄹ`)
- [x] Letters typed inside an English word in Hangul mode stay English even when they could start a particle (te|s|t), and a stray jamo after English becomes a letter at the space (cod|ㄷ)
- [x] Random text in snippets (`{random}`, `{random:16 lower digits=2 clear}`): length, kinds of characters, minimum digits and symbols, no look-alike characters
- [ ] Auto-correction on Space: define what it covers beyond the context fix (open question)
- [x] Next-word suggestions after a space and a pause, from word pairs learned while typing (English, Korean), per profile
- [x] Learned word pairs listed in settings, each removable
- [x] CLI tools (Claude Code, Codex, Antigravity CLI, or any command) for personal subscriptions without API keys, now through a "Run a command" block
- [x] Your-language setting removed from settings; {{your_language}} follows the locale
- [x] Learned-from-typing words shown as known and learning
- [x] Translation as one preset per language (To English, To Korean) instead of a separate target setting
- [ ] Built-in word pairs from an open corpus, so suggestions work before anything is learned
- [ ] Suggestions in apps without surrounding text

## Writing assistant

### Presets
- [x] Everything is a preset: prompt template, result type, hotkey, model
- [x] Any number of presets and hotkeys, editable and reorderable in settings
- [x] Placeholders: text, its language, your language, translation target
- [x] Turn the writing assistant on or off, independently of auto-conversion
- [x] Works for any language, without Korean or Japanese input methods
- [ ] In the version after the next release: stop reading `{date:…}`, `{time:…}`, `{random}`, and `{random:…}` written inside a text. The Date, Time, and Random text blocks give them as variables; the settings (since 2026-12-26) and the READMEs no longer offer the written form, and only the engine still fills it, for files that have it. Move such texts to blocks when an older file is parsed

### Checks
- [x] Grammar, spelling, punctuation, and spacing, including Korean 띄어쓰기 and particles (default preset)
- [x] Fluency check (default preset)
- [x] Apply suggestions selectively: click each change to accept or reject it
- [x] Explanations of each change, in a chosen language
- [ ] Inline checks while typing with underlines (needs a fcitx5 preedit or overlay design)
- [ ] Alternatives: several candidate rewrites to choose from

### Rewrite and prompts
- [x] Rewrite presets (rewrite, formal, casual, concise, summarize)
- [x] One-off prompt from the CLI (`prism-type run -p "..."`)

### Translation and explanation
- [x] Translation into your language, or into a chosen language when the text is already yours
- [x] Explain a text: meaning, nuance, grammar points
- [ ] Language and regional variant settings (e.g. US/UK English)

### Where it works
- [x] Any app through fcitx5 hotkeys: selection, whole field, or primary selection
- [x] Palette, progress, and results in the input method's candidate window, next to the cursor
- [x] Optional result window with the full diff view (Tab from the panel, or the "window" setting)
- [x] Popup editor when an app gives no text to work on
- [x] Strict reply format: structured output (`{"result": ...}`) on every provider, grammar-enforced on llama.cpp
- [x] CLI for scripts and editors (`prism-type grammar < file`, `prism-type run PRESET`)
- [x] Zen: a selection the client doesn't report is replaced, not the line (the next line was deleted)

### Models
- [x] Local models by default: Gemma 4 E2B, E4B, 12B, 26B A4B, 31B in Q4_0/Q8_0 (BF16 for small ones)
- [x] One-command model download with resume (`prism-type model pull`)
- [x] Model manager in settings: download, resume, cancel, delete, pick
- [x] Uncensored (abliterated) Gemma 4 models, listed with the rest
- [x] Local models by GGUF link only (any https site), in settings and `prism-type model pull`; no built-in model list
- [x] Local server via llama.cpp, started on demand, unloaded when idle
- [x] Cloud API providers removed: CLI tools (Claude Code, Codex, Antigravity CLI, opencode, Vibe) cover them; older configs drop their API models
- [x] Per-preset model and a default model
- [x] Models managed like presets: a list of local files, each with its own settings; old provider settings migrate, and CLI tools that were models become command blocks
- [x] Try a model from its page
- [ ] Try the model trial ("Try it") against a real llama-server; so far it has not been run against one
- [x] Streaming results
- [x] Expert knobs: llama.cpp arguments, context, GPU layers

### Experimental
- [ ] Autocomplete: next-word suggestions with the local model, shown in the candidate window
- [ ] Insights: categories of applied suggestions and common mistakes, stored locally
- [ ] Kanji (and later Chinese) candidates picked from the context: mozc shows several kanji for one reading, and the text around the word could choose or rank them (user feedback, 2026-12-13)

### Later: Korean spelling and spacing
A feature of its own in the profile, off by default, Korean only (Japanese has no spaces, and English spacing is a matter of style). It fixes at a word's end like a conversion and the switch key takes it back; it never touches a word it doesn't know, and is measured the way `eval --mixed` is: correct sentences must come out unchanged.
- [ ] Spellings that are never right, from a table (됬 → 됐, 몇일 → 며칠, 할께 → 할게, 어떻해)
- [ ] Spacing around dependent nouns and other sure patterns (할수있다 → 할 수 있다): split only when every piece is a common word of the lists and the joined form is almost never written
- [ ] Spellings that need the ending to decide, sure patterns only (되/돼, 안/않, 데/대, 로서/로써)

### Out of scope
- Cloud sync, licensing, crash reports, auto-update: Prism Type is offline and installed through package managers.

## Platform

- [x] Arch Linux and Artix (PKGBUILD, user-local `install.sh`)
- [x] NixOS (flake package; needs testing on a NixOS machine)
- [x] Fedora (RPM spec and `packaging/fedora/build.sh`; built with rpmbuild on Arch, needs testing on Fedora)
- [x] Debian 13+ and Ubuntu 24.04+ (`packaging/debian`, Rust from rustup; needs testing)
- [x] fcitx5 addon
- [x] English, Korean, and Japanese
- [ ] Spanish
- [x] FreeBSD and OpenBSD build from source (no GNU `install -D`, link libraries per system, a pipe instead of an eventfd, the daemon's replaced-program check without /proc); CI builds both in a VM
- [ ] Later: BSD packages. FreeBSD: a `.pkg` made with `pkg create` in the CI VM and attached to releases (`pkg add`), tied to the FreeBSD major version. OpenBSD: a `.tgz` from `pkg_create` is unsigned (`pkg_add -D unsigned`) and tied to one release, so it breaks more easily. A port in each project's tree needs a run on a real desktop first
- [ ] Later: other input method frameworks. IBus: an engine sees keys only while it is the active one and engines can't be chained, so Prism Type would have to be an IBus engine of its own that types English and Korean itself (`prism_core::hangul` composes already); Japanese would need mozc's server protocol. Kime: no addon interface, so support means a change inside kime
- [x] English, Korean, and Japanese READMEs
- [x] Settings window in English and Korean, following the system font and theme, responsive down to phone width
- [x] Bind shortcuts by pressing the keys
- [x] The settings window and the result window rebuilt on iced (tiny-skia, no GPU needed): one design system in `ui.rs` (palette, type scale, cards, rows, lists, buttons), light and dark from the system, Pretendard when installed, a sidebar that becomes two pickers in a narrow window, and settings a profile changed marked on their rows
- [x] The design system in a repository of its own, Nokmagi, for other programs too (components, the window with its sidebar, texts, pictures without a display), with a look that gives trust: one gray plate per group, Fluent icons, and colors a program can set
- [x] Every list that is opened, picked, added to, or reordered looks the same (automations, triggers, conditions, blocks, recipes, models): a plate per entry with the icon of its kind and a grip, and the settings of the picked one stay in view next to it
- [x] The pictures of the settings window in `docs/screens` show Nokmagi's look
- [x] Every package and `install.sh` install the licenses of the icons and libraries built into the programs (`packaging/THIRD-PARTY-LICENSES`, written by `make licenses`, checked in CI)
- [ ] GUI on iced: it opens its libraries at run time (libwayland-client, libxkbcommon; on X11 libX11, libX11-xcb, libxcb, libXcursor, libXi, libxkbcommon-x11) and no longer needs OpenGL. Arch and Nix list them; Debian and Fedora find none of them through the linker, so check their `Depends`/`Requires`, and build each package in a clean container before a release
- [x] GUI: a new page took 130 to 480 ms to draw on a 4K screen (the software renderer drew the scene once per changed part); the window is now drawn once after a click, a key, or a scroll
- [ ] GUI: moving the pointer over rows still redraws by parts (a hover is no message); measure it on a large window, and give the result window the same treatment if it needs it
- [ ] GUI on iced: not built on FreeBSD or OpenBSD yet, nor with Rust 1.88 (`cargo metadata` shows no dependency that asks for more, with `uuid` held at 1.18.1 in `Cargo.lock`); run the CI VMs before a release
- [ ] GUI on iced: try the windows by hand with a Korean and a Japanese input method (preedit in the fields, shortcut recording while an input method is on); the headless screenshots can't show it
- [x] Settings in one order on every page (main, sections, Learning, Advanced), Models as a page of its own, and a Learned data page for everything learned from typing, with a switch for each kind of learning (`learn_reverts` and `prediction.learn` are new)
- [x] Recently used programs (kept in the runtime folder until logout), to pick for a trigger or a condition; the switch and the list are on the Learned data page
- [x] Settings save as they change, with undo (Ctrl+Z, Ctrl+Y, the notice's button); the automation editor is a draft until Save or until its screen is left, and removed learned data can be brought back
- [ ] None of the new settings (the Automations page, saving, the menu button, the notice) was tried in a real window with an input method, only in headless screenshots
- [x] Sidebar and pages styled after shadcn/ui: one page title, sections of title and card, rows with lines between them, one type scale
- [x] Settings menu: the profile name opens its page, pages of features that are off hidden, and pages of their own for what every profile shares (Automations, Models, Learned data)
- [x] No system settings changed; per-user install under `~/.local`
- [x] Clean removal: manifest-based uninstall plus `prism-type purge`
- [x] fcitx5 integration test with a private instance (`make test`)
- [x] Debug log copy (with version and desktop) and clear buttons in Settings → About
- [x] CI (GitHub Actions, `.github/workflows/build.yml`): main only, since it holds the releases; tests on Ubuntu, packages for Debian 13, Ubuntu 24.04, Fedora, and Arch attached to each release, a Nix build
- [ ] fcitx5 5.1.7 (Ubuntu 24.04): the input method name shown after focus can replace the first line of the AI panel for a moment, and notes at the cursor are a line of the input panel there; check both on a real Ubuntu desktop
- [x] CI builds and runs the unit tests on FreeBSD and OpenBSD in a VM
- [x] Technical terms from Stack Overflow tags (`en-tech.txt`): xlsx로, zstd, avif로
- [ ] Terms that type consonants alone (srt로, zfs로, zstd로) still read as jamo chat
- [x] Jamo chat typed in Latin mode inside Korean text, after borrowed English too (release ㄱㄱ)
- [x] Two consonant jamo typed alone in Hangul mode stay (ㄱㄷ, ㅇㄷ, ㅁㅊ), also before a Korean ending (ㅇㄷ야, ㅁㅊ다)
- [x] `vs` is written in Korean text as it is (윤석열 vs 이재명: 1,849 times in small letters in 8M Leipzig sentences, far more than any other two-letter word), so it is a hand-kept entry of `ko-extra.txt`
- [ ] `dr` and `tv` typed in Hangul mode after Korean now stay jamo (ㅇㄱ 김, 삼성 ㅅㅍ): the text around them should tell them from chat
- [x] A capitalized English word whose Hangul reading starts no Korean word is English (Todo, not 쌔애)
- [x] Punctuation typed after the switch key leads the word (`"cmddp` → `"cmd에`)
- [ ] Idea: show the other reading of a neutral word (층에 / cmd에) in the candidate window, accepted with Tab
