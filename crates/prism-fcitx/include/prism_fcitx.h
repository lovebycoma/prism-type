/* C interface between the fcitx5 addon and the Rust engine. */
#ifndef PRISM_FCITX_H
#define PRISM_FCITX_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct PrismEngine PrismEngine;
typedef struct PrismSession PrismSession;

enum { PRISM_LATIN = 0, PRISM_HANGUL = 1, PRISM_KANA = 2 };
enum { PRISM_NONE = 0, PRISM_COMMIT = 1, PRISM_REPLAY = 2 };

typedef struct {
    uint32_t kind;
    uint32_t lang;
    /* Chars to delete before the cursor, or -1 for the whole current word. */
    int32_t delete_chars;
    /* Whether the triggering key should continue to the input method. */
    bool pass_key;
    /* Word length to report after applying, or -1 to leave it alone. */
    int32_t on_screen_after;
    /* UTF-8 text to commit, or keys to replay: physical keys for Hangul and
       typed characters for Kana. Valid until the next call. */
    const char *text;
    /* The text the deletion removes, or "" when unknown. */
    const char *expect;
    /* Apply only when the client reports `expect` before the cursor
       (prism_expect_consistent): the text spans several words. */
    bool strict;
    /* UTF-8 text committed as is before `text`, or "". */
    const char *prefix;
    /* A command a snippet handed over, for prism_command_start once the
       action is applied, or 0. */
    uint64_t run;
} PrismAction;

PrismEngine *prism_engine_new(void);
void prism_engine_free(PrismEngine *engine);
/* Reloads settings if any config file changed. */
void prism_engine_reload_if_changed(PrismEngine *engine);
/* Reports the active fcitx5 keyboard input method, e.g. "keyboard-us-dvorak". */
void prism_engine_set_latin_im(PrismEngine *engine, const char *im_name);
/* Reports the layout fcitx5 gives the PRISM_HANGUL or PRISM_KANA input
   method, e.g. "us" or "gallium": it reads the characters that layout types. */
void prism_engine_set_im_layout(PrismEngine *engine, uint32_t lang, const char *layout);
/* Reports the group's Hangul input method ("hangul", "semoe"), whose
   keyboard conversion follows. */
void prism_engine_set_hangul_im(PrismEngine *engine, const char *im_name);
/* True when the Hangul input method commits all it types and reads chords
   (fcitx5-semoe): \x02 before a key in a replay joins it to the chord of
   the key before, and the input method is reset before a switch away. */
bool prism_engine_hangul_chords(const PrismEngine *engine);
/* The character fcitx5-hangul reads for a physical key (a replay's keysym). */
uint32_t prism_engine_hangul_key(const PrismEngine *engine, uint32_t physical);
/* The character the Latin input method types for a physical key. */
uint32_t prism_engine_latin_key(const PrismEngine *engine, uint32_t physical);
/* Rules pick a profile by the program and the field: `caps` are the field's
   fcitx5 capability flags, which say what it is for (email, number, ...). */
/* Whether auto-conversion runs in this field. Also selects its profile for
   the session calls that follow. */
bool prism_engine_active(PrismEngine *engine, const char *program, uint64_t caps);
/* The PRISM_* language whose input method to select now that focus arrived
   at this field, by its rule, or -1 to leave the input method alone. It
   applies when focus comes from another program or another rule's fields. */
int32_t prism_engine_start_lang(PrismEngine *engine, const char *program, uint64_t caps);
bool prism_engine_toggle_pause(PrismEngine *engine);
/* The master, auto-conversion, and writing assistant switches. Setting them
   saves Prism Type's own config file. */
void prism_engine_switches(PrismEngine *engine, bool *enabled, bool *conversion, bool *assistant);
void prism_engine_set_switches(PrismEngine *engine, bool enabled, bool conversion, bool assistant);
/* Path of prism-type-gui next to the addon. Valid until the next call. */
const char *prism_engine_gui_path(PrismEngine *engine);
bool prism_engine_undo_enabled(PrismEngine *engine);
/* Stands for the switch key where the name of an automation is given. */
#define PRISM_SWITCH_KEY "\x01"
/* Hotkeys, in the order they are tried. Actions are "toggle_conversion",
   "palette", or "preset:NAME", which starts the automation of that name;
   keys use fcitx5 key syntax. `lang` below is the PRISM_* language of the
   input method in use, or -1. */
