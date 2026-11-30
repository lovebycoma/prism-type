//! Adds system fonts with Hangul and Japanese glyphs, found through fontconfig.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

fn find_font(lang: &str) -> Option<(PathBuf, u32)> {
    let out = Command::new("fc-match")
        .args([
            "-f",
            "%{file}\n%{index}",
            &format!("sans-serif:lang={lang}"),
        ])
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
    let langs = if japanese_first {
        ["ja", "ko"]
    } else {
        ["ko", "ja"]
    };
    let mut seen = Vec::new();
    for lang in langs {
        let Some(found) = find_font(lang) else {
            continue;
        };
        if seen.contains(&found) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&found.0) else {
            continue;
        };
        let mut data = FontData::from_owned(bytes);
        data.index = found.1;
        fonts.font_data.insert(lang.into(), Arc::new(data));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(family).or_default().push(lang.into());
        }
        seen.push(found);
    }
    ctx.set_fonts(fonts);
}
