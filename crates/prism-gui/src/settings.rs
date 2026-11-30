//! The main window: a floating editor plus every setting, on a few tabs.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText};
use prism_ai::{catalog, download};
use prism_config::{Config, PROVIDERS, Preset, TASKS, paths};
use prism_core::{Detector, KoreanLayout, Lang, LatinLayout, Layouts, Learned, lexicon::Lexicon};

use crate::popup::Runner;

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Write,
    Conversion,
    Ai,
    Prompts,
    Shortcuts,
    About,
}

type ModelList = Result<Vec<String>, String>;

#[derive(Default)]
struct Download {
    done: u64,
    total: u64,
    error: Option<String>,
    finished: bool,
}

pub struct Settings {
    tab: Tab,
    config: Config,
    saved: Config,
    status: String,
    learned: Learned,
    // Write tab
    text: String,
    runner: Runner,
    // Conversion tab
    disabled_apps: String,
    never_convert: String,
    try_keys: String,
    new_snippet: (String, String),
    // AI tab
    extra_json: Vec<(String, String)>,
    downloads: Vec<(String, Arc<Mutex<Download>>)>,
    fetched_models: Arc<Mutex<Vec<(String, ModelList)>>>,
    dictionary: String,
    purge_confirm: bool,
}

fn lines(list: &[String]) -> String {
    list.join("\n")
}

fn parse_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

impl Settings {
    pub fn new() -> Self {
        let (config, status) = match Config::load() {
            Ok(c) => (c, String::new()),
            Err(e) => (
                Config::default(),
                format!("Config error, showing defaults: {e}"),
            ),
        };
        let learned =
            Learned::parse(&std::fs::read_to_string(paths::learned_file()).unwrap_or_default());
        let extra_json = ["openai", "anthropic", "mistral", "gemini"]
            .iter()
            .map(|p| {
                let extra = &config
                    .providers
                    .cloud(p)
                    .map(|c| c.extra.clone())
                    .unwrap_or_default();
                let text = if extra.is_empty() {
                    String::new()
                } else {
                    serde_json::to_string(extra).unwrap_or_default()
                };
                (p.to_string(), text)
            })
            .collect();
        Settings {
            tab: Tab::Write,
            disabled_apps: lines(&config.conversion.disabled_apps),
            never_convert: lines(&config.conversion.never_convert),
            dictionary: lines(&config.ai.dictionary),
            runner: Runner::new("grammar", &config),
            saved: config.clone(),
            config,
            status,
            learned,
            text: String::new(),
            try_keys: String::new(),
            new_snippet: Default::default(),
            extra_json,
            downloads: Vec::new(),
            fetched_models: Default::default(),
            purge_confirm: false,
        }
    }

    fn sync_text_fields(&mut self) -> Result<(), String> {
        self.config.conversion.disabled_apps = parse_lines(&self.disabled_apps);
        self.config.conversion.never_convert = parse_lines(&self.never_convert);
        self.config.ai.dictionary = parse_lines(&self.dictionary);
        for (provider, text) in &self.extra_json {
            let extra = if text.trim().is_empty() {
                Default::default()
            } else {
                serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(text)
                    .map_err(|e| format!("{provider} extra JSON: {e}"))?
            };
            if let Some(c) = self.config.providers.cloud_mut(provider) {
                c.extra = extra;
            }
        }
        Ok(())
    }

    fn save(&mut self) {
        match self.sync_text_fields().and_then(|_| self.config.save()) {
            Ok(()) => {
                self.saved = self.config.clone();
                self.status = format!("Saved to {}", paths::config_file().display());
            }
            Err(e) => self.status = format!("Not saved: {e}"),
        }
    }

    fn save_learned(&mut self) {
        let _ = prism_config::write_private(
            &paths::learned_file(),
            self.learned.serialize().as_bytes(),
        );
    }

