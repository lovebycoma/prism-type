#ifndef PRISMTYPE_H
#define PRISMTYPE_H

#include <deque>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <unordered_map>
#include <vector>

#include <fcitx-config/configuration.h>
#include <fcitx-config/option.h>
#include <fcitx-utils/event.h>
#include <fcitx-utils/eventdispatcher.h>
#include <fcitx-utils/handlertable.h>
#include <fcitx-utils/key.h>
#include <fcitx-utils/trackableobject.h>
#include <fcitx/addonfactory.h>
#include <fcitx/addoninstance.h>
#include <fcitx/addonmanager.h>
#include <fcitx/event.h>
#include <fcitx/inputcontext.h>
#include <fcitx/inputcontextproperty.h>
#include <fcitx/instance.h>

#include "prism_fcitx.h"

namespace prismtype {

// Work that waits until the client has applied keys we forwarded. Toolkits
// such as GTK queue forwarded keys but apply commits at once, so a commit sent
// with them lands before the BackSpaces that should precede it.
struct AfterKeys {
    std::function<void()> run;
    std::unique_ptr<fcitx::EventSourceTime> timer;
    std::unique_ptr<fcitx::EventSourceTime> commitTimer;
    // Asks the client for a report (`PrismType::askForReport`).
    std::unique_ptr<fcitx::EventSourceTime> askTimer;
    // A surrounding report shows the keys applied once its cursor is at most
    // `cursor` (or, when only text after the cursor goes, its length at most
    // `length`).
    bool known = false;
    bool byCursor = true;
    size_t cursor = 0;
    size_t length = 0;
    // The text reported when the wait began. Another report with the same text
    // is only a cursor move, which some editors send back and forth after a
    // key.
    std::string reported;
    // The text before the cursor that the deletion leaves, and what it
    // deletes, when known.
    std::string left;
    std::string expect;
    // The text to delete was committed after the last report, so reports of
    // earlier states may still arrive.
    bool ahead = false;
    uint64_t since = 0;
    // Waits ahead that are short, since this client's reports didn't show an
    // earlier deletion in time.
    int hasty = 0;
    // Waiting for a commit instead: a report shows it once the text before
    // the cursor ends with it. A key release says nothing then.
    std::string shows;
    // A report showed the client is done.
    bool done = false;
    // A report didn't match the expected text. A later one may still confirm
    // the deletion, but the wait is cut to that of a client without reports.
    bool doubted = false;
    // The key pressed when the wait began.
    uint32_t key = 0;
    // Tells a timer of an earlier wait from the current one.
    uint64_t generation = 0;
    // What the last deletion left and deleted, and the text committed after
    // it, until a report tells whether the client's reports show deletions.
    std::string wasLeft;
    std::string wasThere;
    std::string added;
    uint64_t ended = 0;
    // They don't (a terminal's hidden text field only grows), so there is
    // nothing to wait for. Forgotten when focus leaves the field.
    bool mute = false;
};

class State : public fcitx::InputContextProperty {
public:
    State() : session(prism_session_new()) {}
    ~State() override { prism_session_free(session); }
    State(const State &) = delete;
    State &operator=(const State &) = delete;

