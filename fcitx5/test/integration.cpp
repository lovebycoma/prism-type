// Runs a private fcitx5 instance with the test frontend, keyboard-us,
// fcitx5-hangul, a stand-in romaji engine, and the Prism Type addon, then
// types into a simulated text field. It never talks to the user's running fcitx5.

#include <unistd.h>
#include <algorithm>
#include <cctype>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <memory>
#include <fstream>
#include <functional>
#include <sstream>
#include <string>
#include <vector>

#include <fcitx-utils/event.h>
#include <fcitx-utils/eventdispatcher.h>
#include <fcitx-utils/key.h>
#include <fcitx-utils/log.h>
#include <fcitx-utils/utf8.h>
#include <fcitx/addonfactory.h>
#include <fcitx/addonloader.h>
#include <fcitx-config/rawconfig.h>
#include <fcitx/addonmanager.h>
#include <fcitx/inputmethodengine.h>
#include <fcitx/inputmethodentry.h>
#include <fcitx/event.h>
#include <fcitx/inputcontextmanager.h>
#include <fcitx/inputmethodgroup.h>
#include <fcitx/candidatelist.h>
#include <fcitx/inputpanel.h>
#include <fcitx/inputmethodmanager.h>
#include <fcitx/instance.h>

#include "testfrontend_public.h"

using namespace fcitx;

namespace {

int failures = 0;

// Stands in for fcitx5's built-in keyboard engine, which is linked into the
// fcitx5 executable. Like the real one without hints, it passes keys through.
class PassThroughKeyboard : public InputMethodEngineV2 {
public:
    std::vector<InputMethodEntry> listInputMethods() override {
        std::vector<InputMethodEntry> list;
        list.emplace_back("keyboard-us", "English (US)", "en", "keyboard");
        list.emplace_back("keyboard-us-dvorak", "English (Dvorak)", "en", "keyboard");
        return list;
    }
    void keyEvent(const InputMethodEntry &, KeyEvent &) override {}
};

class PassThroughKeyboardFactory : public AddonFactory {
public:
    AddonInstance *create(AddonManager *) override { return new PassThroughKeyboard; }
};

// Stands in for mozc: romaji become kana in a preedit, Space and Enter commit
// it. Like the worst case of a real engine, deactivating commits the preedit.
class RomajiEngine : public InputMethodEngineV2 {
public:
    std::vector<InputMethodEntry> listInputMethods() override {
        std::vector<InputMethodEntry> list;
        list.emplace_back("mozc", "Mozc", "ja", "mozc");
        return list;
    }

    void keyEvent(const InputMethodEntry &, KeyEvent &event) override {
        if (event.isRelease()) {
            return;
        }
        auto *ic = event.inputContext();
        const auto sym = event.key().sym();
        if ((sym == FcitxKey_space || sym == FcitxKey_Return) && !romaji_.empty()) {
            commit(ic);
            event.filterAndAccept();
            return;
        }
        // Space with nothing to convert types the wide space.
        if (sym == FcitxKey_space) {
            ic->commitString("\u3000");
            event.filterAndAccept();
            return;
        }
        if (sym == FcitxKey_BackSpace && !romaji_.empty()) {
            romaji_.pop_back();
            update(ic);
            event.filterAndAccept();
            return;
        }
        if ((sym >= FcitxKey_a && sym <= FcitxKey_z) || sym == FcitxKey_minus) {
            romaji_ += static_cast<char>(sym);
            update(ic);
            event.filterAndAccept();
        }
    }

    void reset(const InputMethodEntry &, InputContextEvent &event) override {
        romaji_.clear();
        update(event.inputContext());
    }

    void deactivate(const InputMethodEntry &, InputContextEvent &event) override {
        if (!romaji_.empty()) {
            commit(event.inputContext());
        }
    }

private:
    static std::string kana(const std::string &romaji) {
        static const std::pair<const char *, const char *> table[] = {
            {"shi", "し"}, {"ri", "り"}, {"ga", "が"}, {"to", "と"}, {"wa", "わ"}, {"ta", "た"},
            {"ha", "は"},  {"he", "へ"}, {"a", "あ"},  {"i", "い"},  {"u", "う"},  {"e", "え"},
            {"o", "お"},   {"ko", "こ"}, {"hi", "ひ"}, {"ge", "げ"}, {"mu", "む"}, {"-", "ー"},
            {"bo", "ぼ"},  {"ka", "か"}, {"do", "ど"}, {"mo", "も"},
        };
        std::string out;
        size_t i = 0;
        while (i < romaji.size()) {
            bool matched = false;
            for (const auto &[r, k] : table) {
                if (romaji.compare(i, std::strlen(r), r) == 0) {
                    out += k;
                    i += std::strlen(r);
                    matched = true;
                    break;
                }
            }
            if (!matched) {
                out += romaji[i++];
            }
        }
        return out;
    }

    void update(InputContext *ic) {
        Text preedit;
        if (!romaji_.empty()) {
            preedit.append(kana(romaji_));
        }
        ic->inputPanel().setClientPreedit(preedit);
        ic->updatePreedit();
    }

    void commit(InputContext *ic) {
        const auto text = kana(romaji_);
        romaji_.clear();
        update(ic);
        ic->commitString(text);
    }

    std::string romaji_;
};

class RomajiEngineFactory : public AddonFactory {
public:
    AddonInstance *create(AddonManager *) override { return new RomajiEngine; }
};

void setGroup(Instance *instance, const std::vector<std::string> &ims) {
    auto group = instance->inputMethodManager().currentGroup();
    group.inputMethodList().clear();
    for (const auto &im : ims) {
        group.inputMethodList().push_back(InputMethodGroupItem(im));
    }
    group.setDefaultInputMethod("");
    instance->inputMethodManager().setGroup(group);
}

void popChar(std::string &text) {
    if (text.empty()) {
        return;
    }
    auto start = utf8::nextNChar(text.begin(), utf8::length(text) - 1);
    text.erase(start, text.end());
}

// evdev codes for US QWERTY positions, so the addon sees physical keys.
int codeFor(char c) {
    static const std::string rows[] = {"1234567890-=", "qwertyuiop[]", "asdfghjkl;'", "zxcvbnm,./"};
    static const int starts[] = {2, 16, 30, 44};
    static const std::string shifted[] = {"!@#$%^&*()_+", "QWERTYUIOP{}", "ASDFGHJKL:\"", "ZXCVBNM<>?"};
    if (c == ' ') {
        return 57 + 8;
    }
    for (int r = 0; r < 4; r++) {
        auto i = rows[r].find(c);
        if (i == std::string::npos) {
            i = shifted[r].find(c);
        }
        if (i != std::string::npos) {
            return starts[r] + static_cast<int>(i) + 8;
        }
    }
    return 0;
}

bool isShifted(char c) {
    return std::string("~!@#$%^&*()_+QWERTYUIOP{}|ASDFGHJKL:\"ZXCVBNM<>?").find(c) != std::string::npos;
}

struct Field {
    Instance *instance;
    AddonInstance *frontend;
    ICUUID uuid;
    InputContext *ic;
    std::string text;
    // What each physical key types in the active Latin layout.
    std::string (*latin)(char) = nullptr;
    // Like Wayland text-input-v3, a key's deletions apply before its commits.
    bool batching = false;
    // Like GTK, which queues forwarded keys but applies commits at once: a
    // key's BackSpaces apply after its commits, and the field then reports
    // its text.
    bool gtk = false;
    // Like Chromium on Wayland: commits go through text-input and keys
    // through the keyboard, so a key forwarded in a batch reaches the client
    // before the batch's commits. The field reports its text after each batch.
    bool lateCommits = false;
    // Like most clients: the field reports its text after each key.
    bool reports = false;
    // Like many programs in a long text, which report only what is near the
    // cursor: this many characters of it, 0 for all.
    size_t window = 0;
    // The field reports nothing about what changed.
    bool silent = false;
    // Like a web view of WebKitGTK on Wayland: a key makes it report the text
    // from before that key, and so does a commit, even of nothing. It says
    // nothing about a deletion otherwise. `answer` sends the report owed.
    bool answers = false;
    bool owed = false;
    // Like the terminal in VSCodium: it reports a hidden text that commits
    // add to and that keys, BackSpace included, never change.
    bool terminal = false;
    std::string hidden;
    // The text when Enter last reached the client, which may send it away.
    std::string submitted;
    // Arrow keys forwarded to the client: < and >.
    std::string arrows;
    int pendingBackspaces = 0;
    std::string pendingCommits;
    // fcitx5's Wayland frontend handles a report before the done event that
    // raises its serial, and wlroots drops a commit sent meanwhile.
    bool reporting = false;
    // A busy GTK client: keys wait in its queue until it gets to them
    // (`catchUp`), while commits still apply at once.
    bool busy = false;
    std::vector<std::string> queue;

    void commit(const std::string &s) {
        if (reporting) {
            return;
        }
        if (terminal) {
            text += s;
            hidden += s;
            return;
        }
        if (answers) {
            answer();
            owed = true;
        }
        if (busy) {
            text += s;
            return;
        }
        if (batching) {
            pendingCommits += s;
        } else {
            text += s;
        }
    }

    // Enter reaches the client: with late commits, before those of its batch.
    void enter() {
        submitted = text;
        if (batching) {
            for (int i = 0; i < pendingBackspaces; i++) {
                popChar(submitted);
            }
            if (!lateCommits) {
                submitted += pendingCommits;
            }
        }
    }

    void backspace() {
        if (terminal) {
            popChar(text);
        } else if (busy) {
            queue.emplace_back();
        } else if (batching) {
            pendingBackspaces++;
        } else {
            popChar(text);
        }
    }

    bool send(const Key &key) {
        if (gtk || reports) {
            // A key's press and release reach these clients as separate events.
            const bool handled = sendBatch(key, false);
            sendBatch(key, true);
            return handled;
        }
        batching = true;
        const bool handled = frontend->call<ITestFrontend::sendKeyEvent>(uuid, key, false);
        if (!handled && key.sym() == FcitxKey_Return) {
            enter();
        }
        return sendBatch(key, true) || handled;
    }

    // A commit made before the client got to it is not in the report.
    void answer() {
        if (std::exchange(owed, false)) {
            report(text);
        }
    }

    void report(const std::string &shown) {
        const auto cursor = static_cast<unsigned>(utf8::length(shown));
        ic->surroundingText().setText(shown, cursor, cursor);
        ic->updateSurroundingText();
    }

    bool sendBatch(const Key &key, bool release) {
        const std::string before = text;
        batching = true;
        const bool handled = frontend->call<ITestFrontend::sendKeyEvent>(uuid, key, release);
        batching = false;
        if (gtk) {
            text += pendingCommits;
        }
        for (; pendingBackspaces > 0; pendingBackspaces--) {
            popChar(text);
        }
        if (!gtk) {
            text += pendingCommits;
        }
        pendingCommits.clear();
        if (terminal) {
            reportHidden();
        }
        if (answers && !release) {
            report(before);
        }
        if ((gtk || lateCommits || reports) && !silent) {
            const size_t length = utf8::length(text);
            const size_t from = window > 0 && length > window ? length - window : 0;
            const std::string near(utf8::nextNChar(text.begin(), from), text.end());
            const auto cursor = static_cast<unsigned>(length - from);
            ic->surroundingText().setText(near, cursor, cursor);
            reporting = true;
            ic->updateSurroundingText();
            reporting = false;
        }
        return handled;
    }

    void reportHidden() {
        const auto cursor = static_cast<unsigned>(utf8::length(hidden));
        ic->surroundingText().setText(hidden, cursor, cursor);
        ic->updateSurroundingText();
    }

    void type(const std::string &physical) {
        for (char c : physical) {
            KeyStates states;
            if (isShifted(c)) {
                states |= KeyState::Shift;
            }
            // The active input method's layout decides the keysym.
            const bool hangul = instance->inputMethod(ic) == "hangul";
            std::string typed = latin && !hangul ? latin(c) : std::string(1, c);
            Key key(Key::keySymFromUnicode(static_cast<unsigned char>(typed[0])), states, codeFor(c));
            if (!send(key)) {
                text += typed;
            }
        }
    }

    // One key of a fast typist, who lets go of a key after pressing the next.
    void half(char c, bool release) {
        KeyStates states;
        if (isShifted(c)) {
            states |= KeyState::Shift;
        }
        const std::string typed = latin ? latin(c) : std::string(1, c);
        const Key key(Key::keySymFromUnicode(static_cast<unsigned char>(typed[0])), states,
                      codeFor(c));
        if (!frontend->call<ITestFrontend::sendKeyEvent>(uuid, key, release) && !release) {
            queue.push_back(typed);
        }
    }

    // Keys with Shift as a key of its own, which fcitx5 follows where an
    // input method reads another layout than the group's.
    void typeWithShift(const std::string &physical) {
        const Key shift(FcitxKey_Shift_L, KeyStates(), 50);
        for (char c : physical) {
            if (isShifted(c)) {
                sendBatch(shift, false);
            }
            half(c, false);
            catchUp();
            half(c, true);
            if (isShifted(c)) {
                sendBatch(shift, true);
            }
        }
    }

    // The busy client handles the keys in its queue and reports its text.
    void catchUp() {
        for (const auto &key : std::exchange(queue, {})) {
            if (key.empty()) {
                popChar(text);
            } else {
                text += key;
            }
        }
        if (ic->capabilityFlags().test(CapabilityFlag::SurroundingText)) {
            report(text);
        }
    }

    // Editors such as VSCodium move the cursor back and forth in the reported
    // text, sometimes long after the key when busy.
    void wander(bool back) {
        const auto cursor = static_cast<unsigned>(utf8::length(text));
        for (const unsigned at : {0U, cursor}) {
            if (at == 0 || back) {
                ic->surroundingText().setText(text, at, at);
                ic->updateSurroundingText();
            }
        }
    }

    // Keys pressed together and then let go, as on a chord keyboard; with
    // `space`, Space goes down before they come up.
    void chord(const std::string &physical, bool space = false) {
        std::vector<Key> keys;
        for (char c : physical) {
            KeyStates states;
            if (isShifted(c)) {
                states |= KeyState::Shift;
            }
            keys.emplace_back(Key::keySymFromUnicode(static_cast<unsigned char>(c)), states,
                              codeFor(c));
        }
        if (space) {
            keys.emplace_back(FcitxKey_space, KeyStates(), codeFor(' '));
        }
        for (const Key &key : keys) {
            if (!sendBatch(key, false)) {
                text += Key::keySymToUTF8(key.sym());
            }
        }
        for (const Key &key : keys) {
            sendBatch(key, true);
        }
    }

