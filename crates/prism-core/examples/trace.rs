//! Prints the actions a session takes for typed keys: trace LANG KEYS...
//! LANG is latin, hangul, or kana. Each argument is typed in turn; spaces
//! separate words; ⌫ is BackSpace and ⏸ a pause. English, Korean, and Japanese are all
//! enabled.

use prism_core::{ActionKind, Lang, Langs, Learned, Session, Settings};

fn main() {
    let mut args = std::env::args().skip(1);
    let mut lang = match args.next().as_deref() {
        Some("hangul") => Lang::Hangul,
        Some("kana") => Lang::Kana,
        _ => Lang::Latin,
    };
    let settings = Settings {
        langs: Langs::of(&Lang::ALL),
        ..Settings::default()
    };
    let learned = Learned::default();
    let mut s = Session::new();
    for input in args {
        for ch in input.chars() {
            if ch == '⏸' {
                if let Some(a) = s.pause(lang, &settings, &learned) {
                    println!(
                        "pause: {:?} {:?} -> {:?} delete={:?}",
                        a.kind, a.text, a.lang, a.delete
                    );
                    lang = a.lang;
                    s.applied();
                }
                continue;
            }
            if ch == '⌫' {
                s.backspace(lang, true, &settings.layouts);
                continue;
            }
            let a = s.key(ch, lang, &settings, &learned);
            if std::env::var_os("TRACE_STATE").is_some() {
                eprintln!("  {ch:?} keys={:?} [{}]", s.keys(), s.debug_state());
            }
            if a.kind != ActionKind::None {
                println!(
                    "{ch:?}: {:?} {}{:?} -> {:?} delete={:?}",
                    a.kind,
                    if a.prefix.is_empty() {
                        String::new()
                    } else {
                        format!("{:?} + ", a.prefix)
                    },
                    a.text,
                    a.lang,
                    a.delete
                );
                lang = a.lang;
                s.applied();
            }
        }
    }
}