    PrismSession *session;
    // The field this belongs to, known from its first key on.
    fcitx::InputContext *ic = nullptr;
    // Commits we caused that must not count as typed text.
    std::deque<std::string> ignore;
    bool replaying = false;
    // The key we are sending, as the input method it goes to reads it.
    fcitx::Key sent;
    // Text committed by queued keys since the client's last report. The next
    // deletion may cover it.
    std::string unreported;
    // Keys held down, as the input method pairs a press with its release
    // (`keyId`): a chord keyboard's engine reads which keys are down.
    std::vector<fcitx::Key> down;
    // The client's last surrounding text report.
    std::string lastText;
    unsigned int lastCursor = 0;
    bool reported = false;
    // A report placed the cursor outside the current word. `settleMove` resets
    // the session unless a later report puts it back.
    bool moved = false;
    // When the last key was pressed, in microseconds on CLOCK_MONOTONIC.
    uint64_t lastKey = 0;
    // The last modifier pressed, cleared by any other key, and when it was
    // pressed. It may be a switch key, which acts on release.
    fcitx::Key modifier;
    uint64_t modifierAt = 0;
    // Capability flags last written to the debug log.
    uint64_t loggedCaps = 0;
    AfterKeys after;
    // Presses that came during that wait, as they came from the client: a
    // key handled sooner would reach the client before the word it follows.
    std::vector<fcitx::Key> waiting;
    // Those are being typed now; they are no longer pressed for the first time.
    bool typingWaiting = false;
    // The last text committed since the wait ended.
    std::string committed;
    // A space was typed; learn the word pair before it once the client reports it.
    bool learnPending = false;
    // Text before the cursor when a pair was last learned, so a late report
    // of the same text doesn't count it twice.
    std::string lastLearned;
    // The last key could have selected text (Shift+Home, Ctrl+A), which
    // some clients (Zen) don't report.
    bool selecting = false;
    // Converts the current word when typing pauses.
    std::unique_ptr<fcitx::EventSourceTime> pauseTimer;
    // Presses held back for a combo, as they came from the client.
    std::vector<fcitx::Key> comboKeys;
    std::unique_ptr<fcitx::EventSourceTime> comboTimer;
    // Tells a timer of earlier combo keys from the current one.
    uint64_t comboGeneration = 0;
    // The key being handled has already waited for a combo.
    bool comboDone = false;
    // The language key after a sure conversion, until it is pressed again or
    // something else comes.
    // No key when a block of an automation stands for it.
    bool switchWaits = false;
    fcitx::Key switchKey;
    std::unique_ptr<fcitx::EventSourceTime> switchTimer;
    // It is on its way to fcitx5 now.
    bool switchPasses = false;
    // When the language key switched right after a sure conversion, and the
    // mode before: a second press soon after undoes both.
    uint64_t switchedAt = 0;
    uint32_t switchedFrom = 0;
};

// Next-word suggestions shown after a space and a pause.
struct Suggestions {
    fcitx::TrackableObjectReference<fcitx::InputContext> ic;
    std::vector<std::string> words;
    // The text before the cursor they follow.
    std::string before;
    fcitx::KeyList accept;
    std::string acceptName;
};

struct PendingAi {
    fcitx::TrackableObjectReference<fcitx::InputContext> ic;
    std::string source;
    std::string original;
    unsigned int cursor = 0;
    unsigned int anchor = 0;
    std::string result;
    // The field reported its text, and the line at the cursor is empty with
    // nothing selected: an instruction there asks for new text.
    bool emptyLine = false;
    // The result goes in at the cursor and replaces nothing.
    bool insert = false;
};

// The line around the cursor: its text and the chars before and after the cursor.
struct LineSpan {
    std::string text;
    int before = 0;
    int after = 0;
};

// Switches shown in fcitx5's addon settings. Values live in Prism Type's own
// config file, so fcitx5's config folder stays untouched.
class PrismTypeConfig : public fcitx::Configuration {
public:
    explicit PrismTypeConfig(const std::string &gui)
        : settings{this, "Settings", "Open Prism Type settings", gui} {}
    const char *typeName() const override { return "PrismTypeConfig"; }

