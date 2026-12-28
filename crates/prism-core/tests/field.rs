//! Types into a model of a text field with its input method, and checks at
//! every action that the text to delete is the text before the cursor. The
//! eval counts what comes out; this finds an action that is wrong about the
//! screen, which deletes text it should not.
//!
//! In what is typed, `⇄` is the switch key, `⌫` BackSpace, `⏸` a pause.

use prism_core::{
    Action, ActionKind, KoreanLayout, Lang, Langs, LatinLayout, Layouts, Learned, Session,
    Settings, Snippets, romaji,
};

struct Field {
    settings: Settings,
    learned: Learned,
    session: Session,
    lang: Lang,
    /// Committed text; what the engine composes is in its preedit.
    text: String,
    composing: String,
    /// Space turned the romaji engine's preedit into kanji.
    converted: bool,
    /// Text after the cursor.
    after: String,
    wrong: Vec<String>,
}

impl Field {
    fn new(settings: &Settings, lang: Lang, before: &str) -> Field {
        Field {
            settings: settings.clone(),
            learned: Learned::default(),
            session: Session::new(),
            lang,
            text: before.to_string(),
            composing: String::new(),
            converted: false,
            after: String::new(),
            wrong: Vec::new(),
        }
    }

    /// What the engine has committed of its keys, and its preedit.
    fn composed(&self) -> (String, String) {
        let layouts = &self.settings.layouts;
        match self.lang {
            Lang::Latin => (String::new(), String::new()),
            Lang::Hangul => {
                let c = layouts.korean.compose(&self.composing);
                let mut done: Vec<char> = c.text.chars().collect();
                let preedit = done.split_off(done.len() - c.pending);
                (done.into_iter().collect(), preedit.into_iter().collect())
            }
            Lang::Kana => {
                let r = romaji::reading(&layouts.romaji(&self.composing));
                (String::new(), r.kana + &r.pending)
            }
        }
    }

    fn preedit(&self) -> String {
        self.composed().1
    }

    fn shown(&self) -> String {
        format!("{}{}", self.text, self.preedit())
    }

    fn commit(&mut self, text: &str) {
        self.text.push_str(text);
        if self.lang == Lang::Hangul {
            self.session.committed(text);
        }
    }

    fn flush(&mut self) {
        let preedit = self.preedit();
        self.composing.clear();
        self.converted = false;
        if !preedit.is_empty() {
            self.commit(&preedit);
        }
    }

    /// A key that reaches the engine.
    fn engine(&mut self, key: char) {
        let layouts = self.settings.layouts;
        let output = layouts.latin.output(key);
        if self.lang == Lang::Kana && !self.composing.is_empty() {
            if key == ' ' && !self.converted {
                self.converted = true;
                return;
            }
            if self.converted {
                self.flush();
            }
        }
        let composes = match self.lang {
            Lang::Latin => false,
            Lang::Hangul => layouts.korean.is_jamo_key(key),
            Lang::Kana => output.is_ascii_alphabetic() || key == '-',
        };
        if composes {
            let before = self.composed().0;
            self.composing.push(key);
            let after = self.composed().0;
            if let Some(new) = after.strip_prefix(&before).filter(|new| !new.is_empty()) {
                self.commit(new);
            }
            return;
        }
        self.flush();
        self.text.push(match self.lang {
            _ if key == ' ' => ' ',
            Lang::Hangul => layouts.korean.symbol(key),
            _ => output,
        });
    }

    /// Applies an action as the addon does. False when it was refused.
    fn apply(&mut self, action: &Action, why: char) -> bool {
        let shown = self.shown();
        let preedit = self.preedit();
        if self.lang == Lang::Kana && !preedit.is_empty() {
            let layouts = &self.settings.layouts;
            self.text += &self.session.preedit_before_word(&preedit, layouts);
        }
        self.composing.clear();
        self.converted = false;
        let delete = action.delete.unwrap_or(self.session.on_screen());
        let kept = self.text.chars().count().saturating_sub(delete);
        let gone: String = self.text.chars().skip(kept).collect();
        if gone != action.expect {
            self.wrong.push(format!(
                "{why:?} on {shown:?} deletes {gone:?} for {:?}, then types {:?}{:?}",
                action.expect, action.prefix, action.text
            ));
            if action.strict {
                self.session.reset();
                return false;
            }
        }
        self.text = self.text.chars().take(kept).collect();
        self.text += &action.prefix;
        self.lang = action.lang;
        self.session.applied();
        match action.kind {
            ActionKind::None => {}
            ActionKind::Commit => self.text += &action.text,
            ActionKind::Replay => {
                for c in action.text.chars() {
                    // Kana replays hold typed characters.
                    let latin = self.settings.layouts.latin;
                    let key = (self.lang == Lang::Kana)
                        .then(|| latin.physical(c))
                        .flatten();
                    self.engine(key.unwrap_or(c));
                }
            }
        }
        if let Some(count) = action.on_screen_after {
            self.session.set_on_screen(count);
        }
        true
    }