uint32_t prism_engine_hotkey_count(PrismEngine *engine);
/* The profile index a hotkey belongs to. */
int32_t prism_engine_hotkey_profile(PrismEngine *engine, uint32_t index);
/* Whether the hotkey's key goes on to the program and the input method as if
   it started nothing. */
bool prism_engine_hotkey_passes(PrismEngine *engine, uint32_t index);
/* Whether the conditions of the hotkey's trigger hold in this field. When
   not, the next hotkey with the same key gets its turn. */
bool prism_engine_hotkey_holds(PrismEngine *engine, uint32_t index, const char *program,
                               uint64_t caps, int32_t lang);
/* Focus settled in this field. Selects its profile and returns the
   automation to start because focus came from another program, or NULL.
   Valid until the next call. */
const char *prism_engine_program_trigger(PrismEngine *engine, const char *program, uint64_t caps,
                                         int32_t lang);
/* The values a run starts with, as a JSON array of pairs: `program`, `field`,
   and `mode` here, and `typed`, those typed with a snippet
   (prism_command_preset), or "". Valid until the next call. */
const char *prism_engine_start_values(PrismEngine *engine, const char *program, uint64_t caps,
                                      int32_t lang, const char *typed);
/* Selects the field's profile for the calls that follow (automations, panel,
   session). Returns its index, or -1 when Prism Type is off there. */
int32_t prism_engine_select(PrismEngine *engine, const char *program, uint64_t caps);
/* The keys of the key rules for this field, as a fcitx5 key list, or "".
   Valid until the next call. */
const char *prism_engine_rule_keys(PrismEngine *engine, const char *program, uint64_t caps);
/* Key number `index` of that list was pressed. Returns -2 when no rule
   changes the profile, or else the language to select, -1 for none. */
int32_t prism_engine_rule_key(PrismEngine *engine, const char *program, uint64_t caps,
                              uint32_t index);
/* True when the selected profile shows the input mode at the cursor. */
bool prism_engine_show_mode(PrismEngine *engine);
/* Combos: keys pressed together that start an automation. A key one of them
   uses is held back until the combo is whole, another key comes, it is let
   go, or the delay is over; then the held keys are typed as they came. */
enum { PRISM_COMBO_PASS = 0,     /* the key goes on */
       PRISM_COMBO_HOLD = 1,     /* it waits */
       PRISM_COMBO_SWALLOW = 2,  /* nobody gets it */
       PRISM_COMBO_FIRE = 3 };   /* the held keys are a combo: prism_combo_action */
/* The delay in the selected profile in milliseconds, 0 without combos. */
uint32_t prism_engine_combo_ms(PrismEngine *engine);
/* A key went down; `physical` is 0 for one no combo can use here (Enter, or
   any with Shift or Ctrl). With `flush` the held keys are typed first. */
uint32_t prism_combo_press(PrismEngine *engine, PrismSession *session, uint32_t physical,
                           const char *program, uint64_t caps, int32_t lang, bool *flush);
/* A key went up, or with 0 the delay is over. */
uint32_t prism_combo_release(PrismEngine *engine, PrismSession *session, uint32_t physical,
                             bool *flush);
/* The field lost focus. True when keys were held back. */
bool prism_combo_clear(PrismSession *session);
/* The automation the combo starts, "" for the palette, or PRISM_SWITCH_KEY;
   `text` gets what it types when it only types text, else "". Valid until the next combo. */
const char *prism_combo_action(PrismSession *session, const char **text);
const char *prism_engine_hotkey_action(PrismEngine *engine, uint32_t index);
const char *prism_engine_hotkey_keys(PrismEngine *engine, uint32_t index);
/* The PRISM_* language an input method types, or -1. */
int32_t prism_engine_lang_of_im(PrismEngine *engine, const char *unique_name, bool is_keyboard);
/* Reports which languages the current input method group has, as 1 << PRISM_*. */
void prism_engine_set_langs(PrismEngine *engine, uint32_t mask);

