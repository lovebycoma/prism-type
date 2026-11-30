//! The result window the fcitx5 addon opens for a hotkey. The decision is
//! printed to stdout as JSON when the window closes.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, Key, RichText, Sense, Stroke, TextFormat, text::LayoutJob};
use prism_ai::{RunResult, TaskRequest};
use prism_config::{Output, Profile};

use crate::i18n::t;
use crate::worker::Job;
use prism_diff::{self as diff, Piece};

/// Runs a preset and shows its result. Shared by the popup and the Write tab.
pub struct Runner {
    profile: String,
    pub preset: String,
    output: Output,
    pub job: Option<Job>,
    pub result: Option<RunResult>,
    pub pieces: Vec<Piece>,
    pub edited: String,
    pub explanation: Option<Job>,
    pub explanation_text: String,
    pub error: Option<String>,
    source_text: String,
}

impl Runner {
    pub fn new(preset: &str, profile: &Profile) -> Self {
        let found = profile.preset(preset);
        Runner {
            profile: profile.name.clone(),
            preset: found.map(|p| p.name.clone()).unwrap_or_default(),
            output: found.map(|p| p.output).unwrap_or_default(),
            job: None,
            result: None,
            pieces: Vec::new(),
            edited: String::new(),
            explanation: None,
            explanation_text: String::new(),
            error: None,
            source_text: String::new(),
        }
    }

    pub fn start(&mut self, text: &str, ctx: &egui::Context) {
        if self.preset.is_empty() || text.trim().is_empty() {
            return;
        }
        self.source_text = text.to_string();
        self.result = None;
        self.pieces.clear();
        self.explanation = None;
        self.explanation_text.clear();
        self.error = None;
        let request = TaskRequest {
            profile: Some(self.profile.clone()),
            preset: self.preset.clone(),
            text: text.to_string(),
            ..Default::default()
        };
        self.job = Some(Job::start(request, ctx));
    }

    /// Shows a result that was already computed, e.g. in the input panel.
    pub fn show_result(&mut self, source: &str, text: &str) {
        self.source_text = source.to_string();
        self.error = None;
        if self.shows_diff() {
            self.pieces = diff::pieces(source, text);
        }
        self.edited = text.to_string();
        self.result = Some(RunResult {
            text: text.to_string(),
            ..Default::default()
        });
    }

    pub fn explain_changes(&mut self, ctx: &egui::Context) {
        let request = TaskRequest {
            profile: Some(self.profile.clone()),
            preset: self.preset.clone(),
            text: self.output(),
            original: Some(self.source_text.clone()),
            ..Default::default()
        };
        self.explanation_text.clear();
        self.explanation = Some(Job::start(request, ctx));
    }