    fn backspace(&mut self) {
        let preedit = self.preedit();
        let layouts = self.settings.layouts;
        self.session
            .backspace(self.lang, preedit.is_empty(), &layouts);
        if preedit.is_empty() {
            self.composing.clear();
            self.text.pop();
        } else if self.lang == Lang::Hangul {
            // The engine takes one jamo back.
            self.composing = layouts.korean.decompose(&preedit);
            self.composing.pop();
        } else {
            let count = preedit.chars().count();
            while self.preedit().chars().count() >= count {
                self.composing.pop();
            }
        }
    }

    fn event(&mut self, event: char) {
        match event {
            '⌫' => self.backspace(),
            '⏸' => {
                let action = self.session.pause(self.lang, &self.settings, &self.learned);
                if let Some(action) = action {
                    self.apply(&action, event);
                }
            }
            '⇄' => match self.session.undo(&self.settings) {
                Some(action) => {
                    self.apply(&action, event);
                }
                None => {
                    self.flush();
                    self.lang = match self.lang {
                        Lang::Latin => Lang::Hangul,
                        _ => Lang::Latin,
                    };
                    self.session.mode_switched(true);
                }
            },
            key => {
                if self.session.keys().is_empty() {
                    let composing = self.lang == Lang::Hangul && !self.preedit().is_empty();
                    self.session.goes_on(composing);
                    self.session.seed_context(&self.text, &self.after);
                }
                let action = self
                    .session
                    .key(key, self.lang, &self.settings, &self.learned);
                let applied = action.kind != ActionKind::None && self.apply(&action, key);
                if !applied || action.pass_key {
                    self.engine(key);
                }
            }
        }
    }

    fn type_all(&mut self, keys: &str) {
        for event in keys.chars() {
            self.event(event);
        }
    }
}

fn settings(latin: LatinLayout, korean: KoreanLayout, opener: Option<char>) -> Settings {
    let mut settings = Settings {
        langs: Langs::of(&Lang::ALL),
        layouts: Layouts {
            latin,
            korean,
            ..Layouts::default()
        },
        ..Settings::default()
    };
    if let Some(opener) = opener {
        let mut snippets = Snippets::default();
        snippets.text.insert("sig".into(), "SIGNATURE".into());
        settings.snippets.insert(opener, snippets);
    }
    settings
}

/// Checks (mode, text before, keys, text after).
fn check(settings: &Settings, cases: &[(Lang, &str, &str, &str)]) {
    for (lang, before, keys, want) in cases {
        let mut field = Field::new(settings, *lang, before);
        field.type_all(keys);
        assert_eq!(field.shown(), *want, "{keys:?} in {lang:?}");
        assert_eq!(field.wrong, Vec::<String>::new(), "{keys:?} in {lang:?}");
    }
}

#[test]
fn what_was_typed_right_stays() {
    use Lang::{Hangul, Latin};
    let plain = settings(LatinLayout::Qwerty, KoreanLayout::Dubeolsik, None);
    check(
        &plain,
        &[
            // The rest of a token after the switch key.
            (Latin, "", "S26U⇄fmf ", "S26U를 "),
            (Latin, "", "e-mail⇄fmf ", "e-mail를 "),
            (Latin, "", "3D⇄fh ", "3D로 "),
            // A digit after a mark that leads the token.
            (Hangul, "", "$5k ", "$5k "),
            (Hangul, "", "~5kg ", "~5kg "),
            (Hangul, "", "'90s ", "'90s "),
            (Hangul, "", "(2x ", "(2x "),
            // A digit or BackSpace between a word left as typed and the next.
            (Hangul, "", "x 3fmf ", "ㅌ 3를 "),
            (Hangul, "앞.", "z ⌫sms ", "앞.ㅋ는 "),
            // Digits are no letters of the word undone.
            (Hangul, "", "python3 ⇄", "python3 "),
            (Hangul, "", "e-mail ", "e-mail "),
            // The first word after the switch key, a number before it or not.
            (Hangul, "", "한글 ⇄4th ", "한글 4th "),
            (Latin, "", "so 3x-y dkssud ", "so 3x-y 안녕 "),
        ],
    );
}

#[test]
fn held_words_come_back_whole() {
    use Lang::Latin;
    let plain = settings(LatinLayout::Qwerty, KoreanLayout::Dubeolsik, None);
    check(
        &plain,
        &[
            (Latin, "the end. ", "go fmf⇄", "the end. go fmf"),
            (Latin, "the end. ", "rm tkf⇄", "the end. rm tkf"),
            (Latin, "", "dw akrPC ", "ㅇㅈ 막PC "),
            // A word before the token whose own word was held at its comma.
            (Latin, "", "dla dla, ", "임 임, "),
            (Latin, "", "arigatou ⇄", "arigatou "),
        ],
    );
}

