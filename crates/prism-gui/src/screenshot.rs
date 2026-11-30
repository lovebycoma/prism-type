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
        self.inner.ui(ui, frame);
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
