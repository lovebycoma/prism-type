// fcitx5 addon for Prism Type. It only translates fcitx5 events into calls to
// the Rust engine (libprism_fcitx) and applies the actions it returns.

#include "prismtype.h"

#include <algorithm>
#include <cstdio>
#include <optional>

#include <clipboard_public.h>
#include <fcitx-utils/capabilityflags.h>
#include <fcitx-utils/log.h>
#include <fcitx-utils/utf8.h>
#include <fcitx/candidatelist.h>
#include <fcitx/globalconfig.h>
#include <fcitx/inputcontextmanager.h>
#include <fcitx/inputmethodentry.h>
#include <fcitx/inputmethodgroup.h>
#include <fcitx/inputmethodmanager.h>
#include <fcitx/inputpanel.h>
#include <fcitx/surroundingtext.h>

namespace prismtype {

using namespace fcitx;

namespace {

// evdev keycode -> US QWERTY character without and with Shift.
struct PhysicalKey {
    int code;
    char lower;
    char upper;
};

constexpr PhysicalKey kKeys[] = {
    {2, '1', '!'},   {3, '2', '@'},   {4, '3', '#'},   {5, '4', '$'},   {6, '5', '%'},
    {7, '6', '^'},   {8, '7', '&'},   {9, '8', '*'},   {10, '9', '('},  {11, '0', ')'},
    {12, '-', '_'},  {13, '=', '+'},  {15, '\t', '\t'}, {16, 'q', 'Q'}, {17, 'w', 'W'},
    {18, 'e', 'E'},  {19, 'r', 'R'},  {20, 't', 'T'},  {21, 'y', 'Y'},  {22, 'u', 'U'},
    {23, 'i', 'I'},  {24, 'o', 'O'},  {25, 'p', 'P'},  {26, '[', '{'},  {27, ']', '}'},
    {28, '\n', '\n'}, {30, 'a', 'A'}, {31, 's', 'S'},  {32, 'd', 'D'},  {33, 'f', 'F'},
    {34, 'g', 'G'},  {35, 'h', 'H'},  {36, 'j', 'J'},  {37, 'k', 'K'},  {38, 'l', 'L'},
    {39, ';', ':'},  {40, '\'', '"'}, {41, '`', '~'},  {43, '\\', '|'}, {44, 'z', 'Z'},
    {45, 'x', 'X'},  {46, 'c', 'C'},  {47, 'v', 'V'},  {48, 'b', 'B'},  {49, 'n', 'N'},
    {50, 'm', 'M'},  {51, ',', '<'},  {52, '.', '>'},  {53, '/', '?'},  {57, ' ', ' '},
    {96, '\n', '\n'},
};

constexpr int kXkbOffset = 8;

// How long after a key the client's reports still count as its echo.
constexpr uint64_t kKeyEchoUsec = 100000;
// Typing that goes on after this long shows the input mode again.
constexpr uint64_t kModeIdleUsec = 10000000;

// `key()` is normalized and drops Shift from printable keys, so read
// modifiers from the raw key.
uint32_t physicalChar(const Key &raw, const Key &key) {
    const bool shift = raw.states().test(KeyState::Shift);
    const bool caps = raw.states().test(KeyState::CapsLock);
    const int code = raw.code() - kXkbOffset;
    for (const auto &k : kKeys) {
        if (k.code == code) {
            const bool letter = k.lower >= 'a' && k.lower <= 'z';
            return (shift != (letter && caps)) ? k.upper : k.lower;
        }
    }
    // Some frontends send no keycode. Assume the keysym is QWERTY then.
    if (raw.code() == 0) {
        auto sym = key.sym();
        if (sym >= 0x20 && sym <= 0x7e) {
            return static_cast<uint32_t>(sym);
        }
        if (sym == FcitxKey_Return || sym == FcitxKey_KP_Enter) {
            return '\n';
        }
        if (sym == FcitxKey_Tab) {
            return '\t';
        }
    }
    return 0;
}

// What pairs a key's press with its release, as fcitx5-semoe counts it.
uint32_t keyId(const Key &raw) {
    return raw.code() ? static_cast<uint32_t>(raw.code())
                      : 0x80000000U | static_cast<uint32_t>(raw.sym());
}

// `typed` is the character the key types for the input method it goes to.
Key keyForPhysical(char c, uint32_t typed) {
    for (const auto &k : kKeys) {
        if (k.lower == c || k.upper == c) {
            KeyStates states;
            if (k.upper == c && k.lower != c) {
                states |= KeyState::Shift;
            }
            return Key(Key::keySymFromUnicode(typed), states, k.code + kXkbOffset);
        }
    }
    return Key(Key::keySymFromUnicode(typed));
}

// Romaji input methods read the keysym, so Kana replays typed characters.
Key keyForTyped(char c) {
    switch (c) {
    case '\n':
        return Key(FcitxKey_Return);
    case '\t':
        return Key(FcitxKey_Tab);
    default:
        return Key(Key::keySymFromUnicode(static_cast<unsigned char>(c)));
    }
}

// How long to wait for a client to report that it applied forwarded keys.
constexpr uint64_t kAfterKeysUsec = 100000;
// The same for a client whose reports will show it: only a busy one takes
// longer than a moment.
constexpr uint64_t kAfterKeysReportedUsec = 400000;
// After a wait that long, how many reports must show their deletion in time
// before the client is waited for so long again.
constexpr int kHastyWaits = 3;
// The same for a client known never to show a deletion: the keys only have to
// reach it before the text that follows.
constexpr uint64_t kAfterKeysMuteUsec = 25000;
// When to ask a client that hasn't reported a deletion by itself, and how
// often while its answer doesn't show it.
constexpr uint64_t kAskUsec = 12000;
constexpr uint64_t kAskAgainUsec = 8000;
// Two presses of the switch key within this time count as a double press.
constexpr uint64_t kSecondSwitchUsec = 300000;
// A modifier held longer than this doesn't count as the switch key (fcitx5's
// default).
constexpr uint64_t kModifierSwitchUsec = 250000;

bool isAscii(const std::string &text) {
    return std::all_of(text.begin(), text.end(),
                       [](char c) { return static_cast<unsigned char>(c) < 0x80; });
}

// Keys that move the cursor out of the word being typed.
bool isMovementKey(const Key &key) {
    switch (key.sym()) {
    case FcitxKey_Home:
    case FcitxKey_End:
    case FcitxKey_Left:
    case FcitxKey_Right:
    case FcitxKey_Up:
    case FcitxKey_Down:
    case FcitxKey_Page_Up:
    case FcitxKey_Page_Down:
    case FcitxKey_Tab:
        return true;
    default:
        return false;
    }
}

// Keys that paste: Ctrl+V, Ctrl+Shift+V (terminals), and Shift+Insert.
bool isPasteKey(const Key &key) {
    const auto states = key.states() & KeyStates{KeyState::Ctrl, KeyState::Shift, KeyState::Alt,
                                                 KeyState::Super, KeyState::Hyper};
    if (key.sym() == FcitxKey_Insert) {
        return states == KeyStates{KeyState::Shift};
    }
    return (key.sym() == FcitxKey_v || key.sym() == FcitxKey_V) &&
           (states == KeyStates{KeyState::Ctrl} ||
            states == KeyStates{KeyState::Ctrl, KeyState::Shift});
}

// Keys that select text: Shift with a movement key, or Ctrl+A.
bool isSelectionKey(const Key &key) {
    const auto states = key.states();
    if (states.test(KeyState::Ctrl) && (key.sym() == FcitxKey_a || key.sym() == FcitxKey_A)) {
        return true;
    }
    if (!states.test(KeyState::Shift)) {
        return false;
    }
    switch (key.sym()) {
    case FcitxKey_Home:
    case FcitxKey_End:
    case FcitxKey_Left:
    case FcitxKey_Right:
    case FcitxKey_Up:
    case FcitxKey_Down:
    case FcitxKey_Page_Up:
    case FcitxKey_Page_Down:
    case FcitxKey_KP_Home:
    case FcitxKey_KP_End:
    case FcitxKey_KP_Left:
    case FcitxKey_KP_Right:
    case FcitxKey_KP_Up:
    case FcitxKey_KP_Down:
        return true;
    default:
        return false;
    }
}

std::optional<LineSpan> currentLine(InputContext *ic) {
    const auto &surrounding = ic->surroundingText();
    if (!ic->capabilityFlags().test(CapabilityFlag::SurroundingText) || !surrounding.isValid()) {
        return std::nullopt;
    }
    const auto &text = surrounding.text();
    const auto cursorChars = std::min<size_t>(surrounding.cursor(), utf8::length(text));
    const auto cursor = static_cast<size_t>(utf8::nextNChar(text.begin(), cursorChars) - text.begin());
    const auto newline = cursor == 0 ? std::string::npos : text.rfind('\n', cursor - 1);
    const size_t start = newline == std::string::npos ? 0 : newline + 1;
    const size_t end = std::min(text.find('\n', cursor), text.size());
    LineSpan span;
    span.text = text.substr(start, end - start);
    span.before = static_cast<int>(utf8::length(text.begin() + start, text.begin() + cursor));
    span.after = static_cast<int>(utf8::length(text.begin() + cursor, text.begin() + end));
    return span;
}

// How many characters before the cursor to compare with a report, and how many
// the engine reads at the start of a word (`DOC_CHARS`).
constexpr size_t kNearChars = 200;
constexpr size_t kDocumentChars = 3000;

// The last `chars` characters before the cursor, if the client reports them
// and nothing is selected.
std::optional<std::string> textBeforeCursor(InputContext *ic, size_t chars = kNearChars) {
    const auto &surrounding = ic->surroundingText();
    if (!ic->capabilityFlags().test(CapabilityFlag::SurroundingText) || !surrounding.isValid() ||
        surrounding.cursor() != surrounding.anchor()) {
        return std::nullopt;
    }
    const auto &text = surrounding.text();
    const size_t cursor = std::min<size_t>(surrounding.cursor(), utf8::length(text));
    const auto start = utf8::nextNChar(text.begin(), cursor - std::min(cursor, chars));
    const auto end = utf8::nextNChar(text.begin(), cursor);
    return std::string(start, end);
}

// The rest of the line after the cursor, as far as the client reports it.
std::string textAfterCursor(InputContext *ic) {
    const auto &surrounding = ic->surroundingText();
    if (!ic->capabilityFlags().test(CapabilityFlag::SurroundingText) || !surrounding.isValid()) {
        return {};
    }
    const auto &text = surrounding.text();
    const size_t length = utf8::length(text);
    const size_t cursor = std::min<size_t>(surrounding.cursor(), length);
    if (cursor >= length) {
        return {};
    }
    const auto start = utf8::nextNChar(text.begin(), cursor);
    return std::string(start, std::find(start, text.end(), '\n'));
}

// What the field is for, as rules match it.
uint64_t capsOf(InputContext *ic) { return ic->capabilityFlags().toInteger(); }

bool isPrivateField(InputContext *ic) {
    const auto caps = ic->capabilityFlags();
    return caps.test(CapabilityFlag::Password) || caps.test(CapabilityFlag::Sensitive);
}

// A suggestion that can also be clicked.
class SuggestionWord : public CandidateWord {
public:
    SuggestionWord(Text text, std::function<void(InputContext *)> pick)
        : CandidateWord(std::move(text)), pick_(std::move(pick)) {}
    void select(InputContext *ic) const override { pick_(ic); }

private:
    std::function<void(InputContext *)> pick_;
};

} // namespace

PrismType::PrismType(Instance *instance)
    : instance_(instance), engine_(prism_engine_new()),
      factory_([](InputContext &) { return new State; }) {
    instance_->inputContextManager().registerProperty("prismTypeState", &factory_);
    dispatcher_.attach(&instance_->eventLoop());
    loadHotkeys();

    handlers_.emplace_back(instance_->watchEvent(
        EventType::InputContextKeyEvent, EventWatcherPhase::PreInputMethod,
        [this](Event &event) { onKey(static_cast<KeyEvent &>(event)); }));

    handlers_.emplace_back(instance_->watchEvent(
        EventType::InputContextKeyEvent, EventWatcherPhase::PostInputMethod,
        [this](Event &event) { instructionKey(static_cast<KeyEvent &>(event)); }));

    // Input methods redraw the panel as they compose; the instruction line
    // stays on top of what they draw.
    handlers_.emplace_back(instance_->watchEvent(
        EventType::InputContextUpdateUI, EventWatcherPhase::PreInputMethod, [this](Event &event) {
            auto &update = static_cast<InputContextUpdateUIEvent &>(event);
            auto *ic = update.inputContext();
            if (update.component() == UserInterfaceComponent::InputPanel && instructing(ic)) {
                drawInstruction(ic, false);
            }
        }));

    handlers_.emplace_back(instance_->watchEvent(
        EventType::InputContextCommitString, EventWatcherPhase::PreInputMethod,
        [this](Event &event) {
            auto &commit = static_cast<CommitStringEvent &>(event);
            auto *ic = commit.inputContext();
            // Our question for a report (`askForReport`).
            if (commit.text().empty()) {
                return;
            }
            // What the input method commits while an instruction is typed
            // is the instruction; an accepted commit never reaches the
            // client. Conversion counts it all the same.
            if (instructing(ic)) {
                inline_.instruction += commit.text();
                inline_.recall = -1;
                commit.accept();
                drawInstruction(ic);
            } else if (dropCommits_.get() == ic) {
                debugLog("ai: dropped what the input method held for the instruction");
                commit.accept();
                return;
            }
            auto *state = ic->propertyFor(&factory_);
            if (prism_engine_debug(engine_)) {
                debugLog("commit \"" + commit.text() + "\"");
            }
            state->unreported += commit.text();
            if (!state->after.run && !state->after.wasThere.empty() && state->after.added.empty()) {
                state->after.added = commit.text();
            }
            if (!state->ignore.empty() && state->ignore.front() == commit.text()) {
                state->ignore.pop_front();
                return;
            }
            prism_session_committed(state->session, commit.text().c_str());
        }));

    auto resetOn = [this](EventType type, std::string name) {
        handlers_.emplace_back(instance_->watchEvent(
            type, EventWatcherPhase::PreInputMethod, [this, name](Event &event) {
                if (switching_) {
                    debugLog("ignored " + name + " during our switch");
                    return;
                }
                auto *ic = static_cast<InputContextEvent &>(event).inputContext();
                debugLog("reset: " + name);
                auto *state = ic->propertyFor(&factory_);
                prism_session_reset(state->session);
                state->learnPending = false;
                if (inline_.stage != InlineRun::Stage::Hidden && inline_.ic.get() == ic) {
                    closeInline();
                }
                if (suggest_.ic.get() == ic) {
                    hideSuggestions();
                }
            }));
    };
    handlers_.emplace_back(instance_->watchEvent(
        EventType::InputContextFocusOut, EventWatcherPhase::PreInputMethod, [this](Event &event) {
            auto *ic = static_cast<InputContextEvent &>(event).inputContext();
            auto *state = ic->propertyFor(&factory_);
            if (prism_combo_clear(state->session)) {
                typeComboKeys(ic, state);
            }
            finishSwitch(ic, state);
            // Nothing waits past the field it was typed in.
            while (state->after.run) {
                flushAfterKeys(state, "focus out");
            }
            // The next field may be another one in the same program.
            state->after.mute = false;
            state->after.wasThere.clear();
            state->after.added.clear();
        }));
    resetOn(EventType::InputContextFocusOut, "focus out");
    resetOn(EventType::InputContextReset, "client reset");

    // A report with the same text but another cursor position means the user
    // moved the cursor; typing and our own edits change the text. This holds
    // even for clients that report the cursor in the wrong unit. VSCodium
    // rewrites its text and then moves the cursor after every key, so moves
    // right after a key don't count; nobody clicks that fast.
    handlers_.emplace_back(instance_->watchEvent(
        EventType::InputContextSurroundingTextUpdated, EventWatcherPhase::PreInputMethod,
        [this](Event &event) {
            auto *ic = static_cast<InputContextEvent &>(event).inputContext();
            auto *state = ic->propertyFor(&factory_);
            const auto &surrounding = ic->surroundingText();
            if (!surrounding.isValid()) {
                state->reported = false;
                return;
            }
            const bool moved = state->reported && surrounding.text() == state->lastText &&
                               surrounding.cursor() != state->lastCursor;
            const bool afterKey = now(CLOCK_MONOTONIC) - state->lastKey < kKeyEchoUsec;
            if (prism_session_in_place(state->session, textBeforeCursor(ic).value_or("").c_str(),
                                       preeditText(ic).c_str())) {
                state->moved = false;
            } else if (moved && !switching_ && !afterKey) {
                // A busy editor may report cursor moves late, so keep the
                // current word until the next key in case the cursor comes
                // back.
                state->moved = true;
                if (!prism_session_typing(state->session)) {
                    settleMove(ic, state);
                }
            } else if (moved) {
                debugLog("cursor moved right after a key; kept");
            }
            if (prism_engine_debug(engine_)) {
                const auto &text = surrounding.text();
                const auto cursor = std::min<size_t>(surrounding.cursor(), utf8::length(text));
                const auto end = utf8::nextNChar(text.begin(), cursor);
                const auto start = utf8::nextNChar(text.begin(), cursor - std::min<size_t>(cursor, 16));
                debugLog("surrounding cursor=" + std::to_string(surrounding.cursor()) +
                         " anchor=" + std::to_string(surrounding.anchor()) + " length=" + std::to_string(utf8::length(text)) + " before=\"" +
                         std::string(start, end) + "\"");
            }
            state->lastText = surrounding.text();
            state->lastCursor = surrounding.cursor();
            state->reported = true;
            if (textBeforeCursor(ic).value_or("").ends_with(state->unreported)) {
                state->unreported.clear();
            }
            learnPair(ic, state);
            learnMute(ic, state);
            const auto &after = state->after;
            const char *why = nullptr;
            if (after.run && !after.shows.empty()) {
                const auto &text = surrounding.text();
                const auto cursor = std::min<size_t>(surrounding.cursor(), utf8::length(text));
                const std::string before(text.begin(), utf8::nextNChar(text.begin(), cursor));
                if (before.size() >= after.shows.size() &&
                    before.compare(before.size() - after.shows.size(), after.shows.size(),
                                   after.shows) == 0) {
                    why = "the client committed";
                }
            } else if (after.run && after.known && surrounding.text() != after.reported) {
                const auto text = textBeforeCursor(ic);
                const uint32_t shown =
                    text && !after.expect.empty()
                        ? prism_deletion(after.left.c_str(), after.expect.c_str(), text->c_str(), after.ahead)
                        : PRISM_DELETION_PENDING;
                const bool shorter = after.byCursor
                                         ? surrounding.cursor() <= after.cursor
                                         : utf8::length(surrounding.text()) <= after.length;
                if (shown == PRISM_DELETION_DONE || (shorter && !after.ahead)) {
                    why = "the client deleted";
                    state->after.mute = false;
                    state->after.hasty = std::max(0, after.hasty - 1);
                } else if (shown == PRISM_DELETION_UNKNOWN && !after.doubted && !after.mute) {
                    debugLog("the client reports something else");
                    state->after.doubted = true;
                    state->after.timer->setTime(
                        std::max(now(CLOCK_MONOTONIC), after.since + kAfterKeysUsec));
                }
            }
            if (why) {
                flushSoon(ic, state, why);
            }
        }));

    handlers_.emplace_back(instance_->watchEvent(
        EventType::InputContextFocusIn, EventWatcherPhase::PreInputMethod, [this](Event &event) {
            auto *ic = static_cast<InputContextEvent &>(event).inputContext();
            debugLog("reset: focus in, program=\"" + ic->program() + "\"");
            dropCommits_ = {};
            prism_session_focus_in(ic->propertyFor(&factory_)->session);
            prism_engine_reload_if_changed(engine_);
            loadHotkeys();
            startInputMethod(ic);
            startByProgram(ic);
            showModeLater(ic);
            if (waiting_.empty()) {
                return;
            }
            // Give the client a moment to restore its selection after refocusing.
            applyTimer_ = instance_->eventLoop().addTimeEvent(
                CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + 150000, 0,
                [this](EventSourceTime *, uint64_t) {
                    std::vector<PendingAi> later;
                    for (auto &pending : waiting_) {
                        auto *target = pending.ic.get();
                        if (target && target->hasFocus()) {
                            applyAi(target, pending);
                        } else if (target) {
                            later.push_back(std::move(pending));
                        }
                    }
                    waiting_ = std::move(later);
                    return true;
                });
        }));

    handlers_.emplace_back(instance_->watchEvent(
        EventType::InputContextSwitchInputMethod, EventWatcherPhase::PreInputMethod,
        [this](Event &event) {
            if (switching_) {
                return;
            }
            auto &switched = static_cast<InputContextSwitchInputMethodEvent &>(event);
            auto *ic = switched.inputContext();
            // A program (fcitx5-remote, the tray menu) switches with Other.
            const auto reason = switched.reason();
            const bool byKey = reason == InputMethodSwitchedReason::Trigger ||
                               reason == InputMethodSwitchedReason::AltTrigger ||
                               reason == InputMethodSwitchedReason::Enumerate ||
                               reason == InputMethodSwitchedReason::Activate ||
                               reason == InputMethodSwitchedReason::Deactivate;
            debugLog(byKey ? "manual input method switch" : "input method switched by a program");
            auto *state = ic->propertyFor(&factory_);
            // The mode was chosen another way meanwhile.
            if (!byKey) {
                state->switchedAt = 0;
            }
            state->switchWaits = false;
            state->switchTimer.reset();
            prism_session_mode_switched(state->session, byKey);
        }));

    aiEvent_ = instance_->eventLoop().addIOEvent(
        prism_engine_event_fd(engine_), IOEventFlag::In,
        [this](EventSourceIO *, int, IOEventFlags) {
            processAiReplies();
            processInlineUpdates();
            return true;
        });
}

PrismType::~PrismType() {
    suggestTimer_.reset();
    handlers_.clear();
    aiEvent_.reset();
    applyTimer_.reset();
    prism_engine_free(engine_);
}

const Configuration *PrismType::getConfig() const {
    if (!config_) {
        config_ = std::make_unique<PrismTypeConfig>(prism_engine_gui_path(engine_));
    }
    bool enabled = true;
    bool conversion = true;
    bool assistant = true;
    prism_engine_reload_if_changed(engine_);
    prism_engine_switches(engine_, &enabled, &conversion, &assistant);
    config_->enabled.setValue(enabled);
    config_->conversion.setValue(conversion);
    config_->assistant.setValue(assistant);
    return config_.get();
}

void PrismType::setConfig(const RawConfig &raw) {
    getConfig();
    config_->load(raw, true);
    prism_engine_set_switches(engine_, *config_->enabled, *config_->conversion,
                              *config_->assistant);
    loadHotkeys();
}

void PrismType::reloadConfig() {
    prism_engine_reload_if_changed(engine_);
    loadHotkeys();
}

void PrismType::loadHotkeys() {
    hotkeys_.clear();
    const uint32_t count = prism_engine_hotkey_count(engine_);
    for (uint32_t i = 0; i < count; i++) {
        // Key events arrive normalized (Control+g becomes Control+G), so match that.
        KeyList keys;
        for (const auto &key : Key::keyListFromString(prism_engine_hotkey_keys(engine_, i))) {
            keys.push_back(key.normalize());
        }
        hotkeys_.push_back(Hotkey{prism_engine_hotkey_action(engine_, i), std::move(keys),
                                  prism_engine_hotkey_profile(engine_, i),
                                  prism_engine_hotkey_passes(engine_, i)});
    }
}

AddonInstance *PrismType::clipboard() {
    return instance_->addonManager().addon("clipboard", true);
}

// A note at the cursor. Older fcitx5 (5.1.7 in Ubuntu 24.04) has no call for one, so there
// it is a line of the input panel, taken away after a moment.
template <typename I>
static bool showNote(I *instance, InputContext *ic, const std::string &message) {
    if constexpr (requires { instance->showCustomInputMethodInformation(ic, message); }) {
        instance->showCustomInputMethodInformation(ic, message);
        return true;
    } else {
        return false;
    }
}

// How long a short note stays, as fcitx5 shows its own.
constexpr uint64_t kInfoUs = 1000000;

static void clearNote(InputContext *ic, const std::string &message) {
    if (ic && ic->inputPanel().auxUp().toString() == message) {
        ic->inputPanel().setAuxUp(Text());
        ic->updateUserInterface(UserInterfaceComponent::InputPanel);
    }
}

void PrismType::showInfo(InputContext *ic, const std::string &message, uint64_t us) {
    endInfo();
    const bool timed = showNote(instance_, ic, message);
    if (!timed) {
        ic->inputPanel().setAuxUp(Text(message));
        ic->updateUserInterface(UserInterfaceComponent::InputPanel);
        info_ = message;
        infoAt_ = ic->watch();
    } else if (us <= kInfoUs) {
        return;
    }
    // fcitx5 takes its note away after a second, so a longer one is shown
    // again just before that.
    constexpr uint64_t again = kInfoUs * 9 / 10;
    infoTimer_ = instance_->eventLoop().addTimeEvent(
        CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + (timed ? again : us), 0,
        [this, timed, ref = ic->watch(), message, left = us](EventSourceTime *source,
                                                              uint64_t) mutable {
            auto *target = ref.get();
            if (!timed) {
                clearNote(target, message);
                return true;
            }
            left -= again;
            if (target && target->hasFocus()) {
                showNote(instance_, target, message);
                if (left > kInfoUs) {
                    source->setNextInterval(again);
                    source->setOneShot();
                }
            }
            return true;
        });
}

void PrismType::showText(InputContext *ic, const std::string &text) {
    if (!text.empty()) {
        const uint64_t us = kInfoUs * 2 + utf8::length(text) * 60000;
        showInfo(ic, text, std::clamp(us, kInfoUs * 3, kInfoUs * 8));
    }
}

void PrismType::endInfo() {
    infoTimer_.reset();
    clearNote(infoAt_.get(), info_);
    infoAt_.unwatch();
}

void PrismType::copyToClipboard(const std::string &text) {
    if (auto *cb = clipboard()) {
        cb->call<IClipboard::setClipboard>("prism-type", text);
    }
}

// The automation a hotkey's action starts, or "" for the palette.
static std::string presetOf(const std::string &action) {
    static const std::string prefix = "preset:";
    return action.rfind(prefix, 0) == 0 ? action.substr(prefix.size()) : std::string();
}

bool PrismType::isLanguageKey(const Key &key) const {
    return key.sym() == FcitxKey_Hangul || key.sym() == FcitxKey_Zenkaku_Hankaku ||
           key.sym() == FcitxKey_Eisu_toggle ||
           key.checkKeyList(instance_->globalConfig().triggerKeys());
}

// fcitx5 acts on a modifier-only trigger (such as right Alt) when it is
// released without another key having been pressed.
bool PrismType::switchesOnRelease(const KeyEvent &event, State *state) {
    if (!state->modifier.isValid() || !event.origKey().isReleaseOfModifier(state->modifier)) {
        return false;
    }
    const Key alone = std::exchange(state->modifier, Key());
    return now(CLOCK_MONOTONIC) - state->modifierAt < kModifierSwitchUsec &&
           isLanguageKey(alone);
}

bool PrismType::isSwitchKey(const KeyEvent &event) {
    if (isLanguageKey(event.key())) {
        return true;
    }
    auto *ic = event.inputContext();
    const int hotkey =
        findHotkey(event, prism_engine_select(engine_, ic->program().c_str(), capsOf(ic)));
    return hotkey >= 0 && presetOf(hotkeys_[hotkey].action) == PRISM_SWITCH_KEY;
}

int PrismType::modeOf(InputContext *ic) {
    const auto caps = ic->capabilityFlags();
    if (caps.test(CapabilityFlag::Password) || caps.test(CapabilityFlag::Sensitive)) {
        return kInactive;
    }
    if (!prism_engine_active(engine_, ic->program().c_str(), capsOf(ic))) {
        return kInactive;
    }
    const auto *entry = instance_->inputMethodEntry(ic);
    if (!entry) {
        return kInactive;
    }
    auto &manager = instance_->inputMethodManager();
    std::string found[3];
    for (const auto &item : manager.currentGroup().inputMethodList()) {
        const auto *e = manager.entry(item.name());
        if (!e) {
            continue;
        }
        const int lang =
            prism_engine_lang_of_im(engine_, e->uniqueName().c_str(), e->isKeyboard());
        if (lang >= 0 && found[lang].empty()) {
            found[lang] = e->uniqueName();
        }
    }
    const int current =
        prism_engine_lang_of_im(engine_, entry->uniqueName().c_str(), entry->isKeyboard());
    if (current < 0) {
        return kInactive;
    }
    found[current] = entry->uniqueName();
    uint32_t langs = 0;
    for (int i = 0; i < 3; i++) {
        if (!found[i].empty()) {
            langs |= 1u << i;
        }
    }
    // Conversion needs at least two languages to choose from.
    if (__builtin_popcount(langs) < 2) {
        return kInactive;
    }
    if (found[PRISM_LATIN] != ims_[PRISM_LATIN]) {
        prism_engine_set_latin_im(engine_, found[PRISM_LATIN].c_str());
    }
    if (found[PRISM_HANGUL] != ims_[PRISM_HANGUL]) {
        prism_engine_set_hangul_im(engine_, found[PRISM_HANGUL].c_str());
    }
    // fcitx5-hangul maps the characters its layout types to jamo, and mozc
    // reads them as romaji: on a group whose layout is not QWERTY the jamo
    // move with the letters.
    for (const uint32_t lang : {PRISM_HANGUL, PRISM_KANA}) {
        if (found[lang].empty()) {
            continue;
        }
        const auto &layout = manager.currentGroup().layoutFor(found[lang]);
        if (layout != imLayouts_[lang]) {
            imLayouts_[lang] = layout;
            prism_engine_set_im_layout(engine_, lang, layout.c_str());
        }
    }
    if (langs != langs_) {
        langs_ = langs;
        prism_engine_set_langs(engine_, langs);
    }
    for (int i = 0; i < 3; i++) {
        ims_[i] = found[i];
    }
    return current;
}

int32_t PrismType::languageOf(InputContext *ic) {
    const auto *entry = instance_->inputMethodEntry(ic);
    return entry ? prism_engine_lang_of_im(engine_, entry->uniqueName().c_str(),
                                           entry->isKeyboard())
                 : -1;
}

std::string PrismType::startValues(InputContext *ic, const std::string &typed) {
    return prism_engine_start_values(engine_, ic->program().c_str(), capsOf(ic), languageOf(ic),
                                     typed.c_str());
}

int PrismType::findHotkey(const KeyEvent &event, int profile) {
    const Key &key = event.key();
    auto *ic = event.inputContext();
    // Leave our own windows their keys, so shortcut fields can record them.
    if (ic->program() == "prism-type-gui") {
        return -1;
    }
    for (size_t i = 0; i < hotkeys_.size(); i++) {
        const auto &hotkey = hotkeys_[i];
        // Each profile has its own hotkeys; the program's profile decides.
        if (hotkey.profile != profile || hotkey.keys.empty() ||
            !(key.checkKeyList(hotkey.keys) ||
              (hotkey.passes && key.normalize().checkKeyList(hotkey.keys)))) {
            continue;
        }
        if (ic->capabilityFlags().test(CapabilityFlag::Password) ||
            (hotkey.passes && isPrivateField(ic))) {
            return -1;
        }
        if (prism_engine_hotkey_holds(engine_, static_cast<uint32_t>(i), ic->program().c_str(),
                                      capsOf(ic), languageOf(ic))) {
            return static_cast<int>(i);
        }
    }
    return -1;
}

void PrismType::runHotkey(KeyEvent &event, const std::string &action) {
    auto *ic = event.inputContext();
    // The switch key needs what the session knows of the word before.
    if (presetOf(action) != PRISM_SWITCH_KEY) {
        prism_session_reset(ic->propertyFor(&factory_)->session);
    }
    if (action == "toggle_conversion") {
        const bool on = prism_engine_toggle_pause(engine_);
        showInfo(ic, on ? "Prism: auto conversion on" : "Prism: auto conversion paused");
    } else {
        start(ic, presetOf(action));
    }
    event.filterAndAccept();
}

void PrismType::start(InputContext *ic, const std::string &preset, const std::string &instruction,
                      const std::string &typed) {
    if (preset == PRISM_SWITCH_KEY) {
        pressSwitchKey(ic);
        return;
    }
    const std::string values = startValues(ic, typed);
    if (prism_engine_popup_in_panel(engine_, preset.c_str())) {
        startPanel(ic, preset, instruction, values);
    } else {
        startAi(ic, preset, {}, instruction, values);
    }
}

// The key goes on, and typing with it, so the run stays in the background.
// The palette, and one that asks for text, opens once the key is through.
void PrismType::startByKey(InputContext *ic, const std::string &preset) {
    const bool here = preset.empty() || preset == PRISM_SWITCH_KEY;
    if (!here && !prism_engine_preset_asks(engine_, preset.c_str())) {
        runInBackground(preset, capture(ic, true), startValues(ic), {});
        return;
    }
    dispatcher_.schedule([this, ref = ic->watch(), here, preset, values = startValues(ic)]() {
        auto *target = ref.get();
        if (target && target->hasFocus() &&
            prism_engine_select(engine_, target->program().c_str(), capsOf(target)) >= 0) {
            if (here) {
                start(target, preset);
            } else {
                startPanel(target, preset, {}, values);
            }
        }
    });
}

// Once the focus change has settled, a rule's input method included: a
// window that only passes focus on starts nothing.
void PrismType::startByProgram(InputContext *ic) {
    dispatcher_.schedule([this, ref = ic->watch()]() {
        auto *target = ref.get();
        if (!target || !target->hasFocus()) {
            return;
        }
        const char *found = prism_engine_program_trigger(
            engine_, target->program().c_str(), capsOf(target), languageOf(target));
        if (!found) {
            return;
        }
        const std::string preset = found;
        const std::string values = startValues(target);
        debugLog("program trigger: " + preset);
        // It works on no text, whatever is selected.
        PendingAi pending;
        pending.ic = target->watch();
        pending.source = "none";
        if (!prism_engine_preset_asks(engine_, preset.c_str())) {
            runInBackground(preset, std::move(pending), values, target->program());
        } else if (!isPrivateField(target)) {
            closeInline();
            inline_.ic = target->watch();
            inline_.pending = std::move(pending);
            inline_.values = values;
            askInstruction(target, preset);
        }
    });
}

void PrismType::runInBackground(const std::string &preset, PendingAi pending,
                                const std::string &values, const std::string &program) {
    // A key held down doesn't start it over and over.
    for (const auto &[id, run] : background_) {
        if (run.preset == preset) {
            debugLog("ai: " + preset + " still runs");
            return;
        }
    }
    if (program.empty() && pending.original.empty() &&
        prism_engine_preset_needs_text(engine_, preset.c_str())) {
        debugLog("ai: no text for " + preset);
        return;
    }
    const uint64_t id =
        prism_inline_start(engine_, preset.c_str(), pending.original.c_str(), "", values.c_str());
    if (id == 0) {
        return;
    }
    debugLog("ai: " + preset + " runs in the background on " + pending.source);
    background_.emplace(id, BackgroundRun{preset, std::move(pending), values, program});
}

std::string PrismType::preeditText(InputContext *ic) const {
    auto text = ic->inputPanel().clientPreedit().toString();
    if (text.empty()) {
        text = ic->inputPanel().preedit().toString();
    }
    return text;
}

bool PrismType::handleCombo(KeyEvent &event, State *state) {
    auto *ic = event.inputContext();
    const uint32_t physical = physicalChar(event.rawKey(), event.key());
    if (event.isRelease()) {
        if (physical == 0) {
            return false;
        }
        const bool taken = endCombo(ic, state, physical);
        if (taken) {
            event.filterAndAccept();
        }
        return taken;
    }
    const int profile = prism_engine_select(engine_, ic->program().c_str(), capsOf(ic));
    const uint32_t delay = profile < 0 ? 0 : prism_engine_combo_ms(engine_);
    if (delay == 0 && state->comboKeys.empty()) {
        return false;
    }
    const KeyStates mods{KeyState::Ctrl, KeyState::Alt, KeyState::Super, KeyState::Hyper,
                         KeyState::Shift};
    // Not in our own windows, whose fields record keys, nor while the panel
    // reads them.
    const bool usable = delay != 0 && !event.rawKey().states().testAny(mods) &&
                        ic->program() != "prism-type-gui" && !isPrivateField(ic) &&
                        inline_.stage == InlineRun::Stage::Hidden;
    bool flush = false;
    const uint32_t step =
        prism_combo_press(engine_, state->session, usable ? physical : 0, ic->program().c_str(),
                          capsOf(ic), languageOf(ic), &flush);
    std::string shown;
    if (flush) {
        debugLog("combo: another key, types " + std::to_string(state->comboKeys.size()));
        shown = typeComboKeys(ic, state);
    }
    switch (step) {
    case PRISM_COMBO_HOLD:
        state->comboKeys.push_back(event.origKey());
        // The word goes on: no pause conversion before the key is typed.
        state->pauseTimer.reset();
        if (state->comboKeys.size() == 1) {
            state->comboTimer = instance_->eventLoop().addTimeEvent(
                CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + uint64_t{delay} * 1000, 0,
                [this, ref = ic->watch(), state,
                 generation = ++state->comboGeneration](EventSourceTime *, uint64_t) {
                    if (auto *target = ref.get();
                        target && state->comboGeneration == generation) {
                        endCombo(target, state, 0);
                    }
                    return true;
                });
        }
        break;
    case PRISM_COMBO_SWALLOW:
        break;
    case PRISM_COMBO_FIRE:
        runCombo(ic, state);
        state->after.key = keyId(event.rawKey());
        break;
    default:
        if (!flush || event.key().isModifier()) {
            return false;
        }
        // It follows the held keys the way they went.
        typeKey(ic, state, event.origKey(), shown);
        break;
    }
    event.filterAndAccept();
    return true;
}

bool PrismType::endCombo(InputContext *ic, State *state, uint32_t released) {
    bool flush = false;
    const uint32_t step = prism_combo_release(engine_, state->session, released, &flush);
    if (flush) {
        typeComboKeys(ic, state);
    }
    if (step == PRISM_COMBO_FIRE) {
        runCombo(ic, state);
    }
    return step != PRISM_COMBO_PASS;
}

void PrismType::runCombo(InputContext *ic, State *state) {
    state->comboKeys.clear();
    state->comboGeneration++;
    state->pauseTimer.reset();
    state->learnPending = false;
    hideSuggestions();
    const char *text = nullptr;
    const std::string preset = prism_combo_action(state->session, &text);
    debugLog("combo: " + (preset.empty()                ? "palette"
                          : preset == PRISM_SWITCH_KEY ? "switch key"
                                                       : preset));
    if (text && *text) {
        insertAtCursor(ic, text, false);
    } else if (preset == PRISM_SWITCH_KEY) {
        pressSwitchKey(ic);
    } else {
        flushAfterKeys(state, "combo");
        prism_session_reset(state->session);
        start(ic, preset);
    }
}

std::string PrismType::typeComboKeys(InputContext *ic, State *state) {
    const auto keys = std::move(state->comboKeys);
    state->comboKeys.clear();
    state->comboGeneration++;
    std::string shown;
    for (const auto &key : keys) {
        typeKey(ic, state, key, shown);
    }
    return shown;
}

bool PrismType::onSwitchKey(InputContext *ic, State *state, const Key &key) {
    const uint64_t pressed = now(CLOCK_MONOTONIC);
    const bool switched =
        state->switchedAt != 0 && pressed - state->switchedAt < kSecondSwitchUsec;
    const bool second = state->switchWaits || switched;
    state->switchedAt = 0;
    state->switchWaits = false;
    state->switchTimer.reset();
    if (!prism_engine_undo_enabled(engine_)) {
        return false;
    }
    PrismAction action{};
    if (switched) {
        prism_session_before_switch(state->session);
        if (modeOf(ic) != static_cast<int>(state->switchedFrom)) {
            switchTo(ic, state->switchedFrom);
        }
    } else if (const int mode = modeOf(ic);
               !second && mode != kInactive && prism_session_sure(engine_, state->session)) {
        const auto lang = static_cast<uint32_t>(mode);
        if (prism_session_switch_waits(engine_, state->session, lang)) {
            waitForSecondSwitch(ic, state, key);
            return true;
        }
        state->switchedAt = pressed;
        state->switchedFrom = lang;
        debugLog("language key: after a sure conversion, switches");
        return prism_session_switch(engine_, state->session, lang, &action);
    }
    if (!prism_session_undo(engine_, state->session, &action)) {
        debugLog("language key: nothing to undo");
        return false;
    }
    debugLog("language key: undo");
    // There is nothing we can safely undo, so let the key switch as usual.
    if (refused(ic, state, action)) {
        return false;
    }
    apply(ic, state, action);
    // The key again brings the conversion back; the note says so.
    if (const char *hint = prism_session_undo_hint(engine_, state->session)) {
        showInfo(ic, hint);
    }
    return true;
}

void PrismType::pressSwitchKey(InputContext *ic) {
    auto *state = ic->propertyFor(&factory_);
    if (state->after.done) {
        flushAfterKeys(state, "switch key");
    }
    if (state->after.run) {
        state->ic = ic;
        state->waiting.emplace_back();
        return;
    }
    if (modeOf(ic) == kInactive || !onSwitchKey(ic, state, Key())) {
        instance_->toggle();
    }
}

void PrismType::waitForSecondSwitch(InputContext *ic, State *state, const Key &key) {
    debugLog("language key: after a sure conversion, waits for a second press");
    state->switchWaits = true;
    state->switchKey = key;
    state->switchTimer = instance_->eventLoop().addTimeEvent(
        CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + kSecondSwitchUsec, 0,
        [this, ref = ic->watch()](EventSourceTime *, uint64_t) {
            if (auto *target = ref.get()) {
                finishSwitch(target, target->propertyFor(&factory_));
            }
            return true;
        });
}

void PrismType::finishSwitch(InputContext *ic, State *state) {
    if (!state->switchWaits) {
        return;
    }
    const Key key = state->switchKey;
    state->switchWaits = false;
    const int mode = modeOf(ic);
    PrismAction action{};
    if (mode != kInactive && prism_session_switch(engine_, state->session,
                                                  static_cast<uint32_t>(mode), &action)) {
        debugLog(action.kind == PRISM_NONE ? "language key: the mode is right already"
                                           : "language key: types the word again");
        if (action.kind != PRISM_NONE) {
            apply(ic, state, action);
        }
        return;
    }
    debugLog("language key: switches");
    if (!key.isValid()) {
        instance_->toggle();
        return;
    }
    state->switchPasses = true;
    KeyEvent press(ic, key);
    if (!ic->keyEvent(press)) {
        ic->forwardKey(key, false);
    }
    KeyEvent release(ic, key, true);
    if (!ic->keyEvent(release)) {
        ic->forwardKey(key, true);
    }
    state->switchPasses = false;
}

bool PrismType::send(InputContext *ic, State *state, const Key &key, bool release) {
    const Key outer = std::exchange(state->sent, key);
    KeyEvent event(ic, key, release);
    const bool handled = ic->keyEvent(event);
    state->sent = outer;
    return handled;
}

void PrismType::typeKey(InputContext *ic, State *state, const Key &pressed, std::string &shown) {
    // The key as the current input method reads it, with its own Shift.
    Key key = pressed;
    const uint32_t physical = physicalChar(pressed, pressed);
    const int mode = modeOf(ic);
    if (mode != kInactive && physical > 0x20 && physical < 0x7f &&
        !pressed.states().testAny(KeyStates{KeyState::Ctrl, KeyState::Alt, KeyState::Super,
                                            KeyState::Hyper, KeyState::CapsLock})) {
        const Key read = keyFor(static_cast<uint32_t>(mode), static_cast<char>(physical));
        key = Key(read.sym(), pressed.states(), pressed.code());
    }
    // Only the press: the release still comes from the keyboard.
    KeyEvent press(ic, key);
    state->comboDone = true;
    const Key outer = std::exchange(state->sent, key);
    const bool handled = ic->keyEvent(press);
    state->sent = outer;
    state->comboDone = false;
    if (handled) {
        return;
    }
    const Key &typed = press.rawKey();
    const auto ch = Key::keySymToUnicode(typed.sym());
    if (ch >= 0x20 && ch != 0x7f &&
        !typed.states().testAny(
            KeyStates{KeyState::Ctrl, KeyState::Alt, KeyState::Super, KeyState::Hyper})) {
        const std::string text = utf8::UCS4ToUTF8(ch);
        commit(ic, state, text);
        shown += text;
        return;
    }
    // Enter could reach the client before the text it follows.
    auto forward = [ic, key]() {
        ic->forwardKey(key, false);
        ic->forwardKey(key, true);
    };
    if (shown.empty()) {
        forward();
    } else {
        afterCommit(state, shown, forward);
    }
}

void PrismType::onKey(KeyEvent &event) {
    auto *ic = event.inputContext();
    auto *state = ic->propertyFor(&factory_);
    // Where an input method reads another layout than the group's, fcitx5 has
    // just translated the key again, with the Shift that is down now.
    if (state->sent.isValid() && event.rawKey().sym() != state->sent.sym()) {
        event.setRawKey(state->sent);
    }
    if (state->replaying) {
        return;
    }
    // Typing goes on: fcitx5 hides its note, and so does ours.
    if (!event.isRelease() && !event.key().isModifier()) {
        endInfo();
    }
    const bool combo = !state->comboDone && handleCombo(event, state);
    if (combo && !event.isRelease()) {
        return;
    }
    // A key is released well after the client handled keys forwarded at its press.
    if (event.isRelease()) {
        const uint32_t id = keyId(event.rawKey());
        if (switchesOnRelease(event, state) && modeOf(ic) != kInactive) {
            if (state->after.run) {
                pressSwitchKey(ic);
                event.filterAndAccept();
            } else if (onSwitchKey(ic, state, Key())) {
                event.filterAndAccept();
            }
        }
        if (!combo) {
            std::erase_if(state->down, [id](const Key &k) { return keyId(k) == id; });
            prism_session_release(state->session, id);
        }
        // A fast typist lets go of the key before after pressing this one,
        // which says nothing; nor does any release while the client's
        // report is still to come.
        if (state->after.done || (state->after.shows.empty() && id == state->after.key &&
                                  (!state->after.known || state->after.doubted))) {
            flushAfterKeys(state, "key release");
        }
        return;
    }
    const uint64_t pressed = now(CLOCK_MONOTONIC);
    if (prism_engine_debug(engine_)) {
        debugLog("pressed " + event.origKey().toString() +
                 (state->typingWaiting ? " (had waited)" : "") + " preedit=\"" +
                 preeditText(ic) + "\"");
    }
    state->modifier = event.key().isModifier() ? event.origKey() : Key();
    state->modifierAt = pressed;
    state->ic = ic;
    settleMove(ic, state);
    if (!event.key().isModifier() && !isSwitchKey(event)) {
        state->switchedAt = 0;
    }
    if (state->switchWaits && !event.key().isModifier() && !isSwitchKey(event)) {
        // The switch comes first, and the key is typed again after it: this
        // event has the layout of the input method before.
        finishSwitch(ic, state);
        if (state->after.run) {
            state->after.key = keyId(event.rawKey());
            state->waiting.push_back(event.origKey());
        } else {
            std::string shown;
            typeKey(ic, state, event.origKey(), shown);
        }
        event.filterAndAccept();
        return;
    }
    if (state->after.run && !state->typingWaiting && !event.key().isModifier()) {
        // A chord keyboard reads when its keys go down and up: no key of
        // those can wait.
        const bool chords =
            languageOf(ic) == PRISM_HANGUL && prism_engine_hangul_chords(engine_);
        if (!state->after.done && !chords) {
            debugLog("a key waits for the client");
            state->waiting.push_back(event.origKey());
            state->lastKey = pressed;
            event.filterAndAccept();
            return;
        }
        flushAfterKeys(state, "next key");
        // A queued key started another wait, so this key joins the queue.
        if (state->after.run && !chords) {
            state->waiting.push_back(event.origKey());
            state->lastKey = pressed;
            event.filterAndAccept();
            return;
        }
    }
    if (!event.key().isModifier() && !state->typingWaiting) {
        const uint32_t id = keyId(event.rawKey());
        state->after.key = id;
        if (std::none_of(state->down.begin(), state->down.end(),
                         [id](const Key &k) { return keyId(k) == id; })) {
            // A release that went to another field leaves its key here.
            if (state->down.size() >= 16) {
                state->down.clear();
            }
            state->down.push_back(event.rawKey());
        }
    }
    if (state->lastKey != 0 && pressed - state->lastKey > kModeIdleUsec &&
        !event.key().isModifier()) {
        showModeLater(ic);
    }
    state->lastKey = pressed;
    dropCommits_ = {};
    state->pauseTimer.reset();
    state->ignore.clear();
    // The client also has to handle this key, so earlier commits no longer
    // directly follow its last report. Only queued keys, typed all at once,
    // keep that order.
    if (!state->typingWaiting) {
        state->unreported.clear();
    }
    if (handleSuggestionKey(event)) {
        return;
    }
    if (!event.key().isModifier()) {
        hideSuggestions();
    }
    if (event.key().sym() == FcitxKey_space && !instructing(ic) &&
        !event.key().states().testAny(
            KeyStates{KeyState::Ctrl, KeyState::Alt, KeyState::Super, KeyState::Hyper})) {
        scheduleSuggestions(ic, state);
    }
    const int profile = prism_engine_select(engine_, ic->program().c_str(), capsOf(ic));
    const int hotkey = findHotkey(event, profile);
    const bool passes = hotkey >= 0 && hotkeys_[hotkey].passes;
    if (hotkey >= 0 && !passes) {
        runHotkey(event, hotkeys_[hotkey].action);
        return;
    }
    if (handleInlineKey(event)) {
        return;
    }
    // The key goes on below as if it had started nothing.
    if (passes && !instructing(ic)) {
        startByKey(ic, presetOf(hotkeys_[hotkey].action));
    }
    const Key &key = event.key();
    if (key.isModifier()) {
        return;
    }
    // Key rules: a key that changes the field's profile from now on (Esc
    // turning Prism Type off for the commands of vim, i turning it back
    // on). The key still goes where it was going. Not for an instruction,
    // which is typed outside the field.
    if (!instructing(ic)) {
        const std::string wanted = prism_engine_rule_keys(engine_, ic->program().c_str(), capsOf(ic));
        if (wanted != ruleKeysText_) {
            ruleKeysText_ = wanted;
            ruleKeys_.clear();
            for (const auto &k : Key::keyListFromString(wanted)) {
                ruleKeys_.push_back(k.normalize());
            }
        }
        int index = ruleKeys_.empty() ? -1 : key.keyListIndex(ruleKeys_);
        if (index < 0 && !ruleKeys_.empty()) {
            index = key.normalize().keyListIndex(ruleKeys_);
        }
        if (index >= 0) {
            const int lang = prism_engine_rule_key(engine_, ic->program().c_str(), capsOf(ic),
                                                   static_cast<uint32_t>(index));
            if (lang != -2) {
                debugLog("key rule: " + key.toString() + ", profile " +
                         std::to_string(prism_engine_select(engine_, ic->program().c_str(),
                                                            capsOf(ic))));
                prism_session_reset(state->session);
                if (lang >= 0) {
                    selectLanguageLater(ic, lang);
                }
                return;
            }
        }
    }
    state->selecting = isSelectionKey(key);
    const int mode = modeOf(ic);
    if (mode == kInactive) {
        debugLog("inactive: program=\"" + ic->program() + "\" im=" +
                 instance_->currentInputMethod());
        prism_session_reset(state->session);
        return;
    }
    const auto lang = static_cast<uint32_t>(mode);
    const uint64_t caps = ic->capabilityFlags().toInteger();
    if (caps != state->loggedCaps) {
        state->loggedCaps = caps;
        char hex[32];
        snprintf(hex, sizeof hex, "%llx", static_cast<unsigned long long>(caps));
        debugLog(std::string("field flags=") + hex + " program=\"" + ic->program() + "\"");
    }

    // A chord keyboard's engine reads keys by when they go down and up.
    {
        const KeyStates mods{KeyState::Ctrl, KeyState::Alt, KeyState::Super, KeyState::Hyper};
        const auto sym = key.sym();
        uint32_t kind = 3;
        if (key.states().testAny(mods)) {
            // A shortcut: the engine commits what it holds.
        } else if (key.check(FcitxKey_BackSpace)) {
            kind = 2;
        } else if (key.check(FcitxKey_space)) {
            kind = 1;
        } else if (sym >= 0x21 && sym <= 0x7e) {
            kind = 0;
        }
        if (!prism_session_press(engine_, state->session, keyId(event.rawKey()),
                                 physicalChar(event.rawKey(), key), kind, lang,
                                 event.rawKey().states().test(KeyState::CapsLock),
                                 pressed / 1000)) {
            return;
        }
    }
    if (isLanguageKey(key)) {
        if (!state->switchPasses && onSwitchKey(ic, state, event.origKey())) {
            event.filterAndAccept();
        }
        return;
    }
    // Held words wait past pasted text for the next word (Claude Code fh,
    // a pasted command, 이거 → 로).
    if (isPasteKey(key)) {
        debugLog("paste: " + key.toString());
        prism_session_paste(state->session, beforeCursor(ic, kDocumentChars).value_or("").c_str());
        return;
    }
    if (key.states().testAny(KeyStates{KeyState::Ctrl, KeyState::Alt, KeyState::Super,
                                       KeyState::Hyper})) {
        debugLog("reset: shortcut " + key.toString());
        prism_session_reset(state->session);
        return;
    }
    if (key.sym() == FcitxKey_BackSpace) {
        prism_session_backspace(engine_, state->session, lang, preeditText(ic).empty());
        return;
    }
    const uint32_t physical = physicalChar(event.rawKey(), key);
    // A move within the line keeps a snippet sentence going; the field's
    // text ends it (VS Code closes brackets: !calc sqrt(2|) → sqrt(2)|).
    const auto sym = key.sym();
    if ((sym == FcitxKey_Left || sym == FcitxKey_Right || sym == FcitxKey_Home ||
         sym == FcitxKey_End) &&
        !key.states().test(KeyState::Shift) &&
        prism_session_sentence_move(engine_, state->session, sym == FcitxKey_Right,
                                    afterCursor(ic).c_str())) {
        debugLog("snippet: moved within the line");
        return;
    }
    if (physical == 0) {
        debugLog("reset: key " + key.toString() + " code=" + std::to_string(event.rawKey().code()));
        // Leaving a word with a movement key ends it like Space would, which
        // matters for words inserted into a sentence (世界の|から|Kitchen).
        bool held = false;
        PrismAction action{};
        if (isMovementKey(key) && prism_session_typing(state->session) &&
            prism_session_pause(engine_, state->session, lang, true, &action)) {
            action.pass_key = true;
            const Key raw = event.rawKey();
            held = apply(ic, state, action, &raw);
        }
        // End past text that tells nothing keeps held words waiting for the
        // next word (도| doop, End, 이렇게).
        if (key.sym() == FcitxKey_End && !key.states().test(KeyState::Shift) && !held) {
            prism_session_end_of_line(engine_, state->session, afterCursor(ic).c_str());
        } else {
            prism_session_reset(state->session);
        }
        if (held) {
            event.filterAndAccept();
        }
        return;
    }
    if (!prism_session_typing(state->session)) {
        const bool composing = lang == PRISM_HANGUL && !prism_engine_hangul_chords(engine_) &&
                               !preeditText(ic).empty();
        if (composing) {
            debugLog("session was reset mid-syllable; leaving the word alone");
        }
        prism_session_set_composing(state->session, composing);
        if (const auto before = beforeCursor(ic, kDocumentChars)) {
            prism_session_context(state->session, before->c_str(), afterCursor(ic).c_str());
        }
    }
    // A sentence snippet typed while conversion goes on reads the field.
    if (prism_session_wants_text(engine_, state->session)) {
        if (const auto before = beforeCursor(ic, kDocumentChars)) {
            prism_session_field_text(state->session, before->c_str(), preeditText(ic).c_str());
        }
    }
    PrismAction action{};
    prism_session_key(engine_, state->session, physical, lang, &action);
    schedulePause(ic, state);
    if (action.kind == PRISM_NONE) {
        // Why a snippet didn't expand (a value it refused, a name the words
        // don't fit).
        if (const char *hint = prism_session_hint(engine_, state->session)) {
            showHintAfterKey(ic, hint);
        }
        // The engine redraws the panel at each key, which hides the undo
        // note; while the language key can still undo, it comes back.
        if (const char *hint = prism_session_undo_hint(engine_, state->session)) {
            showHintAfterKey(ic, hint);
        }
        // Punctuation follows the text right before it: 。 after Japanese,
        // a plain dot after Korean or English in a romaji engine.
        const uint32_t typedChar = Key::keySymToUnicode(key.sym());
        if (typedChar != 0 && preeditText(ic).empty() &&
            !key.states().testAny(KeyStates{KeyState::Ctrl, KeyState::Alt, KeyState::Super})) {
            if (const auto before = beforeCursor(ic)) {
                if (const uint32_t fit = prism_fitting_punctuation(engine_, before->c_str(),
                                                                    typedChar, lang)) {
                    commit(ic, state, utf8::UCS4ToUTF8(fit));
                    event.filterAndAccept();
                    return;
                }
            }
        }
        // A romaji engine types 　 for Space with nothing to convert; in
        // Korean or English text a plain space fits (彼女 라고).
        if (lang == PRISM_KANA && key.sym() == FcitxKey_space &&
            !key.states().test(KeyState::Shift) && preeditText(ic).empty()) {
            if (const auto before = beforeCursor(ic);
                before && prism_half_width_space(before->c_str())) {
                commit(ic, state, " ");
                event.filterAndAccept();
            } else {
                prism_session_wide_space(state->session);
            }
        }
        return;
    }
    // fcitx5 read the key with the layout of the input method it came to;
    // the one the action switches to may type another character for it
    // (Gallium's . is / on the QWERTY that fcitx5-hangul reads).
    Key raw = event.rawKey();
    bool retyped = false;
    if (action.pass_key && action.lang != static_cast<uint32_t>(lang) && physical >= 0x20 &&
        physical < 0x7f &&
        !key.states().testAny(KeyStates{KeyState::Ctrl, KeyState::Alt, KeyState::Super})) {
        const Key there = keyFor(action.lang, static_cast<char>(physical));
        if (there.sym() != key.sym()) {
            raw = there;
            retyped = true;
        }
    }
    const bool held = apply(ic, state, action, &raw);
    if (const char *hint = prism_session_hint(engine_, state->session)) {
        showHintAfterKey(ic, hint);
    }
    if (!action.pass_key || held) {
        event.filterAndAccept();
    } else if (retyped) {
        resend(ic, state, raw);
        event.filterAndAccept();
    }
}

void PrismType::showHintAfterKey(InputContext *ic, const std::string &text) {
    // After the key reaches the engine, which redraws the panel.
    dispatcher_.schedule([this, ref = ic->watch(), text]() {
        if (auto *target = ref.get()) {
            showInfo(target, text);
        }
    });
}

// The input mode as a note at the cursor (A, 한, あ), once the current event
// is done: a focus change may still restore an input method, and a key may
// switch it. Only where the profile asks for it.
void PrismType::showModeLater(InputContext *ic) {
    dispatcher_.schedule([this, ref = ic->watch()]() {
        auto *target = ref.get();
        if (!target || !target->hasFocus() || isPrivateField(target)) {
            return;
        }
        if (prism_engine_select(engine_, target->program().c_str(), capsOf(target)) < 0 ||
            !prism_engine_show_mode(engine_)) {
            return;
        }
        const auto *entry = instance_->inputMethodEntry(target);
        if (!entry) {
            return;
        }
        static const char *const labels[] = {"A", "한", "あ"};
        const int lang =
            prism_engine_lang_of_im(engine_, entry->uniqueName().c_str(), entry->isKeyboard());
        if (lang >= 0 && lang <= static_cast<int>(PRISM_KANA)) {
            showInfo(target, labels[lang]);
        }
    });
}

// A rule's starting input method, once the focus change has settled:
// fcitx5 may still restore the input method the field had. It works without
// conversion, so the group is read here.
void PrismType::startInputMethod(InputContext *ic) {
    if (isPrivateField(ic)) {
        return;
    }
    const int lang = prism_engine_start_lang(engine_, ic->program().c_str(), capsOf(ic));
    if (lang < 0) {
        return;
    }
    selectLanguageLater(ic, lang);
}

// Selects the group's input method for `lang` once the current event is done.
void PrismType::selectLanguageLater(InputContext *ic, int lang) {
    dispatcher_.schedule([this, ref = ic->watch(), lang]() {
        auto *target = ref.get();
        if (!target || !target->hasFocus()) {
            return;
        }
        auto &manager = instance_->inputMethodManager();
        for (const auto &item : manager.currentGroup().inputMethodList()) {
            const auto *e = manager.entry(item.name());
            if (!e || prism_engine_lang_of_im(engine_, e->uniqueName().c_str(),
                                              e->isKeyboard()) != lang) {
                continue;
            }
            const auto *now = instance_->inputMethodEntry(target);
            if (!now || now->uniqueName() != e->uniqueName()) {
                debugLog("starting input method " + e->uniqueName() + " for program=\"" +
                         target->program() + "\"");
                switching_ = true;
                instance_->setCurrentInputMethod(target, e->uniqueName(), false);
                switching_ = false;
            }
            return;
        }
    });
}

void PrismType::switchTo(InputContext *ic, uint32_t lang) {
    if (lang > PRISM_KANA) {
        return;
    }
    const auto &name = ims_[lang];
    if (name.empty()) {
        return;
    }
    switching_ = true;
    instance_->setCurrentInputMethod(ic, name, false);
    switching_ = false;
    const auto *entry = instance_->inputMethodEntry(ic);
    debugLog("switch to " + name + ", now " + (entry ? entry->uniqueName() : "none"));
}

void PrismType::debugLog(const std::string &message) {
    if (prism_engine_debug(engine_)) {
        prism_engine_log(engine_, message.c_str());
    }
}

bool PrismType::deleteBefore(InputContext *ic, int chars, const std::string &expect,
                             bool droppedPreedit) {
    // An instruction is ours: nothing to delete in the field.
    if (instructing(ic)) {
        auto &text = inline_.instruction;
        const auto keep = utf8::length(text) - std::min<size_t>(utf8::length(text), chars);
        text.erase(utf8::nextNChar(text.begin(), keep) - text.begin());
        debugLog("delete " + std::to_string(chars) + " from the instruction");
        drawInstruction(ic);
        return false;
    }
    // Delete through surrounding text only when the client's report shows the
    // text being deleted right before the cursor. Reports lag behind fast
    // typing, and editors such as VS Code report a hidden buffer instead of
    // the document; BackSpace deletes exactly in both cases.
    // Chromium also turns the byte count Wayland sends into a different count
    // for non-ASCII text, deleting too much, so only ASCII goes this way.
    // Chromium also drops a deletion that comes in the same batch as the
    // preedit we just dropped. A terminal would delete from its hidden text.
    const auto &surrounding = ic->surroundingText();
    const bool mute = ic->propertyFor(&factory_)->after.mute;
    if (!droppedPreedit && !mute && ic->capabilityFlags().test(CapabilityFlag::SurroundingText) && surrounding.isValid() &&
        !expect.empty() && isAscii(expect) && utf8::length(expect) == static_cast<size_t>(chars)) {
        const auto &text = surrounding.text();
        const auto cursor = std::min<size_t>(surrounding.cursor(), utf8::length(text));
        const std::string before(text.begin(), utf8::nextNChar(text.begin(), cursor));
        if (before.size() >= expect.size() &&
            before.compare(before.size() - expect.size(), expect.size(), expect) == 0) {
            ic->deleteSurroundingText(-chars, chars);
            debugLog("delete " + std::to_string(chars) + " through surrounding text");
            return false;
        }
    }
    debugLog("delete " + std::to_string(chars) + " with BackSpace");
    for (int i = 0; i < chars; i++) {
        ic->forwardKey(Key(FcitxKey_BackSpace), false);
        ic->forwardKey(Key(FcitxKey_BackSpace), true);
    }
    return chars > 0;
}

bool PrismType::deleteAround(InputContext *ic, int before, int after, bool ascii) {
    if (ascii) {
        ic->deleteSurroundingText(-before, before + after);
        return false;
    }
    for (int i = 0; i < after; i++) {
        ic->forwardKey(Key(FcitxKey_Delete), false);
        ic->forwardKey(Key(FcitxKey_Delete), true);
    }
    for (int i = 0; i < before; i++) {
        ic->forwardKey(Key(FcitxKey_BackSpace), false);
        ic->forwardKey(Key(FcitxKey_BackSpace), true);
    }
    return before + after > 0;
}

void PrismType::afterKeys(InputContext *ic, State *state, int before, int after,
                          std::function<void()> work, const std::string &expect) {
    flushAfterKeys(state, "more keys");
    auto &pending = state->after;
    pending.run = std::move(work);
    pending.shows.clear();
    pending.done = false;
    pending.doubted = false;
    pending.since = now(CLOCK_MONOTONIC);
    pending.expect.clear();
    pending.ahead = false;
    const std::string unreported = std::exchange(state->unreported, {});
    const uint64_t generation = ++pending.generation;
    const auto &surrounding = ic->surroundingText();
    // A key that only moves the cursor doesn't change the text, so no report
    // can confirm it.
    pending.known = ic->capabilityFlags().test(CapabilityFlag::SurroundingText) &&
                    surrounding.isValid() && before + after > 0;
    pending.byCursor = before > 0;
    if (pending.known) {
        const size_t cursor = surrounding.cursor();
        const size_t length = utf8::length(surrounding.text());
        // The report may lag behind and show only the start of what goes, or
        // not be about the text here at all.
        if (!expect.empty()) {
            const std::string text = textBeforeCursor(ic).value_or("");
            size_t shown = utf8::length(expect);
            std::string_view start = expect;
            while (!start.empty() && !std::string_view(text).ends_with(start)) {
                shown--;
                start = std::string_view(expect).substr(
                    0, utf8::nextNChar(expect.begin(), shown) - expect.begin());
            }
            pending.expect = expect;
            pending.left = text.substr(0, text.size() - start.size());
            // The text to delete was committed after this report.
            if (const std::string all = text + unreported;
                shown == 0 && !unreported.empty() && all.ends_with(expect)) {
                pending.ahead = true;
                pending.left = all.substr(0, all.size() - expect.size());
            }
            pending.known = shown > 0 || pending.ahead;
            before = static_cast<int>(shown);
        }
        pending.known = pending.known && (pending.byCursor ? cursor >= static_cast<size_t>(before)
                                                           : length >= static_cast<size_t>(after));
        pending.cursor = cursor - std::min<size_t>(cursor, before);
        pending.length = length - std::min<size_t>(length, after);
        pending.reported = surrounding.text();
    }
    // Clients that don't report, or report something else, get a moment.
    pending.timer = instance_->eventLoop().addTimeEvent(
        CLOCK_MONOTONIC,
        pending.since +
            (pending.mute                          ? kAfterKeysMuteUsec
             : pending.known && pending.hasty == 0 ? kAfterKeysReportedUsec
                                                   : kAfterKeysUsec),
        0, [this, state, generation](EventSourceTime *, uint64_t) {
            if (state->after.generation == generation) {
                if (state->after.run && state->after.known && !state->after.doubted &&
                    !state->after.mute) {
                    state->after.hasty = kHastyWaits;
                }
                flushAfterKeys(state, "timeout");
            }
            return true;
        });
    askForReport(ic, state);
}

// On Wayland, GTK reports the text only after a commit or a new preedit, so a
// web view (WebKitGTK) deletes within a moment but never says so, and every
// conversion there took the full wait. A commit of nothing makes it report.
// A client that reports by itself in time is not asked; Chromium and Firefox
// ignore the question.
void PrismType::askForReport(InputContext *ic, State *state) {
    auto &pending = state->after;
    pending.askTimer.reset();
    // fcitx5's own modules for GTK and Qt, and IBus's, report in their own way.
    const auto frontend = ic->frontendName();
    if (!pending.known || pending.mute || frontend == "dbus" || frontend == "ibus" ||
        frontend == "fcitx4") {
        return;
    }
    pending.askTimer = instance_->eventLoop().addTimeEvent(
        CLOCK_MONOTONIC, pending.since + kAskUsec, 0,
        [ic, state, generation = pending.generation](EventSourceTime *timer, uint64_t) {
            const auto &after = state->after;
            if (after.generation == generation && after.run && !after.done) {
                ic->commitString("");
                timer->setTime(now(CLOCK_MONOTONIC) + kAskAgainUsec);
                timer->setOneShot();
            }
            return true;
        });
}

// Learns from a report whether this client's reports show deletions. In a busy
// client the text to delete may stand a moment longer than what follows it,
// so only a later report counts.
void PrismType::learnMute(InputContext *ic, State *state) {
    auto &after = state->after;
    if (after.run || after.added.empty() ||
        now(CLOCK_MONOTONIC) - after.ended < kAfterKeysReportedUsec) {
        return;
    }
    const std::string text = textBeforeCursor(ic).value_or("");
    const uint32_t shown = prism_deletion_shown(after.wasLeft.c_str(), after.wasThere.c_str(),
                                                after.added.c_str(), text.c_str());
    if (shown != PRISM_DELETION_UNKNOWN) {
        after.mute = shown == PRISM_DELETION_PENDING;
        debugLog(after.mute ? "the client never reports deletions" : "the client reports deletions");
    }
    after.wasThere.clear();
    after.added.clear();
}

// Enter that follows a commit could reach the client first and send a form
// (a web comment box) with the word as typed: on Wayland, commits go through
// text-input and keys through the keyboard, in no fixed order. It waits until
// a report shows the commit, or for a moment.
void PrismType::afterCommit(State *state, const std::string &text, std::function<void()> work) {
    flushAfterKeys(state, "more keys");
    auto &pending = state->after;
    pending.run = std::move(work);
    pending.known = false;
    pending.done = false;
    pending.shows = text;
    pending.since = now(CLOCK_MONOTONIC);
    const uint64_t generation = ++pending.generation;
    // A separate timer: this may run inside the callback of the other one.
    pending.commitTimer = instance_->eventLoop().addTimeEvent(
        CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + kAfterKeysUsec, 0,
        [this, state, generation](EventSourceTime *, uint64_t) {
            if (state->after.generation == generation) {
                flushAfterKeys(state, "timeout");
            }
            return true;
        });
}

// The Wayland frontend reports surrounding text before the done event that
// raises its serial, and wlroots drops a commit sent with the old one: flushes
// once the batch has been handled.
void PrismType::flushSoon(InputContext *ic, State *state, const char *why) {
    state->after.done = true;
    dispatcher_.schedule(
        [this, ref = ic->watch(), state, generation = state->after.generation, why]() {
            if (ref.get() && state->after.generation == generation) {
                flushAfterKeys(state, why);
            }
        });
}

// Resets the session if the cursor moved away and didn't come back.
void PrismType::settleMove(InputContext *ic, State *state) {
    if (!std::exchange(state->moved, false)) {
        return;
    }
    debugLog("reset: the cursor moved");
    prism_session_reset(state->session);
    state->learnPending = false;
    if (suggest_.ic.get() == ic) {
        hideSuggestions();
    }
}

void PrismType::flushAfterKeys(State *state, const char *why) {
    if (!state->after.run) {
        return;
    }
    auto run = std::move(state->after.run);
    state->after.run = nullptr;
    state->after.shows.clear();
    state->after.done = false;
    debugLog(std::string("after forwarded keys: ") + why + ", " +
             std::to_string((now(CLOCK_MONOTONIC) - state->after.since) / 1000) + " ms");
    if (!state->after.expect.empty()) {
        state->after.wasLeft = std::exchange(state->after.left, {});
        state->after.wasThere = std::exchange(state->after.expect, {});
        state->after.added.clear();
        state->after.ended = now(CLOCK_MONOTONIC);
    }
    state->committed.clear();
    run();
    typeWaitingKeys(state);
}

// Types the keys that came during a wait, in order, until one of them
// makes the next wait.
void PrismType::typeWaitingKeys(State *state) {
    if (state->typingWaiting) {
        return;
    }
    std::string shown = state->committed;
    while (!state->waiting.empty() && !state->after.run) {
        const Key key = state->waiting.front();
        state->waiting.erase(state->waiting.begin());
        if (!key.isValid()) {
            pressSwitchKey(state->ic);
            continue;
        }
        state->typingWaiting = true;
        typeKey(state->ic, state, key, shown);
        state->typingWaiting = false;
    }
}

void PrismType::commit(InputContext *ic, State *state, const std::string &text) {
    state->ignore.push_back(text);
    state->committed = text;
    ic->commitString(text);
}

// Keys for an input method that reads chords: \x02 before a key presses it
// while the key before it is down. Keys of the last chord that are really
// down stay down, since more keys may join them; their releases come from
// the keyboard.
void PrismType::replayChords(InputContext *ic, State *state, const std::string &keys) {
    std::vector<std::vector<Key>> chords;
    bool joins = false;
    for (char c : keys) {
        if (c == '\x02') {
            joins = true;
            continue;
        }
        const Key key = keyFor(PRISM_HANGUL, c);
        if (joins && !chords.empty()) {
            chords.back().push_back(key);
        } else {
            chords.push_back({key});
        }
        joins = false;
    }
    state->replaying = true;
    for (size_t i = 0; i < chords.size(); i++) {
        for (const Key &key : chords[i]) {
            if (!send(ic, state, key, false)) {
                const auto ch = Key::keySymToUnicode(key.sym());
                if (ch >= 0x20 && ch != 0x7f) {
                    ic->commitString(utf8::UCS4ToUTF8(ch));
                }
            }
        }
        for (const Key &key : chords[i]) {
            const bool held =
                i + 1 == chords.size() && key.code() != 0 &&
                std::any_of(state->down.begin(), state->down.end(),
                            [&key](const Key &k) { return k.code() == key.code(); });
            if (!held) {
                send(ic, state, key, true);
            }
        }
    }
    state->replaying = false;
}

// Tells the input method the keys that are down went up: after a switch
// it never sees their releases, and a chord keyboard's engine takes the
// next press of a key it holds for a repeat, a replayed one too.
void PrismType::releaseHeld(InputContext *ic, State *state) {
    state->replaying = true;
    for (const Key &key : state->down) {
        KeyEvent release(ic, key, true);
        ic->keyEvent(release);
    }
    state->replaying = false;
}

void PrismType::replay(InputContext *ic, State *state, const std::string &keys, uint32_t lang) {
    if (lang == PRISM_HANGUL && prism_engine_hangul_chords(engine_)) {
        replayChords(ic, state, keys);
        return;
    }
    state->replaying = true;
    for (char c : keys) {
        // Kana replays hold typed characters already.
        const Key key = lang == PRISM_KANA ? keyForTyped(c) : keyFor(lang, c);
        if (!send(ic, state, key, false)) {
            ic->commitString(std::string(1, c));
        }
        send(ic, state, key, true);
    }
    state->replaying = false;
}

Key PrismType::keyFor(uint32_t lang, char physical) const {
    const auto c = static_cast<unsigned char>(physical);
    switch (lang) {
    case PRISM_KANA:
        return keyForTyped(static_cast<char>(prism_engine_latin_key(engine_, c)));
    case PRISM_HANGUL:
        return keyForPhysical(physical, prism_engine_hangul_key(engine_, c));
    default:
        return keyForPhysical(physical, prism_engine_latin_key(engine_, c));
    }
}

void PrismType::resend(InputContext *ic, State *state, const Key &key) {
    state->replaying = true;
    if (!send(ic, state, key, false)) {
        const auto ch = Key::keySymToUnicode(key.sym());
        if (ch >= 0x20 && ch != 0x7f) {
            ic->commitString(utf8::UCS4ToUTF8(ch));
        } else {
            ic->forwardKey(key, false);
            ic->forwardKey(key, true);
        }
    }
    send(ic, state, key, true);
    state->replaying = false;
}

// Text spanning several words is replaced only if the field shows it, because
// a wrong count would delete the text before it.
bool PrismType::refused(InputContext *ic, State *state, const PrismAction &action) {
    if (!action.strict || !action.expect) {
        return false;
    }
    const auto before = beforeCursor(ic);
    if (before && prism_expect_consistent(before->c_str(), action.expect)) {
        return false;
    }
    debugLog(std::string("left as typed: the field doesn't show \"") + action.expect + "\"");
    prism_session_reset(state->session);
    return true;
}

bool PrismType::apply(InputContext *ic, State *state, const PrismAction &action,
                      const Key *passed) {
    flushAfterKeys(state, "next action");
    const std::string text = action.text ? action.text : "";
    if (refused(ic, state, action)) {
        return false;
    }
    const int mode = modeOf(ic);
    const uint32_t current = mode == kInactive ? PRISM_LATIN : static_cast<uint32_t>(mode);
    int remove = action.delete_chars;

    switching_ = true;
    // Drop the preedit instead of letting the switch commit it. Deleting a
    // commit made in the same batch fails on Wayland, where text-input-v3
    // applies deletions before commits. A romaji engine's preedit may also
    // hold earlier Japanese not yet confirmed, which is committed, not lost.
    const std::string preedit = preeditText(ic);
    // A chord keyboard's engine may hold more than its preedit shows (a
    // space that joined the chord).
    const bool chords = current == PRISM_HANGUL && prism_engine_hangul_chords(engine_);
    if (!preedit.empty() || chords) {
        const std::string kept =
            current == PRISM_KANA
                ? prism_session_preedit_kept(engine_, state->session, preedit.c_str())
                : "";
        ic->reset();
        if (!kept.empty()) {
            debugLog("kept the preedit before the word: \"" + kept + "\"");
            commit(ic, state, kept);
        }
    }
    if (chords) {
        releaseHeld(ic, state);
    }
    if (action.lang != current) {
        switchTo(ic, action.lang);
        switching_ = true;
    }
    if (remove < 0) {
        remove = static_cast<int>(prism_session_on_screen(state->session));
    }
    const bool keys = remove > 0 && deleteBefore(ic, remove, action.expect ? action.expect : "", !preedit.empty());
    prism_session_applied(engine_, state->session);
    switching_ = false;
    auto rest = [this, ic, state, text, kind = action.kind, lang = action.lang,
                 onScreen = action.on_screen_after, run = action.run,
                 prefix = std::string(action.prefix ? action.prefix : "")]() {
        // A snippet's command starts once the snippet is gone, so its
        // output can't land before the deletion.
        if (run != 0) {
            startCommand(ic, run);
        }
        if (!prefix.empty()) {
            commit(ic, state, prefix);
        }
        if (kind == PRISM_COMMIT && !text.empty()) {
            commit(ic, state, text);
        }
        if (kind == PRISM_REPLAY) {
            replay(ic, state, text, lang);
        }
        if (onScreen >= 0) {
            prism_session_set_on_screen(state->session, onScreen);
        }
    };
    // Enter after a commit waits until the commit shows, since it may send
    // the text away.
    const bool enter = action.pass_key && passed &&
                       (passed->sym() == FcitxKey_Return || passed->sym() == FcitxKey_KP_Enter) &&
                       action.kind == PRISM_COMMIT && !text.empty();
    auto enterAfter = [this, ic, state, text, key = passed ? *passed : Key()]() {
        afterCommit(state, text, [this, ic, state, key]() { resend(ic, state, key); });
    };
    if (!keys) {
        rest();
        if (enter) {
            enterAfter();
            return true;
        }
        return false;
    }
    const std::string expected = action.expect ? action.expect : "";
    // The key would reach the client before the held text, so it waits too.
    if (action.pass_key && passed) {
        afterKeys(ic, state, remove, 0, [this, ic, state, rest, enter, enterAfter, key = *passed]() {
            rest();
            if (enter) {
                enterAfter();
            } else {
                resend(ic, state, key);
            }
        }, expected);
        return true;
    }
    afterKeys(ic, state, remove, 0, std::move(rest), expected);
    return false;
}

void PrismType::startCommand(InputContext *ic, uint64_t run) {
    // A snippet may start an automation, as its hotkey would.
    const char *instruction = nullptr;
    const char *values = nullptr;
    if (const char *preset = prism_command_preset(engine_, run, &instruction, &values)) {
        const std::string name = preset;
        debugLog("snippet: runs " + name);
        start(ic, name, instruction, values);
        return;
    }
    if (!prism_command_start(engine_, run)) {
        return;
    }
    PendingAi pending;
    pending.ic = ic->watch();
    pending.source = "command";
    pending_[run] = std::move(pending);
    showInfo(ic, "Prism: running…");
}

std::string PrismType::commitPreedit(InputContext *ic, State *state) {
    const std::string preedit = preeditText(ic);
    if (!preedit.empty()) {
        switching_ = true;
        ic->reset();
        switching_ = false;
        commit(ic, state, preedit);
    }
    return preedit;
}

PendingAi PrismType::capture(InputContext *ic, bool typing) {
    PendingAi pending;
    pending.ic = ic->watch();
    auto *state = ic->propertyFor(&factory_);
    // Read the line before committing the preedit, which the client will
    // report later.
    const auto line = currentLine(ic);
    const std::string composed = typing ? "" : commitPreedit(ic, state);
    auto *cb = clipboard();
    const std::string primary = cb ? cb->call<IClipboard::primary>(ic) : std::string();
    const auto &surrounding = ic->surroundingText();
    if (ic->capabilityFlags().test(CapabilityFlag::SurroundingText) && surrounding.isValid()) {
        pending.cursor = surrounding.cursor();
        pending.anchor = surrounding.anchor();
        const auto &text = surrounding.text();
        const auto cursor = utf8::nextNChar(
            text.begin(), std::min<size_t>(surrounding.cursor(), utf8::length(text)));
        if (surrounding.cursor() != surrounding.anchor()) {
            pending.source = "selection";
            pending.original = surrounding.selectedText();
        } else if (state->selecting ||
                   prism_hidden_selection(std::string(text.begin(), cursor).c_str(),
                                          std::string(cursor, text.end()).c_str(),
                                          primary.c_str())) {
            // Some clients (Zen) don't report their selection. Deleting the
            // line with keys would delete the selection and then the text
            // after it, so the selection (primary) is replaced instead.
            debugLog("ai: the client may have an unreported selection");
        } else if (line && !(line->text.empty() && composed.empty())) {
            // Without a selection, work on the line around the cursor. Clients
            // such as Chromium report only part of a long field.
            pending.source = "line";
            pending.original = line->text;
            const auto at = utf8::nextNChar(pending.original.begin(), line->before);
            pending.original.insert(at - pending.original.begin(), composed);
        } else {
            pending.emptyLine = true;
        }
    }
    if (pending.original.empty() && !primary.empty()) {
        pending.original = primary;
        pending.source = "primary";
    }
    if (pending.source.empty()) {
        pending.source = "none";
    }
    return pending;
}

void PrismType::startAi(InputContext *ic, const std::string &preset, const std::string &result,
                        const std::string &instruction, const std::string &values) {
    PendingAi pending = capture(ic);
    pending.insert = !preset.empty() && prism_engine_preset_output(engine_, preset.c_str()) ==
                                            PRISM_OUTPUT_INSERT;
    const uint64_t id =
        prism_ai_start(engine_, preset.c_str(), pending.original.c_str(), pending.source.c_str(),
                       result.c_str(), instruction.c_str(), values.c_str());
    if (id == 0) {
        showInfo(ic, "Prism: cannot start prism-type-gui");
        return;
    }
    pending_.emplace(id, std::move(pending));
}

void PrismType::processAiReplies() {
    uint64_t id = 0;
    bool accepted = false;
    bool insert = false;
    const char *text = nullptr;
    while (prism_ai_poll(engine_, &id, &accepted, &insert, &text)) {
        auto it = pending_.find(id);
        if (it == pending_.end()) {
            continue;
        }
        PendingAi pending = std::move(it->second);
        pending_.erase(it);
        if (!accepted) {
            // A snippet's command has a note to show, or says why it failed.
            auto *ic = pending.ic.get();
            if (pending.source == "command" && ic && text && *text) {
                debugLog(std::string("command: ") + text);
                showText(ic, text);
            }
            continue;
        }
        pending.result = text ? text : "";
        pending.insert |= insert;
        auto *ic = pending.ic.get();
        if (!ic) {
            copyToClipboard(pending.result);
        } else if (ic->hasFocus()) {
            applyAi(ic, pending);
        } else {
            waiting_.push_back(std::move(pending));
        }
    }
}

// Types `text` at the cursor and replaces nothing. While the person is
// `typing`, what the input method composes is left alone.
void PrismType::insertAtCursor(InputContext *ic, const std::string &text, bool typing) {
    if (text.empty()) {
        return;
    }
    debugLog("ai: insert at the cursor");
    auto *state = ic->propertyFor(&factory_);
    flushAfterKeys(state, "text to insert");
    prism_session_reset(state->session);
    // What was composed before the shortcut comes before the text.
    const std::string preedit = typing ? preeditText(ic) : commitPreedit(ic, state);
    // A commit replaces a selection, so an arrow key ends it first, on the
    // side the cursor is on.
    const auto &surrounding = ic->surroundingText();
    if (preedit.empty() && ic->capabilityFlags().test(CapabilityFlag::SurroundingText) &&
        surrounding.isValid()) {
        const auto cursor = surrounding.cursor();
        const auto anchor = surrounding.anchor();
        bool selected = cursor != anchor;
        bool atStart = cursor < anchor;
        if (!selected) {
            // A selection the client doesn't report (Zen).
            auto *cb = clipboard();
            const std::string primary = cb ? cb->call<IClipboard::primary>(ic) : std::string();
            atStart = prism_hidden_selection("", textAfterCursor(ic).c_str(), primary.c_str());
            selected = state->selecting || atStart ||
                       prism_hidden_selection(textBeforeCursor(ic).value_or("").c_str(), "",
                                              primary.c_str());
        }
        if (selected) {
            const Key arrow(atStart ? FcitxKey_Left : FcitxKey_Right);
            ic->forwardKey(arrow, false);
            ic->forwardKey(arrow, true);
            afterKeys(ic, state, 0, 0, [this, ic, state, text]() { commit(ic, state, text); });
            return;
        }
    }
    commit(ic, state, text);
}

void PrismType::applyAi(InputContext *ic, PendingAi &pending) {
    if (pending.insert) {
        insertAtCursor(ic, pending.result, false);
        return;
    }
    debugLog("ai: apply over " + pending.source);
    auto *state = ic->propertyFor(&factory_);
    prism_session_reset(state->session);
    const auto &surrounding = ic->surroundingText();
    const bool known =
        ic->capabilityFlags().test(CapabilityFlag::SurroundingText) && surrounding.isValid();
    bool done = false;
    if (pending.source == "selection") {
        if (!known || surrounding.selectedText() == pending.original) {
            ic->commitString(pending.result);
            done = true;
        }
    } else if (pending.source == "line") {
        auto line = currentLine(ic);
        if (known && line && line->text == pending.original &&
            surrounding.cursor() == surrounding.anchor()) {
            const std::string result = pending.result;
            if (deleteAround(ic, line->before, line->after, isAscii(line->text))) {
                afterKeys(ic, state, line->before, line->after,
                          [ic, result]() { ic->commitString(result); });
            } else {
                ic->commitString(result);
            }
            done = true;
        }
    } else {
        ic->commitString(pending.result);
        done = true;
    }
    if (!done) {
        copyToClipboard(pending.result);
        showInfo(ic, "Prism: the text changed, so the result was copied to the clipboard");
    }
}

void PrismType::startPanel(InputContext *ic, const std::string &preset,
                           const std::string &instruction, const std::string &values) {
    closeInline();
    PendingAi pending = capture(ic);
    // With no text to work on, the window's editor is more useful, unless
    // the automation needs none.
    if (pending.source == "none" &&
        (preset.empty() || prism_engine_preset_needs_text(engine_, preset.c_str()))) {
        startAi(ic, preset, {}, instruction, values);
        return;
    }
    inline_ = InlineRun{};
    inline_.ic = ic->watch();
    inline_.pending = std::move(pending);
    inline_.instruction = instruction;
    inline_.values = values;
    if (preset.empty()) {
        const uint32_t count = prism_engine_palette(engine_, ic->program().c_str(), capsOf(ic),
                                                    languageOf(ic));
        for (uint32_t i = 0; i < count; i++) {
            inline_.presets.emplace_back(prism_engine_palette_name(engine_, i));
        }
        if (inline_.presets.empty()) {
            closeInline();
            showInfo(ic, "Prism: no automation is listed here");
            return;
        }
        inline_.stage = InlineRun::Stage::Palette;
        drawPalette(ic);
    } else {
        startPreset(ic, preset);
    }
}

// Whether text holds nothing but spaces, the wide one included.
static bool isBlank(const std::string &text) {
    std::string rest = text;
    for (const std::string space : {" ", "\t", "\u3000"}) {
        for (auto at = rest.find(space); at != std::string::npos; at = rest.find(space)) {
            rest.erase(at, space.size());
        }
    }
    return rest.empty();
}

void PrismType::startPreset(InputContext *ic, const std::string &preset) {
    if (prism_engine_preset_asks(engine_, preset.c_str()) && isBlank(inline_.instruction)) {
        askInstruction(ic, preset);
    } else {
        runInline(ic, preset);
    }
}

void PrismType::askInstruction(InputContext *ic, const std::string &preset) {
    // On an empty line the instruction asks for new text, not for whatever
    // was selected last somewhere else.
    if (inline_.pending.emptyLine && inline_.pending.source == "primary") {
        inline_.pending.source = "none";
        inline_.pending.original.clear();
    }
    inline_.preset = preset;
    inline_.stage = InlineRun::Stage::Instruction;
    inline_.instruction.clear();
    if (const char *hint = prism_engine_preset_asks(engine_, preset.c_str())) {
        inline_.hint = hint;
    }
    inline_.draft.clear();
    inline_.recall = -1;
    // The input method's preedit goes to the panel: in the field it would
    // replace the selected text in many programs.
    inline_.preeditWasEnabled = ic->isPreeditEnabled();
    ic->setEnablePreedit(false);
    // Conversion starts afresh in the instruction, and the field's words
    // are no context for it.
    prism_session_reset(ic->propertyFor(&factory_)->session);
    ic->inputPanel().setCandidateList(nullptr);
    debugLog("ai: " + preset + " asks for an instruction");
    drawInstruction(ic);
}

void PrismType::drawInstruction(InputContext *ic, bool update) {
    ic->inputPanel().setAuxUp(Text("Prism · " + inline_.preset +
                                   (inline_.hint.empty() ? "" : " (" + inline_.hint + ")") +
                                   " › " + inline_.instruction));
    std::string hint = "Enter run";
    if (prism_engine_instruction(engine_, 0)) {
        hint += " · ↑ earlier";
    }
    ic->inputPanel().setAuxDown(Text(hint + " · Tab window · Esc cancel"));
    if (update) {
        ic->updateUserInterface(UserInterfaceComponent::InputPanel);
    }
}

void PrismType::recallInstruction(InputContext *ic, int step) {
    const int back = inline_.recall + step;
    if (back < 0) {
        if (inline_.recall >= 0) {
            inline_.instruction = inline_.draft;
            inline_.recall = -1;
            drawInstruction(ic);
        }
        return;
    }
    const char *found = prism_engine_instruction(engine_, static_cast<uint32_t>(back));
    if (!found) {
        return;
    }
    if (inline_.recall < 0) {
        inline_.draft = inline_.instruction;
    }
    inline_.instruction = found;
    inline_.recall = back;
    drawInstruction(ic);
}

void PrismType::endInstruction(InputContext *ic) {
    ic->setEnablePreedit(inline_.preeditWasEnabled);
    auto *state = ic->propertyFor(&factory_);
    state->pauseTimer.reset();
    prism_session_reset(state->session);
}

bool PrismType::instructing(InputContext *ic) const {
    return inline_.stage == InlineRun::Stage::Instruction && inline_.ic.get() == ic;
}

std::optional<std::string> PrismType::beforeCursor(InputContext *ic, size_t chars) const {
    if (instructing(ic)) {
        const auto &text = inline_.instruction;
        const size_t length = utf8::length(text);
        return std::string(utf8::nextNChar(text.begin(), length - std::min(length, chars)),
                           text.end());
    }
    return textBeforeCursor(ic, chars);
}

std::string PrismType::afterCursor(InputContext *ic) const {
    return instructing(ic) ? std::string() : textAfterCursor(ic);
}

void PrismType::instructionKey(KeyEvent &event) {
    auto *ic = event.inputContext();
    if (event.isRelease() || inline_.stage != InlineRun::Stage::Instruction ||
        inline_.ic.get() != ic) {
        return;
    }
    const Key &key = event.key();
    if (key.isModifier()) {
        return;
    }
    // Nothing typed for the instruction reaches the program.
    event.filterAndAccept();
    const auto sym = key.sym();
    const bool plain = !key.states().testAny(
        KeyStates{KeyState::Ctrl, KeyState::Alt, KeyState::Super, KeyState::Hyper});
    const bool action = sym == FcitxKey_Return || sym == FcitxKey_KP_Enter ||
                        sym == FcitxKey_Escape || sym == FcitxKey_BackSpace ||
                        sym == FcitxKey_Up || sym == FcitxKey_Down || sym == FcitxKey_Tab;
    if (!action) {
        // A key the input method left alone types itself, as a commit, so it
        // lands after what the input method committed for the same key even
        // when the frontend holds commits until the key is handled.
        // As in a field: conversion counts a key typed itself, and a
        // replayed key by its commit.
        const uint32_t code = Key::keySymToUnicode(sym);
        if (plain && code >= 0x20 && code != 0x7f) {
            auto *state = ic->propertyFor(&factory_);
            if (state->replaying) {
                ic->commitString(Key::keySymToUTF8(sym));
            } else {
                commit(ic, state, Key::keySymToUTF8(sym));
            }
        }
        return;
    }
    // The input method's commits for this key may still be on their way.
    dispatcher_.schedule([this, ref = ic->watch(), sym]() {
        auto *ic = ref.get();
        if (!ic || inline_.stage != InlineRun::Stage::Instruction || inline_.ic.get() != ic) {
            return;
        }
        switch (sym) {
        case FcitxKey_Return:
        case FcitxKey_KP_Enter: {
            if (isBlank(inline_.instruction)) {
                return;
            }
            prism_engine_instruction_used(engine_, inline_.instruction.c_str());
            endInstruction(ic);
            runInline(ic, inline_.preset);
            break;
        }
        case FcitxKey_Escape:
            debugLog("ai: instruction cancelled");
            closeInline();
            break;
        case FcitxKey_BackSpace:
            if (!inline_.instruction.empty()) {
                auto &text = inline_.instruction;
                const auto chars = utf8::length(text);
                text.erase(utf8::nextNChar(text.begin(), chars - 1) - text.begin());
                inline_.recall = -1;
                drawInstruction(ic);
            }
            break;
        case FcitxKey_Up:
            recallInstruction(ic, 1);
            break;
        case FcitxKey_Down:
            recallInstruction(ic, -1);
            break;
        case FcitxKey_Tab: {
            const std::string preset = inline_.preset;
            const std::string instruction = inline_.instruction;
            const std::string values = inline_.values;
            closeInline();
            startAi(ic, preset, {}, instruction, values);
            break;
        }
        default:
            break;
        }
    });
}

void PrismType::runInline(InputContext *ic, const std::string &preset) {
    inline_.preset = preset;
    inline_.output = prism_engine_preset_output(engine_, preset.c_str());
    inline_.id = prism_inline_start(engine_, preset.c_str(), inline_.pending.original.c_str(),
                                    inline_.instruction.c_str(), inline_.values.c_str());
    if (inline_.id == 0) {
        closeInline();
        showInfo(ic, "Prism: cannot start prism-type");
        return;
    }
    inline_.stage = InlineRun::Stage::Running;
    debugLog("ai: " + preset + " runs on " + inline_.pending.source);
    ic->inputPanel().setCandidateList(nullptr);
    ic->inputPanel().setAuxUp(Text("Prism · " + preset + " · working…"));
    ic->inputPanel().setAuxDown(Text(runningHint()));
    ic->updateUserInterface(UserInterfaceComponent::InputPanel);
}

void PrismType::drawPalette(InputContext *ic) {
    std::vector<Text> rows;
    for (size_t i = 0; i < inline_.presets.size(); i++) {
        const std::string label = i < 9 ? std::to_string(i + 1) + "  " : "   ";
        rows.emplace_back(label + inline_.presets[i]);
    }
    auto list = std::make_unique<DisplayOnlyCandidateList>();
    list->setContent(std::move(rows));
    list->setLayoutHint(CandidateLayoutHint::Vertical);
    list->setCursorIndex(inline_.cursor);
    ic->inputPanel().setCandidateList(std::move(list));
    ic->inputPanel().setAuxUp(Text("Prism · pick an automation"));
    ic->inputPanel().setAuxDown(Text("↑↓ Enter · 1–9 · Esc"));
    ic->updateUserInterface(UserInterfaceComponent::InputPanel);
}

void PrismType::drawLines(InputContext *ic, const std::string &title, const std::string &hint) {
    std::vector<Text> rows;
    const uint32_t lines = prism_inline_line_count(engine_);
    for (uint32_t l = 0; l < lines; l++) {
        Text row;
        const uint32_t runs = prism_inline_run_count(engine_, l);
        for (uint32_t r = 0; r < runs; r++) {
            uint32_t style = PRISM_STYLE_PLAIN;
            const char *text = prism_inline_run(engine_, l, r, &style);
            TextFormatFlags format;
            if (style == PRISM_STYLE_REMOVED) {
                format = TextFormatFlag::Strike;
            } else if (style == PRISM_STYLE_ADDED) {
                format = TextFormatFlags{TextFormatFlag::Underline, TextFormatFlag::Bold};
            }
            row.append(text, format);
        }
        rows.push_back(std::move(row));
    }
    if (rows.empty()) {
        ic->inputPanel().setCandidateList(nullptr);
    } else {
        auto list = std::make_unique<DisplayOnlyCandidateList>();
        list->setContent(std::move(rows));
        list->setLayoutHint(CandidateLayoutHint::Vertical);
        list->setCursorIndex(-1);
        ic->inputPanel().setCandidateList(std::move(list));
    }
    ic->inputPanel().setAuxUp(Text("Prism · " + title));
    ic->inputPanel().setAuxDown(Text(hint));
    ic->updateUserInterface(UserInterfaceComponent::InputPanel);
}

void PrismType::closeInline() {
    if (inline_.stage == InlineRun::Stage::Running) {
        prism_inline_cancel(engine_, inline_.id);
    }
    if (auto *ic = inline_.ic.get(); ic && inline_.stage == InlineRun::Stage::Instruction) {
        // The input method may still hold part of the instruction, which
        // must not land in the field.
        dropCommits_ = ic->watch();
        switching_ = true;
        ic->reset();
        switching_ = false;
        endInstruction(ic);
    }
    const bool shown = inline_.stage != InlineRun::Stage::Hidden;
    // Hidden first: redrawing the panel must not bring the instruction back.
    inline_.stage = InlineRun::Stage::Hidden;
    if (auto *ic = inline_.ic.get(); ic && shown) {
        ic->inputPanel().setCandidateList(nullptr);
        ic->inputPanel().setAuxUp(Text());
        ic->inputPanel().setAuxDown(Text());
        ic->updateUserInterface(UserInterfaceComponent::InputPanel);
    }
    inline_ = InlineRun{};
}

void PrismType::processInlineUpdates() {
    uint64_t id = 0;
    uint32_t kind = 0;
    uint32_t output = 0;
    const char *text = nullptr;
    while (prism_inline_poll(engine_, &id, &kind, &output, &text)) {
        if (const auto found = background_.find(id); found != background_.end()) {
            if (kind != PRISM_PROGRESS) {
                BackgroundRun run = std::move(found->second);
                background_.erase(found);
                finishBackground(std::move(run), kind, output, text ? text : "");
            }
            continue;
        }
        if (inline_.stage != InlineRun::Stage::Running || id != inline_.id) {
            continue;
        }
        auto *ic = inline_.ic.get();
        if (!ic) {
            closeInline();
            continue;
        }
        if (kind == PRISM_PROGRESS) {
            drawLines(ic, inline_.preset + " · working…", runningHint());
            continue;
        }
        inline_.stage = InlineRun::Stage::Result;
        inline_.failed = kind == PRISM_ERROR;
        inline_.output = output;
        inline_.pending.result = text ? text : "";
        if (!inline_.failed && (output == PRISM_OUTPUT_NONE || output == PRISM_OUTPUT_INSERT ||
                                output == PRISM_OUTPUT_NOTE)) {
            const std::string result = inline_.pending.result;
            closeInline();
            if (output == PRISM_OUTPUT_INSERT) {
                insertAtCursor(ic, result, false);
            } else if (output == PRISM_OUTPUT_NOTE) {
                debugLog("ai: note shown");
                showText(ic, result);
            } else {
                debugLog("ai: done, with nothing to show");
            }
        } else if (!inline_.failed && inline_.takeWhenDone) {
            takeInline(ic);
        } else {
            showResult(ic);
        }
    }
}

void PrismType::finishBackground(BackgroundRun run, uint32_t kind, uint32_t output,
                                 const std::string &text) {
    auto *ic = run.pending.ic.get();
    if (!run.program.empty() && !(ic && ic->hasFocus())) {
        ic = instance_->inputContextManager().lastFocusedInputContext();
        if (ic && ic->program() != run.program) {
            ic = nullptr;
        }
    }
    const bool failed = kind == PRISM_ERROR;
    if (!failed && output == PRISM_OUTPUT_NONE) {
        debugLog("ai: " + run.preset + " done in the background");
        return;
    }
    // Text only goes where it was meant to, never where focus went since.
    if (!ic || !ic->hasFocus() || isPrivateField(ic)) {
        debugLog("ai: " + run.preset + " finished after focus left");
        return;
    }
    if (!failed && output == PRISM_OUTPUT_INSERT) {
        insertAtCursor(ic, text, true);
        return;
    }
    if (!failed && output == PRISM_OUTPUT_NOTE) {
        debugLog("ai: note shown");
        showText(ic, text);
        return;
    }
    if (inline_.stage != InlineRun::Stage::Hidden) {
        debugLog("ai: the panel is in use, so " + run.preset + " shows nothing");
        return;
    }
    hideSuggestions();
    // The shown result belongs to this field's profile.
    prism_engine_select(engine_, ic->program().c_str(), capsOf(ic));
    inline_ = InlineRun{};
    inline_.ic = ic->watch();
    inline_.stage = InlineRun::Stage::Result;
    inline_.preset = run.preset;
    inline_.output = output;
    inline_.failed = failed;
    inline_.pending = std::move(run.pending);
    inline_.pending.ic = ic->watch();
    inline_.pending.result = text;
    inline_.values = run.values;
    showResult(ic);
}

// Draws the result, or the error, of the last update polled.
void PrismType::showResult(InputContext *ic) {
    debugLog(inline_.failed ? "ai: the automation failed" : "ai: result shown");
    if (inline_.failed) {
        drawLines(ic, inline_.preset + " · error", "Esc close");
        return;
    }
    const bool answer = inline_.output == PRISM_OUTPUT_ANSWER;
    drawLines(ic, inline_.preset,
              answer ? "Enter copy · Tab window · Esc close"
                     : "Enter apply · Tab window · Esc cancel");
}

// What Enter does while the automation still runs, as the panel says it.
std::string PrismType::runningHint() const {
    if (inline_.output == PRISM_OUTPUT_INSERT || inline_.output == PRISM_OUTPUT_NONE ||
        inline_.output == PRISM_OUTPUT_NOTE) {
        return "Esc cancel";
    }
    const bool answer = inline_.output == PRISM_OUTPUT_ANSWER;
    if (inline_.takeWhenDone) {
        return answer ? "Copies when done · Esc cancel" : "Applies when done · Esc cancel";
    }
    return answer ? "Enter copy when done · Esc cancel" : "Enter apply when done · Esc cancel";
}

// Takes the result: an answer is copied, anything else replaces the text.
void PrismType::takeInline(InputContext *ic) {
    PendingAi pending = std::move(inline_.pending);
    const bool answer = inline_.output == PRISM_OUTPUT_ANSWER;
    closeInline();
    if (answer) {
        copyToClipboard(pending.result);
        showInfo(ic, "Prism: copied");
    } else {
        applyAi(ic, pending);
    }
}

bool PrismType::handleInlineKey(KeyEvent &event) {
    auto *ic = event.inputContext();
    if (inline_.stage == InlineRun::Stage::Hidden || inline_.ic.get() != ic) {
        return false;
    }
    const Key &key = event.key();
    if (key.isModifier()) {
        return true;
    }
    // The instruction is typed through the input method, with conversion
    // as in a field; what the input method leaves alone comes back in
    // `instructionKey`.
    if (inline_.stage == InlineRun::Stage::Instruction) {
        return false;
    }
    const auto sym = key.sym();
    const bool enter = sym == FcitxKey_Return || sym == FcitxKey_KP_Enter;
    if (sym == FcitxKey_Escape) {
        closeInline();
        event.filterAndAccept();
        return true;
    }
    switch (inline_.stage) {
    case InlineRun::Stage::Palette: {
        const int count = static_cast<int>(inline_.presets.size());
        if (count == 0) {
            break;
        }
        int pick = -1;
        if (sym == FcitxKey_Up || sym == FcitxKey_Down) {
            inline_.cursor = (inline_.cursor + (sym == FcitxKey_Up ? count - 1 : 1)) % count;
            drawPalette(ic);
            event.filterAndAccept();
            return true;
        }
        if (enter) {
            pick = inline_.cursor;
        } else if (sym >= FcitxKey_1 && sym <= FcitxKey_9 && key.states() == KeyStates()) {
            pick = static_cast<int>(sym - FcitxKey_1);
        }
        if (pick >= 0 && pick < count) {
            const std::string preset = inline_.presets[static_cast<size_t>(pick)];
            startPreset(ic, preset);
            event.filterAndAccept();
            return true;
        }
        break;
    }
    case InlineRun::Stage::Result:
        if (enter && !inline_.failed) {
            takeInline(ic);
            event.filterAndAccept();
            return true;
        }
        if (sym == FcitxKey_Tab && !inline_.failed) {
            const std::string preset = inline_.preset;
            const std::string result = inline_.pending.result;
            const std::string instruction = inline_.instruction;
            const std::string values = inline_.values;
            closeInline();
            startAi(ic, preset, result, instruction, values);
            event.filterAndAccept();
            return true;
        }
        break;
    default:
        break;
    }
    // Enter never goes on to the application: the text the automation works on
    // may be selected, and Enter would replace it. While it runs, Enter
    // asks for the result as soon as it is done; after an error it closes
    // the panel.
    if (enter) {
        if (inline_.stage == InlineRun::Stage::Running) {
            inline_.takeWhenDone = true;
            ic->inputPanel().setAuxDown(Text(runningHint()));
            ic->updateUserInterface(UserInterfaceComponent::InputPanel);
        } else {
            closeInline();
        }
        debugLog("ai: Enter kept from the application");
        event.filterAndAccept();
        return true;
    }
    // Any other key dismisses the panel and goes on to the application.
    debugLog("ai: panel closed by a key");
    closeInline();
    return false;
}

void PrismType::schedulePause(InputContext *ic, State *state) {
    const uint32_t ms = prism_engine_pause_ms(engine_, state->session);
    if (ms == 0 || !prism_session_typing(state->session)) {
        return;
    }
    state->pauseTimer = instance_->eventLoop().addTimeEvent(
        CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + uint64_t{ms} * 1000, 0,
        [this, ref = ic->watch()](EventSourceTime *, uint64_t) {
            auto *target = ref.get();
            if (!target || !target->hasFocus()) {
                return true;
            }
            const int mode = modeOf(target);
            if (mode == kInactive) {
                return true;
            }
            auto *state = target->propertyFor(&factory_);
            settleMove(target, state);
            // The client hasn't caught up with the last conversion.
            if (state->after.run) {
                schedulePause(target, state);
                return true;
            }
            PrismAction action{};
            if (prism_session_pause(engine_, state->session, static_cast<uint32_t>(mode), false,
                                    &action)) {
                apply(target, state, action);
                if (const char *hint = prism_session_hint(engine_, state->session)) {
                    showInfo(target, hint);
                }
            }
            return true;
        });
}

void PrismType::learnPair(InputContext *ic, State *state) {
    if (!state->learnPending) {
        return;
    }
    const auto before = textBeforeCursor(ic);
    if (!before || before->empty() || before->back() != ' ' || *before == state->lastLearned) {
        return;
    }
    state->learnPending = false;
    state->lastLearned = *before;
    // A held word may still flip (agent dp → agent 에).
    if (prism_session_holding(state->session)) {
        return;
    }
    prism_predict_learn(engine_, ic->program().c_str(), capsOf(ic), before->c_str());
}

void PrismType::scheduleSuggestions(InputContext *ic, State *state) {
    uint32_t delay = 0;
    const char *accept = nullptr;
    if (isPrivateField(ic) ||
        !prism_predict_settings(engine_, ic->program().c_str(), capsOf(ic), &delay, &accept)) {
        return;
    }
    // Romaji input methods use Space to convert, not to end a word.
    if (const auto *entry = instance_->inputMethodEntry(ic);
        entry && prism_engine_lang_of_im(engine_, entry->uniqueName().c_str(),
                                         entry->isKeyboard()) == PRISM_KANA) {
        return;
    }
    state->learnPending = true;
    suggest_.accept.clear();
    for (const auto &key : Key::keyListFromString(accept ? accept : "")) {
        suggest_.accept.push_back(key.normalize());
    }
    suggest_.acceptName = accept ? accept : "";
    suggestTimer_ = instance_->eventLoop().addTimeEvent(
        CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + uint64_t{delay} * 1000, 0,
        [this, ref = ic->watch()](EventSourceTime *, uint64_t) {
            auto *target = ref.get();
            if (!target || !target->hasFocus()) {
                return true;
            }
            learnPair(target, target->propertyFor(&factory_));
            if (inline_.stage != InlineRun::Stage::Hidden || !preeditText(target).empty()) {
                return true;
            }
            if (const auto before = textBeforeCursor(target);
                before && !before->empty() && before->back() == ' ') {
                showSuggestions(target, *before);
            }
            return true;
        });
}

void PrismType::showSuggestions(InputContext *ic, const std::string &before) {
    const uint32_t count = prism_predict(engine_, ic->program().c_str(), capsOf(ic), before.c_str());
    if (count == 0) {
        return;
    }
    suggest_.ic = ic->watch();
    suggest_.before = before;
    suggest_.words.clear();
    auto list = std::make_unique<CommonCandidateList>();
    std::vector<std::string> labels;
    for (uint32_t i = 0; i < count; i++) {
        suggest_.words.emplace_back(prism_predict_word(engine_, i));
        labels.push_back(std::to_string(i + 1) + " ");
    }
    list->setLabels(labels);
    list->setPageSize(static_cast<int>(count));
    list->setLayoutHint(CandidateLayoutHint::Horizontal);
    for (size_t i = 0; i < suggest_.words.size(); i++) {
        list->append<SuggestionWord>(Text(suggest_.words[i]),
                                     [this, i](InputContext *target) { insertSuggestion(target, i); });
    }
    list->setGlobalCursorIndex(0);
    ic->inputPanel().setCandidateList(std::move(list));
    std::string hint = "Alt+1–" + std::to_string(count) + " · Esc";
    if (!suggest_.acceptName.empty()) {
        hint = suggest_.acceptName + " · " + hint;
    }
    ic->inputPanel().setAuxDown(Text(hint));
    ic->updateUserInterface(UserInterfaceComponent::InputPanel);
}

void PrismType::hideSuggestions() {
    suggestTimer_.reset();
    if (auto *ic = suggest_.ic.get(); ic && !suggest_.words.empty()) {
        ic->inputPanel().setCandidateList(nullptr);
        ic->inputPanel().setAuxDown(Text());
        ic->updateUserInterface(UserInterfaceComponent::InputPanel);
    }
    suggest_.words.clear();
    suggest_.ic.unwatch();
}

bool PrismType::handleSuggestionKey(KeyEvent &event) {
    auto *ic = event.inputContext();
    if (suggest_.words.empty() || suggest_.ic.get() != ic) {
        return false;
    }
    const Key &key = event.key();
    if (key.isModifier()) {
        return false;
    }
    int pick = -1;
    if (!suggest_.accept.empty() && key.checkKeyList(suggest_.accept)) {
        pick = 0;
    } else if (key.sym() >= FcitxKey_1 && key.sym() <= FcitxKey_9 &&
               key.states() == KeyStates{KeyState::Alt}) {
        pick = static_cast<int>(key.sym() - FcitxKey_1);
    } else if (key.sym() == FcitxKey_Escape) {
        hideSuggestions();
        event.filterAndAccept();
        return true;
    }
    if (pick < 0 || static_cast<size_t>(pick) >= suggest_.words.size()) {
        return false;
    }
    insertSuggestion(ic, static_cast<size_t>(pick));
    event.filterAndAccept();
    return true;
}

void PrismType::insertSuggestion(InputContext *ic, size_t index) {
    if (suggest_.ic.get() != ic || index >= suggest_.words.size()) {
        return;
    }
    const std::string word = suggest_.words[index];
    const std::string before = suggest_.before + word + " ";
    hideSuggestions();
    auto *state = ic->propertyFor(&factory_);
    prism_session_reset(state->session);
    commit(ic, state, word + " ");
    state->learnPending = false;
    state->lastLearned = before;
    prism_predict_learn(engine_, ic->program().c_str(), capsOf(ic), before.c_str());
    debugLog("suggestion " + std::to_string(index + 1) + " inserted");
    // Like a phone keyboard, offer what may follow right away.
    showSuggestions(ic, before);
}

} // namespace prismtype

// The second form is all that older fcitx5 knows.
#ifdef FCITX_ADDON_FACTORY_V2_BACKWARDS
FCITX_ADDON_FACTORY_V2_BACKWARDS(prismtype, prismtype::PrismTypeFactory)
#else
FCITX_ADDON_FACTORY(prismtype::PrismTypeFactory)
#endif
