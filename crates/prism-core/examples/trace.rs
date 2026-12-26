//! Prints the actions a session takes for typed keys: trace LANG KEYS...
//! LANG is latin, hangul, or kana. Each argument is typed in turn; spaces
//! separate words; ⌫ is BackSpace and ⏸ a pause. English, Korean, and Japanese are all
//! enabled. `EVAL_LATIN` and `EVAL_KOREAN` pick layouts by id (`colemak`,
//! `sebeolsik-390`), `EVAL_HANGUL_BASE` the layout fcitx5-hangul reads
//! (`gallium`); keys are physical, named by the US QWERTY character,
//! and an argument starting with `@` is Hangul typed through the Korean
//! layout (`@16자` on 세벌식 types the keys for 1, 6, and 자), one starting
//! with `%` Latin text typed through the Latin layout (`%1.` on Gallium).
//! `TRACE_BEFORE` and `TRACE_AFTER` are the text around the cursor.

use prism_core::{
    ActionKind, KoreanLayout, Lang, Langs, LatinLayout, Layouts, Learned, Session, Settings,
};

fn main() {
    let mut args = std::env::args().skip(1);
    let mut lang = match args.next().as_deref() {
        Some("hangul") => Lang::Hangul,
        Some("kana") => Lang::Kana,
        _ => Lang::Latin,
    };
    let settings = Settings {
        langs: Langs::of(&Lang::ALL),
        layouts: Layouts {
            latin: std::env::var("EVAL_LATIN")
                .ok()
                .and_then(|id| latin_by_name(&id))
                .unwrap_or_default(),
            korean: std::env::var("EVAL_KOREAN")
                .ok()
                .and_then(|id| KoreanLayout::from_id(&id))
                .unwrap_or_default()
                .on(std::env::var("EVAL_HANGUL_BASE")
                    .ok()
                    .and_then(|id| latin_by_name(&id))
                    .unwrap_or_default()),
            kana: std::env::var("EVAL_KANA_BASE")
                .ok()
                .and_then(|id| latin_by_name(&id)),
        },
        // TRACE_SNIPPETS=";!" makes those characters open snippets, though
        // none has a name.
        snippets: std::env::var("TRACE_SNIPPETS")
            .unwrap_or_default()
            .chars()
            .map(|opener| (opener, Default::default()))
            .collect(),
        ..Settings::default()
    };
    let learned = Learned::default();
    let mut s = Session::new();
    for input in args {
        let input = if let Some(hangul) = input.strip_prefix('@') {
            settings.layouts.korean.decompose(hangul)
        } else if let Some(latin) = input.strip_prefix('%') {
            settings.layouts.latin.keys_for(latin)
        } else {
            input
        };
        for ch in input.chars() {
            if s.keys().is_empty() {
                let before = std::env::var("TRACE_BEFORE").unwrap_or_default();
                let after = std::env::var("TRACE_AFTER").unwrap_or_default();
                if !before.is_empty() || !after.is_empty() {
                    s.seed_context(&before, &after);
                }
            }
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

/// A Latin layout by id (`dvorak`) or by XKB name (`gallium`, `de(neo)`),
/// read from the user's maps or the system's.
fn latin_by_name(name: &str) -> Option<LatinLayout> {
    LatinLayout::from_id(name).or_else(|| {
        let config = std::env::var("XDG_CONFIG_HOME")
            .unwrap_or_else(|_| format!("{}/.config", std::env::var("HOME").unwrap_or_default()));
        let dirs = [format!("{config}/xkb"), "/usr/share/X11/xkb".into()];
        let file = |n: &str| {
            dirs.iter()
                .find_map(|d| std::fs::read_to_string(format!("{d}/symbols/{n}")).ok())
        };
        prism_core::xkb::read(name, &file).map(LatinLayout::from_table)
    })
}