    void press(Key key) {
        if (!send(key) && key.sym() == FcitxKey_BackSpace) {
            popChar(text);
        }
    }

    void pressTwice() {
        press(Key(FcitxKey_Hangul));
        press(Key(FcitxKey_Hangul));
    }

    void reset(const std::string &im) {
        text.clear();
        instance->setCurrentInputMethod(ic, im, false);
        ic->reset();
        ic->focusOut();
        ic->focusIn();
    }
};

void expect(const char *name, const std::string &got, const std::string &want) {
    if (got == want) {
        std::printf("PASS  %s\n", name);
    } else {
        std::printf("FAIL  %s: got \"%s\", want \"%s\"\n", name, got.c_str(), want.c_str());
        failures++;
    }
}

std::string dvorak(char c) {
    static const std::string from = "qwertyuiop[]asdfghjkl;'zxcvbnm,./-=";
    static const std::string to = "',.pyfgcrl/=aoeuidhtns-;qjkxbmwvz[]";
    auto i = from.find(c);
    if (i != std::string::npos) {
        return std::string(1, to[i]);
    }
    auto lower = static_cast<char>(c | 0x20);
    i = from.find(lower);
    if (c >= 'A' && c <= 'Z' && i != std::string::npos) {
        return std::string(1, static_cast<char>(to[i] & ~0x20));
    }
    return std::string(1, c);
}

Field *field = nullptr;

std::string aux_of(InputContext *ic) { return ic->inputPanel().auxUp().toString(); }

// The note at the cursor, which older fcitx5 shows in the panel's line.
template <typename Panel> std::string noteOn(const Panel &panel) {
    if constexpr (requires { panel.overlayMessage(); }) {
        return panel.overlayMessage().toString();
    } else {
        return panel.auxUp().toString();
    }
}
std::string note_of(InputContext *ic) { return noteOn(ic->inputPanel()); }

void finishInline(Instance *instance) {
    auto *ic = instance->mostRecentInputContext();
    const auto *list = ic->inputPanel().candidateList().get();
    std::string shown;
    for (int i = 0; list && i < list->size(); i++) {
        shown += list->candidate(i).text().toString();
    }
    expect("panel shows the change", shown, "i has a appleI HAS A APPLE");
    field->text.clear();
    field->press(Key(FcitxKey_Return));
    expect("Enter applies the result", field->text, "I HAS A APPLE");
    expect("panel closes after applying", ic->inputPanel().auxUp().toString(), "");

    // Enter while the preset runs would replace a selection in the
    // application; it asks for the result as soon as it is done instead.
    field->text.clear();
    field->press(Key("Control+Alt+space"));
    field->press(Key(FcitxKey_2)); // Grammar
    expect("Enter stays out of the application",
           field->send(Key(FcitxKey_Return)) ? "kept" : "forwarded", "kept");
    expect("Enter waits for the result", ic->inputPanel().auxUp().toString(),
           "Prism · Grammar · working…");
    expect("and the panel says so", ic->inputPanel().auxDown().toString(),
           "Applies when done · Esc cancel");
}

// fcitx5-semoe, the real addon: a chord keyboard that commits all it types.
// `sequential` is its other input style, one key after another.
void semoeSteps(Instance *instance, bool sequential) {
    Field &f = *field;
    auto shown = [&f]() {
        return f.text + f.ic->inputPanel().clientPreedit().toString() +
               f.ic->inputPanel().preedit().toString();
    };
    // A syllable's keys, as the style types them: in one chord and in any
    // order, or one after another.
    auto syllable = [&f, sequential](const std::string &inOrder, const std::string &scrambled) {
        if (sequential) {
            f.type(inOrder);
        } else {
            f.chord(scrambled);
        }
    };
    f.reset("semoe");
    syllable("jfs", "sfj");
    syllable("uta", "atu");
    f.type(" ");
    expect("Korean typed in Semoe mode stays", f.text, "안녕 ");
    syllable("hf", "fh");
    syllable("nc", "cn");
    f.type(" ");
    expect("and so does the next word", f.text, "안녕 하세 ");
    expect("in the same input method", instance->inputMethod(f.ic), "semoe");

    f.reset("semoe");
    f.type("hello ");
    expect("English typed in Semoe mode turns English", f.text, "hello ");
    expect("and the input method follows", instance->inputMethod(f.ic), "keyboard-us");
    f.type("there ");
    expect("typing goes on in English", f.text, "hello there ");

    f.reset("semoe");
    f.type("there ");
    expect("a word turns English at its end too", f.text, "there ");
    f.pressTwice();
    // Back to what Semoe typed for the keys: jamo, whatever its layout.
    const bool letters = std::any_of(f.text.begin(), f.text.end(),
                                     [](char c) { return std::isalpha(static_cast<unsigned char>(c)); });
    expect("the switch key twice takes the conversion back",
           f.text.empty() || letters ? f.text : "jamo", "jamo");
    expect("and goes back to Semoe", instance->inputMethod(f.ic), "semoe");
    f.press(Key(FcitxKey_Hangul));
    expect("the key again brings the conversion back", f.text, "there ");

    f.reset("keyboard-us");
    syllable("jfs", "sfj");
    syllable("uta", "atu");
    syllable("hf", "fh");
    expect("Semoe keys typed in English mode turn into Hangul mid-word",
           instance->inputMethod(f.ic), "semoe");
    expect("typed again as the keyboard reads them", shown(), "안녕하");
    syllable("nc", "cn");
    f.type(" ");
    expect("and the word goes on in Semoe", f.text, "안녕하세 ");

    f.reset("keyboard-us");
    syllable("kf", "fk");
    f.type(" ");
    expect("a short word turns into Hangul at Space", f.text, "가 ");
    expect("with the input method", instance->inputMethod(f.ic), "semoe");
    f.press(Key(FcitxKey_Hangul));
    expect("the switch key brings the letters back", f.text, sequential ? "kf " : "fk ");
    expect("and English", instance->inputMethod(f.ic), "keyboard-us");

    if (!sequential) {
        // An abbreviation types a word and its space; the word after it is
        // typed as usual.
        f.reset("semoe");
        f.chord("sk");
        expect("an abbreviation stays", f.text, "기는 ");
        f.chord("sfj");
        f.chord("atu");
        f.type(" ");
        expect("and so does the word after it", f.text, "기는 안녕 ");
        // Space pressed inside a chord ends the word there.
        f.reset("semoe");
        f.chord("sfj", true);
        f.chord("atu", true);
        expect("Space inside a chord ends a word as typed", f.text, "안 녕 ");
        expect("in Semoe", instance->inputMethod(f.ic), "semoe");
        f.type("hello ");
        expect("English after it still turns English", f.text, "안 녕 hello ");
        // Keys pressed one by one are letters, though Shift types signs.
        f.reset("semoe");
        f.type("NOTE: ");
        expect("capitals pressed one by one are letters", f.text, "NOTE: ");
        f.type("hello ");
        expect("and English goes on after them", f.text, "NOTE: hello ");
        f.reset("semoe");
        f.type("Just ");
        expect("a capital that opens the symbol extension is one too", f.text, "Just ");
        f.reset("semoe");
        f.chord("fk");
        f.type("PC ");
        expect("letters after a chord leave its Hangul", f.text, "가PC ");
        expect("and stay in Semoe", instance->inputMethod(f.ic), "semoe");
        f.chord("sfj");
        f.type("PP ");
        expect("one sign repeated stays", f.text, "가PC 안;; ");
    }
}

void run(Instance *instance, const std::string &korean) {
    const bool semoe = korean.rfind("semoe", 0) == 0;
    // An earlier run may have saved another layout.
    auto group = instance->inputMethodManager().currentGroup();
    group.setDefaultLayout("us");
    group.inputMethodList().clear();
    group.inputMethodList().push_back(InputMethodGroupItem("keyboard-us"));
    group.inputMethodList().push_back(InputMethodGroupItem(semoe ? "semoe" : "hangul"));
    group.setDefaultInputMethod("");
    instance->inputMethodManager().setGroup(group);

    auto *frontend = instance->addonManager().addon("testfrontend");
    FCITX_ASSERT(frontend);
    FCITX_ASSERT(instance->addonManager().addon("prismtype")) << "addon failed to load";
    auto uuid = frontend->call<ITestFrontend::createInputContext>("testapp");
    auto *ic = instance->inputContextManager().findByUUID(uuid);
    static Field f{instance, frontend, uuid, ic, {}};
    field = &f;
    ic->focusIn();

    // An accepted commit never reaches the client (an instruction typed for
    // a preset).
    instance->watchEvent(EventType::InputContextCommitString, EventWatcherPhase::PostInputMethod,
                         [&f](Event &e) {
                             auto &commit = static_cast<CommitStringEvent &>(e);
                             if (!e.accepted() && commit.inputContext() == f.ic) {
                                 f.commit(commit.text());
                             }
                         })
        .release();
    instance->watchEvent(EventType::InputContextForwardKey, EventWatcherPhase::PostInputMethod,
                         [&f](Event &e) {
                             auto &fk = static_cast<ForwardKeyEvent &>(e);
                             if (!fk.isRelease() && fk.rawKey().sym() == FcitxKey_BackSpace) {
                                 f.backspace();
                             }
                             if (!fk.isRelease() && fk.rawKey().sym() == FcitxKey_Return) {
                                 f.enter();
                             }
                             if (!fk.isRelease() && fk.rawKey().sym() == FcitxKey_Left) {
                                 f.arrows += "<";
                             }
                             if (!fk.isRelease() && fk.rawKey().sym() == FcitxKey_Right) {
                                 f.arrows += ">";
                             }
                         })
        .release();

    if (korean == "automations" || semoe) {
        return; // See `automationSteps` and `semoeSteps`.
    }

    if (korean == "command") {
        // A command snippet's output is typed once the snippet is gone.
        if (const char *config = std::getenv("XDG_CONFIG_HOME")) {
            std::ofstream(std::filesystem::path(config) / "prism-type/config.toml")
                << "[[profiles]]\nname = \"Default\"\n[profiles.conversion]\nenabled = true\n"
                   "[profiles.snippets]\nenabled = true\n"
                   "[profiles.snippets.commands.\"say {x}\"]\ncommand = \"printf '<%s>' {x}\"\n";
        }
        f.reset("keyboard-us");
        f.type("a ;say x;y");
        f.press(Key(FcitxKey_Return));
        return;
    }

    if (korean == "pause") {
        // A pause ends the word like Space, without typing one.
        f.reset("keyboard-us");
        f.type("rk");
        return;
    }

    if (korean == "busy") {
        return;
    }

    if (korean == "predict") {
        // Word pairs are learned from the text the client reports after a space.
        f.reset("keyboard-us");
        ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
        for (const char *word : {"good", "morning", "good", "night", "good", "morning", "good"}) {
            f.type(std::string(word) + " ");
            const auto cursor = static_cast<unsigned>(utf8::length(f.text));
            ic->surroundingText().setText(f.text, cursor, cursor);
            ic->updateSurroundingText();
        }
        return;
    }

    if (korean == "inline") {
        // A preset hotkey runs the preset and shows the result in the panel.
        f.reset("keyboard-us");
        ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
        ic->surroundingText().setText("i has a apple", 13, 13);
        ic->updateSurroundingText();
        f.press(Key("Control+Alt+space"));
        f.press(Key(FcitxKey_2)); // Grammar
        expect("preset runs in the panel", ic->inputPanel().auxUp().toString(),
               "Prism · Grammar · working…");
        expect("the panel says what Enter does", ic->inputPanel().auxDown().toString(),
               "Enter apply when done · Esc cancel");
        return;
    }

    if (korean == "japanese") {
        setGroup(instance, {"keyboard-us", "mozc"});
        f.reset("keyboard-us");
        f.type("arigatou ");
        expect("Japanese typed in Latin mode", f.text, "ありがとう");
        expect("switches to the romaji engine", instance->inputMethod(ic), "mozc");

        f.reset("mozc");
        f.type("hello ");
        expect("English typed in Japanese mode", f.text, "hello ");
        expect("switches to Latin from Japanese", instance->inputMethod(ic), "keyboard-us");

        f.reset("mozc");
        f.type("arigatou ");
        expect("Japanese typed in Japanese mode stays", f.text, "ありがとう");

        f.reset("keyboard-us");
        f.type("hello world ");
        expect("English stays with a romaji engine", f.text, "hello world ");

        setGroup(instance, {"keyboard-us", "hangul", "mozc"});
        f.reset("mozc");
        f.type("dkssud ");
        expect("Korean typed in Japanese mode", f.text, "안녕 ");
        expect("switches to Hangul from Japanese", instance->inputMethod(ic), "hangul");

        f.reset("hangul");
        f.type("watashiha ");
        expect("Japanese typed in Hangul mode", f.text, "わたしは");

        // The engine's wide space stays between Japanese words and becomes a
        // plain one when the next word leaves Kana.
        f.reset("mozc");
        f.type("arigatou  arigatou ");
        expect("a wide space between Japanese words", f.text, "ありがとう\u3000ありがとう");
        f.reset("mozc");
        f.type("arigatou  dkssud ");
        expect("a plain space before Korean", f.text, "ありがとう 안녕 ");
        f.reset("mozc");
        f.type("arigatou  hello ");
        expect("a plain space before English", f.text, "ありがとう hello ");

        // English that reads as romaji too (あまじんg) switches once it is
        // far more common than the Japanese its letters start, and such a
        // guess is taken back when the word turns out Japanese.
        f.reset("hangul");
        f.type("dkssud amaz");
        expect("English leaves Hangul mode before the word ends", instance->inputMethod(ic),
               "keyboard-us");
        f.type("ing ");
        expect("and is typed whole", f.text, "안녕 amazing ");
        f.reset("hangul");
        f.type("abokado ");
        expect("an early English guess goes on to Japanese", f.text, "あぼかど");
        f.reset("hangul");
        f.type("moshi ");
        expect("the word's end takes an English guess back", f.text, "もし");

        // An English word before a particle is not romaji (main에, not まいん).
        f.reset("hangul");
        f.type("maindp ");
        expect("English with a particle stays out of romaji", f.text, "main에 ");
        f.reset("keyboard-us");
        f.type("maindp ");
        expect("also from Latin mode", f.text, "main에 ");

        // The long vowel mark belongs to the word, unless it's English.
        f.reset("keyboard-us");
        f.type("ko-hi- ");
        expect("long vowel typed in Latin mode", f.text, "こーひー");
        f.reset("hangul");
        f.type("ge-mu ");
        expect("long vowel typed in Hangul mode", f.text, "げーむ");
        f.reset("keyboard-us");
        f.type("to-do ");
        expect("English with a hyphen stays", f.text, "to-do ");

        setGroup(instance, {"keyboard-us"});
        f.reset("keyboard-us");
        f.type("dkssud ");
        expect("one input method: no conversion", f.text, "dkssud ");
        return;
    }

    if (korean == "390") {
        f.reset("keyboard-us");
        f.type("kfs ");  // 간 in Sebeolsik 390
        expect("390: Korean typed in Latin mode", f.text, "간 ");
        return;
    }

    f.reset("keyboard-us");
    f.type("dkssud ");
    expect("Korean typed in Latin mode", f.text, "안녕 ");
    expect("switches to Hangul", instance->inputMethod(ic), "hangul");

    f.reset("hangul");
    f.type("hello ");
    expect("English typed in Hangul mode", f.text, "hello ");

    // A digit typed before the letters is already on screen.
    f.reset("hangul");
    f.type("3D 1km ");
    expect("a digit before letters is not typed twice", f.text, "3D 1km ");

    f.reset("hangul");
    f.type("dkssud GUI ");
    expect("English word after Korean leaves no syllable behind", f.text, "안녕 GUI ");

    f.reset("hangul");
    f.type("to the store ");
    expect("next word fixes an ambiguous word", f.text, "to the store ");

    // An ambiguous word waits across the punctuation that ends it too.
    f.reset("hangul");
    f.type("so... what is ");
    expect("next word fixes a word before punctuation", f.text, "so... what is ");
    // A file name: the ending joins capitals that became letters at the dot.
    f.reset("hangul");
    f.type("rmflrh AGENTS.mddp dlrj ");
    expect("a file name with a particle", f.text, "그리고 AGENTS.md에 이거 ");
    // A particle after a digit, in a word that switched to English mid-word.
    f.reset("hangul");
    f.type("dlwp fcitx5rk ");
    expect("a particle after a digit", f.text, "이제 fcitx5가 ");
    // Behind other text of its token, and a particle after a name with a dot.
    f.reset("hangul");
    f.type("qnffjdhrl(fcitx5rk gksek)sms llama.cppfmf Tmsek ");
    expect("a switched word inside a token", f.text,
           "불러오기(fcitx5가 한다)는 llama.cpp를 쓴다 ");
    // Jamo before a particle typed alone were letters.
    f.reset("hangul");
    f.type("x fmf snfmaus ");
    expect("a letter before a particle typed alone", f.text, "x 를 누르면 ");
    f.reset("keyboard-us");
    f.type("rm. dkssud ");
    expect("also from Latin mode", f.text, "그. 안녕 ");
    // A token of several characters is replaced only in a field that shows it.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    f.lateCommits = true;
    f.type("dud, dlf ");
    f.lateCommits = false;
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
    expect("a word the token converts is not typed twice", f.text, "영, 일 ");

    f.reset("keyboard-us");
    f.type("rm tkfkadms ");
    expect("next Korean word fixes an ambiguous word", f.text, "그 사람은 ");

    f.reset("hangul");
    f.type("to\n");
    f.type("the ");
    expect("Enter ends the context", f.text, "새\nthe ");

    f.reset("hangul");
    f.type("dkssudgktpdy React ");
    expect("English after a Korean word keeps the space", f.text, "안녕하세요 React ");

    f.reset("hangul");
    f.type("QNA rptlvks ");
    expect("an acronym that reads as a Korean word", f.text, "QNA 게시판 ");
    expect("typing stays in Hangul after an acronym", instance->inputMethod(ic), "hangul");
    f.reset("hangul");
    f.type("KTX xkTdma PCqkd ");
    expect("acronyms in a Korean sentence", f.text, "KTX 탔음 PC방 ");
    f.reset("hangul");
    f.type("Q. dkssud A: sp Q&A ");
    expect("one-letter labels and capitals joined by &", f.text, "Q. 안녕 A: 네 Q&A ");
    f.reset("hangul");
    f.type("devdp QQQsms ETFek ");
    expect("short stems and acronyms with Korean after them", f.text, "dev에 QQQ는 ETF다 ");
    f.reset("hangul");
    f.type("asdf hello ");
    expect("mashed jamo before English are letters", f.text, "asdf hello ");
    f.reset("hangul");
    f.type("fddla asdf dkssud ");
    expect("chat jamo stay in Korean", f.text, "ㄹㅇ임 ㅁㄴㅇㄹ 안녕 ");
    f.reset("hangul");
    f.type("rand32 fkrh v2 ");
    expect("English with digits typed in Hangul mode", f.text, "rand32 라고 v2 ");
    f.reset("hangul");
    f.type("r. cjtWo ");
    expect("a jamo label stays", f.text, "ㄱ. 첫째 ");

    f.reset("keyboard-us");
    f.type("roQkrcls dkssud ");
    expect("next Korean word decides an unknown word", f.text, "개빡친 안녕 ");

    // Edits change the text, so reports after a conversion keep 한/영 working.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    f.type("rkatk ");
    for (const char *text : {"감사 ", "감사  ", "감사 "}) {
        ic->surroundingText().setText(text, 0, 0);
        ic->updateSurroundingText();
    }
    f.pressTwice();
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
    expect("reports after a conversion keep undo", f.text, "rkatk ");

    // A cursor move between words drops the context, so 한/영 can't undo the
    // conversion somewhere else.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    f.type("dkssud ");
    ic->surroundingText().setText("hello 안녕 ", 9, 9);
    ic->updateSurroundingText();
    // A click: the same text, another cursor position, a moment after typing.
    usleep(150000);
    ic->surroundingText().setText("hello 안녕 ", 2, 2);
    ic->updateSurroundingText();
    f.press(Key(FcitxKey_Hangul));
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
    expect("a cursor move drops the context", f.text, "안녕 ");

    // 한/영 twice still undoes a conversion while the next word is typed, and the
    // word goes on in the original mode.
    f.reset("keyboard-us");
    f.type("dkssud gks");
    f.pressTwice();
    f.type("w ");
    expect("undo while typing the next word", f.text, "dkssud gksw ");

    // 한/영 twice undoes a mid-word conversion keys after it, while the Hangul
    // engine still composes the last syllable (issue #1).
    f.reset("keyboard-us");
    f.type("qusghk");
    f.pressTwice();
    expect("mid-word undo with a preedit", f.text, "qusghk");
    expect("mid-word undo restores Latin mode", instance->inputMethod(ic), "keyboard-us");
    f.type("s ");
    expect("the rest of the word stays as typed", f.text, "qusghks ");

    // After a sure conversion, 한/영 pressed once is about the mode: the text
    // stays, and the next word is typed in the mode it chose.
    f.reset("keyboard-us");
    f.type("rkatk ");
    f.press(Key(FcitxKey_Hangul));
    f.type("you ");
    expect("one press keeps a sure conversion", f.text, "감사 you ");
    expect("and switches the mode", instance->inputMethod(ic), "keyboard-us");
    f.reset("hangul");
    f.type("hello ");
    f.press(Key(FcitxKey_Hangul));
    f.type("dkssud ");
    expect("the same from Hangul to English", f.text, "hello 안녕 ");
    // In the middle of the word, the mode the key asks for is there already.
    f.reset("keyboard-us");
    f.type("dkssu");
    expect("a word turned Korean halfway", instance->inputMethod(ic), "hangul");
    f.press(Key(FcitxKey_Hangul));
    f.type("d gktpdy ");
    expect("one press mid-word changes nothing", f.text, "안녕 하세요 ");
    // Keys of the next word typed in the wrong mode are typed again.
    f.reset("keyboard-us");
    f.type("rkatk str");
    f.press(Key(FcitxKey_Hangul));
    f.type("ing ");
    expect("the next word goes on in the mode chosen", f.text, "감사 string ");
    // A word both ways is a guess: one press takes it back.
    f.reset("keyboard-us");
    f.type("rm tkf ");
    expect("a guess", f.text, "그 살 ");
    f.press(Key(FcitxKey_Hangul));
    expect("one press undoes a guess", f.text, "rm tkf ");

    // The word typed right after 한/영 stays; the next one is checked again.
    f.reset("hangul");
    f.type("dkssud ");
    f.press(Key(FcitxKey_Hangul));
    f.type("wlsWk dkssud ");
    expect("the word after 한/영 stays as typed", f.text, "안녕 wlsWk 안녕 ");

    // A Korean particle typed in Latin mode right after English on screen.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    f.text = "Magisk";
    ic->surroundingText().setText("Magisk 항상", 6, 6);
    ic->updateSurroundingText();
    f.type("sms ");
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
    expect("particle after English on screen", f.text, "Magisk는 ");

    // An address typed in Hangul mode turns into letters at the key that
    // joins its next part, and the rest is typed in English.
    // A field that shows its text: the address is several characters long.
    f.reset("hangul");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    ic->surroundingText().setText("", 0, 0);
    ic->updateSurroundingText();
    f.reports = true;
    f.type("ghcr.io/");
    expect("an address converts at its join", f.text, "ghcr.io/");
    expect("the rest of an address is English", instance->inputMethod(ic), "keyboard-us");
    f.type("thsi ");
    expect("the next part stays letters", f.text, "ghcr.io/thsi ");
    f.reset("hangul");
    ic->surroundingText().setText("", 0, 0);
    ic->updateSurroundingText();
    f.type("www.naver.comdptj ");
    expect("a particle after an address", f.text, "www.naver.com에서 ");
    f.reports = false;
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));

    // A held word inserted into a line keeps waiting when End skips only
    // words that tell nothing, so the next word typed still decides it.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    f.text = "db ";
    ic->surroundingText().setText("db doop", 3, 3);
    ic->updateSurroundingText();
    f.type("eh ");
    ic->surroundingText().setText("db eh doop", 6, 6);
    ic->updateSurroundingText();
    f.press(Key(FcitxKey_End));
    f.text = "db eh doop";
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
    f.type(" dlfjgrp ");
    expect("End keeps a held word for the next word", f.text, "db 도 doop 이렇게 ");
    // Common English skipped shows an English sentence.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    f.text = "db ";
    ic->surroundingText().setText("db to him", 3, 3);
    ic->updateSurroundingText();
    f.type("eh ");
    ic->surroundingText().setText("db eh to him", 6, 6);
    ic->updateSurroundingText();
    f.press(Key(FcitxKey_End));
    f.text = "db eh to him";
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
    f.type(" dlfjgrp ");
    expect("End past English drops a held word", f.text, "db eh to him 이렇게 ");

    // A held word waits past pasted text for the next word typed.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    f.text = "Claude Code ";
    ic->surroundingText().setText(f.text, 12, 12);
    ic->updateSurroundingText();
    f.type("fh ");
    ic->surroundingText().setText(f.text, 15, 15);
    ic->updateSurroundingText();
    f.press(Key("Control+V"));
    f.text += "\"mcp add x\"";
    ic->surroundingText().setText(f.text, 26, 26);
    ic->updateSurroundingText();
    f.reports = true;
    f.type(" dlrj ");
    f.reports = false;
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
    expect("a held word waits past a paste", f.text, "Claude Code 로 \"mcp add x\" 이거 ");

    // The same works deep in a long text, and earlier words still count as
    // context.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    std::string page = "cmd 창을 열고 ";
    for (int i = 0; i < 40; i++) {
        page += "글을 써서 저장하고 ";
    }
    f.text = page;
    f.reports = true;
    f.press(Key(FcitxKey_Shift_L));
    f.type("cmddp ");
    expect("a word used much earlier in the text counts", f.text.substr(page.size()), "cmd에 ");
    f.reset("keyboard-us");
    f.text = page + "Claude Code ";
    f.press(Key(FcitxKey_Shift_L));
    f.type("fh ");
    f.press(Key(FcitxKey_Shift_L));
    f.press(Key("Control+V"));
    f.text += "\"mcp add x\"";
    f.press(Key(FcitxKey_Shift_L));
    f.type(" dlrj ");
    expect("a held word waits past a paste in a long text", f.text.substr(page.size()),
           "Claude Code 로 \"mcp add x\" 이거 ");
    f.reports = false;
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));

    // A modifier-only switch key acts on release.
    {
        RawConfig raw;
        instance->globalConfig().save(raw);
        RawConfig altered = raw;
        altered.setValueByPath("Hotkey/TriggerKeys/0", "Alt+Alt_R");
        instance->globalConfig().load(altered, true);
        const Key down(FcitxKey_Alt_R, KeyStates(), 108);
        const Key up(FcitxKey_Alt_R, KeyState::Alt, 108);
        const auto tap = [&] {
            f.sendBatch(down, false);
            f.sendBatch(up, true);
        };
        f.reset("keyboard-us");
        ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
        f.reports = true;
        f.type("dkssud ");
        tap();
        tap();
        f.type("s");
        f.reports = false;
        ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
        expect("pressing right Alt twice undoes a conversion", f.text, "dkssud s");
        expect("and restores the mode", instance->inputMethod(ic), "keyboard-us");
        f.reset("keyboard-us");
        tap();
        expect("pressing it once switches the mode", instance->inputMethod(ic), "hangul");
        instance->globalConfig().load(raw, true);
    }

    // Held words flipped by a word in a Hangul preedit: the preedit is dropped
    // in the same batch, and Chromium then drops a surrounding-text deletion,
    // as the test frontend does.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    ic->surroundingText().setText("", 0, 0);
    ic->updateSurroundingText();
    f.type("git alc github cli fmf");
    ic->surroundingText().setText(f.text, utf8::length(f.text), utf8::length(f.text));
    ic->updateSurroundingText();
    f.reports = true;
    f.type(" ");
    f.reports = false;
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
    expect("held words flipped from a preedit", f.text, "git 및 github cli 를 ");

    // A client whose reports change the text after the cursor on every key,
    // like Chromium reporting the cursor in the wrong unit.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    {
        int n = 0;
        for (char c : std::string("dkssud ")) {
            const std::string noise = "|" + std::to_string(n++);
            ic->surroundingText().setText(f.text + noise, 0, 0);
            ic->updateSurroundingText();
            f.type(std::string(1, c));
        }
    }
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
    expect("noisy surrounding reports don't stop conversion", f.text, "안녕 ");

    // VSCodium rewrites its text after every key, moving the cursor back and
    // forth with the text unchanged. That is no cursor move by the user.
    f.reset("hangul");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    for (char c : std::string("ther rjator ")) {
        f.type(std::string(1, c));
        // Placeholder text, so deletions use BackSpace, which the test models.
        const auto cursor = static_cast<unsigned>(utf8::length(f.text));
        ic->surroundingText().setText(std::string(cursor, '.'), cursor, cursor);
        ic->updateSurroundingText();
        ic->surroundingText().setText(std::string(cursor + 1, '.'), cursor - 1, cursor - 1);
        ic->updateSurroundingText();
        ic->surroundingText().setText(std::string(cursor + 1, '.'), cursor, cursor);
        ic->updateSurroundingText();
    }
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
    expect("cursor echoes right after a key keep the word", f.text, "ther 검색 ");


    // Zen: BackSpaces for Korean text must land before the English commit.
    f.reset("hangul");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    f.gtk = true;
    f.type("sensitive data");
    expect("a GTK client gets BackSpaces before the commit", f.text, "sensitive data");
    f.reset("hangul");
    f.type("watchtower");
    expect("a GTK client gets BackSpaces before a mid-word commit", f.text, "watchtower");
    f.gtk = false;
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));

    f.reset("hangul");
    f.type("Ema ");
    expect("Shift for a double consonant keeps Korean", f.text, "뜸 ");

    f.reset("hangul");
    f.type("Snippet ");
    expect("capitalized English in Hangul mode", f.text, "Snippet ");
    expect("switches to Latin", instance->inputMethod(ic), "keyboard-us");

    f.reset("hangul");
    f.type("dkssud ");
    expect("Korean typed in Hangul mode stays", f.text, "안녕 ");

    f.reset("keyboard-us");
    f.type("hello world ");
    expect("English typed in Latin mode stays", f.text, "hello world ");

    f.reset("keyboard-us");
    f.type("dkssudgktpdy ");
    expect("mid-word conversion", f.text, "안녕하세요 ");

    f.reset("keyboard-us");
    f.type("build.sh v2 ");
    expect("code is protected", f.text, "build.sh v2 ");

    f.reset("keyboard-us");
    f.type("rkatk ");
    f.pressTwice();
    expect("language key twice undoes the conversion", f.text, "rkatk ");
    expect("undo restores Latin mode", instance->inputMethod(ic), "keyboard-us");
    // The key again right away: it was meant for the next word, so the
    // conversion comes back and typing goes on in the mode the key chose.
    f.press(Key(FcitxKey_Hangul));
    expect("language key again takes the undo back", f.text, "감사 ");
    expect("typing goes on in Latin mode", instance->inputMethod(ic), "keyboard-us");
    f.type("you ");
    expect("the next word is typed in that mode", f.text, "감사 you ");

    f.reset("keyboard-us");
    f.type("GitHubdp ");
    expect("English stem with Korean particle", f.text, "GitHub에 ");

    // An English noun between a held word and a Korean word stays English.
    f.reset("keyboard-us");
    f.type("so github dptj ");
    expect("held word flips across an English noun", f.text, "내 github 에서 ");
    f.reset("keyboard-us");
    f.type("so githubdptj ");
    expect("a particle after the noun flips the held word", f.text, "내 github에서 ");
    f.reset("hangul");
    f.type("so githubdptj ");
    expect("an English noun with a particle keeps 내", f.text, "내 github에서 ");
    f.reset("hangul");
    f.type("so macdptjsms ");
    expect("a short noun switched mid-word still takes a particle", f.text, "내 mac에서는 ");

    // After a click into Korean text, an ambiguous word follows it.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    f.text = "회의 끝나고 ";
    ic->surroundingText().setText(f.text, 7, 7);
    ic->updateSurroundingText();
    f.type("so ");
    expect("text before the cursor is context", f.text, "회의 끝나고 내 ");
    // Korean lines above decide a word after an acronym (CLI 모드).
    f.reset("keyboard-us");
    f.text = "설정을 바꾸려면 ";
    ic->surroundingText().setText(f.text, 9, 9);
    ic->updateSurroundingText();
    f.type("CLI ahem ");
    expect("the text above decides after an acronym", f.text, "설정을 바꾸려면 CLI 모드 ");
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));

    // Deleting through surrounding text leaves the client's report as it was.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    ic->surroundingText().setText("reports", 7, 7);
    f.type("dkssud ");
    expect("surrounding text is restored after deleting", ic->surroundingText().text(),
           "reports");
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));

    // The palette opens in the candidate window when there is text to work on.
    f.reset("keyboard-us");
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    ic->surroundingText().setText("I has a apple", 13, 13);
    ic->updateSurroundingText();
    f.press(Key("Control+Alt+space"));
    expect("palette opens in the panel", ic->inputPanel().auxUp().toString(),
           "Prism · pick an automation");
    const auto *list = ic->inputPanel().candidateList().get();
    expect("palette lists the automations", list ? std::to_string(list->size()) : "none", "11");
    f.press(Key(FcitxKey_Down));
    list = ic->inputPanel().candidateList().get();
    expect("arrow keys move in the palette", list ? std::to_string(list->cursorIndex()) : "none",
           "1");
    f.press(Key(FcitxKey_Escape));
    expect("Esc closes the palette", ic->inputPanel().auxUp().toString(), "");
    // A preset with {{instruction}} picked in the palette asks for one; the
    // next hotkey closes it.
    f.press(Key("Control+Alt+space"));
    f.press(Key(FcitxKey_1));
    expect("a picked preset asks for its instruction", ic->inputPanel().auxUp().toString(),
           "Prism · Instruction › ");
    f.press(Key(FcitxKey_Escape));
    f.press(Key("Control+Alt+space"));
    f.type("x");
    expect("other keys close the palette and type", ic->inputPanel().auxUp().toString() + f.text,
           "x");
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));

    group.inputMethodList()[0] = InputMethodGroupItem("keyboard-us-dvorak");
    instance->inputMethodManager().setGroup(group);
    f.latin = dvorak;
    f.reset("keyboard-us-dvorak");
    f.type("dkssud ");
    expect("Dvorak: Korean typed in Latin mode", f.text, "안녕 ");
    f.reset("hangul");
    f.type("jdpps ");
    expect("Dvorak: English typed in Hangul mode", f.text, "hello ");

    group.inputMethodList()[0] = InputMethodGroupItem("keyboard-us");
    instance->inputMethodManager().setGroup(group);
    f.latin = nullptr;

    // A word in no dictionary, kept twice, becomes a known word.
    f.reset("hangul");
    f.type("qj ");
    expect("a rare syllable stays before it is learned", f.text, "버 ");
    f.reset("keyboard-us");
    f.type("qj a qj a ");
    f.reset("hangul");
    f.type("qj ");
    expect("a learned word wins in the other mode", f.text, "qj ");

    // Email fields skip conversion by default.
    ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::Email);
    f.reset("keyboard-us");
    f.type("dkssud ");
    expect("an email field keeps what was typed", f.text, "dkssud ");
    ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::Email));
    f.reset("keyboard-us");
    f.type("dkssud ");
    expect("a plain field converts again", f.text, "안녕 ");

    // fcitx5's addon settings turn Prism Type off and on.
    auto *addon = instance->addonManager().addon("prismtype");
    RawConfig off;
    addon->getConfig()->save(off);
    off.setValueByPath("Enabled", "False");
    addon->setConfig(off);
    f.reset("keyboard-us");
    f.type("dkssud ");
    expect("switching Prism Type off in fcitx5 stops conversion", f.text, "dkssud ");
    RawConfig on;
    addon->getConfig()->save(on);
    expect("the switch reads back from Prism Type's config", on.valueByPath("Enabled") ? *on.valueByPath("Enabled") : "", "False");
    on.setValueByPath("Enabled", "True");
    addon->setConfig(on);
    f.reset("keyboard-us");
    f.type("dkssud ");
    expect("switching it back on converts again", f.text, "안녕 ");

    // Snippets expand even with auto-conversion off, named in either mode.
    if (const char *config = std::getenv("XDG_CONFIG_HOME")) {
        std::ofstream(std::filesystem::path(config) / "prism-type/config.toml")
            << "[[profiles]]\nname = \"Default\"\n[profiles.conversion]\nenabled = false\n"
               "[profiles.snippets]\nenabled = true\n[profiles.snippets.items]\nsig = \"Best regards\"\n\"서명\" = \"감사합니다\"\nrd4 = \"four\"\n";
    }
    f.reset("keyboard-us");
    f.type(";sig dkssud ");
    expect("a snippet expands with conversion off", f.text, "Best regards dkssud ");
    f.reset("hangul");
    f.type(";tjaud ");
    expect("a snippet named in Korean expands", f.text, "감사합니다 ");
    f.reset("keyboard-us");
    f.type(";rd4 ");
    expect("a snippet name with a digit expands", f.text, "four ");
    f.reset("hangul");
    f.type(";rd4 ");
    expect("a snippet name with a digit expands in Hangul mode", f.text, "four ");
    f.reset("keyboard-us");
    f.type("prism;sig ");
    expect("a snippet opens right after a word", f.text, "prismBest regards ");
    f.reset("hangul");
    f.type("rkwk;sig ");
    expect("a snippet opens right after a Korean word", f.text, "가자Best regards ");

    if (const char *config = std::getenv("XDG_CONFIG_HOME")) {
        std::ofstream(std::filesystem::path(config) / "prism-type/config.toml")
            << "[[profiles]]\nname = \"Default\"\n[profiles.conversion]\nenabled = true\n"
               "[profiles.snippets]\nenabled = true\n[profiles.snippets.items]\nsig = \"Best regards\"\n";
    }
    f.reset("hangul");
    f.type(";rand32 fkrh ");
    expect("a word after the prefix that is no snippet converts", f.text, ";rand32 라고 ");
    f.reset("hangul");
    f.type(";sig ");
    expect("a snippet still expands with conversion on", f.text, "Best regards ");

    // Snippets of more words: placeholders, Enter, and no
    // conversion inside.
    if (const char *config = std::getenv("XDG_CONFIG_HOME")) {
        std::ofstream(std::filesystem::path(config) / "prism-type/config.toml")
            << "[[profiles]]\nname = \"Default\"\n[profiles.conversion]\nenabled = true\n"
               "[profiles.snippets]\nenabled = true\n[profiles.snippets.items]\n"
               "\"greet {name}\" = \"Hello, {name}!\"\n"
               "\"say {text:text} !\" = \"<{text}>\"\n"
               "\"calc {sum:text}=\" = \"[{sum}]\"\n";
    }
    f.reset("keyboard-us");
    f.submitted.clear();
    f.type(";greet dkssud");
    f.press(Key(FcitxKey_Return));
    expect("a sentence snippet expands at Enter", f.text, "Hello, dkssud!");
    expect("and Enter stays with it", f.submitted, "");
    f.reset("hangul");
    f.type(";greet rlaals");
    f.press(Key(FcitxKey_Return));
    expect("a sentence snippet expands in Hangul mode", f.text, "Hello, 김민!");
    f.reset("hangul");
    f.type(";say dkssud gktpdy!");
    f.press(Key(FcitxKey_Return));
    expect("a sentence placeholder ends at its end word", f.text, "<안녕 하세요>");
    f.reset("keyboard-us");
    f.type(";greet");
    f.press(Key(FcitxKey_Return));
    expect("no such snippet stays as typed", f.text, ";greet");
    // An editor closes the bracket (VS Code), and Right steps over it.
    f.reset("keyboard-us");
    f.type(";calc sqrt(2");
    f.ic->setCapabilityFlags(f.ic->capabilityFlags() | CapabilityFlag::SurroundingText);
    {
        const auto cursor = static_cast<unsigned>(utf8::length(f.text));
        f.ic->surroundingText().setText(f.text + ")", cursor, cursor);
        f.ic->updateSurroundingText();
    }
    f.press(Key(FcitxKey_Right));
    f.ic->setCapabilityFlags(f.ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
    f.text += ")";
    f.type("*pi=");
    f.press(Key(FcitxKey_Return));
    expect("a sentence snippet goes on past a bracket the editor closed", f.text, "[sqrt(2)*pi]");

    // 한/영 right after a word left as typed that is no word there converts
    // it. Undone three times, gksrnr stays as typed; this comes last, since
    // the learned revert stays.
    if (const char *config = std::getenv("XDG_CONFIG_HOME")) {
        std::ofstream(std::filesystem::path(config) / "prism-type/config.toml")
            << "[[profiles]]\nname = \"Default\"\n[profiles.conversion]\nenabled = true\n"
               "midword = false\n";
    }
    for (const char *word : {"gksrnr ", "dkssud "}) {
        for (int i = 0; i < 3; i++) {
            f.reset("keyboard-us");
            f.type(word);
            f.pressTwice();
        }
    }
    f.reset("keyboard-us");
    f.type("dkssud ");
    expect("undoing a very common word teaches nothing", f.text, "안녕 ");
    f.reset("keyboard-us");
    f.type("gksrnr ");
    expect("an undone word stays as typed", f.text, "gksrnr ");
    f.press(Key(FcitxKey_Hangul));
    expect("한/영 converts a word left as typed", f.text, "한국 ");
    expect("and typing goes on in Hangul", instance->inputMethod(ic), "hangul");
    f.type("gksrmf ");
    expect("the next word in Hangul", f.text, "한국 한글 ");
    f.reset("keyboard-us");
    f.type("hello ");
    f.press(Key(FcitxKey_Hangul));
    expect("after a word 한/영 only switches", f.text, "hello ");

    if (korean.empty()) {
        // Enter that sends a form waits until the client shows the conversion
        // (vusgoka was posted instead of 편함). The report that shows it ends
        // the wait once the event loop turns; the driver checks then.
        f.reset("keyboard-us");
        ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
        f.type("rk");
        // A report that doesn't show the word, so it goes with BackSpace.
        ic->surroundingText().setText("..", 2, 2);
        ic->updateSurroundingText();
        f.lateCommits = true;
        f.submitted.clear();
        f.press(Key(FcitxKey_Return));
        f.lateCommits = false;
    }
}