#[test]
fn an_opener_leaves_the_text_around_it() {
    use Lang::Latin;
    let semicolon = settings(LatinLayout::Qwerty, KoreanLayout::Dubeolsik, Some(';'));
    check(
        &semicolon,
        &[
            (Latin, "", ";sig ", "SIGNATURE "),
            (Latin, "", "rm ;dork ", "rm ;애가 "),
            (Latin, "hello wor", ";⌫sig ", "hello worsig "),
        ],
    );
    let mark = settings(LatinLayout::Qwerty, KoreanLayout::Dubeolsik, Some('!'));
    check(&mark, &[(Latin, "", "so! sig ", "so! sig ")]);
    let first = Settings {
        first_word_only: true,
        ..semicolon
    };
    check(
        &first,
        &[(Latin, "", "the cat ;sig ", "the cat SIGNATURE ")],
    );
}

/// xorshift: the same text every run.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

const ENGLISH: &str = "the so of to go is do in for eh rm sk dh sns cmd github gitlab docker \
    main merge file test build readme fcitx5 mp3 CLI API PC KTX K T SK e-mail x dw and it he me \
    kitchen linux node webp Todo use I a sig due arigatou kara no sekai moshi nihon";
const KOREAN: &str = "안녕 안녕하세요 그 애가 두 이 가 에 에서 를 을 는 이렇게 눈 사진을 겨울 스팟 \
    팝 방 내 새 폰 도 로 마리 ㅋㅋ ㄱㄱ ㅇㅈ ㅌ ㄴㄴ 회의 끝나고 말고 층에 해 층 봐 했다 미리 용 임";

/// Words of both languages with marks, digits, pauses, BackSpace, and the
/// switch key anywhere, typed into the field.
fn random_keys(random: &mut Random, layouts: &Layouts) -> String {
    let english: Vec<&str> = ENGLISH.split_whitespace().collect();
    let korean: Vec<&str> = KOREAN.split_whitespace().collect();
    let marks: Vec<char> = ".,;-/'$&".chars().collect();
    let mut keys = String::new();
    for _ in 0..1 + random.below(6) {
        if random.below(6) == 0 {
            keys.push(random.pick(&marks));
        }
        if random.below(8) == 0 {
            keys.push(char::from(b'0' + random.below(10) as u8));
        }
        let word = if random.below(2) == 0 {
            layouts.latin.keys_for(random.pick(&english))
        } else {
            layouts.korean.decompose(random.pick(&korean))
        };
        for key in word.chars() {
            keys.push(key);
            if random.below(12) == 0 {
                keys.push(random.pick(&['⇄', '⌫', '⏸']));
            }
        }
        if random.below(5) == 0 {
            keys.push(random.pick(&marks));
        }
        if random.below(8) != 0 {
            keys.push(' ');
        }
    }
    keys
}

/// The keys with every one taken out that the mistake doesn't need.
fn shortest(settings: &Settings, lang: Lang, keys: &str) -> (String, String) {
    let wrong = |keys: &[char]| {
        let mut field = Field::new(settings, lang, "");
        keys.iter().for_each(|&key| field.event(key));
        field.wrong.into_iter().next()
    };
    let mut keys: Vec<char> = keys.chars().collect();
    let mut i = 0;
    while i < keys.len() {
        let key = keys.remove(i);
        if wrong(&keys).is_some() {
            i = 0;
        } else {
            keys.insert(i, key);
            i += 1;
        }
    }
    let why = wrong(&keys).unwrap_or_default();
    (keys.into_iter().collect(), why)
}

/// `FIELD_RUNS` and `FIELD_SEED` look further than every test run does.
#[test]
fn deletes_only_what_it_means_to() {
    let number = |name: &str, default| {
        std::env::var(name)
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(default)
    };
    let (runs, seed) = (number("FIELD_RUNS", 400), number("FIELD_SEED", 1));
    std::thread::scope(|s| {
        for (latin, korean) in [
            (LatinLayout::Qwerty, KoreanLayout::Dubeolsik),
            (LatinLayout::Qwerty, KoreanLayout::Sebeolsik390),
            (LatinLayout::Qwerty, KoreanLayout::SebeolsikFinal),
            (LatinLayout::Colemak, KoreanLayout::Dubeolsik),
        ] {
            s.spawn(move || {
                let settings = settings(latin, korean, Some(';'));
                let mut random = Random(seed * 0x9E37_79B9 + 1);
                for _ in 0..runs {
                    let lang = random.pick(&[Lang::Latin, Lang::Hangul]);
                    let keys = random_keys(&mut random, &settings.layouts);
                    let mut field = Field::new(&settings, lang, "");
                    field.type_all(&keys);
                    if !field.wrong.is_empty() {
                        let (keys, why) = shortest(&settings, lang, &keys);
                        panic!("{latin:?} {korean:?}: {keys:?} in {lang:?}: {why}");
                    }
                }
            });
        }
    });
}