    fn write_tab(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.runner.task_bar(ui, &self.config, false) && !self.text.trim().is_empty() {
            self.runner.start(&self.text, &ctx);
        }
        ui.add(
            egui::TextEdit::multiline(&mut self.text)
                .hint_text("Write or paste text here")
                .desired_width(f32::INFINITY)
                .desired_rows(8),
        );
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.runner.busy(), egui::Button::new("Run  Ctrl+Enter"))
                .clicked()
                || ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Enter))
            {
                self.runner.start(&self.text, &ctx);
            }
            if ui
                .add_enabled(self.runner.has_output(), egui::Button::new("Use result"))
                .clicked()
            {
                self.text = self.runner.output();
                self.runner.result = None;
            }
            if ui
                .add_enabled(
                    self.runner.result.is_some(),
                    egui::Button::new("Copy result"),
                )
                .clicked()
            {
                ctx.copy_text(self.runner.output());
            }
            if self.runner.has_output()
                && matches!(self.runner.task.as_str(), "grammar" | "fluency")
                && ui.button("Explain changes").clicked()
            {
                self.runner.explain_changes(&ctx);
            }
            ui.weak(self.runner.status());
        });
        ui.separator();
        self.runner.result_view(ui);
    }

    fn conversion_tab(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.config.conversion;
        ui.checkbox(
            &mut c.enabled,
            "Convert Korean/English typed in the wrong mode",
        );
        ui.checkbox(&mut c.midword, "Convert while typing, before the word ends");
        ui.add_enabled(
            c.midword,
            egui::Slider::new(&mut c.midword_min_keys, 2..=6)
                .text("keys before converting mid-word"),
        );
        ui.checkbox(&mut c.convert_on_enter, "Convert when pressing Enter");
        ui.checkbox(&mut c.protect_code, "Leave code alone (build.sh, v2, URLs)");
        ui.checkbox(
            &mut c.undo_with_language_key,
            "Undo a conversion with the 한/영 key right after it",
        );
        ui.add(
            egui::Slider::new(&mut c.learn_after_reverts, 1..=10)
                .text("undos before a word is never converted"),
        );

        ui.add_space(8.0);
        egui::Grid::new("layouts").num_columns(2).show(ui, |ui| {
            ui.label("English layout");
            layout_combo(
                ui,
                "latin",
                &mut c.latin_layout,
                LatinLayout::ALL.iter().map(|l| (l.id(), l.label())),
            );
            ui.end_row();
            ui.label("Korean layout");
            layout_combo(
                ui,
                "korean",
                &mut c.korean_layout,
                KoreanLayout::ALL.iter().map(|l| (l.id(), l.label())),
            );
            ui.end_row();
        });

        ui.add_space(8.0);
        ui.label("Try it: type keys as if in English mode");
        ui.text_edit_singleline(&mut self.try_keys);
        if !self.try_keys.is_empty() {
            let layouts = self
                .config
                .core_settings(Layouts {
                    latin: LatinLayout::Qwerty,
                    korean: prism_config::fcitx_hangul_layout(),
                })
                .layouts;
            let detector = Detector::new(Lexicon::global(), layouts);
            let out: Vec<String> = self
                .try_keys
                .split_whitespace()
                .map(|w| {
                    let keys = layouts.latin.keys_for(w);
                    detector
                        .judge_word(&keys, Lang::Latin)
                        .map(|j| j.text)
                        .unwrap_or_else(|| w.to_string())
                })
                .collect();
            ui.label(RichText::new(out.join(" ")).strong());
        }

        ui.add_space(8.0);
        ui.columns(2, |cols| {
            cols[0].label("Disabled in these programs (one per line)");
            cols[0].add(egui::TextEdit::multiline(&mut self.disabled_apps).desired_rows(4));
            cols[1].label("Never convert these words (one per line)");
            cols[1].add(egui::TextEdit::multiline(&mut self.never_convert).desired_rows(4));
        });

        ui.add_space(8.0);
        egui::CollapsingHeader::new(format!("Learned words ({})", self.learned.iter().count()))
            .show(ui, |ui| {
                ui.weak("Words you undid often enough are no longer converted.");
                let mut remove = None;
                let mut words: Vec<(String, u32)> = self
                    .learned
                    .iter()
                    .map(|(k, n)| (k.to_string(), n))
                    .collect();
                words.sort();
                for (keys, count) in words {
                    ui.horizontal(|ui| {
                        let hangul = KoreanLayout::Dubeolsik.compose(&keys).text;
                        ui.label(format!("{keys}  ({hangul})  ×{count}"));
                        if ui.small_button("Remove").clicked() {
                            remove = Some(keys.clone());
                        }
                    });
                }
                if let Some(keys) = remove {
                    self.learned.remove(&keys);
                    self.save_learned();
                }
            });

        egui::CollapsingHeader::new("Snippets").show(ui, |ui| {
            let s = &mut self.config.snippets;
            ui.checkbox(&mut s.enabled, "Expand snippets");
            ui.horizontal(|ui| {
                ui.label("Prefix");
                ui.add(egui::TextEdit::singleline(&mut s.prefix).desired_width(30.0));
                ui.weak(format!("Type {}name then space to expand.", s.prefix));
            });
            let mut remove = None;
            let prefix = s.prefix.clone();
            for (name, text) in s.items.iter_mut() {
                ui.horizontal(|ui| {
                    ui.label(format!("{prefix}{name}"));
                    ui.text_edit_singleline(text);
                    if ui.small_button("Remove").clicked() {
                        remove = Some(name.clone());
                    }
                });
            }
            let s = &mut self.config.snippets;
            if let Some(name) = remove {
                s.items.remove(&name);
            }
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_snippet.0)
                        .hint_text("name")
                        .desired_width(80.0),
                );
                ui.add(egui::TextEdit::singleline(&mut self.new_snippet.1).hint_text("expansion"));
                if ui.button("Add").clicked() && !self.new_snippet.0.trim().is_empty() {
                    let (name, text) = std::mem::take(&mut self.new_snippet);
                    s.items.insert(name.trim().to_string(), text);
                }
            });
        });
    }

    fn ai_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Tasks");
        ui.weak("Pick a provider per task. Add :model to override its model, e.g. openai:gpt-5.");
        egui::Grid::new("tasks")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                for task in TASKS {
                    ui.label(task);
                    let route = self.config.tasks.get_mut(task);
                    ui.horizontal(|ui| {
                        let (mut provider, model) = match route.split_once(':') {
                            Some((p, m)) => (p.to_string(), m.to_string()),
                            None => (route.clone(), String::new()),
                        };
                        let mut model = model;
                        egui::ComboBox::from_id_salt(("route", task))
                            .selected_text(&provider)
                            .show_ui(ui, |ui| {
                                for p in PROVIDERS {
                                    ui.selectable_value(&mut provider, p.to_string(), p);
                                }
                            });
                        ui.add(
                            egui::TextEdit::singleline(&mut model)
                                .hint_text("default model")
                                .desired_width(180.0),
                        );
                        *route = if model.trim().is_empty() {
                            provider
                        } else {
                            format!("{provider}:{}", model.trim())
                        };
                    });
                    ui.end_row();
                }
            });

        ui.add_space(10.0);
        ui.heading("Local model (offline)");
        let local = &mut self.config.providers.local;
        egui::ComboBox::from_label("Model")
            .selected_text(
                catalog::find(&local.model)
                    .map(|m| m.label)
                    .unwrap_or(&local.model),
            )
            .show_ui(ui, |ui| {
                for m in catalog::MODELS {
                    let mark = if m.is_installed() { "✓ " } else { "" };
                    ui.selectable_value(
                        &mut local.model,
                        m.id.to_string(),
                        format!("{mark}{} ({})", m.label, catalog::human_size(m.bytes)),
                    );
                }
            });
        if let Some(m) = catalog::find(&local.model) {
            let state = self
                .downloads
                .iter()
                .find(|(id, _)| id == m.id)
                .map(|(_, s)| Arc::clone(s));
            ui.horizontal(|ui| match state {
                Some(state) => {
                    let s = state.lock().unwrap();
                    if let Some(e) = &s.error {
                        ui.colored_label(Color32::from_rgb(0xd0, 0x40, 0x40), e);
                    } else if s.finished {
                        ui.label("✓ Downloaded");
                    } else {
                        let fraction = if s.total > 0 {
                            s.done as f32 / s.total as f32
                        } else {
                            0.0
                        };
                        ui.add(
                            egui::ProgressBar::new(fraction)
                                .show_percentage()
                                .desired_width(260.0),
                        );
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(250));
                    }
                }
                None if m.is_installed() => {
                    ui.label(format!("✓ Installed at {}", m.path().display()));
                    if ui.button("Delete").clicked() {
                        let _ = download::remove(m);
                    }
                }
                None => {
                    if ui
                        .button(format!("Download {}", catalog::human_size(m.bytes)))
                        .clicked()
                    {
                        let state = Arc::new(Mutex::new(Download::default()));
                        self.downloads.push((m.id.to_string(), Arc::clone(&state)));
                        let ctx = ui.ctx().clone();
                        std::thread::spawn(move || {
                            let result = download::download(m, |done, total| {
                                let mut s = state.lock().unwrap();
                                s.done = done;
                                s.total = total;
                                true
                            });
                            let mut s = state.lock().unwrap();
                            s.finished = true;
                            s.error = result.err();
                            ctx.request_repaint();
                        });
                    }
                    ui.weak("from Hugging Face (ggml-org)");
                }
            });
        }
        egui::CollapsingHeader::new("llama.cpp server").show(ui, |ui| {
            egui::Grid::new("local").num_columns(2).show(ui, |ui| {
                ui.label("Server binary");
                ui.text_edit_singleline(&mut local.server);
                ui.end_row();
                ui.label("Context size");
                ui.add(
                    egui::DragValue::new(&mut local.context)
                        .range(512..=131072)
                        .speed(256),
                );
                ui.end_row();
                ui.label("GPU layers");
                ui.add(egui::DragValue::new(&mut local.gpu_layers).range(0..=999));
                ui.end_row();
                ui.label("Threads (0 = auto)");
                ui.add(egui::DragValue::new(&mut local.threads).range(0..=256));
                ui.end_row();
                ui.label("Unload after idle (min)");
                ui.add(egui::DragValue::new(&mut local.unload_after_minutes).range(0..=1440));
                ui.end_row();
                ui.label("Extra arguments");
                let mut args = local.extra_args.join(" ");
                if ui.text_edit_singleline(&mut args).changed() {
                    local.extra_args = args.split_whitespace().map(str::to_string).collect();
                }
                ui.end_row();
            });
        });

        ui.add_space(10.0);
        ui.heading("Cloud providers (optional)");
        ui.weak("Text is sent to a provider only for tasks you route to it.");
        for (i, name) in ["openai", "anthropic", "mistral", "gemini"]
            .into_iter()
            .enumerate()
        {
            let Some(cloud) = self.config.providers.cloud_mut(name) else {
                continue;
            };
            let configured = cloud.key().is_some();
            let title = format!("{name}{}", if configured { "  ✓" } else { "" });
            egui::CollapsingHeader::new(title)
                .id_salt(name)
                .show(ui, |ui| {
                    egui::Grid::new(("cloud", name))
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label("API key");
                            ui.add(
                                egui::TextEdit::singleline(&mut cloud.api_key)
                                    .password(true)
                                    .hint_text(format!("or set ${}", cloud.api_key_env)),
                            );
                            ui.end_row();
                            ui.label("Base URL");
                            ui.text_edit_singleline(&mut cloud.base_url);
                            ui.end_row();
                            ui.label("Model");
                            ui.horizontal(|ui| {
                                ui.text_edit_singleline(&mut cloud.model);
                                if ui.button("Fetch list").clicked() {
                                    let store = Arc::clone(&self.fetched_models);
                                    let provider = name.to_string();
                                    let ctx = ui.ctx().clone();
                                    std::thread::spawn(move || {
                                        let result = match prism_ipc::call(
                                            &prism_ipc::Request::Models {
                                                provider: provider.clone(),
                                            },
                                            |_| true,
                                        ) {
                                            Ok(prism_ipc::Event::Models { ids }) => Ok(ids),
                                            Ok(other) => Err(format!("{other:?}")),
                                            Err(e) => Err(e),
                                        };
                                        let mut s = store.lock().unwrap();
                                        s.retain(|(p, _)| *p != provider);
                                        s.push((provider, result));
                                        ctx.request_repaint();
                                    });
                                }
                            });
                            ui.end_row();
                            ui.label("Extra request JSON");
                            ui.text_edit_singleline(&mut self.extra_json[i].1);
                            ui.end_row();
                        });
                    let fetched = self.fetched_models.lock().unwrap();
                    if let Some((_, result)) = fetched.iter().find(|(p, _)| p == name) {
                        match result {
                            Ok(ids) => {
                                egui::ScrollArea::vertical()
                                    .id_salt(("models", name))
                                    .max_height(120.0)
                                    .show(ui, |ui| {
                                        for id in ids {
                                            if ui.selectable_label(cloud.model == *id, id).clicked()
                                            {
                                                cloud.model = id.clone();
                                            }
                                        }
                                    });
                            }
                            Err(e) => {
                                ui.colored_label(Color32::from_rgb(0xd0, 0x40, 0x40), e);
                            }
                        }
                    }
                });
        }

        ui.add_space(10.0);
        ui.heading("Writing");
        egui::Grid::new("writing").num_columns(2).show(ui, |ui| {
            ui.label("Explanation language");
            ui.text_edit_singleline(&mut self.config.ai.explanation_language);
            ui.end_row();
            ui.label("Default translation target");
            ui.text_edit_singleline(&mut self.config.ai.translate_target);
            ui.end_row();
            ui.label("Temperature");
            ui.add(egui::Slider::new(
                &mut self.config.ai.temperature,
                0.0..=1.5,
            ));
            ui.end_row();
            ui.label("Max output tokens");
            ui.add(egui::DragValue::new(&mut self.config.ai.max_output_tokens).range(64..=32768));
            ui.end_row();
            ui.label("Stop the daemon after idle (min)");
            ui.add(egui::DragValue::new(&mut self.config.ai.idle_exit_minutes).range(0..=1440));
            ui.end_row();
        });
        ui.label("Never change these terms (one per line)");
        ui.add(egui::TextEdit::multiline(&mut self.dictionary).desired_rows(3));
    }

    fn prompts_tab(&mut self, ui: &mut egui::Ui) {
        for (title, list) in [
            ("Rewrite presets", &mut self.config.rewrite_presets),
            ("Custom prompts", &mut self.config.custom_prompts),
        ] {
            ui.heading(title);
            let mut remove = None;
            for (i, preset) in list.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut preset.name).desired_width(110.0));
                    ui.add(
                        egui::TextEdit::singleline(&mut preset.instruction)
                            .desired_width(f32::INFINITY),
                    );
                });
                if ui.small_button(format!("Remove {}", preset.name)).clicked() {
                    remove = Some(i);
                }
            }
            if let Some(i) = remove {
                list.remove(i);
            }
            if ui.button("Add").clicked() {
                list.push(Preset {
                    name: "New".into(),
                    instruction: String::new(),
                });
            }
            ui.add_space(10.0);
        }
    }

    fn shortcuts_tab(&mut self, ui: &mut egui::Ui) {
        ui.weak("fcitx5 key syntax, e.g. Control+Alt+g. Several keys: separate with spaces. Empty disables.");
        let h = &mut self.config.hotkeys;
        egui::Grid::new("hotkeys")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                for (label, value) in [
                    ("Pause/resume auto conversion", &mut h.toggle_conversion),
                    ("Open the task palette", &mut h.palette),
                    ("Grammar", &mut h.grammar),
                    ("Fluency", &mut h.fluency),
                    ("Rewrite", &mut h.rewrite),
                    ("Translate", &mut h.translate),
                    ("Explain", &mut h.explain),
                ] {
                    ui.label(label);
                    ui.text_edit_singleline(value);
                    ui.end_row();
                }
            });
        ui.add_space(8.0);
        ui.weak("Hotkeys work in any app through fcitx5. They act on the selection, or on the whole field when nothing is selected.");
    }

    fn about_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading(format!("Prism Type {}", env!("CARGO_PKG_VERSION")));
        ui.label("Free and open source under the MIT license.");
        ui.label(
            "Conversion and local models run entirely on this computer. Nothing is collected.",
        );
        ui.add_space(8.0);
        egui::Grid::new("paths").num_columns(2).show(ui, |ui| {
            for (label, path) in [
                ("Config", paths::config_file()),
                ("Data", paths::data_dir()),
                ("Models", paths::models_dir()),
                ("Runtime", paths::runtime_dir()),
            ] {
                ui.label(label);
                ui.monospace(path.display().to_string());
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        ui.heading("Remove everything");
        ui.label("Deletes settings, learned words, and downloaded models. Program files are removed by your package manager or `prism-type uninstall`.");
        ui.checkbox(&mut self.purge_confirm, "I understand");
        if ui
            .add_enabled(
                self.purge_confirm,
                egui::Button::new("Delete all Prism Type data"),
            )
            .clicked()
        {
            if let Some(mut s) = prism_ipc::connect_existing() {
                let _ = prism_ipc::send(&mut s, &prism_ipc::Request::Shutdown);
            }
            let mut errors = Vec::new();
            for dir in paths::owned_dirs() {
                if dir.exists()
                    && let Err(e) = std::fs::remove_dir_all(&dir)
                {
                    errors.push(format!("{}: {e}", dir.display()));
                }
            }
            self.status = if errors.is_empty() {
                "All data deleted.".into()
            } else {
                errors.join("; ")
            };
            self.config = Config::default();
            self.saved = self.config.clone();
            self.learned = Learned::default();
            self.purge_confirm = false;
        }
    }
}

fn layout_combo<'a>(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut String,
    options: impl Iterator<Item = (&'a str, &'a str)>,
) {
    let options: Vec<_> = options.collect();
    let current = options
        .iter()
        .find(|(i, _)| i == value)
        .map(|(_, l)| *l)
        .unwrap_or("Automatic (from fcitx5)");
    egui::ComboBox::from_id_salt(id)
        .selected_text(current)
        .show_ui(ui, |ui| {
            ui.selectable_value(value, "auto".to_string(), "Automatic (from fcitx5)");
            for (i, label) in options {
                ui.selectable_value(value, i.to_string(), label);
            }
        });
}