std::string candidates(InputContext *ic) {
    std::string out;
    if (const auto *list = ic->inputPanel().candidateList().get()) {
        for (int i = 0; i < list->size(); i++) {
            out += (i ? "," : "") + list->candidate(i).text().toString();
        }
    }
    return out;
}

void finishPredict(Instance *instance) {
    Field &f = *field;
    auto *ic = f.ic;
    expect("suggestions follow the last word", candidates(ic), "morning,night");
    f.press(Key(FcitxKey_Tab));
    expect("Tab inserts the first suggestion", f.text,
           "good morning good night good morning good morning ");
    expect("what may follow shows right away", candidates(ic), "good");
    f.type("x");
    expect("typing hides the suggestions", candidates(ic) + f.text,
           "good morning good night good morning good morning x");
}

// What an automation test does, what it waits for, and what must hold then.
struct Step {
    std::function<void()> act;
    std::function<bool()> ready;
    std::function<void()> check;
};

std::string runtimeFile(const char *name) {
    std::string content;
    if (const char *run = std::getenv("XDG_RUNTIME_DIR")) {
        std::getline(std::ifstream(std::filesystem::path(run) / name), content);
    }
    return content;
}

void removeRuntimeFile(const char *name) {
    if (const char *run = std::getenv("XDG_RUNTIME_DIR")) {
        std::filesystem::remove(std::filesystem::path(run) / name);
    }
}