    pub fn poll(&mut self) {
        if let Some(job) = &mut self.job {
            match job.poll() {
                Some(Ok(result)) => {
                    if self.shows_diff() {
                        self.pieces = diff::pieces(&self.source_text, &result.text);
                    }
                    self.edited = result.text.clone();
                    self.result = Some(result);
                    self.job = None;
                }
                Some(Err(e)) => {
                    self.error = Some(e);
                    self.job = None;
                }
                None => {}
            }
        }
        if let Some(job) = &mut self.explanation {
            match job.poll() {
                Some(Ok(r)) => {
                    self.explanation_text = r.text;
                    self.explanation = None;
                }
                Some(Err(e)) => {
                    self.explanation_text = format!("{}: {e}", t("Error"));
                    self.explanation = None;
                }
                None => self.explanation_text = job.streamed.clone(),
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn shows_diff(&self) -> bool {
        self.output == Output::Diff
    }

    /// The text to apply: accepted diff hunks, or the edited result.
    pub fn output(&self) -> String {
        if self.shows_diff() && !self.pieces.is_empty() {
            diff::result(&self.pieces)
        } else {
            self.edited.clone()
        }
    }

    /// True when there is a result that can replace the text.
    pub fn has_output(&self) -> bool {
        self.result.is_some() && self.output != Output::Answer
    }

    /// Preset picker. Returns true when the user picked another preset.
    pub fn preset_bar(&mut self, ui: &mut egui::Ui, profile: &Profile, numbered: bool) -> bool {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            for (i, p) in profile.presets.iter().enumerate() {
                let label = if numbered && i < 9 {
                    format!("{}  {}", p.name, i + 1)
                } else {
                    p.name.clone()
                };
                let mut button = ui.selectable_label(self.preset == p.name, label);
                if !p.hotkey.is_empty() {
                    button = button.on_hover_text(&p.hotkey);
                }
                if button.clicked() && self.preset != p.name {
                    *self = Runner {
                        source_text: std::mem::take(&mut self.source_text),
                        ..Runner::new(&p.name, profile)
                    };
                    changed = true;
                }
            }
        });
        changed
    }

    /// The streamed or final result. Diff hunks toggle on click.
    pub fn result_view(&mut self, ui: &mut egui::Ui) {
        if let Some(e) = &self.error {
            ui.colored_label(Color32::from_rgb(0xd0, 0x40, 0x40), format!("⚠ {e}"));
            return;
        }
        if let Some(job) = &self.job {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.weak(t("Working…"));
            });
            if !job.streamed.is_empty() {
                ui.label(job.streamed.as_str());
            }
            return;
        }
        if self.result.is_none() {
            return;
        }
        match self.output {
            Output::Diff if diff::changes(&self.pieces) == 0 => {
                ui.label(RichText::new(t("✓ No changes needed")).strong());
                ui.label(self.source_text.as_str());
                return;
            }
            Output::Diff => {
                ui.weak(t("Click a change to accept or reject it."));
                diff_view(ui, &mut self.pieces);
            }
            Output::Answer => {
                ui.label(self.edited.as_str());
            }
            Output::Replace => {
                ui.add(
                    egui::TextEdit::multiline(&mut self.edited)
                        .desired_width(f32::INFINITY)
                        .desired_rows(4),
                );
            }
        }
        if self.explanation.is_some() || !self.explanation_text.is_empty() {
            ui.separator();
            if self.explanation.is_some() && self.explanation_text.is_empty() {
                ui.spinner();
            }
            ui.label(self.explanation_text.as_str());
        }
    }

    pub fn status(&self) -> String {
        match &self.result {
            Some(r) => format!(
                "{} · {} · {:.1}s",
                r.provider,
                r.model,
                r.elapsed_ms as f32 / 1000.0
            ),
            None => String::new(),
        }
    }
}

fn diff_view(ui: &mut egui::Ui, pieces: &mut [Piece]) {
    let body = ui.style().text_styles[&egui::TextStyle::Body].clone();
    let text_color = ui.visuals().text_color();
    let removed = Color32::from_rgb(0xd0, 0x45, 0x45);
    let added = Color32::from_rgb(0x2e, 0x9e, 0x5b);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for piece in pieces.iter_mut() {
            match piece {
                Piece::Same(text) => {
                    for (i, line) in text.split('\n').enumerate() {
                        if i > 0 {
                            ui.end_row();
                        }
                        for word in line.split_inclusive(' ') {
                            ui.label(word);
                        }
                    }
                }
                Piece::Change { old, new, accepted } => {
                    let mut job = LayoutJob::default();
                    let strike = |c: Color32| TextFormat {
                        font_id: body.clone(),
                        color: c,
                        strikethrough: Stroke::new(1.0, c),
                        ..Default::default()
                    };
                    let plain = |c: Color32| TextFormat {
                        font_id: body.clone(),
                        color: c,
                        background: c.gamma_multiply(0.15),
                        ..Default::default()
                    };
                    if *accepted {
                        if !old.is_empty() {
                            job.append(old, 0.0, strike(removed));
                        }
                        job.append(new, if old.is_empty() { 0.0 } else { 3.0 }, plain(added));
                    } else {
                        job.append(old, 0.0, plain(text_color));
                        if !new.is_empty() {
                            job.append(new, 0.0, strike(text_color.gamma_multiply(0.4)));
                        }
                    }
                    let response = ui
                        .add(egui::Label::new(job).sense(Sense::click()))
                        .on_hover_text(if *accepted {
                            t("Click to keep the original")
                        } else {
                            t("Click to accept")
                        });
                    if response.clicked() {
                        *accepted = !*accepted;
                    }
                }
            }
        }
    });
}

pub struct Popup {
    profile: Profile,
    runner: Runner,
    input: String,
    editable: bool,
    decision: Arc<Mutex<Option<String>>>,
    started: bool,
}

