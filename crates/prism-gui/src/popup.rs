//! The result window the fcitx5 addon opens for a hotkey. The decision is
//! printed to stdout as JSON when the window closes.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, Key, RichText, Sense, Stroke, TextFormat, text::LayoutJob};
use prism_ai::{RunResult, TaskRequest};
use prism_config::Config;

use crate::diff::{self, Piece};
use crate::worker::Job;

pub const TASKS: [(&str, &str); 6] = [
    ("grammar", "Grammar"),
    ("fluency", "Fluency"),
    ("rewrite", "Rewrite"),
    ("translate", "Translate"),
    ("explain", "Explain"),
    ("custom", "Custom"),
];

pub const TRANSLATE_TARGETS: [(&str, &str); 6] = [
    ("auto", "Auto (Korean ↔ English)"),
    ("en", "English"),
    ("ko", "Korean"),
    ("ja", "Japanese"),
    ("zh", "Chinese"),
    ("es", "Spanish"),
];

fn shows_diff(task: &str) -> bool {
    matches!(task, "grammar" | "fluency")
}

/// Shared state for running a task and showing its result.
pub struct Runner {
    pub task: String,
    pub preset: String,
    pub target: String,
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
    pub fn new(task: &str, config: &Config) -> Self {
        let default_preset = |task: &str| match task {
            "rewrite" => config.rewrite_presets.first().map(|p| p.name.clone()),
            "custom" => config.custom_prompts.first().map(|p| p.name.clone()),
            _ => None,
        };
        Runner {
            task: task.to_string(),
            preset: default_preset(task).unwrap_or_default(),
            target: config.ai.translate_target.clone(),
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
        if self.task.is_empty() || text.trim().is_empty() {
            return;
        }
        self.source_text = text.to_string();
        self.result = None;
        self.pieces.clear();
        self.explanation = None;
        self.explanation_text.clear();
        self.error = None;
        let request = TaskRequest {
            task: self.task.clone(),
            text: text.to_string(),
            preset: (!self.preset.is_empty()).then(|| self.preset.clone()),
            target: (self.task == "translate").then(|| self.target.clone()),
            ..Default::default()
        };
        self.job = Some(Job::start(request, ctx));
    }

    pub fn explain_changes(&mut self, ctx: &egui::Context) {
        let revised = self.output();
        let request = TaskRequest {
            task: "explain".into(),
            text: revised,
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
                    if shows_diff(&self.task) {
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
                    self.explanation_text = format!("Error: {e}");
                    self.explanation = None;
                }
                None => self.explanation_text = job.streamed.clone(),
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// The text to apply: accepted diff hunks, or the edited result.
    pub fn output(&self) -> String {
        if shows_diff(&self.task) && !self.pieces.is_empty() {
            diff::result(&self.pieces)
        } else {
            self.edited.clone()
        }
    }

    pub fn has_output(&self) -> bool {
        self.result.is_some() && self.task != "explain"
    }

    /// Task picker with preset and target menus. Returns true when the user changed something.
    pub fn task_bar(&mut self, ui: &mut egui::Ui, config: &Config, numbered: bool) -> bool {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            for (i, (id, label)) in TASKS.iter().enumerate() {
                let text = if numbered {
                    format!("{label}  {}", i + 1)
                } else {
                    label.to_string()
                };
                if ui.selectable_label(self.task == *id, text).clicked() && self.task != *id {
                    *self = Runner {
                        source_text: std::mem::take(&mut self.source_text),
                        ..Runner::new(id, config)
                    };
                    changed = true;
                }
            }
        });
        let presets: Vec<String> = match self.task.as_str() {
            "rewrite" => config
                .rewrite_presets
                .iter()
                .map(|p| p.name.clone())
                .collect(),
            "custom" => config
                .custom_prompts
                .iter()
                .map(|p| p.name.clone())
                .collect(),
            _ => Vec::new(),
        };
        if !presets.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for name in presets {
                    if ui.selectable_label(self.preset == name, &name).clicked()
                        && self.preset != name
                    {
                        self.preset = name;
                        changed = true;
                    }
                }
            });
        }
        if self.task == "translate" {
            ui.horizontal_wrapped(|ui| {
                for (id, label) in TRANSLATE_TARGETS {
                    if ui.selectable_label(self.target == id, label).clicked() && self.target != id
                    {
                        self.target = id.to_string();
                        changed = true;
                    }
                }
            });
        }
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
                ui.weak("Working…");
            });
            if !job.streamed.is_empty() {
                ui.label(job.streamed.as_str());
            }
            return;
        }
        if self.result.is_none() {
            return;
        }
        if shows_diff(&self.task) {
            if diff::changes(&self.pieces) == 0 {
                ui.label(RichText::new("✓ No changes needed").strong());
                ui.label(self.source_text.as_str());
                return;
            }
            ui.weak("Click a change to accept or reject it.");
            diff_view(ui, &mut self.pieces);
        } else if self.task == "explain" {
            ui.label(self.edited.as_str());
        } else {
            ui.add(
                egui::TextEdit::multiline(&mut self.edited)
                    .desired_width(f32::INFINITY)
                    .desired_rows(4),
            );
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
                            "Click to keep the original"
                        } else {
                            "Click to accept"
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
    config: Config,
    runner: Runner,
    input: String,
    editable: bool,
    decision: Arc<Mutex<Option<String>>>,
    started: bool,
}