const char *const automationsConfig = R"([[profiles]]
name = "Default"
[profiles.conversion]
enabled = true
[profiles.assistant]
enabled = true
[profiles.snippets]
enabled = true

[[profiles.automations]]
name = "Where"
triggers = [{ on = "key", keys = ["F5"] }]
steps = [{ do = "reply", text = "[{program} {field} {mode}]", show = "insert" }]

[[profiles.automations]]
name = "Sent"
triggers = [{ on = "key", keys = ["Return"] }]
steps = [{ do = "command", command = 'echo sent > "$XDG_RUNTIME_DIR/sent"' }]

[[profiles.automations]]
name = "Loud"
triggers = [{ on = "hotkey", keys = "Control+Alt+j" }]
steps = [
  { do = "command", command = "tr a-z A-Z", into = "result" },
  { do = "reply", show = "insert" },
]

[[profiles.automations]]
name = "Quote"
triggers = [{ on = "hotkey", keys = "F8" }]
steps = [
  { do = "command", command = "sed 's/^/</; s/$/>/'", into = "result" },
  { do = "reply", show = "replace" },
]

[[profiles.automations]]
name = "Korean"
triggers = [{ on = "hotkey", keys = "Control+Alt+m", when = [{ value = "mode", to = "ko" }] }]
steps = [{ do = "reply", text = "K", show = "insert" }]