impl Popup {
    pub fn new(
        profile: Profile,
        preset: &str,
        source: &str,
        text: String,
        result: Option<String>,
        decision: Arc<Mutex<Option<String>>>,
    ) -> Self {
        let mut runner = Runner::new(preset, &profile);
        let started = match &result {
            Some(r) => {
                runner.show_result(&text, r);
                true
            }
            None => false,
        };
        Popup {
            runner,
            profile,
            editable: source == "none" || text.trim().is_empty(),
            input: text,
            decision,
            started,
        }
    }

    fn finish(&mut self, ctx: &egui::Context, apply: bool) {
        let json = if apply {
            serde_json::json!({ "action": "apply", "text": self.runner.output() })
        } else {
            serde_json::json!({ "action": "cancel" })
        };
        *self.decision.lock().unwrap() = Some(json.to_string());
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

impl eframe::App for Popup {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.runner.poll();
        if !self.started && !self.editable && !self.runner.preset.is_empty() {
            self.started = true;
            self.runner.start(&self.input, &ctx);
        }

        let presets = self.profile.presets.len().min(9);
        let (escape, apply_key, copy_key, explain_key, retry_key, number) = ctx.input(|i| {
            let number = (1..=presets).find(|n| {
                let key = Key::from_name(&n.to_string()).unwrap_or(Key::Num1);
                i.modifiers.alt && i.key_pressed(key)
            });
            (
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::Enter) && (i.modifiers.ctrl || !ctx.egui_wants_keyboard_input()),
                i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(Key::C),
                i.modifiers.ctrl && i.key_pressed(Key::E),
                i.modifiers.ctrl && i.key_pressed(Key::R),
                number,
            )
        });
        if escape {
            self.finish(&ctx, false);
        }
        if let Some(n) = number {
            let name = self.profile.presets[n - 1].name.clone();
            self.runner = Runner::new(&name, &self.profile);
            self.runner.start(&self.input, &ctx);
        }

        egui::Panel::top("presets").show(ui, |ui| {
            ui.add_space(4.0);
            if self.runner.preset_bar(ui, &self.profile, true) {
                self.runner.start(&self.input, &ctx);
            }
            ui.add_space(2.0);
        });

        egui::Panel::bottom("actions").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let can_apply = self.runner.has_output() && !self.runner.busy();
                if ui
                    .add_enabled(
                        can_apply,
                        egui::Button::new(format!("{}  Enter", t("Apply"))),
                    )
                    .clicked()
                    || (apply_key && can_apply)
                {
                    self.finish(&ctx, true);
                }
                let can_copy = self.runner.result.is_some();
                if ui
                    .add_enabled(can_copy, egui::Button::new(t("Copy")))
                    .clicked()
                    || (copy_key && can_copy)
                {
                    ctx.copy_text(self.runner.output());
                }
                if self.runner.shows_diff()
                    && can_apply
                    && (ui.button(t("Explain changes")).clicked() || explain_key)
                {
                    self.runner.explain_changes(&ctx);
                }
                if ui
                    .add_enabled(!self.runner.busy(), egui::Button::new(t("Retry")))
                    .clicked()
                    || retry_key
                {
                    self.runner.start(&self.input, &ctx);
                }
                if ui.button(t("Close")).clicked() {
                    self.finish(&ctx, false);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(self.runner.status());
                });
            });
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if self.editable {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.input)
                                .hint_text(t("Type or paste text, then pick a preset"))
                                .desired_width(f32::INFINITY)
                                .desired_rows(4),
                        );
                        if ui
                            .add_enabled(
                                !self.runner.preset.is_empty(),
                                egui::Button::new(t("Run")),
                            )
                            .clicked()
                        {
                            self.runner.start(&self.input, &ctx);
                        }
                        ui.separator();
                    } else if self.runner.preset.is_empty() {
                        ui.weak(t("Pick a preset above (Alt+1…9)."));
                        ui.label(self.input.as_str());
                    } else {
                        egui::CollapsingHeader::new(t("Original"))
                            .default_open(false)
                            .show(ui, |ui| {
                                ui.label(self.input.as_str());
                            });
                    }
                    self.runner.result_view(ui);
                });
        });
    }
}