PrismSession *prism_session_new(void);
void prism_session_free(PrismSession *session);
void prism_session_reset(PrismSession *session);
/* The user pasted, with `before` the text before the cursor (empty when
 * unknown): like reset, but held words may wait past the pasted text, which
 * the next prism_session_context call shows. */
void prism_session_paste(PrismSession *session, const char *before);
/* End moved the cursor to the end of the line past `skipped`: like reset,
 * but held words may keep waiting for the next word. */
void prism_session_end_of_line(PrismEngine *engine, PrismSession *session, const char *skipped);
/* Left, Right, Home, or End moved the cursor within the line, `after`
 * following it: true when a snippet sentence goes on instead of ending. */
bool prism_session_sentence_move(PrismEngine *engine, PrismSession *session, bool right,
                                 const char *after);
/* Focus came into the field: like reset, and with first_word_only the next
 * word may convert again. */
void prism_session_focus_in(PrismSession *session);
/* True while a word is being typed. */
bool prism_session_typing(PrismSession *session);
/* Call before the first key of a word with whether the Hangul engine is already
 * composing a syllable. If it is, the session was reset mid-syllable, and the
 * word is left alone. */
void prism_session_set_composing(PrismSession *session, bool composing);
/* Whether the text before the cursor still ends with the word being typed,
 * whose last syllable may be in the preedit. */
bool prism_session_in_place(PrismSession *session, const char *before, const char *preedit);
/* The debug log, when `debug_log` is on in the config. */
bool prism_engine_debug(PrismEngine *engine);
void prism_engine_log(PrismEngine *engine, const char *message);
void prism_session_mode_switched(PrismSession *session, bool by_key);
/* Whether Space in a romaji engine with nothing to convert should type a
   plain space instead of the engine's ideographic one, because the text
   before the cursor is mostly Korean or English. */
bool prism_half_width_space(const char *before);
/* The part of a romaji engine's preedit to commit before switching away:
   earlier Japanese not yet confirmed, without the current word. Valid until
   the next call. */
const char *prism_session_preedit_kept(PrismEngine *engine, PrismSession *session,
                                       const char *preedit);
/* The punctuation (a code point) to type instead of `typed` in `lang`, or 0:
   Japanese punctuation right after Japanese, plain punctuation right after
   Korean or English in a romaji engine. */
uint32_t prism_fitting_punctuation(PrismEngine *engine, const char *before, uint32_t typed,
                                   uint32_t lang);
/* False when `before`, the text reported before the cursor, contradicts
   `expect`; a report a few characters behind still counts. */
bool prism_expect_consistent(const char *before, const char *expect);
/* What `text` before the cursor says about deleting `expect` after `left`:
 * PRISM_DELETION_UNKNOWN when it is about something else.
 * `ahead` means `expect` was committed after the last report, so reports of
 * earlier states of the text count as pending too. */
enum { PRISM_DELETION_UNKNOWN = 0, PRISM_DELETION_PENDING = 1, PRISM_DELETION_DONE = 2 };
uint32_t prism_deletion(const char *left, const char *expect, const char *text, bool ahead);
/* What `text` before the cursor, reported well after `expect` was deleted
   behind `left` and `added` committed, says about the client's reports:
   PRISM_DELETION_DONE when they show deletions, PRISM_DELETION_PENDING when
   they never do (a terminal's hidden text field). */
uint32_t prism_deletion_shown(const char *left, const char *expect, const char *added,
                              const char *text);
/* True when `primary`, the last selected text, sits right before or after the
   cursor: a selection the client didn't report. */
bool prism_hidden_selection(const char *before, const char *after, const char *primary);
/* The text around the cursor, when a word starts. A session with no context of
   its own (after a click) takes the previous word's language from it, and
   leaves a word alone when typing next to letters already there. `after` is
   the rest of the line: it decides an inserted word that reads well in two
   languages. */
void prism_session_context(PrismSession *session, const char *before, const char *after);
void prism_session_committed(PrismSession *session, const char *text);
void prism_session_backspace(PrismEngine *engine, PrismSession *session, uint32_t lang,
                             bool preedit_empty);