[[profiles.automations]]
name = "English"
triggers = [{ on = "hotkey", keys = "Control+Alt+m" }]
steps = [{ do = "reply", text = "E", show = "insert" }]

[[profiles.automations]]
name = "Never"
triggers = [{ on = "hotkey", keys = "Control+Alt+n" }]
steps = [
  { do = "only_if", value = "program", to = "nowhere" },
  { do = "reply", text = "", show = "replace" },
]

[[profiles.automations]]
name = "Signature"
triggers = [{ on = "snippet", text = ";sig" }]
steps = [{ do = "reply", text = "semicolon", show = "insert" }]

[[profiles.automations]]
name = "Bang"
triggers = [{ on = "snippet", text = "!sig" }]
steps = [{ do = "reply", text = "bang", show = "insert" }]

[[profiles.automations]]
name = "Only there"
triggers = [{ on = "snippet", text = ";who", when = [{ value = "program", to = "other" }] }]
steps = [{ do = "reply", text = "there", show = "insert" }]

[[profiles.automations]]
name = "Backend"
triggers = [{ on = "snippet", text = "!bk", at_once = true }]
steps = [{ do = "reply", text = "backend", show = "insert" }]

[[profiles.automations]]
name = "Slow"
triggers = [{ on = "snippet", text = "!slow" }]
steps = [{ do = "reply", text = "waited", show = "insert" }]

[[profiles.automations]]
name = "Mail"
triggers = [{ on = "snippet", text = "!이메일", at_once = true }]
steps = [{ do = "reply", text = "me@example.com", show = "insert" }]

[[profiles.automations]]
name = "Echo"
triggers = [{ on = "snippet", text = "!run", at_once = true }]
steps = [{ do = "command", command = "printf ran", into = "result" }, { do = "reply", show = "insert" }]

[[profiles.automations]]
name = "Check"
triggers = [{ on = "snippet", text = "!in {after:word}" }]
steps = [
  { do = "command", command = "if echo {after} | grep -q m; then echo in {after}; else echo no time; fi", into = "result" },
  { do = "note" },
]

[[profiles.automations]]
name = "Note"
triggers = [{ on = "hotkey", keys = "F10" }]
steps = [{ do = "note", text = "in {program}" }]

[[profiles.automations]]
name = "Place"
triggers = [{ on = "snippet", text = "!at", at_once = true }]
steps = [{ do = "reply", text = "in {program}", show = "insert" }]

[[profiles.automations]]
name = "Palette"
triggers = [
  { on = "hotkey", keys = "Control+Alt+l", when = [{ value = "mode", to = "ko" }] },
  { on = "snippet", text = "!list", at_once = true },
  { on = "key", keys = ["F6"] },
  { on = "panel" },
  { on = "program", program = "oth.*" },
]
steps = [{ do = "palette" }]

[[profiles.automations]]
name = "Listed"
triggers = [{ on = "panel" , when = [{ value = "field", test = "is_not", to = "url" }] }]
steps = [{ do = "reply", text = "picked", show = "insert" }]

[[profiles.automations]]
name = "Topic"
triggers = [{ on = "snippet", text = ";about {topic:text} !" }]
steps = [
  { do = "ask", into = "topic", hint = "about what" },
  { do = "reply", text = "{topic} in {program}", show = "insert" },
]

[[profiles.automations]]
name = "Thanks"
triggers = [{ on = "combo", keys = ["r", "ㅅ"] }]
steps = [{ do = "reply", text = "감사합니다", show = "insert" }]

[[profiles.automations]]
name = "Switch"
triggers = [{ on = "combo", keys = ["f", "j"] }, { on = "hotkey", keys = "Control+F9" }]
steps = [{ do = "switch_key" }]

[[profiles.automations]]
name = "Combo by name"
triggers = [{ on = "combo", keys = ["z", "x"], when = [{ value = "mode", to = "en" }] }]
steps = [{ do = "reply", text = "at {program}", show = "insert" }]

[[profiles.automations]]
name = "Hello"
triggers = [{ on = "program", program = "oth.*" }]
steps = [{ do = "reply", text = "hello {program}", show = "insert" }]
)";

// One list for every profile, with rules among it.
const char *const listConfig = R"([[automations]]
name = "Off in names"
triggers = [{ on = "program", program = "test.*" }]
conditions = [{ value = "field", to = "name" }]
steps = [{ do = "profile", name = "off" }]

[[automations]]
name = "Korean there"
triggers = [{ on = "program", program = "other" }]
steps = [{ do = "mode", lang = "ko" }]

[[automations]]
name = "Leave"
triggers = [{ on = "key", keys = ["F7"] }]
conditions = [{ value = "program", to = "testapp" }]
steps = [{ do = "profile", name = "off" }, { do = "mode", lang = "en" }]

[[automations]]
name = "Return"
triggers = [{ on = "key", keys = ["F8"] }]
steps = [{ do = "profile" }]

[[automations]]
name = "Korean key"
triggers = [{ on = "key", keys = ["F9"] }]
steps = [{ do = "mode", lang = "ko" }]

[[automations]]
name = "Default only"
profiles = ["Default"]
triggers = [{ on = "snippet", text = ";one" }, { on = "snippet", text = ";two" }]
conditions = [{ value = "program", to = "testapp" }]
steps = [{ do = "reply", text = "1", show = "insert" }]

[[automations]]
name = "Elsewhere"
profiles = ["Spare"]
triggers = [{ on = "snippet", text = ";spare" }]
steps = [{ do = "reply", text = "no", show = "insert" }]

[[profiles]]
name = "Default"
[profiles.conversion]
enabled = true
[profiles.snippets]
enabled = true

[[profiles]]
name = "Spare"
)";

