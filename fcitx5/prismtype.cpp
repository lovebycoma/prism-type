// fcitx5 addon for Prism Type. It only translates fcitx5 events into calls to
// the Rust engine (libprism_fcitx) and applies the actions it returns.

#include "prismtype.h"

#include <clipboard_public.h>
#include <fcitx-utils/capabilityflags.h>
#include <fcitx-utils/log.h>
#include <fcitx-utils/utf8.h>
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

Key keyForPhysical(char c) {
    for (const auto &k : kKeys) {
        if (k.lower == c || k.upper == c) {
            KeyStates states;
            if (k.upper == c && k.lower != c) {
                states |= KeyState::Shift;
            }
            return Key(Key::keySymFromUnicode(static_cast<unsigned char>(c)), states,
                       k.code + kXkbOffset);
        }
    }
    return Key(Key::keySymFromUnicode(static_cast<unsigned char>(c)));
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

} // namespace

PrismType::PrismType(Instance *instance)
    : instance_(instance), engine_(prism_engine_new()),
      factory_([](InputContext &) { return new State; }) {
    instance_->inputContextManager().registerProperty("prismTypeState", &factory_);
    loadHotkeys();

    handlers_.emplace_back(instance_->watchEvent(
        EventType::InputContextKeyEvent, EventWatcherPhase::PreInputMethod,
        [this](Event &event) { onKey(static_cast<KeyEvent &>(event)); }));

    handlers_.emplace_back(instance_->watchEvent(
        EventType::InputContextCommitString, EventWatcherPhase::PreInputMethod,
        [this](Event &event) {
            auto &commit = static_cast<CommitStringEvent &>(event);
            auto *state = commit.inputContext()->propertyFor(&factory_);
            if (!state->ignore.empty() && state->ignore.front() == commit.text()) {
                state->ignore.pop_front();
                return;
            }
            prism_session_committed(state->session, commit.text().c_str());
        }));

    auto resetOn = [this](EventType type) {
        handlers_.emplace_back(instance_->watchEvent(
            type, EventWatcherPhase::PreInputMethod, [this](Event &event) {
                if (switching_) {
                    return;
                }
                auto *ic = static_cast<InputContextEvent &>(event).inputContext();
                prism_session_reset(ic->propertyFor(&factory_)->session);
            }));
    };
    resetOn(EventType::InputContextFocusOut);
    resetOn(EventType::InputContextReset);

    handlers_.emplace_back(instance_->watchEvent(
        EventType::InputContextFocusIn, EventWatcherPhase::PreInputMethod, [this](Event &event) {
            auto *ic = static_cast<InputContextEvent &>(event).inputContext();
            prism_session_reset(ic->propertyFor(&factory_)->session);
            prism_engine_reload_if_changed(engine_);
            loadHotkeys();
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
            auto *ic = static_cast<InputContextEvent &>(event).inputContext();
            prism_session_mode_switched(ic->propertyFor(&factory_)->session);
        }));

    aiEvent_ = instance_->eventLoop().addIOEvent(
        prism_engine_event_fd(engine_), IOEventFlag::In,
        [this](EventSourceIO *, int, IOEventFlags) {
            processAiReplies();
            return true;
        });
}

PrismType::~PrismType() {
    handlers_.clear();
    aiEvent_.reset();
    applyTimer_.reset();
    prism_engine_free(engine_);
}

void PrismType::reloadConfig() {
    prism_engine_reload_if_changed(engine_);
    loadHotkeys();
}

void PrismType::loadHotkeys() {
    hotkeys_.clear();
    const uint32_t count = prism_engine_hotkey_count(engine_);
    for (uint32_t i = 0; i < count; i++) {
        hotkeys_.emplace_back(prism_engine_hotkey_action(engine_, i),
                              Key::keyListFromString(prism_engine_hotkey_keys(engine_, i)));
    }
}

AddonInstance *PrismType::clipboard() {
    return instance_->addonManager().addon("clipboard", true);
}

void PrismType::showInfo(InputContext *ic, const std::string &message) {
    instance_->showCustomInputMethodInformation(ic, message);
}

void PrismType::copyToClipboard(const std::string &text) {
    if (auto *cb = clipboard()) {
        cb->call<IClipboard::setClipboard>("prism-type", text);
    }
}