uint32_t prism_session_on_screen(PrismSession *session);
void prism_session_set_on_screen(PrismSession *session, uint32_t chars);
/* Reports a key press before prism_session_key, for input methods that
   read chords: `code` pairs it with its release, `kind` is 0 for a key that
   types a character (`physical`), 1 Space, 2 BackSpace, 3 any other key;
   `time_ms` is monotonic. False when the session must not see the key. */
bool prism_session_press(PrismEngine *engine, PrismSession *session, uint32_t code,
                         uint32_t physical, uint32_t kind, uint32_t lang, bool caps_lock,
                         uint64_t time_ms);
void prism_session_release(PrismSession *session, uint32_t code);
/* `physical` is the key's US QWERTY character; '\n' is Return, '\t' is Tab. */
void prism_session_key(PrismEngine *engine, PrismSession *session, uint32_t physical,
                       uint32_t lang, PrismAction *out);
bool prism_session_undo(PrismEngine *engine, PrismSession *session, PrismAction *out);
/* The conversion the language key could undo is hardly wrong: the key waits
 * for a second press, which undoes it, when prism_session_switch_waits says
 * so. Else it acts at once, and a second press first brings back the session
 * as it was. Pressed once, prism_session_switch says what it does: false to
 * switch as usual, true when it is used up. */
bool prism_session_sure(PrismEngine *engine, PrismSession *session);
bool prism_session_switch_waits(PrismEngine *engine, PrismSession *session, uint32_t lang);
void prism_session_before_switch(PrismSession *session);
bool prism_session_switch(PrismEngine *engine, PrismSession *session, uint32_t lang,
                          PrismAction *out);
void prism_session_applied(PrismEngine *engine, PrismSession *session);
/* "dkssud → 안녕 ↶ 한/영" after a conversion, once; NULL otherwise. */
const char *prism_session_hint(PrismEngine *engine, PrismSession *session);
/* A romaji engine is about to type its wide space for this Space; a next
 * word that leaves Kana makes it a plain one. */
void prism_session_wide_space(PrismSession *session);
/* Whether the last words may still change with the next word. */
bool prism_session_holding(const PrismSession *session);
/* The same note while the next word is typed and the language key can still
 * undo the conversion before it; NULL otherwise. */
const char *prism_session_undo_hint(PrismEngine *engine, PrismSession *session);

/* Readable when AI replies are waiting. */
int prism_engine_event_fd(PrismEngine *engine);
/* Opens the popup window for `text` with an automation's name, or "" for the
   palette. `result` is a finished result to show, or "". `instruction` is
   what was typed so far for the block that asks, or "", and `values` the
   values it starts with (prism_engine_start_values), or "". Returns a request id, or 0 on failure. */
uint64_t prism_ai_start(PrismEngine *engine, const char *preset, const char *text,
                        const char *source, const char *result, const char *instruction,
                        const char *values);
/* Pops one finished reply. With `insert` its text goes in at the cursor and
   replaces nothing. `text` stays valid until the next call. */
bool prism_ai_poll(PrismEngine *engine, uint64_t *id, bool *apply, bool *insert,
                   const char **text);
/* Starts a snippet's command; its output to type (apply), or a note or an
   error to show, comes through prism_ai_poll with the same id. False when nothing will come. */
bool prism_command_start(PrismEngine *engine, uint64_t id);
/* The automation a snippet handed over to start like its hotkey does, ""
   for the palette, PRISM_SWITCH_KEY, or NULL when it runs a command
   (prism_command_start). `instruction` gets what was typed for the block that
   asks and `values` the other placeholders; all stay valid until the next
   call. */
const char *prism_command_preset(PrismEngine *engine, uint64_t id, const char **instruction,
                                 const char **values);
/* A sentence snippet typed while conversion goes on needs the text before
   the cursor and the preedit before each key. */
bool prism_session_wants_text(PrismEngine *engine, PrismSession *session);
void prism_session_field_text(PrismSession *session, const char *before, const char *preedit);

/* Automations in the input method's candidate window. */
enum { PRISM_PROGRESS = 1, PRISM_DONE = 2, PRISM_ERROR = 3 };
enum { PRISM_OUTPUT_DIFF = 0, PRISM_OUTPUT_REPLACE = 1, PRISM_OUTPUT_ANSWER = 2,
       PRISM_OUTPUT_NONE = 3, PRISM_OUTPUT_INSERT = 4,
       PRISM_OUTPUT_NOTE = 5 };