impl eframe::App for Settings {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.runner.poll();
        egui::Panel::top("tabs").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (tab, label) in [
                    (Tab::Write, "Write"),
                    (Tab::Conversion, "Conversion"),
                    (Tab::Ai, "AI"),
                    (Tab::Prompts, "Prompts"),
                    (Tab::Shortcuts, "Shortcuts"),
                    (Tab::About, "About"),
                ] {
                    ui.selectable_value(&mut self.tab, tab, label);
                }
            });
            ui.add_space(2.0);
        });
        let dirty = {
            let mut probe = self.config.clone();
            probe.conversion.disabled_apps = parse_lines(&self.disabled_apps);
            probe.conversion.never_convert = parse_lines(&self.never_convert);
            probe.ai.dictionary = parse_lines(&self.dictionary);
            probe != self.saved
        };
        if self.tab != Tab::Write {
            egui::Panel::bottom("save").show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let save_key = ui
                        .ctx()
                        .input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S));
                    if ui
                        .add_enabled(dirty, egui::Button::new("Save  Ctrl+S"))
                        .clicked()
                        || (save_key && dirty)
                    {
                        self.save();
                    }
                    if ui.add_enabled(dirty, egui::Button::new("Revert")).clicked() {
                        *self = Settings {
                            tab: self.tab,
                            ..Settings::new()
                        };
                    }
                    ui.weak(&self.status);
                });
                ui.add_space(4.0);
            });
        }
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match self.tab {
                    Tab::Write => self.write_tab(ui),
                    Tab::Conversion => self.conversion_tab(ui),
                    Tab::Ai => self.ai_tab(ui),
                    Tab::Prompts => self.prompts_tab(ui),
                    Tab::Shortcuts => self.shortcuts_tab(ui),
                    Tab::About => self.about_tab(ui),
                });
        });
    }
}
