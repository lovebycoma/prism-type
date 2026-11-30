//! Adds a system font with Hangul glyphs, found through fontconfig.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

fn find_korean_font() -> Option<(PathBuf, u32)> {
    let out = Command::new("fc-match")
        .args(["-f", "%{file}\n%{index}", "sans-serif:lang=ko"])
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

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    if let Some((path, index)) = find_korean_font()
        && let Ok(bytes) = std::fs::read(&path)
    {
        let mut data = FontData::from_owned(bytes);
        data.index = index;
        fonts.font_data.insert("hangul".into(), Arc::new(data));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push("hangul".into());
        }
    }
    ctx.set_fonts(fonts);
}