// Fast typing in a client that handles its keys late: what replaces a word
// must wait until the client has deleted it, whatever keys come meanwhile.
std::vector<Step> busySteps(Instance *instance) {
    static int waits = 0;
    std::vector<Step> steps;
    auto once = [] { return true; };
    auto nothing = [] {};
    // `every` is how many keys pass before the client gets to its queue.
    auto type = [&](const char *name, const char *im, bool reports, const std::string &keys,
                    size_t every, const std::string &want) {
        steps.push_back({[im, reports] {
                             Field &f = *field;
                             f.busy = false;
                             f.reset(im);
                             f.queue.clear();
                             auto caps = f.ic->capabilityFlags();
                             f.ic->setCapabilityFlags(
                                 reports ? caps | CapabilityFlag::SurroundingText
                                         : caps.unset(CapabilityFlag::SurroundingText));
                             f.busy = true;
                             f.catchUp();
                         },
                         once, nothing});
        for (size_t i = 0; i < keys.size(); i++) {
            steps.push_back({[keys, i, every] {
                                 field->half(keys[i], false);
                                 if (i % every == every - 1) {
                                     field->catchUp();
                                 }
                                 if (i > 0) {
                                     field->half(keys[i - 1], true);
                                 }
                             },
                             once, nothing});
        }
        steps.push_back({[keys] {
                             field->half(keys.back(), true);
                             waits = 0;
                         },
                         [] {
                             field->catchUp();
                             return ++waits > 20;
                         },
                         [name, want] { expect(name, field->text, want); }});
    };
    type("fast English in Hangul mode", "hangul", true, "watchtower and sensitive data ", 2,
         "watchtower and sensitive data ");
    type("in a client that handles keys later", "hangul", true, "watchtower and sensitive data ",
         4, "watchtower and sensitive data ");
    type("and one that reports no text", "hangul", false, "watchtower and sensitive data ", 2,
         "watchtower and sensitive data ");
    type("fast Korean in Latin mode", "keyboard-us", true, "dkssudgktpdy qksrkqtmqslek ", 3,
         "안녕하세요 반갑습니다 ");
    type("without reports", "keyboard-us", false, "dkssudgktpdy qksrkqtmqslek ", 2,
         "안녕하세요 반갑습니다 ");
    // A busy editor moves its cursor long after a key, in the middle of a
    // word. A reset there would leave us from 변 and ms from 는.
    auto wanders = [&](const char *name, const char *im, const std::string &first,
                       const std::string &rest, bool back, const std::string &want) {
        steps.push_back({[im, first] {
                             Field &f = *field;
                             f.busy = false;
                             f.queue.clear();
                             f.reset(im);
                             f.ic->setCapabilityFlags(f.ic->capabilityFlags() |
                                                      CapabilityFlag::SurroundingText);
                             f.reports = true;
                             f.type(first);
                             waits = 0;
                         },
                         [] { return ++waits > 7; }, nothing});
        steps.push_back({[rest, back] {
                             field->wander(back);
                             field->type(rest);
                             waits = 0;
                         },
                         [] { return ++waits > 7; },
                         [name, want] {
                             expect(name, field->text, want);
                             field->reports = false;
                         }});
    };
    wanders("a late cursor move in the middle of a syllable", "hangul", "dl q", "us ", true, "이 변 ");
    wanders("a late cursor move that doesn't come back", "hangul", "dl q", "us ", false, "이 변 ");
    wanders("a late cursor move right before a space", "hangul", "dl doq", " there ", false, "이 앱 there ");
    wanders("a late cursor move in the last syllable", "hangul", "dlrjs", "ms ", true, "이거는 ");
    wanders("English still converts after a late cursor move", "hangul", "wat", "chtower ", true, "watchtower ");
    wanders("Korean still converts after a late cursor move", "keyboard-us", "dkss", "udgktpdy ", true, "안녕하세요 ");
    // A report that only moves the cursor doesn't confirm the deletion. The
    // conversion waits for the report that does, and no longer.
    steps.push_back({[] {
                         Field &f = *field;
                         f.busy = false;
                         f.queue.clear();
                         f.reset("hangul");
                         f.busy = true;
                         for (const char c : std::string("we")) {
                             f.half(c, false);
                             f.half(c, true);
                             f.catchUp();
                         }
                         f.half(' ', false);
                         f.wander(true);
                     },
                     once,
                     [] {
                         expect("a cursor move doesn't count as a deletion", field->text, "ㅈ");
                         field->catchUp();
                     }});
    steps.push_back({nothing, once, [] { expect("the next report confirms it", field->text, "we "); }});
    // A report that confirms the deletion ends the wait even after an
    // unrelated one.
    steps.push_back({[] {
                         Field &f = *field;
                         f.busy = false;
                         f.reset("hangul");
                         f.busy = true;
                         for (const char c : std::string("we")) {
                             f.half(c, false);
                             f.half(c, true);
                             f.catchUp();
                         }
                         f.half(' ', false);
                         f.ic->surroundingText().setText("a hidden buffer", 3, 3);
                         f.ic->updateSurroundingText();
                         f.catchUp();
                     },
                     once,
                     [] {
                         expect("a matching report ends the wait after an unrelated one", field->text, "we ");
                         field->busy = false;
                     }});
    // Queued keys can trigger a second conversion. It waits for its own
    // deletion, and keys pressed in the meantime stay in order.
    for (const bool same : {false, true}) {
        static const std::string word = "watchtower";
        static size_t typed = 0;
        const auto busyFor = [&steps](int turns, std::function<void()> then) {
            steps.push_back({[] { waits = 0; }, [turns] { return ++waits >= turns; }, std::move(then)});
        };
        steps.push_back({[] {
                             Field &f = *field;
                             f.busy = false;
                             f.queue.clear();
                             f.reset("hangul");
                             f.ic->setCapabilityFlags(f.ic->capabilityFlags() |
                                                      CapabilityFlag::SurroundingText);
                             f.busy = true;
                             f.catchUp();
                             // Type until the first BackSpace is queued.
                             for (typed = 0; typed < word.size();) {
                                 f.half(word[typed++], false);
                                 if (std::count(f.queue.begin(), f.queue.end(), "") > 0) {
                                     break;
                                 }
                                 f.half(word[typed - 1], true);
                                 f.catchUp();
                             }
                             for (const char c : word.substr(typed) + " dkssud") {
                                 f.half(c, false);
                             }
                             f.catchUp();
                         },
                         once, nothing});
        if (same) {
            // This key arrives in the same batch as the report that ends the
            // first wait.
            steps.back().act = [act = std::move(steps.back().act)] {
                act();
                field->half('g', false);
            };
        } else {
            steps.push_back({[] { field->half(word[typed - 1], true); }, once, nothing});
        }
        busyFor(8, [same] {
            field->catchUp();
            for (const char c : std::string(same ? "ktpdy " : "gktpdy ")) {
                field->half(c, false);
            }
        });
        steps.push_back({[] { waits = 0; },
                         [] {
                             field->catchUp();
                             return ++waits > 20;
                         },
                         [same] {
                             expect(same ? "a key pressed right after the report stays in order"
                                         : "a conversion triggered by queued keys waits too",
                                    field->text, "watchtower 안녕하세요 ");
                             field->busy = false;
                         }});
    }
    // fcitx5-hangul reads us while the group types Dvorak (or Gallium), so
    // fcitx5 translates each key again, with the Shift of that moment: keys
    // typed again and keys that waited keep their own.
    static InputMethodGroup before = instance->inputMethodManager().currentGroup();
    const auto otherLayout = [&](const char *name, const char *im, const std::string &keys,
                                 const std::string &want) {
        steps.push_back({[instance, im, keys] {
                             auto group = before = instance->inputMethodManager().currentGroup();
                             group.setDefaultLayout("us-dvorak");
                             group.inputMethodList().clear();
                             group.inputMethodList().push_back(
                                 InputMethodGroupItem("keyboard-us-dvorak"));
                             group.inputMethodList().push_back(
                                 InputMethodGroupItem("hangul").setLayout("us"));
                             instance->inputMethodManager().setGroup(group);
                             Field &f = *field;
                             f.latin = dvorak;
                             f.busy = false;
                             f.queue.clear();
                             f.reset(im);
                             f.ic->setCapabilityFlags(
                                 f.ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
                             f.busy = true;
                             f.catchUp();
                             f.typeWithShift(keys);
                             waits = 0;
                         },
                         [] {
                             field->catchUp();
                             return ++waits > 20;
                         },
                         [instance, name, want] {
                             expect(name, field->text, want);
                             field->busy = false;
                             field->latin = nullptr;
                             instance->inputMethodManager().setGroup(before);
                         }});
    };
    otherLayout("Shift in Hangul mode with another layout", "hangul", "dlTsmsep ", "있는데 ");
    otherLayout("a word typed again keeps its Shift", "keyboard-us-dvorak", "rkTsmsep ", "갔는데 ");
    otherLayout("and so do the words after it", "keyboard-us-dvorak",
                "dksgdkTsmsep goTdjTek ", "않았는데 했었다 ");
    // How long a conversion takes to show, for each kind of client.
    auto timed = [&](const char *name, const char *im, const std::string &keys,
                     const std::string &want, size_t window, bool silent, uint64_t most) {
        static uint64_t start = 0;
        steps.push_back({[=] {
                             Field &f = *field;
                             f.busy = false;
                             f.queue.clear();
                             f.reset(im);
                             f.ic->setCapabilityFlags(f.ic->capabilityFlags() |
                                                      CapabilityFlag::SurroundingText);
                             f.gtk = true;
                             f.window = window;
                             for (int i = 0; i < 12; i++) {
                                 f.text += "이 글은 아주 길다 ";
                             }
                             f.press(Key(FcitxKey_Shift_L));
                             if (silent) {
                                 // The reports stop before the last letter.
                                 f.type(keys.substr(0, keys.size() - 2));
                                 f.sendBatch(Key(FcitxKey_Shift_L), true);
                                 f.silent = true;
                             }
                             start = now(CLOCK_MONOTONIC);
                             f.type(silent ? keys.substr(keys.size() - 2) : keys);
                         },
                         [want] { return field->text.ends_with(want); },
                         [name, want, most] {
                             const uint64_t took = (now(CLOCK_MONOTONIC) - start) / 1000;
                             std::printf("      %s: %d ms\n", name, static_cast<int>(took));
                             expect(name, field->text.ends_with(want) ? "" : field->text, "");
                             expect("and it takes no longer than it must",
                                    took <= most ? "soon" : std::to_string(took), "soon");
                             field->gtk = field->silent = false;
                             field->window = 0;
                         }});
    };
    timed("English converts at once", "hangul", "there ", "길다 there ", 0, false, 60);
    timed("in a long text too", "hangul", "there ", "길다 there ", 100, false, 60);
    timed("and Korean", "keyboard-us", "dho rkatk ", "길다 왜 감사 ", 0, false, 60);
    timed("Korean in a long text", "keyboard-us", "dho rkatk ", "길다 왜 감사 ", 100, false, 60);
    // One that stopped reporting is waited for once, then only a moment.
    timed("a client that stopped reporting", "keyboard-us", "dho ", "길다 왜 ", 0, true, 450);
    timed("the next time", "keyboard-us", "dho ", "길다 왜 ", 0, true, 150);
    // A terminal's reports never show a deletion: once that is known, a
    // conversion waits only for the keys to get there first.
    static uint64_t start = 0;
    // A web view reports the deletion only when asked.
    const auto inWebView = [&](const char *name, const char *im, const std::string &keys,
                               const std::string &want) {
        steps.push_back({[im, keys] {
                             Field &f = *field;
                             f.busy = false;
                             f.queue.clear();
                             f.reset(im);
                             f.ic->setCapabilityFlags(f.ic->capabilityFlags() |
                                                      CapabilityFlag::SurroundingText);
                             f.gtk = f.silent = f.answers = true;
                             start = now(CLOCK_MONOTONIC);
                             f.type(keys);
                         },
                         [want] {
                             field->answer();
                             return field->text == want;
                         },
                         [name, want] {
                             const uint64_t took = (now(CLOCK_MONOTONIC) - start) / 1000;
                             std::printf("      %s: %d ms\n", name, static_cast<int>(took));
                             expect(name, field->text, want);
                             expect("and it takes no longer than it must",
                                    took <= 90 ? "soon" : std::to_string(took), "soon");
                             field->gtk = field->silent = field->answers = field->owed = false;
                         }});
    };
    inWebView("English in a web view", "hangul", "PRISM ", "PRISM ");
    inWebView("and Korean", "keyboard-us", "dho ", "왜 ");
    inWebView("and a word with keys after it", "keyboard-us", "dkssudgktpdy ", "안녕하세요 ");
    const auto inTerminal = [&](const char *name, bool fresh, const std::string &keys,
                                const std::string &want, uint64_t most) {
        steps.push_back({[fresh, keys] {
                             Field &f = *field;
                             if (fresh) {
                                 f.busy = false;
                                 f.queue.clear();
                                 f.reset("hangul");
                                 f.hidden.clear();
                                 f.ic->setCapabilityFlags(f.ic->capabilityFlags() |
                                                          CapabilityFlag::SurroundingText);
                                 f.terminal = true;
                                 f.reportHidden();
                             }
                             start = now(CLOCK_MONOTONIC);
                             f.type(keys);
                         },
                         [want] { return field->text == want; },
                         [name, want, most] {
                             const uint64_t took = (now(CLOCK_MONOTONIC) - start) / 1000;
                             std::printf("      %s: %d ms\n", name, static_cast<int>(took));
                             expect(name, field->text, want);
                             expect("and it takes no longer than it must",
                                    took <= most ? "soon" : std::to_string(took), "soon");
                         }});
    };
    const auto rest = [&] {
        steps.push_back({[] { start = now(CLOCK_MONOTONIC); },
                         [] { return now(CLOCK_MONOTONIC) - start > 450000; }, nothing});
    };
    inTerminal("the first conversion in a terminal", true, "PRISM", "PRISM", 450);
    rest();
    inTerminal("the next one there", false, " dlqslek PRISM", "PRISM 입니다 PRISM", 80);
    rest();
    inTerminal("and English", false, " there ", "PRISM 입니다 PRISM there ", 80);
    // The hidden text ends in the r of "there" here, by chance.
    inTerminal("and never deletes from the hidden text", false, "rkatk ",
               "PRISM 입니다 PRISM there 감사 ", 80);
    steps.push_back({[] {
                         field->hidden.clear();
                         field->reportHidden();
                         field->terminal = false;
                     },
                     once, nothing});
    // 한/영 once after a sure conversion switches the mode at once.
    steps.push_back({[instance] {
                         field->busy = false;
                         field->reset("keyboard-us");
                         field->type("rkatk ");
                         field->press(Key(FcitxKey_Hangul));
                         expect("one press switches at once", instance->inputMethod(field->ic),
                                "keyboard-us");
                         expect("and keeps the text", field->text, "감사 ");
                         field->press(Key(FcitxKey_Hangul));
                         expect("a second one undoes the conversion", field->text, "rkatk ");
                         expect("with its mode", instance->inputMethod(field->ic), "keyboard-us");
                         field->press(Key(FcitxKey_Hangul));
                         expect("a third brings it back", field->text, "감사 ");
                         field->reset("keyboard-us");
                         field->type("rkatk ");
                         field->press(Key(FcitxKey_Hangul));
                         field->type("hello ");
                         expect("typing goes on in the new mode", field->text, "감사 hello ");
                     },
                     once, nothing});
    return steps;
}

std::vector<Step> automationSteps(Instance *instance) {
    static Field &f = *field;
    static InputContext *ic = f.ic;
    static ICUUID otherId = f.frontend->call<ITestFrontend::createInputContext>("other");
    static InputContext *other = instance->inputContextManager().findByUUID(otherId);
    static std::string there;
    static int waits = 0;
    static uint64_t shownAt = 0;
    if (const char *config = std::getenv("XDG_CONFIG_HOME")) {
        std::ofstream(std::filesystem::path(config) / "prism-type/config.toml")
            << automationsConfig;
    }
    instance
        ->watchEvent(EventType::InputContextCommitString, EventWatcherPhase::PostInputMethod,
                     [](Event &e) {
                         auto &commit = static_cast<CommitStringEvent &>(e);
                         if (commit.inputContext() == other) {
                             there += commit.text();
                         }
                     })
        .release();
    auto report = [](const std::string &text, unsigned cursor, unsigned anchor) {
        ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
        ic->surroundingText().setText(text, cursor, anchor);
        ic->updateSurroundingText();
    };
    auto idle = [] { return aux_of(ic).find("working") == std::string::npos; };
    auto awhile = [] { return ++waits > 15; };
    static const Key r(FcitxKey_r, KeyStates(), codeFor('r'));
    return {
        {[] {
             f.reset("hangul");
             f.chord("rt");
             expect("keys pressed together start a combo", f.text, "감사합니다");
             f.chord("tr");
             expect("in any order, again and again", f.text, "감사합니다감사합니다");
             f.reset("keyboard-us");
             f.chord("rt");
             expect("and in any input mode", f.text, "감사합니다");
             f.reset("hangul");
             f.type("gk");
             f.chord("rt");
             expect("after what is still composed", f.text, "하감사합니다");
             f.type("gksrmf ");
             expect("combo keys typed one by one are typed", f.text, "하감사합니다한글 ");
             f.reset("hangul");
             f.chord("rk");
             f.type(" ");
             expect("so is one with another key after it", f.text, "가 ");
             f.reset("keyboard-us");
             f.type("art rat ");
             expect("in English too", f.text, "art rat ");
             f.reset("keyboard-us");
             f.type("gkrtod ");
             expect("and conversion sees them", f.text, "학생 ");
             f.reset("keyboard-us");
             f.submitted.clear();
             f.sendBatch(r, false);
             expect("a combo key waits", f.text, "");
             f.press(Key(FcitxKey_Return));
             f.sendBatch(r, true);
             f.reset("keyboard-us");
             f.sendBatch(r, false);
         },
         [] { return !f.text.empty(); },
         [] {
             expect("until the delay is over", f.text, "r");
             if (!f.sendBatch(r, false)) {
                 f.text += "r";
             }
             f.sendBatch(r, true);
             expect("held down, it repeats", f.text, "rr");
         }},
        // A block that is the switch key: a mode, an undo, and pressed once
        // after a sure conversion, the mode again.
        {[instance] {
             f.reset("keyboard-us");
             f.chord("fj");
             expect("a combo is the switch key", instance->inputMethod(ic), "hangul");
             f.chord("jf");
             expect("and back", instance->inputMethod(ic), "keyboard-us");
             expect("which types nothing", f.text, "");
             f.type("rkatk ");
             f.chord("fj");
             f.chord("fj");
             expect("twice it undoes a conversion", f.text, "rkatk ");
             expect("with the mode", instance->inputMethod(ic), "keyboard-us");
             f.reset("keyboard-us");
             f.type("rm tkf ");
             f.chord("fj");
             expect("once a guess", f.text, "rm tkf ");
             f.reset("keyboard-us");
             f.type("rkatk ");
             f.chord("fj");
             f.type("you ");
             expect("once it keeps a sure one", f.text, "감사 you ");
             static const Key f9(FcitxKey_F9, KeyStates(KeyState::Ctrl));
             f.reset("keyboard-us");
             f.press(f9);
             expect("a shortcut can be it too", instance->inputMethod(ic), "hangul");
             f.reset("keyboard-us");
             f.type("rkatk ");
             f.press(f9);
             f.press(f9);
             expect("and undo", f.text, "rkatk ");
             f.reset("keyboard-us");
             f.type("rkatk ");
             f.chord("fj");
         },
         [instance] { return instance->inputMethod(ic) == "keyboard-us"; },
         [instance] {
             expect("the mode follows after a moment", instance->inputMethod(ic), "keyboard-us");
             expect("with the text kept", f.text, "감사 ");
         }},
        {[] {
             f.reset("hangul");
             f.chord("zx");
             f.type(" ");
             expect("a combo follows its conditions", f.text, "ㅋㅌ ");
             f.reset("keyboard-us");
             f.chord("zx");
         },
         [idle] { return idle() && !f.text.empty(); },
         [] { expect("one that needs a run runs", f.text, "at testapp"); }},
        {[] {
             f.reset("keyboard-us");
             f.type("a");
             expect("a key trigger lets its key through",
                    f.send(Key(FcitxKey_F5)) ? "kept" : "passed", "passed");
             f.type("b");
             expect("and shows no panel", aux_of(ic), "");
         },
         [] { return f.text != "ab"; },
         [] { expect("typing goes on while it runs", f.text, "ab[testapp text en]"); }},
        {[] {
             removeRuntimeFile("sent");
             f.reset("keyboard-us");
             f.submitted.clear();
             f.type("rkatk");
             f.press(Key(FcitxKey_Return));
         },
         [] { return !runtimeFile("sent").empty() && !f.submitted.empty(); },
         [] {
             expect("Enter as a trigger still ends the word and goes on", f.submitted, "감사");
             expect("and starts the automation", runtimeFile("sent"), "sent");
             expect("which shows nothing", aux_of(ic), "");
         }},
        {[report] {
             f.reset("keyboard-us");
             f.text = "abc";
             report("abc", 3, 3);
             f.press(Key("Control+Alt+j"));
             expect("a run shows that it works", aux_of(ic), "Prism · Loud · working…");
         },
         [] { return f.text != "abc"; },
         [] {
             expect("an insert reply is typed without Enter", f.text, "abcABC");
             expect("and the panel closes", aux_of(ic), "");
             expect("with nothing selected no arrow is sent", f.arrows, "");
         }},
        {[] {
             f.reset("hangul");
             ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
             f.gtk = true;
             // The last syllable is still in the preedit.
             f.type("dkssud ehdtod");
             f.press(Key(FcitxKey_F8));
         },
         [idle] { return idle(); },
         [] { f.press(Key(FcitxKey_Return)); }},
        {[] {}, [] { return f.text.ends_with(">"); },
         [] {
             expect("an automation includes the preedit", f.text, "<안녕 동생>");
             f.gtk = false;
         }},
        {[report] {
             f.reset("keyboard-us");
             f.text = "abc";
             // Selected from the end back to the start.
             report("abc", 0, 3);
             f.press(Key("Control+Alt+j"));
         },
         [] { return f.text != "abc"; },
         [] {
             expect("an arrow ends a selection before the text goes in", f.arrows, "<");
             expect("so the selection stays", f.text, "abcABC");
             ic->setCapabilityFlags(
                 ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
         }},
        {[] {
             f.reset("hangul");
             f.press(Key("Control+Alt+m"));
         },
         [] { return !f.text.empty(); },
         [] { expect("a condition on the mode holds", f.text, "K"); }},
        {[] {
             f.reset("keyboard-us");
             f.press(Key("Control+Alt+m"));
         },
         [] { return !f.text.empty(); },
         [] { expect("else the next one on the shortcut starts", f.text, "E"); }},
        {[report] {
             f.reset("keyboard-us");
             f.text = "keep me";
             report("keep me", 7, 7);
             f.press(Key("Control+Alt+n"));
             // Taking the result as soon as it is done must not take nothing.
             f.press(Key(FcitxKey_Return));
         },
         idle,
         [] {
             expect("a run that stops leaves the text", f.text, "keep me");
             expect("and closes quietly", aux_of(ic), "");
             ic->setCapabilityFlags(
                 ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
         }},
        {[] {
             f.reset("keyboard-us");
             f.type(";sig !sig ;who ");
             expect("each opener has its snippets, and conditions keep one out", f.text,
                    "semicolon bang ;who ");
             f.reset("keyboard-us");
             f.type(";about tea!");
             f.press(Key(FcitxKey_Return));
         },
         [] { return f.text.find("tea in") != std::string::npos; },
         [] { expect("a snippet answers the block that asks", f.text, "tea in testapp"); }},
        {[] {
             f.reset("keyboard-us");
             f.type("a !bk");
             expect("a trigger at once needs no Space", f.text, "a backend");
             f.press(Key(FcitxKey_Hangul));
             expect("한/영 brings back what was typed", f.text, "a !bk");
             f.reset("keyboard-us");
             f.type("!bk !slow");
             expect("a Space after it is a Space, and others wait for theirs", f.text,
                    "backend !slow");
             f.type(" ");
             expect("which expands them", f.text, "backend waited ");
             // The last syllable is still in the engine's preedit.
             f.reset("hangul");
             f.type("rk !bk");
             expect("at once in Hangul mode", f.text, "가 backend");
             f.type("fmf ");
             expect("and typing goes on in Hangul", f.text, "가 backend를 ");
             f.reset("hangul");
             f.type("!dlapdlf");
             expect("a Korean name at once", f.text, "me@example.com");
             f.press(Key(FcitxKey_Hangul));
             expect("which an undo writes again", f.text, "!이메일");
             // The deletion reaches the client after a commit sent with it.
             f.reset("hangul");
             ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::SurroundingText);
             f.gtk = true;
             f.type("rk !dlapdl");
             ic->surroundingText().setText("..", 2, 2);
             ic->updateSurroundingText();
             f.type("f");
             waits = 0;
         },
         awhile,
         [] {
             expect("the text waits for the deletion in GTK", f.text, "가 me@example.com");
             f.gtk = false;
             ic->setCapabilityFlags(
                 ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
         }},
        {[] {
             f.reset("hangul");
             f.lateCommits = true;
             f.type("rk !bk");
             f.lateCommits = false;
             expect("at once where commits come late", f.text, "가 backend");
             f.reset("hangul");
             f.type("!run");
             expect("a command at once is deleted first", f.text, "");
         },
         [] { return !f.text.empty(); },
         [] { expect("then its output is typed", f.text, "ran"); }},
        {[] {
             f.reset("keyboard-us");
             f.type("!at");
         },
         [] { return f.text.find("in ") != std::string::npos; },
         [] { expect("an automation at once runs by name", f.text, "in testapp"); }},
        // Notes: what a command says, and how long they stay.
        {[] {
             f.reset("keyboard-us");
             f.type("!in 30x ");
         },
         [] { return note_of(ic) == "no time"; },
         [] {
             expect("a command's note is shown", note_of(ic), "no time");
             expect("and not typed", f.text, "");
             f.type("!in 30m ");
         }},
        {[] {}, [] { return note_of(ic) == "in 30m"; },
         [] {
             expect("a command answers in a note", note_of(ic), "in 30m");
             expect("which is not typed either", f.text, "");
             shownAt = now(CLOCK_MONOTONIC);
         }},
        {[] {}, [] { return now(CLOCK_MONOTONIC) > shownAt + 1500000; },
         [] {
             expect("it stays long enough to read", note_of(ic), "in 30m");
             f.type("a");
             expect("until typing goes on", note_of(ic), "");
             shownAt = now(CLOCK_MONOTONIC);
         }},
        {[] {}, [] { return now(CLOCK_MONOTONIC) > shownAt + 1000000; },
         [] {
             expect("and it doesn't come back", note_of(ic), "");
             f.reset("keyboard-us");
             f.press(Key(FcitxKey_F10));
         }},
        {[] {}, [] { return note_of(ic) == "in testapp"; },
         [] {
             expect("a shortcut shows a note", note_of(ic), "in testapp");
             expect("closes the panel", aux_of(ic), "");
             expect("and types nothing", f.text, "");
         }},
        {[report] {
             f.reset("keyboard-us");
             f.text = "some text ";
             report("some text ", 10, 10);
             f.press(Key("Control+Alt+l"));
             expect("the palette's shortcut follows its condition", aux_of(ic), "");
             f.type("!list");
             expect("a typed trigger opens the palette", aux_of(ic), "Prism · pick an automation");
             expect("which never lists itself", candidates(ic), "1  Listed");
             expect("and types nothing", f.text, "some text ");
             f.press(Key(FcitxKey_Escape));
             f.reset("hangul");
             report("some text ", 10, 10);
             f.press(Key("Control+Alt+l"));
             expect("the shortcut opens it in Hangul mode", candidates(ic), "1  Listed");
             f.press(Key(FcitxKey_Escape));
             ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::Url);
             f.press(Key("Control+Alt+l"));
             expect("with nothing to list it stays closed", candidates(ic), "");
             ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::Url));
             waits = 0;
             f.press(Key(FcitxKey_F6));
         },
         [] { return !candidates(ic).empty(); },
         [] {
             expect("a key that goes on opens it too", candidates(ic), "1  Listed");
             f.press(Key(FcitxKey_Escape));
             ic->setCapabilityFlags(
                 ic->capabilityFlags().unset(CapabilityFlag::SurroundingText));
         }},
        {[] {
             f.text.clear();
             there.clear();
             other->focusIn();
         },
         [] { return !there.empty(); },
         [] {
             expect("focus from another program starts its trigger", there, "hello other");
             expect("and types only there", f.text, "");
             there.clear();
         }},
        // Back at once, as when two triggers send focus to each other.
        {[] {
             waits = 0;
             other->focusOut();
             ic->focusIn();
         },
         awhile, [] { ic->focusOut(); }},
        {[] {
             waits = 0;
             other->focusIn();
         },
         awhile, [] { expect("coming back at once doesn't start it", there, ""); }},
        // Another field of the same program, after the time that guards
        // against loops.
        {[] { waits = -45; }, awhile, [] {}},
        {[] {
             waits = 0;
             other->focusOut();
             other->focusIn();
         },
         awhile, [] { expect("a field of the same program doesn't either", there, ""); }},
        {[] {
             for (const char c : {';', 'w', 'h', 'o', ' '}) {
                 f.frontend->call<ITestFrontend::sendKeyEvent>(
                     otherId, Key(Key::keySymFromUnicode(static_cast<unsigned char>(c)),
                                  KeyStates(), codeFor(c)),
                     false);
             }
         },
         [] { return !there.empty(); },
         [] {
             expect("a snippet expands in the program it is for", there, "there ");
             there.clear();
             other->focusOut();
             ic->focusIn();
         }},
        {[] {
             ic->focusOut();
             other->focusIn();
         },
         [] { return !there.empty(); },
         [] { expect("coming back later starts it again", there, "hello other"); }},
        {[] {
             if (const char *config = std::getenv("XDG_CONFIG_HOME")) {
                 std::ofstream(std::filesystem::path(config) / "prism-type/config.toml")
                     << listConfig;
             }
             other->focusOut();
             f.reset("keyboard-us");
             f.type("dkssud ;one ;spare ");
             expect("an automation runs in its profiles only", f.text, "안녕 1 ;spare ");
             ic->setCapabilityFlags(ic->capabilityFlags() | CapabilityFlag::Name);
             f.reset("keyboard-us");
             f.type("dkssud ;one ");
             expect("one with a profile block turns Prism Type off", f.text, "dkssud ;one ");
             ic->setCapabilityFlags(ic->capabilityFlags().unset(CapabilityFlag::Name));
             f.reset("hangul");
             f.press(Key(FcitxKey_F7));
         },
         [instance] { return instance->inputMethod(ic) == "keyboard-us"; },
         [instance] {
             expect("a key selects the input method", instance->inputMethod(ic), "keyboard-us");
             f.reset("keyboard-us");
             f.type("dkssud ");
             expect("and turns Prism Type off", f.text, "dkssud ");
             f.press(Key(FcitxKey_F8));
             f.reset("keyboard-us");
             f.type("dkssud ");
             expect("until another key turns it on", f.text, "안녕 ");
             f.reset("keyboard-us");
             f.press(Key(FcitxKey_F9));
         }},
        {[] {}, [instance] { return instance->inputMethod(ic) == "hangul"; },
         [instance] {
             expect("a key that only selects the input method", instance->inputMethod(ic),
                    "hangul");
             instance->setCurrentInputMethod(other, "keyboard-us", false);
             ic->focusOut();
             other->focusIn();
         }},
        {[] {}, [instance] { return instance->inputMethod(other) == "hangul"; },
         [instance] {
             expect("a program starts with its input method", instance->inputMethod(other),
                    "hangul");
         }},
    };
}

} // namespace