impl Popup {
    pub fn new(
        task: &str,
        source: &str,
        text: String,
        decision: Arc<Mutex<Option<String>>>,
    ) -> Self {
        let config = Config::load_or_default();
        let task = if task == "palette" { "" } else { task };
        Popup {
            runner: Runner::new(task, &config),
            config,
            editable: source == "none" || text.trim().is_empty(),
            input: text,
            decision,
            started: false,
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
        if !self.started && !self.editable && !self.runner.task.is_empty() {
            self.started = true;
            self.runner.start(&self.input, &ctx);
        }

        let (escape, apply_key, copy_key, explain_key, retry_key, number) = ctx.input(|i| {
            let number = (1..=TASKS.len()).find(|n| {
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
            let id = TASKS[n - 1].0;
            self.runner = Runner::new(id, &self.config);
            self.runner.start(&self.input, &ctx);
        }

        egui::Panel::top("tasks").show(ui, |ui| {
            ui.add_space(4.0);
            if self.runner.task_bar(ui, &self.config, true) {
                self.runner.start(&self.input, &ctx);
            }
            ui.add_space(2.0);
        });

        egui::Panel::bottom("actions").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let can_apply = self.runner.has_output() && !self.runner.busy();
                if ui
                    .add_enabled(can_apply, egui::Button::new("Apply  Enter"))
                    .clicked()
                    || (apply_key && can_apply)
                {
                    self.finish(&ctx, true);
                }
                let can_copy = self.runner.result.is_some();
                if ui
                    .add_enabled(can_copy, egui::Button::new("Copy"))
                    .clicked()
                    || (copy_key && can_copy)
                {
                    ctx.copy_text(self.runner.output());
                }
                if shows_diff(&self.runner.task)
                    && can_apply
                    && (ui.button("Explain changes").clicked() || explain_key)
                {
                    self.runner.explain_changes(&ctx);
                }
                if ui
                    .add_enabled(!self.runner.busy(), egui::Button::new("Retry"))
                    .clicked()
                    || retry_key
                {
                    self.runner.start(&self.input, &ctx);
                }
                if ui.button("Close").clicked() {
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
                                .hint_text("Type or paste text, then pick a task")
                                .desired_width(f32::INFINITY)
                                .desired_rows(4),
                        );
                        if ui
                            .add_enabled(!self.runner.task.is_empty(), egui::Button::new("Run"))
                            .clicked()
                        {
                            self.runner.start(&self.input, &ctx);
                        }
                        ui.separator();
                    } else if self.runner.task.is_empty() {
                        ui.weak("Pick a task above (Alt+1…6).");
                        ui.label(self.input.as_str());
                    } else {
                        egui::CollapsingHeader::new("Original")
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
