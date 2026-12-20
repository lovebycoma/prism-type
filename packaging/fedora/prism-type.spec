Name:           prism-type
Version:        0.3.10
Release:        1%{?dist}
Summary:        AI writing presets and offline English/Korean/Japanese auto-conversion for fcitx5
License:        MIT AND CC-BY-SA-4.0 AND LicenseRef-IPAdic
URL:            https://github.com/lovebycoma/prism-type
Source0:        %{name}-%{version}.tar.gz
ExclusiveArch:  x86_64 aarch64

# Cargo fetches crates during the build, so build locally (build.sh), not in mock.
BuildRequires:  cargo >= 1.88
BuildRequires:  rust >= 1.88
BuildRequires:  cmake
BuildRequires:  gcc-c++
BuildRequires:  make
BuildRequires:  fcitx5-devel >= 5.1
Requires:       fcitx5 >= 5.1
Recommends:     fontconfig
Suggests:       fcitx5-hangul
Suggests:       fcitx5-mozc
Suggests:       llama-cpp

# The addon links a Rust static library; its debug info is not split.
%global debug_package %{nil}

%description
Prism Type adds two things to fcitx5: writing presets (grammar, rewrite,
translate, and your own) that run on a local model or a cloud provider, and
offline auto-conversion of words typed in the wrong input mode between
English, Korean, and Japanese.

%prep
%autosetup

%build
make build PREFIX=%{_prefix}

%check
cargo test --release -p prism-core -p prism-config -p prism-ai

%install
make install PREFIX=%{_prefix} DESTDIR=%{buildroot}

%files
%{_bindir}/prism-type
%{_bindir}/prism-type-gui
%{_libdir}/fcitx5/libprismtype.so
%{_datadir}/fcitx5/addon/prismtype.conf
%{_datadir}/applications/prism-type.desktop
%{_datadir}/licenses/%{name}/

%changelog
* Sun Dec 20 2026 Prism Type contributors - 0.3.10-1
- Conversions no longer vanish on wlroots compositors (Sway, Hyprland
  and others) when a word typed in the wrong mode was deleted with
  BackSpace first (#3).

* Sat Dec 19 2026 Prism Type contributors - 0.3.9-1
- Keyboard layouts follow fcitx5 with no setting: every keyboard
  fcitx5-hangul offers (세벌식 두벌 배열, 옛글, Romaja, 안마태 added) and
  any XKB Latin layout, a user's own map included (Gallium, QWERTZ).
- Typos are fixed on every layout, not only QWERTY and 두벌식.

* Fri Dec 18 2026 Prism Type contributors - 0.3.8-1
- One Actions page for presets and snippets, an Instruction preset,
  presets and snippets that run commands, snippet names of more words
  with placeholders, and a local model that stays loaded between requests.
- Key rules change a field's profile at a key (vim in a terminal), unused
  learned data can be forgotten, addresses typed in Hangul mode turn into
  letters, and the switch key converts words left as typed.
- The Korean web word list and the context tables are rebuilt without the
  Leipzig corpora (CC BY-NC).

* Wed Dec 16 2026 Prism Type contributors - 0.3.7-1
- The switch key undoes a word converted mid-word until the word ends.

* Sat Dec 12 2026 Prism Type contributors - 0.3.6-1
- Packages built for each release, builds with fcitx5 5.1.7 (Ubuntu 24.04)
  and on FreeBSD and OpenBSD, and vs kept in Korean text.

* Sat Dec 12 2026 Prism Type contributors - 0.3.5-1
- Two-jamo chat typed alone stays (ㄱㄷ, ㅇㄷ야, ㅁㅊ다), jamo chat typed in
  English mode follows Korean text (release ㄱㄱ), Todo typed in Hangul
  mode, and punctuation after the switch key.

* Sat Dec 12 2026 Prism Type contributors - 0.3.4-1
- Technical terms from Stack Overflow tags, particles after unlisted
  letters (webp) and after English typed following the switch key, and
  results of CLI tools read from result tags.

* Sat Dec 12 2026 Prism Type contributors - 0.3.3-1
- Words typed inside existing text are judged by the text on both sides,
  Esc in a terminal can select English, settings pages share one order with
  a Learned data page, and the README is also in Japanese.

* Fri Dec 11 2026 Prism Type contributors - 0.3.2-1
- Typos show in the language they were meant in, the switch key pressed
  again takes an undo back, Enter during a preset applies its result when
  done, and files are saved off the key path.

* Fri Dec 11 2026 Prism Type contributors - 0.3.1-1
- Words of two languages follow the text before the cursor, a reading chosen
  with the switch key is learned, Korean web and news words join the word
  list, and English sentences keep their words.

* Fri Dec 11 2026 Prism Type contributors - 0.3.0-1
- Rules over the program and the field kind with a starting input method,
  profiles that inherit from the default one, a much larger English list,
  random text in snippets, and an option to keep the first letter after a
  manual switch
* Sat Dec 05 2026 Prism Type contributors - 0.2.3-1
- AI through local models and CLI tools only (cloud API models removed),
  English stems with acronyms before particles (GUI에는), and a working
  clipboard in the settings window
* Sat Dec 05 2026 Prism Type contributors - 0.2.2-1
- Jamo chat by word frequency instead of a list, words with digits and
  symbols judged part by part, Japanese particles after English, Japanese
  spaces and punctuation that follow the text, conversion inside sentences,
  safer multi-word fixes, faster held-word fixes, and debug log copy in
  settings
* Fri Dec 04 2026 Prism Type contributors - 0.2.1-1
- Models managed like presets (local files, CLI tools, and APIs), CLI tools
  for signed-in AI subscriptions, and acronyms that follow the paragraph
* Fri Dec 04 2026 Prism Type contributors - 0.2.0-1
- Context across English nouns and from the text before the cursor, Korean
  words with particles, hand-kept phrases, convert on pause, local models by
  GGUF link only, translation presets per language, and a cleaner settings
  window
* Fri Dec 04 2026 Prism Type contributors - 0.1.1-1
- Word suggestions, language pair switches, wordfreq word lists, and
  packages for Fedora and Debian
* Fri Dec 04 2026 Prism Type contributors - 0.1.0-1
- First package
