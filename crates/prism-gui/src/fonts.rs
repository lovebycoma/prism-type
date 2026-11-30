//! Uses the system's fonts through fontconfig: its default sans-serif and
//! monospace faces first, then faces with Hangul and Japanese glyphs, then
//! egui's built-in fonts for symbols.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

fn find_font(pattern: &str) -> Option<(PathBuf, u32)> {
    let out = Command::new("fc-match")
        .args(["-f", "%{file}\n%{index}", pattern])
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let mut lines = text.lines();
    let path = PathBuf::from(lines.next()?);
    let index = lines
        .next()
        .and_then(|i| i.trim().parse().ok())
        .unwrap_or(0);
    path.is_file().then_some((path, index))
}

/// `japanese_first` prefers Japanese glyph shapes for shared characters.
pub fn install(ctx: &egui::Context, japanese_first: bool) {
    let mut fonts = FontDefinitions::default();
    let cjk = if japanese_first {
        ["sans-serif:lang=ja", "sans-serif:lang=ko"]
    } else {
        ["sans-serif:lang=ko", "sans-serif:lang=ja"]
    };
    let mut seen: Vec<(PathBuf, u32)> = Vec::new();
    let mut add = |fonts: &mut FontDefinitions, pattern: &str, families: &[FontFamily]| {
        let Some(found) = find_font(pattern) else {
            return;
        };
        let name = format!("{}#{}", found.0.display(), found.1);
        if !seen.contains(&found) {
            let Ok(bytes) = std::fs::read(&found.0) else {
                return;
            };
            let mut data = FontData::from_owned(bytes);
            data.index = found.1;
            fonts.font_data.insert(name.clone(), Arc::new(data));
            seen.push(found);
        }
        for family in families {
            let list = fonts.families.entry(family.clone()).or_default();
            if !list.contains(&name) {
                list.push(name.clone());
            }
        }
    };
    // System faces go in front of egui's own; CJK faces follow them.
    let builtin_sans = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let builtin_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    fonts.families.insert(FontFamily::Proportional, Vec::new());
    fonts.families.insert(FontFamily::Monospace, Vec::new());
    add(&mut fonts, "sans-serif", &[FontFamily::Proportional]);
    add(&mut fonts, "monospace", &[FontFamily::Monospace]);
    for pattern in cjk {
        add(
            &mut fonts,
            pattern,
            &[FontFamily::Proportional, FontFamily::Monospace],
        );
    }
    for (family, builtin) in [
        (FontFamily::Proportional, builtin_sans),
        (FontFamily::Monospace, builtin_mono),
    ] {
        let list = fonts.families.entry(family).or_default();
        for name in builtin {
            if !list.contains(&name) {
                list.push(name);
            }
        }
    }
    ctx.set_fonts(fonts);
}