    fcitx::Option<bool> enabled{this, "Enabled", "Enable Prism Type", true};
    fcitx::Option<bool> conversion{this, "Conversion", "Auto-conversion", false};
    fcitx::Option<bool> assistant{this, "Assistant", "Writing assistant", false};
    fcitx::ExternalOption settings;
};

// An automation shown in the input method's candidate window.
struct InlineRun {
    // Instruction: the automation asks for text (an instruction), typed
    // through the input method, whose commits we take.
    enum class Stage { Hidden, Palette, Instruction, Running, Result };
    Stage stage = Stage::Hidden;
    fcitx::TrackableObjectReference<fcitx::InputContext> ic;
    int cursor = 0;
    uint64_t id = 0;
    std::string preset;
    uint32_t output = 0;
    bool failed = false;
    // Enter was pressed while the automation ran: its result is taken at once.
    bool takeWhenDone = false;
    PendingAi pending;
    // The automations the palette lists.
    std::vector<std::string> presets;
    std::string instruction;
    // What the block that asks says it asks for.
    std::string hint;
    // The values the run starts with, as JSON (prism_engine_start_values).
    std::string values;
    // What was typed before ↑ brought back earlier instructions, and how
    // far back the one shown is (-1: the typed one).
    std::string draft;
    int recall = -1;
    // The field showed the input method's preedit before the instruction
    // took it into the panel.
    bool preeditWasEnabled = true;
};

// An automation started by a key that went on to the program, or by a
// program's focus. The person goes on typing, so nothing shows until it is
// done and no key ends it.
struct BackgroundRun {
    std::string preset;
    PendingAi pending;
    std::string values;
    // Set for a program's trigger: the answer goes to whichever of the
    // program's fields has focus then.
    std::string program;
};

class PrismType : public fcitx::AddonInstance {
public:
    explicit PrismType(fcitx::Instance *instance);
    ~PrismType() override;

    void reloadConfig() override;
    const fcitx::Configuration *getConfig() const override;
    void setConfig(const fcitx::RawConfig &raw) override;

private:
    static constexpr int kInactive = -1;