enum { PRISM_STYLE_PLAIN = 0, PRISM_STYLE_REMOVED = 1, PRISM_STYLE_ADDED = 2 };
/* In the calls below `preset` is the name of an automation of the selected
   profile. */
/* Whether it (or the palette, "") runs in the candidate window instead of a
   separate window. One that types its answer at the cursor or shows
   a note there always does. */
bool prism_engine_popup_in_panel(PrismEngine *engine, const char *preset);
/* Lists the automations the palette offers in this field and returns how
   many; the names stay valid until the next listing. */
uint32_t prism_engine_palette(PrismEngine *engine, const char *program, uint64_t caps,
                              int32_t lang);
const char *prism_engine_palette_name(PrismEngine *engine, uint32_t index);
/* How it gives its answer (PRISM_OUTPUT_*), as far as known before it runs. */
uint32_t prism_engine_preset_output(PrismEngine *engine, const char *preset);
/* The hint ("" for none) of the block that asks for text first, or NULL when
   it asks for nothing. Valid until the next call. */
const char *prism_engine_preset_asks(PrismEngine *engine, const char *preset);
/* Whether it can only run on some text. */
bool prism_engine_preset_needs_text(PrismEngine *engine, const char *preset);
/* Keeps an instruction that ran, while the profile learns instructions
   (in the runtime folder, gone at logout). */
void prism_engine_instruction_used(PrismEngine *engine, const char *instruction);
/* The instruction `back` runs before the last one (0 is the last), or NULL. */
const char *prism_engine_instruction(PrismEngine *engine, uint32_t back);
/* Runs it in the background, with the instruction typed for it or "" and the
   values it starts with (prism_engine_start_values) or "". Returns an id, or 0 on failure. */
uint64_t prism_inline_start(PrismEngine *engine, const char *preset, const char *text,
                            const char *instruction, const char *values);
void prism_inline_cancel(PrismEngine *engine, uint64_t id);
/* Pops one update (PRISM_PROGRESS with the text so far, PRISM_DONE with the
   result, PRISM_ERROR with a message) and lays it out as display lines.
   `output` is how the answer is given (PRISM_OUTPUT_*), which only the run
   knows for sure: PRISM_OUTPUT_NONE when it stopped without one. `text`
   stays valid until the next poll. */
bool prism_inline_poll(PrismEngine *engine, uint64_t *id, uint32_t *kind, uint32_t *output,
                       const char **text);
uint32_t prism_inline_line_count(PrismEngine *engine);
uint32_t prism_inline_run_count(PrismEngine *engine, uint32_t line);
/* Text of a run in a display line; `style` gets a PRISM_STYLE_* value. */
const char *prism_inline_run(PrismEngine *engine, uint32_t line, uint32_t run, uint32_t *style);

/* Milliseconds of typing pause after which the current word converts as if
   Space ended it, for the selected profile; 0 when off. */
uint32_t prism_engine_pause_ms(PrismEngine *engine, PrismSession *session);
/* Converts the current word after a pause, or with `sure` when the cursor is
   leaving it. Returns true with an action. */
bool prism_session_pause(PrismEngine *engine, PrismSession *session, uint32_t lang, bool sure,
                         PrismAction *out);

/* Next-word suggestions after a space and a pause. Returns whether
   the field's profile suggests words, with the delay and the key that inserts
   the first suggestion (valid until the next call). */
bool prism_predict_settings(PrismEngine *engine, const char *program, uint64_t caps,
                            uint32_t *delay_ms, const char **accept_key);
/* Learns the word pair that ends at `before`, the text before the cursor. */
void prism_predict_learn(PrismEngine *engine, const char *program, uint64_t caps,
                         const char *before);
/* Suggestions for the word after `before`. Returns how many. */
uint32_t prism_predict(PrismEngine *engine, const char *program, uint64_t caps,
                       const char *before);
/* A suggestion from the last prism_predict. Valid until the next call. */
const char *prism_predict_word(PrismEngine *engine, uint32_t index);

#ifdef __cplusplus
}
#endif

#endif
