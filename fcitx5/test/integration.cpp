// Runs a private fcitx5 instance with the test frontend, keyboard-us,
// fcitx5-hangul, a stand-in romaji engine, and the Prism Type addon, then
// types into a simulated text field. It never talks to the user's running fcitx5.

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

#include <fcitx-utils/eventdispatcher.h>
#include <fcitx-utils/key.h>
#include <fcitx-utils/log.h>
#include <fcitx-utils/utf8.h>
#include <fcitx/addonfactory.h>
#include <fcitx/addonloader.h>
#include <fcitx/addonmanager.h>
#include <fcitx/inputmethodengine.h>
#include <fcitx/inputmethodentry.h>
#include <fcitx/event.h>
#include <fcitx/inputcontextmanager.h>
#include <fcitx/inputmethodgroup.h>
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
            {"o", "お"},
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
            const bool handled = frontend->call<ITestFrontend::sendKeyEvent>(uuid, key, false);
            frontend->call<ITestFrontend::sendKeyEvent>(uuid, key, true);
            if (!handled) {
                text += typed;
            }
        }
    }

    void press(Key key) {
        const bool handled = frontend->call<ITestFrontend::sendKeyEvent>(uuid, key, false);
        frontend->call<ITestFrontend::sendKeyEvent>(uuid, key, true);
        if (!handled && key.sym() == FcitxKey_BackSpace) {
            popChar(text);
        }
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

void run(Instance *instance, const std::string &korean) {
    auto group = instance->inputMethodManager().currentGroup();
    group.inputMethodList().clear();
    group.inputMethodList().push_back(InputMethodGroupItem("keyboard-us"));
    group.inputMethodList().push_back(InputMethodGroupItem("hangul"));
    group.setDefaultInputMethod("");
    instance->inputMethodManager().setGroup(group);

    auto *frontend = instance->addonManager().addon("testfrontend");
    FCITX_ASSERT(frontend);
    FCITX_ASSERT(instance->addonManager().addon("prismtype")) << "addon failed to load";
    auto uuid = frontend->call<ITestFrontend::createInputContext>("testapp");
    auto *ic = instance->inputContextManager().findByUUID(uuid);
    Field f{instance, frontend, uuid, ic, {}};
    ic->focusIn();

    instance->watchEvent(EventType::InputContextCommitString, EventWatcherPhase::PostInputMethod,
                         [&f](Event &e) { f.text += static_cast<CommitStringEvent &>(e).text(); })
        .release();
    instance->watchEvent(EventType::InputContextForwardKey, EventWatcherPhase::PostInputMethod,
                         [&f](Event &e) {
                             auto &fk = static_cast<ForwardKeyEvent &>(e);
                             if (!fk.isRelease() && fk.rawKey().sym() == FcitxKey_BackSpace) {
                                 popChar(f.text);
                             }
                         })
        .release();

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
    f.press(Key(FcitxKey_Hangul));
    expect("language key undoes the conversion", f.text, "rkatk ");
    expect("undo restores Latin mode", instance->inputMethod(ic), "keyboard-us");

    f.reset("keyboard-us");
    f.type("GitHubdp ");
    expect("English stem with Korean particle", f.text, "GitHub에 ");

    group.inputMethodList()[0] = InputMethodGroupItem("keyboard-us-dvorak");
    instance->inputMethodManager().setGroup(group);
    f.latin = dvorak;
    f.reset("keyboard-us-dvorak");
    f.type("dkssud ");
    expect("Dvorak: Korean typed in Latin mode", f.text, "안녕 ");
    f.reset("hangul");
    f.type("jdpps ");
    expect("Dvorak: English typed in Hangul mode", f.text, "hello ");
}

} // namespace

int main(int argc, char **argv) {
    const std::string korean = argc > 1 ? argv[1] : "";
    // Learned words from earlier runs would change the results.
    if (const char *data = std::getenv("XDG_DATA_HOME")) {
        std::filesystem::remove_all(std::filesystem::path(data) / "prism-type");
    }
    // fcitx5-hangul reads its layout from the private config dir set by the test.
    if (const char *config = std::getenv("XDG_CONFIG_HOME")) {
        const auto dir = std::filesystem::path(config) / "fcitx5/conf";
        std::filesystem::create_directories(dir);
        std::ofstream(dir / "hangul.conf")
            << "Keyboard=" << (korean == "390" ? "Sebeolsik 390" : "Dubeolsik") << "\n";
    }
    char arg0[] = "prismtype-test";
    char arg1[] = "--disable=all";
    char arg2[] = "--enable=testfrontend,keyboard,hangul,mozc,prismtype";
    char *args[] = {arg0, arg1, arg2};
    Log::setLogRule(std::getenv("PRISM_TEST_LOG") ? std::getenv("PRISM_TEST_LOG") : "default=1");
    Instance instance(3, args);
    PassThroughKeyboardFactory keyboard;
    RomajiEngineFactory romaji;
    StaticAddonRegistry registry{{"keyboard", &keyboard}, {"mozc", &romaji}};
    instance.addonManager().registerDefaultLoader(&registry);
    instance.eventDispatcher().schedule([&instance, korean]() {
        run(&instance, korean);
        instance.exit();
    });
    instance.exec();
    std::printf("%s\n", failures ? "FAILED" : "OK");
    return failures ? 1 : 0;
}
