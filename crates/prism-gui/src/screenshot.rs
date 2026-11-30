//! Development aid behind the `screenshot` feature.

use std::time::{Duration, Instant};

use eframe::egui;

pub struct Capture<A> {
    pub inner: A,
    pub path: String,
    pub started: Instant,
    pub requested: bool,
}

impl<A: eframe::App> eframe::App for Capture<A> {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // Tiling compositors pick the window size, so PRISM_GUI_SIZE=WxH
        // confines the interface instead, to check narrow layouts.
        let size = std::env::var("PRISM_GUI_SIZE").ok().and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some(egui::vec2(w.parse().ok()?, h.parse().ok()?))
        });
        match size {
            Some(size) => {
                let rect = egui::Rect::from_min_size(ui.max_rect().min, size);
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    ui.set_clip_rect(rect);
                    self.inner.ui(ui, frame)
                });
            }
            None => self.inner.ui(ui, frame),
        }
        let ctx = ui.ctx().clone();
        if !self.requested && self.started.elapsed() > Duration::from_secs(3) {
            self.requested = true;
            let path = self.path.clone();
            let closer = ctx.clone();
            ctx.request_screenshot(move |image| {
                let [w, h] = image.size;
                let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
                for p in &image.pixels {
                    out.extend_from_slice(&[p.r(), p.g(), p.b()]);
                }
                let _ = std::fs::write(&path, out);
                closer.send_viewport_cmd(egui::ViewportCommand::Close);
            });
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}