// False for older fcitx5 (5.1.7 in Ubuntu 24.04).
template <typename I>
constexpr bool hasCustomInformation = requires(I &instance, InputContext *ic) {
    instance.showCustomInputMethodInformation(ic, std::string());
};

int main(int argc, char **argv) {
    const std::string korean = argc > 1 ? argv[1] : "";
    // Learned words and settings from earlier runs would change the results.
    if (const char *data = std::getenv("XDG_DATA_HOME")) {
        std::filesystem::remove_all(std::filesystem::path(data) / "prism-type");
    }
    if (const char *config = std::getenv("XDG_CONFIG_HOME"); config && korean != "inline" && korean != "automations") {
        const auto dir = std::filesystem::path(config) / "prism-type";
        std::filesystem::remove_all(dir);
        // Every feature starts off, so turn on the ones under test.
        std::filesystem::create_directories(dir);
        std::ofstream(dir / "config.toml")
            << (std::getenv("PRISM_TEST_DEBUG") ? "debug_log = true\n" : "")
            << "[[profiles]]\nname = \"Default\"\n[profiles.conversion]\nenabled = true\n"
            << (korean == "pause" ? "convert_on_pause = true\npause_ms = 200\n" : "")
            << "[profiles.assistant]\nenabled = true\n[profiles.snippets]\nenabled = true\n"
               "[profiles.prediction]\nenabled = "
            << (korean == "predict" ? "true" : "false") << "\ndelay_ms = 50\n";

    }
    // fcitx5-hangul reads its layout from the private config dir set by the test.
    if (const char *config = std::getenv("XDG_CONFIG_HOME")) {
        const auto dir = std::filesystem::path(config) / "fcitx5/conf";
        std::filesystem::create_directories(dir);
        std::ofstream(dir / "hangul.conf")
            << "Keyboard=" << (korean == "390" ? "Sebeolsik 390" : "Dubeolsik") << "\n";
    }
    const bool semoe = korean.rfind("semoe", 0) == 0;
    if (semoe) {
        // The real addon, when it is installed.
        bool installed = false;
        if (const char *dirs = std::getenv("FCITX_DATA_DIRS")) {
            std::stringstream list(dirs);
            for (std::string dir; std::getline(list, dir, ':');) {
                installed |= std::filesystem::exists(std::filesystem::path(dir) / "addon/semoe.conf") &&
                             std::filesystem::exists(std::filesystem::path(dir) / "semoe/semoe.layout");
            }
        }
        if (!installed) {
            std::printf("SKIP  fcitx5-semoe is not installed\n");
            return 77;
        }
        if (const char *config = std::getenv("XDG_CONFIG_HOME")) {
            std::ofstream(std::filesystem::path(config) / "fcitx5/conf/semoe.conf")
                << "InputStyle=\""
                << (korean == "semoe-sequential" ? "Sequential (이어치기 & 중종성 모아치기)"
                                                 : "Chord (한 번에 모아치기)")
                << "\"\n";
        }
    }
    char arg0[] = "prismtype-test";
    char arg1[] = "--disable=all";
    char arg2[] = "--enable=testfrontend,keyboard,hangul,mozc,prismtype";
    char arg2semoe[] = "--enable=testfrontend,keyboard,semoe,prismtype";
    if (semoe) {
        std::memcpy(arg2, arg2semoe, sizeof arg2semoe);
    }
    char *args[] = {arg0, arg1, arg2};
    Log::setLogRule(std::getenv("PRISM_TEST_LOG") ? std::getenv("PRISM_TEST_LOG") : "default=1");
    Instance instance(3, args);
    PassThroughKeyboardFactory keyboard;
    RomajiEngineFactory romaji;
    StaticAddonRegistry registry{{"keyboard", &keyboard}, {"mozc", &romaji}};
    instance.addonManager().registerDefaultLoader(&registry);
    std::unique_ptr<EventSourceTime> poll;
    int waited = 0;
    // Our own dispatcher: older fcitx5 has no Instance::eventDispatcher.
    EventDispatcher dispatcher;
    dispatcher.attach(&instance.eventLoop());
    dispatcher.schedule([&instance, korean, &poll, &waited]() {
        run(&instance, korean);
        if (korean.rfind("semoe", 0) == 0) {
            // The first key makes the addon read Semoe's keyboard, on a
            // thread; the word lists load meanwhile.
            field->reset("semoe");
            field->type(" ");
            poll = instance.eventLoop().addTimeEvent(
                CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + 500000, 0,
                [&instance, korean](EventSourceTime *, uint64_t) {
                    semoeSteps(&instance, korean == "semoe-sequential");
                    instance.exit();
                    return true;
                });
            return;
        }
        if (korean == "pause") {
            poll = instance.eventLoop().addTimeEvent(
                CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + 500000, 0,
                [&instance](EventSourceTime *source, uint64_t) {
                    Field &f = *field;
                    static int step = 0;
                    // Names in capitals turn into letters at the pause, and
                    // what comes after doesn't write them again.
                    const auto next = [&](const char *keys) {
                        step++;
                        f.reset("hangul");
                        f.type(keys);
                        source->setNextInterval(500000);
                        source->setOneShot();
                    };
                    if (step == 1) {
                        expect("a pause turns a name into letters", f.text, "Y2K");
                        f.type("sms ");
                        expect("Korean goes on after it", f.text, "Y2K는 ");
                        next("MP");
                        return true;
                    }
                    if (step == 2) {
                        f.type("3 ");
                        expect("a digit after a pause goes on the name", f.text, "MP3 ");
                        instance.exit();
                        return true;
                    }
                    // 가 is still composing in fcitx5-hangul. Ubuntu 24.04's
                    // shows the test frontend no preedit then; the next
                    // checks still see the conversion there.
                    const std::string shown =
                        f.text + f.ic->inputPanel().clientPreedit().toString() +
                        f.ic->inputPanel().preedit().toString();
                    if (!shown.empty()) {
                        expect("a pause converts the word", shown, "가");
                    }
                    expect("a pause switches the input method", instance.inputMethod(f.ic),
                           "hangul");
                    f.type("w ");
                    expect("typing goes on in the new mode", f.text, "갖 ");
                    next("Y2K");
                    return true;
                });
            return;
        }
        if (korean == "rules") {
            Field &f = *field;
            // Rules by field: a profile (or off) and a starting input method.
            if (const char *config = std::getenv("XDG_CONFIG_HOME")) {
                std::ofstream(std::filesystem::path(config) / "prism-type/config.toml")
                    << "[[profiles]]\nname = \"Default\"\n[profiles.conversion]\nenabled = true\n"
                       "[profiles.input]\nshow_mode = true\n"
                       "[[rules]]\nfield = \"name\"\nprofile = \"off\"\n"
                       "[[rules]]\nfield = \"url\"\ninput_method = \"ko\"\n"
                       "[[key_rules]]\nkeys = [\"Return\"]\nprofile = \"off\"\n"
                       "input_method = \"en\"\n"
                       "[[key_rules]]\nkeys = [\"s\", \"A\"]\n";
            }
            f.reset("keyboard-us");
            f.type("dkssud ");
            expect("a plain field converts under the rules", f.text, "안녕 ");
            f.ic->setCapabilityFlags(f.ic->capabilityFlags() | CapabilityFlag::Name);
            f.reset("keyboard-us");
            f.type("dkssud ");
            expect("a rule turns Prism Type off in name fields", f.text, "dkssud ");
            f.ic->setCapabilityFlags(f.ic->capabilityFlags().unset(CapabilityFlag::Name) |
                                     CapabilityFlag::Url);
            f.reset("keyboard-us");
            // The starting input method applies once the focus change settled.
            poll = instance.eventLoop().addTimeEvent(
                CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + 20000, 0,
                [&instance, &waited](EventSourceTime *source, uint64_t) {
                    Field &f = *field;
                    static bool entered = false;
                    if (entered) {
                        // English once the key is done.
                        if (instance.inputMethod(f.ic) != "keyboard-us" && ++waited < 50) {
                            source->setNextInterval(20000);
                            source->setOneShot();
                            return true;
                        }
                        expect("Enter selects English", instance.inputMethod(f.ic),
                               "keyboard-us");
                        // And turns Prism Type off, until a key of the
                        // other rule; that key does nothing while it is on.
                        f.reset("keyboard-us");
                        f.type("dkdl ");
                        expect("a key rule turns Prism Type off", f.text, "dkdl ");
                        f.type("A");
                        f.reset("keyboard-us");
                        f.type("dkssud ");
                        expect("another key turns it back on", f.text, "안녕 ");
                        instance.exit();
                        return true;
                    }
                    if (instance.inputMethod(f.ic) != "hangul" && ++waited < 50) {
                        source->setNextInterval(20000);
                        source->setOneShot();
                        return true;
                    }
                    expect("a rule starts a field in Korean", instance.inputMethod(f.ic),
                           "hangul");
                    f.type("dkssud ");
                    expect("typing goes on in that input method", f.text, "안녕 ");
                    // Switching by hand stays until focus comes from elsewhere.
                    instance.setCurrentInputMethod(f.ic, "keyboard-us", false);
                    f.ic->setCapabilityFlags(f.ic->capabilityFlags().unset(CapabilityFlag::Url));
                    f.ic->focusOut();
                    f.ic->focusIn();
                    expect("a field without a rule keeps the input method",
                           instance.inputMethod(f.ic), "keyboard-us");
                    // A key rule selects English (Enter closing a game's chat).
                    instance.setCurrentInputMethod(f.ic, "hangul", false);
                    f.press(Key(FcitxKey_Return));
                    entered = true;
                    waited = 0;
                    source->setNextInterval(20000);
                    source->setOneShot();
                    return true;
                });
            return;
        }
        if (korean == "automations" || korean == "busy") {
            poll = instance.eventLoop().addTimeEvent(
                CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + 20000, 0,
                [&instance, &waited, steps = korean == "busy" ? busySteps(&instance) : automationSteps(&instance), at = size_t{0},
                 acted = false](EventSourceTime *source, uint64_t) mutable {
                    if (!acted) {
                        steps[at].act();
                        acted = true;
                        waited = 0;
                    } else if (steps[at].ready() || ++waited > 250) {
                        steps[at].check();
                        acted = false;
                        if (++at == steps.size()) {
                            instance.exit();
                            return true;
                        }
                    }
                    source->setNextInterval(20000);
                    source->setOneShot();
                    return true;
                });
            return;
        }
        if (korean == "command") {
            poll = instance.eventLoop().addTimeEvent(
                CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + 50000, 0,
                [&instance, &waited](EventSourceTime *source, uint64_t) {
                    if (field->text == "a " && ++waited < 100) {
                        source->setNextInterval(50000);
                        source->setOneShot();
                        return true;
                    }
                    expect("a command's output replaces the snippet", field->text,
                           "a <x;y>");
                    instance.exit();
                    return true;
                });
            return;
        }
        if (korean == "predict") {
            // Suggestions show after the pause that follows a space.
            poll = instance.eventLoop().addTimeEvent(
                CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + 300000, 0,
                [&instance](EventSourceTime *, uint64_t) {
                    finishPredict(&instance);
                    instance.exit();
                    return true;
                });
            return;
        }
        if (korean.empty()) {
            // Sooner than the wait's timeout, so the report ended it.
            poll = instance.eventLoop().addTimeEvent(
                CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + 30000, 0,
                [&instance](EventSourceTime *, uint64_t) {
                    expect("Enter waits for the conversion", field->submitted, "가");
                    instance.exit();
                    return true;
                });
            return;
        }
        if (korean != "inline") {
            instance.exit();
            return;
        }
        // Wait for the preset's result, then apply it with Enter.
        poll = instance.eventLoop().addTimeEvent(
            CLOCK_MONOTONIC, now(CLOCK_MONOTONIC) + 100000, 0,
            [&instance, &waited](EventSourceTime *source, uint64_t) {
                auto *ic = instance.mostRecentInputContext();
                const auto aux = ic ? ic->inputPanel().auxUp().toString() : "";
                if (aux.find("working") != std::string::npos && ++waited < 100) {
                    source->setNextInterval(100000);
                    source->setOneShot();
                    return true;
                }
                static bool second = false;
                if (!second) {
                    // Older fcitx5 (5.1.7 in Ubuntu 24.04) writes the input
                    // method's name over this line for a moment after focus.
                    if (hasCustomInformation<Instance>) {
                        expect("result shows in the panel", aux, "Prism · Grammar");
                    }
                    finishInline(&instance);
                    second = true;
                    waited = 0;
                    source->setNextInterval(100000);
                    source->setOneShot();
                    return true;
                }
                static int step = 0;
                if (step == 0) {
                    expect("the result is applied when done", field->text, "I HAS A APPLE");
                    expect("and the panel closes", aux, "");
                    // A preset with {{instruction}} asks for one, typed
                    // through the input method; nothing reaches the field.
                    Field &f = *field;
                    f.reset("hangul");
                    ic->surroundingText().setText("i has a apple", 13, 13);
                    ic->updateSurroundingText();
                    f.press(Key("Control+Alt+i"));
                    expect("the preset asks for an instruction", aux_of(ic),
                           "Prism · Instruction › ");
                    expect("the field shows no preedit meanwhile",
                           ic->isPreeditEnabled() ? "shown" : "in the panel", "in the panel");
                    f.type("akwcna");
                    expect("composing shows in the panel", ic->inputPanel().preedit().toString(),
                           "춤");
                    f.type(" ");
                    expect("keys the input method leaves alone type too", aux_of(ic),
                           "Prism · Instruction › 맞춤 ");
                    instance.setCurrentInputMethod(ic, "keyboard-us", false);
                    f.type("x");
                    f.press(Key(FcitxKey_BackSpace));
                    instance.setCurrentInputMethod(ic, "hangul", false);
                    expect("nothing reaches the field", f.text, "");
                    step = 1;
                } else if (step == 1) {
                    // BackSpace waits for the input method's commits.
                    expect("BackSpace with nothing composed deletes a character", aux,
                           "Prism · Instruction › 맞춤 ");
                    expect("the panel says what the keys do", ic->inputPanel().auxDown().toString(),
                           "Enter run · Tab window · Esc cancel");
                    field->type("dkssud");
                    field->press(Key(FcitxKey_Return));
                    step = 2;
                } else if (step == 2) {
                    if (aux.find("working") != std::string::npos && ++waited < 100) {
                        source->setNextInterval(100000);
                        source->setOneShot();
                        return true;
                    }
                    expect("Enter runs the preset with the instruction", aux,
                           "Prism · Instruction");
                    expect("the field shows the preedit again",
                           ic->isPreeditEnabled() ? "shown" : "in the panel", "shown");
                    field->text.clear();
                    field->press(Key(FcitxKey_Return));
                    expect("the instruction reaches the model", field->text,
                           "I HAS A APPLE [맞춤 안녕]");
                    // ↑ brings the last instruction back; Esc drops what the
                    // input method still holds.
                    field->text.clear();
                    field->press(Key("Control+Alt+i"));
                    field->press(Key(FcitxKey_Up));
                    step = 3;
                } else if (step == 3) {
                    expect("↑ brings the last instruction back", aux,
                           "Prism · Instruction › 맞춤 안녕");
                    expect("and the panel says so", ic->inputPanel().auxDown().toString(),
                           "Enter run · ↑ earlier · Tab window · Esc cancel");
                    field->press(Key(FcitxKey_Down));
                    field->type("dk");
                    field->press(Key(FcitxKey_Escape));
                    step = 4;
                } else if (step == 4) {
                    expect("Esc cancels the instruction", aux, "");
                    expect("and what was composed stays out of the field", field->text, "");
                    expect("the field shows the preedit again after Esc",
                           ic->isPreeditEnabled() ? "shown" : "in the panel", "shown");
                    // On an empty line, an instruction alone asks for new text.
                    // Auto-conversion works in it as in a field.
                    field->reset("keyboard-us");
                    ic->surroundingText().setText("", 0, 0);
                    ic->updateSurroundingText();
                    field->press(Key("Control+Alt+i"));
                    expect("an empty line asks for an instruction too", aux_of(ic),
                           "Prism · Instruction › ");
                    field->type("apdlf hello");
                    expect("conversion works in the instruction", aux_of(ic),
                           "Prism · Instruction › 메일 hello");
                    expect("and leaves the field alone", field->text, "");
                    field->press(Key(FcitxKey_Return));
                    step = 5;
                } else if (aux.find("working") != std::string::npos && ++waited < 100) {
                    source->setNextInterval(100000);
                    source->setOneShot();
                    return true;
                } else if (step == 5) {
                    field->press(Key(FcitxKey_Return));
                    expect("its result lands at the cursor", field->text, "[메일 hello]");
                    // A preset may run a command instead of a model, and a
                    // snippet may start a preset.
                    if (const char *config = std::getenv("XDG_CONFIG_HOME")) {
                        std::ofstream(std::filesystem::path(config) / "prism-type/config.toml",
                                      std::ios::app)
                            << "[profiles.snippets]\nenabled = true\n"
                               "[profiles.snippets.commands.\"ai {instruction:text} !\"]\n"
                               "preset = \"Instruction\"\n"
                               "[profiles.snippets.commands.ping]\npreset = \"Ping\"\n"
                               "[[profiles.presets]]\nname = \"Instruction\"\n"
                               "prompt = \"Follow this instruction: {{instruction}}\"\n"
                               "output = \"replace\"\n"
                               "[[profiles.presets]]\nname = \"Upper\"\n"
                               "command = \"tr a-z A-Z\"\noutput = \"replace\"\n"
                               "[[profiles.presets]]\nname = \"Ping\"\n"
                               "command = 'printf pong > \"$XDG_RUNTIME_DIR/ping\"'\n"
                               "output = \"none\"\n";
                    }
                    field->reset("keyboard-us");
                    ic->surroundingText().setText("make me loud", 12, 12);
                    ic->updateSurroundingText();
                    field->press(Key("Control+Alt+space"));
                    field->press(Key(FcitxKey_2));
                    step = 6;
                } else if (step == 6) {
                    expect("a command preset shows its output", aux, "Prism · Upper");
                    field->text.clear();
                    field->press(Key(FcitxKey_Return));
                    expect("and applies it", field->text, "MAKE ME LOUD");
                    field->reset("keyboard-us");
                    ic->surroundingText().setText("", 0, 0);
                    ic->updateSurroundingText();
                    field->type(";ai say hi!");
                    field->press(Key(FcitxKey_Return));
                    step = 7;
                } else if (step == 7) {
                    expect("a snippet runs a preset with its instruction", aux,
                           "Prism · Instruction");
                    field->press(Key(FcitxKey_Return));
                    expect("and the snippet gives way to the result", field->text, "[say hi]");
                    field->reset("keyboard-us");
                    field->type(";ping ");
                    step = 8;
                } else {
                    expect("a preset that only runs closes the panel", aux, "");
                    std::string pong;
                    if (const char *run = std::getenv("XDG_RUNTIME_DIR")) {
                        std::ifstream(std::filesystem::path(run) / "ping") >> pong;
                    }
                    expect("after its command ran", pong, "pong");
                    instance.exit();
                    return true;
                }
                waited = 0;
                source->setNextInterval(100000);
                source->setOneShot();
                return true;
            });
    });
    instance.exec();
    std::printf("%s\n", failures ? "FAILED" : "OK");
    return failures ? 1 : 0;
}
