//! Prints the actions a session takes for typed keys: trace LANG KEYS...
//! LANG is latin or hangul. Each argument is typed in turn; spaces separate words.

use prism_core::{ActionKind, Lang, Learned, Session, Settings};

fn main() {
    let mut args = std::env::args().skip(1);
    let mut lang = match args.next().as_deref() {
        Some("hangul") => Lang::Hangul,
        _ => Lang::Latin,
    };
    let settings = Settings::default();
    let learned = Learned::default();
    let mut s = Session::new();
    for input in args {
        for ch in input.chars() {
            let a = s.key(ch, lang, &settings, &learned);
            if a.kind != ActionKind::None {
                println!(
                    "{ch:?}: {:?} {:?} -> {:?} delete={:?}",
                    a.kind, a.text, a.lang, a.delete
                );
                lang = a.lang;
                s.applied();
            }
        }
    }
}