    void onKey(fcitx::KeyEvent &event);
    // The hotkey whose key was pressed and whose conditions hold, or -1.
    int findHotkey(const fcitx::KeyEvent &event, int profile);
    void runHotkey(fcitx::KeyEvent &event, const std::string &action);
    // The PRISM_* language of the active input method, or -1.
    int32_t languageOf(fcitx::InputContext *ic);
    // The variables a run started here begins with, and the typed ones.
    std::string startValues(fcitx::InputContext *ic, const std::string &typed = {});
    // The PRISM_* language of the active input method, or kInactive.
    int modeOf(fcitx::InputContext *ic);
    bool isLanguageKey(const fcitx::Key &key) const;
    // That key, or a shortcut that stands for it.
    bool isSwitchKey(const fcitx::KeyEvent &event);
    bool switchesOnRelease(const fcitx::KeyEvent &event, State *state);
    bool refused(fcitx::InputContext *ic, State *state, const PrismAction &action);
    // Returns true when it holds back `passed`, the key that caused the
    // action, to send it after the action's text.
    bool apply(fcitx::InputContext *ic, State *state, const PrismAction &action,
               const fcitx::Key *passed = nullptr);
    // Sends a key through the input method again, or to the client if no
    // input method takes it.
    // The key that types `physical` for the input method of `lang`.
    fcitx::Key keyFor(uint32_t lang, char physical) const;
    void resend(fcitx::InputContext *ic, State *state, const fcitx::Key &key);
    void switchTo(fcitx::InputContext *ic, uint32_t lang);
    void startInputMethod(fcitx::InputContext *ic);
    void selectLanguageLater(fcitx::InputContext *ic, int lang);
    // Both return true when they forwarded keys.
    bool deleteBefore(fcitx::InputContext *ic, int chars, const std::string &expect,
                      bool droppedPreedit);
    bool deleteAround(fcitx::InputContext *ic, int before, int after, bool ascii);
    // Runs `work` once the client has applied the keys just forwarded to
    // delete `before` chars before the cursor and `after` chars after it.
    // `expect` is the text those before it are, when known.
    void afterKeys(fcitx::InputContext *ic, State *state, int before, int after,
                   std::function<void()> work, const std::string &expect = "");
    void typeWaitingKeys(State *state);
    void askForReport(fcitx::InputContext *ic, State *state);
    void learnMute(fcitx::InputContext *ic, State *state);
    void afterCommit(State *state, const std::string &text, std::function<void()> work);
    void waitForSecondSwitch(fcitx::InputContext *ic, State *state, const fcitx::Key &key);
    // The language key was pressed; true when that was not a plain switch.
    bool onSwitchKey(fcitx::InputContext *ic, State *state, const fcitx::Key &key);
    // The same from a block of an automation.
    void pressSwitchKey(fcitx::InputContext *ic);
    // The language key was pressed once.
    void finishSwitch(fcitx::InputContext *ic, State *state);
    void flushAfterKeys(State *state, const char *why);
    void flushSoon(fcitx::InputContext *ic, State *state, const char *why);
    void settleMove(fcitx::InputContext *ic, State *state);
    void commit(fcitx::InputContext *ic, State *state, const std::string &text);
    void replay(fcitx::InputContext *ic, State *state, const std::string &keys, uint32_t lang);
    void replayChords(fcitx::InputContext *ic, State *state, const std::string &keys);
    void releaseHeld(fcitx::InputContext *ic, State *state);
    std::string preeditText(fcitx::InputContext *ic) const;
    // Commits the preedit before an automation reads or inserts text. Returns
    // the committed text.
    std::string commitPreedit(fcitx::InputContext *ic, State *state);
    // Captures the text an automation works on. The preedit is left alone
    // while the user is still `typing`.
    PendingAi capture(fcitx::InputContext *ic, bool typing = false);
    void startAi(fcitx::InputContext *ic, const std::string &preset,
                 const std::string &result = {}, const std::string &instruction = {},
                 const std::string &values = {});
    // Starts an automation, or with "" the palette, in the panel or the
    // window.
    void start(fcitx::InputContext *ic, const std::string &preset,
               const std::string &instruction = {}, const std::string &typed = {});
    void startByKey(fcitx::InputContext *ic, const std::string &preset);
    // Holds back keys that may become a combo; true when it took the key.
    bool handleCombo(fcitx::KeyEvent &event, State *state);
    // What became of the keys held back, once the delay is over or one is
    // let go. True when they started something.
    bool endCombo(fcitx::InputContext *ic, State *state, uint32_t released);
    void runCombo(fcitx::InputContext *ic, State *state);
    // Types the keys held back; returns what was committed for the client
    // itself.
    std::string typeComboKeys(fcitx::InputContext *ic, State *state);
    // Sends a key on as if it came now. `shown` is text just committed that
    // it must follow.
    void typeKey(fcitx::InputContext *ic, State *state, const fcitx::Key &pressed,
                 std::string &shown);
    // Sends a key of ours through the input method; false when it left the key.
    bool send(fcitx::InputContext *ic, State *state, const fcitx::Key &key, bool release);
    void startByProgram(fcitx::InputContext *ic);
    void runInBackground(const std::string &preset, PendingAi pending, const std::string &values,
                         const std::string &program);
    // Opens the panel; `instruction` and `values` are what is known already.
    void startPanel(fcitx::InputContext *ic, const std::string &preset,
                    const std::string &instruction = {}, const std::string &values = {});
    // Runs the automation, or asks for its instruction first.
    void startPreset(fcitx::InputContext *ic, const std::string &preset);
    void runInline(fcitx::InputContext *ic, const std::string &preset);
    bool handleInlineKey(fcitx::KeyEvent &event);
    void askInstruction(fcitx::InputContext *ic, const std::string &preset);
    // Shows the instruction typed so far; `update` asks for a redraw.
    void drawInstruction(fcitx::InputContext *ic, bool update = true);
    // A key the input method left alone while the instruction is typed.
    void instructionKey(fcitx::KeyEvent &event);
    void recallInstruction(fcitx::InputContext *ic, int step);
    // Leaves the instruction stage, the field's preedit back as it was.
    void endInstruction(fcitx::InputContext *ic);
    // Whether keys in `ic` type an instruction for an automation.
    bool instructing(fcitx::InputContext *ic) const;
    // The text before and after the cursor that conversion reads: the
    // instruction while one is typed, else what the field reports.
    std::optional<std::string> beforeCursor(fcitx::InputContext *ic, size_t chars = 200) const;
    std::string afterCursor(fcitx::InputContext *ic) const;
    void processInlineUpdates();
    void finishBackground(BackgroundRun run, uint32_t kind, uint32_t output,
                          const std::string &text);
    void showResult(fcitx::InputContext *ic);
    void insertAtCursor(fcitx::InputContext *ic, const std::string &text, bool typing);
    void drawPalette(fcitx::InputContext *ic);
    void drawLines(fcitx::InputContext *ic, const std::string &title, const std::string &hint);
    void closeInline();
    void takeInline(fcitx::InputContext *ic);
    std::string runningHint() const;
    void processAiReplies();
    void applyAi(fcitx::InputContext *ic, PendingAi &pending);
    void startCommand(fcitx::InputContext *ic, uint64_t run);
    // A note at the cursor, until the next key or for `us`.
    void showInfo(fcitx::InputContext *ic, const std::string &message, uint64_t us = 1000000);
    // A sentence to read there: it stays longer.
    void showText(fcitx::InputContext *ic, const std::string &text);
    void endInfo();
    void showHintAfterKey(fcitx::InputContext *ic, const std::string &text);
    void showModeLater(fcitx::InputContext *ic);
    void debugLog(const std::string &message);
    void copyToClipboard(const std::string &text);
    void loadHotkeys();
    void scheduleSuggestions(fcitx::InputContext *ic, State *state);
    void showSuggestions(fcitx::InputContext *ic, const std::string &before);
    void hideSuggestions();
    bool handleSuggestionKey(fcitx::KeyEvent &event);
    void insertSuggestion(fcitx::InputContext *ic, size_t index);
    void learnPair(fcitx::InputContext *ic, State *state);
    void schedulePause(fcitx::InputContext *ic, State *state);