bool PrismType::isLanguageKey(const Key &key) const {
    return key.sym() == FcitxKey_Hangul || key.sym() == FcitxKey_Zenkaku_Hankaku ||
           key.sym() == FcitxKey_Eisu_toggle ||
           key.checkKeyList(instance_->globalConfig().triggerKeys());
}

int PrismType::modeOf(InputContext *ic) {
    const auto caps = ic->capabilityFlags();
    if (caps.test(CapabilityFlag::Password) || caps.test(CapabilityFlag::Sensitive)) {
        return kInactive;
    }
    if (!prism_engine_active(engine_, ic->program().c_str())) {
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
    if (langs != langs_) {
        langs_ = langs;
        prism_engine_set_langs(engine_, langs);
    }
    for (int i = 0; i < 3; i++) {
        ims_[i] = found[i];
    }
    return current;
}

bool PrismType::handleHotkey(KeyEvent &event) {
    const Key &key = event.key();
    auto *ic = event.inputContext();
    for (const auto &[action, keys] : hotkeys_) {
        if (keys.empty() || !key.checkKeyList(keys)) {
            continue;
        }
        if (ic->capabilityFlags().test(CapabilityFlag::Password)) {
            return false;
        }
        prism_session_reset(ic->propertyFor(&factory_)->session);
        static const std::string presetPrefix = "preset:";
        if (action == "toggle_conversion") {
            const bool on = prism_engine_toggle_pause(engine_);
            showInfo(ic, on ? "Prism: auto conversion on" : "Prism: auto conversion paused");
        } else if (ic->program() != "prism-type-gui") {
            startAi(ic, action.rfind(presetPrefix, 0) == 0 ? action.substr(presetPrefix.size())
                                                            : std::string());
        }
        event.filterAndAccept();
        return true;
    }
    return false;
}

std::string PrismType::preeditText(InputContext *ic) const {
    auto text = ic->inputPanel().clientPreedit().toString();
    if (text.empty()) {
        text = ic->inputPanel().preedit().toString();
    }
    return text;
}

void PrismType::onKey(KeyEvent &event) {
    if (event.isRelease()) {
        return;
    }
    auto *ic = event.inputContext();
    auto *state = ic->propertyFor(&factory_);
    if (state->replaying) {
        return;
    }
    state->ignore.clear();
    if (handleHotkey(event)) {
        return;
    }
    const Key &key = event.key();
    if (key.isModifier()) {
        return;
    }
    const int mode = modeOf(ic);
    if (mode == kInactive) {
        prism_session_reset(state->session);
        return;
    }
    const auto lang = static_cast<uint32_t>(mode);

    if (isLanguageKey(key)) {
        PrismAction action{};
        if (prism_engine_undo_enabled(engine_) &&
            prism_session_undo(engine_, state->session, &action)) {
            apply(ic, state, action);
            event.filterAndAccept();
        }
        return;
    }
    if (key.states().testAny(KeyStates{KeyState::Ctrl, KeyState::Alt, KeyState::Super,
                                       KeyState::Hyper})) {
        prism_session_reset(state->session);
        return;
    }
    if (key.sym() == FcitxKey_BackSpace) {
        prism_session_backspace(state->session, lang, preeditText(ic).empty());
        return;
    }
    const uint32_t physical = physicalChar(event.rawKey(), key);
    if (physical == 0) {
        prism_session_reset(state->session);
        return;
    }
    PrismAction action{};
    prism_session_key(engine_, state->session, physical, lang, &action);
    if (action.kind == PRISM_NONE) {
        return;
    }
    apply(ic, state, action);
    if (!action.pass_key) {
        event.filterAndAccept();
    }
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
}

void PrismType::deleteBefore(InputContext *ic, int chars) {
    if (ic->capabilityFlags().test(CapabilityFlag::SurroundingText)) {
        ic->deleteSurroundingText(-chars, chars);
        return;
    }
    for (int i = 0; i < chars; i++) {
        ic->forwardKey(Key(FcitxKey_BackSpace), false);
        ic->forwardKey(Key(FcitxKey_BackSpace), true);
    }
}

void PrismType::commit(InputContext *ic, State *state, const std::string &text) {
    state->ignore.push_back(text);
    ic->commitString(text);
}

void PrismType::replay(InputContext *ic, State *state, const std::string &keys, uint32_t lang) {
    state->replaying = true;
    for (char c : keys) {
        const Key key = lang == PRISM_KANA ? keyForTyped(c) : keyForPhysical(c);
        KeyEvent press(ic, key);
        if (!ic->keyEvent(press)) {
            ic->commitString(std::string(1, c));
        }
        KeyEvent release(ic, key, true);
        ic->keyEvent(release);
    }
    state->replaying = false;
}

void PrismType::apply(InputContext *ic, State *state, const PrismAction &action) {
    const std::string text = action.text ? action.text : "";
    const int mode = modeOf(ic);
    const uint32_t current = mode == kInactive ? PRISM_LATIN : static_cast<uint32_t>(mode);
    const std::string preedit = preeditText(ic);
    const int preeditChars = static_cast<int>(utf8::length(preedit));
    int remove = action.delete_chars;

    switching_ = true;
    if (action.lang != current && current == PRISM_KANA) {
        // A romaji preedit holds the whole word and nothing else, so drop it.
        if (!preedit.empty()) {
            ic->reset();
        }
        switchTo(ic, action.lang);
        switching_ = true;
        if (remove < 0) {
            remove = static_cast<int>(prism_session_on_screen(state->session));
        }
    } else if (action.lang != current) {
        // Switching away from Hangul commits the preedit, so delete it too.
        if (!preedit.empty()) {
            state->ignore.push_back(preedit);
        }
        switchTo(ic, action.lang);
        switching_ = true;
        if (remove < 0) {
            remove = static_cast<int>(prism_session_on_screen(state->session)) + preeditChars;
        }
    } else {
        if (!preedit.empty()) {
            ic->reset();
        }
        if (remove < 0) {
            remove = static_cast<int>(prism_session_on_screen(state->session));
        }
    }
    if (remove > 0) {
        deleteBefore(ic, remove);
    }
    if (action.kind == PRISM_COMMIT && !text.empty()) {
        commit(ic, state, text);
    }
    prism_session_applied(engine_, state->session);
    switching_ = false;
    if (action.kind == PRISM_REPLAY) {
        replay(ic, state, text, action.lang);
    }
    if (action.on_screen_after >= 0) {
        prism_session_set_on_screen(state->session, action.on_screen_after);
    }
}

void PrismType::startAi(InputContext *ic, const std::string &preset) {
    PendingAi pending;
    pending.ic = ic->watch();
    const auto &surrounding = ic->surroundingText();
    if (ic->capabilityFlags().test(CapabilityFlag::SurroundingText) && surrounding.isValid()) {
        pending.cursor = surrounding.cursor();
        pending.anchor = surrounding.anchor();
        if (surrounding.cursor() != surrounding.anchor()) {
            pending.source = "selection";
            pending.original = surrounding.selectedText();
        } else if (!surrounding.text().empty()) {
            pending.source = "field";
            pending.original = surrounding.text();
        }
    }
    if (pending.original.empty()) {
        if (auto *cb = clipboard()) {
            pending.original = cb->call<IClipboard::primary>(ic);
            if (!pending.original.empty()) {
                pending.source = "primary";
            }
        }
    }
    if (pending.source.empty()) {
        pending.source = "none";
    }
    const uint64_t id =
        prism_ai_start(engine_, preset.c_str(), pending.original.c_str(), pending.source.c_str());
    if (id == 0) {
        showInfo(ic, "Prism: cannot start prism-type-gui");
        return;
    }
    pending_.emplace(id, std::move(pending));
}

void PrismType::processAiReplies() {
    uint64_t id = 0;
    bool accepted = false;
    const char *text = nullptr;
    while (prism_ai_poll(engine_, &id, &accepted, &text)) {
        auto it = pending_.find(id);
        if (it == pending_.end()) {
            continue;
        }
        PendingAi pending = std::move(it->second);
        pending_.erase(it);
        if (!accepted) {
            continue;
        }
        pending.result = text ? text : "";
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

void PrismType::applyAi(InputContext *ic, PendingAi &pending) {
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
    } else if (pending.source == "field") {
        if (known && surrounding.text() == pending.original &&
            surrounding.cursor() == surrounding.anchor()) {
            ic->deleteSurroundingText(-static_cast<int>(surrounding.cursor()),
                                      utf8::length(surrounding.text()));
            ic->commitString(pending.result);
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

} // namespace prismtype

FCITX_ADDON_FACTORY_V2_BACKWARDS(prismtype, prismtype::PrismTypeFactory)