    fcitx::AddonInstance *clipboard();

    fcitx::Instance *instance_;
    // Our own: older fcitx5 (5.1.7 in Ubuntu 24.04) has no Instance::eventDispatcher.
    fcitx::EventDispatcher dispatcher_;
    // Keeps a note shown, or on older fcitx5 clears it: there it is the line
    // `info_` of the panel at `infoAt_`.
    std::unique_ptr<fcitx::EventSourceTime> infoTimer_;
    std::string info_;
    fcitx::TrackableObjectReference<fcitx::InputContext> infoAt_;
    PrismEngine *engine_;
    fcitx::FactoryFor<State> factory_;
    std::vector<std::unique_ptr<fcitx::HandlerTableEntry<fcitx::EventHandler>>> handlers_;
    std::unique_ptr<fcitx::EventSourceIO> aiEvent_;
    std::unique_ptr<fcitx::EventSourceTime> applyTimer_;
    struct Hotkey {
        std::string action;
        fcitx::KeyList keys;
        int profile;
        // The key goes on to the program too.
        bool passes;
    };
    std::vector<Hotkey> hotkeys_;
    // The field's key rule keys, parsed once.
    std::string ruleKeysText_;
    fcitx::KeyList ruleKeys_;
    std::unordered_map<uint64_t, PendingAi> pending_;
    std::vector<PendingAi> waiting_;
    InlineRun inline_;
    std::unordered_map<uint64_t, BackgroundRun> background_;
    Suggestions suggest_;
    std::unique_ptr<fcitx::EventSourceTime> suggestTimer_;
    mutable std::unique_ptr<PrismTypeConfig> config_;
    // Input method names by PRISM_* language.
    std::string ims_[3];
    // The layouts fcitx5 gives the Hangul and Kana input methods.
    std::string imLayouts_[3];
    uint32_t langs_ = 0;
    bool switching_ = false;
    // After an instruction was cancelled, what its input method still
    // commits is dropped until the next key or focus.
    fcitx::TrackableObjectReference<fcitx::InputContext> dropCommits_;
};

class PrismTypeFactory : public fcitx::AddonFactory {
public:
    fcitx::AddonInstance *create(fcitx::AddonManager *manager) override {
        return new PrismType(manager->instance());
    }
};

} // namespace prismtype

#endif
