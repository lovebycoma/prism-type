//! The main window: a floating editor plus every setting, on a few tabs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText};
use prism_ai::{catalog, download};
use prism_config::{CLOUD_PROVIDERS, Config, Output, PROVIDERS, Popup, Preset, paths, split_route};
use prism_core::{
    Detector, KoreanLayout, Lang, Langs, LatinLayout, Layouts, Learned, lexicon::Lexicon, romaji,
};

use crate::popup::Runner;

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Write,
    Presets,
    Models,
    Conversion,
    Apps,
    About,
}

const TABS: [(Tab, &str); 6] = [
    (Tab::Write, "Write"),
    (Tab::Presets, "Presets"),
    (Tab::Models, "Models"),
    (Tab::Conversion, "Conversion"),
    (Tab::Apps, "Apps"),
    (Tab::About, "About"),
];

type ModelList = Result<Vec<String>, String>;
type ModelLists = Arc<Mutex<HashMap<String, ModelList>>>;

const ERROR: Color32 = Color32::from_rgb(0xd0, 0x40, 0x40);

#[derive(Default)]
struct Download {
    done: u64,
    total: u64,
    error: Option<String>,
    finished: bool,
    cancel: bool,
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
    // Presets tab
    selected: usize,
    dictionary: String,
    // Models tab
    extra_json: Vec<(String, String)>,
    downloads: Vec<(String, Arc<Mutex<Download>>)>,
    show_uncensored: bool,
    confirm_delete: Option<String>,
    models: ModelLists,
    // Conversion tab
    never_convert: String,
    try_keys: String,
    new_snippet: (String, String),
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

fn initial_tab() -> Tab {
    let wanted = std::env::var("PRISM_GUI_TAB").unwrap_or_default();
    TABS.iter()
        .find(|(_, label)| label.eq_ignore_ascii_case(&wanted))
        .map(|(tab, _)| *tab)
        .unwrap_or(Tab::Write)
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
        let extra_json = CLOUD_PROVIDERS
            .iter()
            .map(|p| {
                let extra = config
                    .providers
                    .cloud(p)
                    .map(|c| c.extra.clone())
                    .unwrap_or_default();
                let text = if extra.is_empty() {
                    String::new()
                } else {
                    serde_json::to_string(&extra).unwrap_or_default()
                };
                (p.to_string(), text)
            })
            .collect();
        let first = config
            .presets
            .first()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        Settings {
            tab: initial_tab(),
            never_convert: lines(&config.conversion.never_convert),
            dictionary: lines(&config.assistant.dictionary),
            runner: Runner::new(&first, &config),
            saved: config.clone(),
            config,
            status,
            learned,
            text: String::new(),
            selected: 0,
            try_keys: String::new(),
            new_snippet: Default::default(),
            extra_json,
            downloads: Vec::new(),
            show_uncensored: false,
            confirm_delete: None,
            models: Default::default(),
            purge_confirm: false,
        }
    }

    fn synced(&self) -> Result<Config, String> {
        let mut c = self.config.clone();
        c.conversion.never_convert = parse_lines(&self.never_convert);
        c.assistant.dictionary = parse_lines(&self.dictionary);
        for (provider, text) in &self.extra_json {
            let extra = if text.trim().is_empty() {
                Default::default()
            } else {
                serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(text)
                    .map_err(|e| format!("{provider} extra JSON: {e}"))?
            };
            if let Some(cloud) = c.providers.cloud_mut(provider) {
                cloud.extra = extra;
            }
        }
        let mut names = std::collections::HashSet::new();
        for p in &c.presets {
            let name = p.name.trim().to_lowercase();
            if name.is_empty() {
                return Err("every preset needs a name".into());
            }
            if !names.insert(name) {
                return Err(format!("two presets are named \"{}\"", p.name.trim()));
            }
        }
        Ok(c)
    }

    fn save(&mut self) {
        match self.synced().and_then(|c| c.save().map(|_| c)) {
            Ok(c) => {
                self.config = c.clone();
                self.saved = c;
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
        if !self.config.assistant.enabled {
            ui.label("The writing assistant is off.");
            if ui.button("Turn it on").clicked() {
                self.config.assistant.enabled = true;
            }
            return;
        }
        if self.config.presets.is_empty() {
            ui.label("There are no presets. Add one in the Presets tab.");
            return;
        }
        let ctx = ui.ctx().clone();
        if self.runner.preset_bar(ui, &self.config, false) && !self.text.trim().is_empty() {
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
                && self.runner.shows_diff()
                && ui.button("Explain changes").clicked()
            {
                self.runner.explain_changes(&ctx);
            }
            ui.weak(self.runner.status());
        });
        if self.saved != self.config {
            ui.weak("Unsaved settings take effect after you save them.");
        }
        ui.separator();
        self.runner.result_view(ui);
    }

    fn presets_tab(&mut self, ui: &mut egui::Ui) {
        let a = &mut self.config.assistant;
        ui.checkbox(&mut a.enabled, "Writing assistant");
        ui.add_enabled_ui(a.enabled, |ui| {
            egui::Grid::new("assistant").num_columns(2).show(ui, |ui| {
                ui.label("Palette shortcut");
                ui.add(egui::TextEdit::singleline(&mut a.palette_hotkey).desired_width(200.0));
                ui.end_row();
                ui.label("Show results");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut a.popup, Popup::Panel, "Next to the cursor")
                        .on_hover_text("In the input method's candidate window");
                    ui.radio_value(&mut a.popup, Popup::Window, "In a window");
                });
                ui.end_row();
                ui.label("Your language");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut a.language).desired_width(120.0));
                    ui.weak(format!("now {}", a.your_language()));
                });
                ui.end_row();
                ui.label("Translate your language to");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut a.translate_to).desired_width(120.0));
                    ui.weak(format!(
                        "now {}",
                        a.target_language(Some(&a.your_language()))
                    ));
                });
                ui.end_row();
            });
            ui.weak("Languages: a name or code such as ko, ja, en, or auto.");
        });

        ui.add_space(10.0);
        ui.heading("Presets");
        ui.weak(
            "A preset fills its prompt with your text and sends it to a model. \
             Placeholders: {{text}}, {{language}} (of the text), {{your_language}}, \
             {{target_language}}.",
        );
        ui.add_space(4.0);
        let models = Arc::clone(&self.models);
        let defaults = provider_defaults(&self.config);
        let presets = &mut self.config.presets;
        if self.selected >= presets.len() {
            self.selected = presets.len().saturating_sub(1);
        }
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(170.0);
                let mut swap = None;
                for (i, p) in presets.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let mut item = ui.selectable_label(self.selected == i, &p.name);
                        if !p.hotkey.is_empty() {
                            item = item.on_hover_text(&p.hotkey);
                        }
                        if item.clicked() {
                            self.selected = i;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("↓").clicked() && i + 1 < presets.len() {
                                swap = Some((i, i + 1));
                            }
                            if ui.small_button("↑").clicked() && i > 0 {
                                swap = Some((i, i - 1));
                            }
                        });
                    });
                }
                if let Some((a, b)) = swap {
                    presets.swap(a, b);
                    if self.selected == a {
                        self.selected = b;
                    }
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Add").clicked() {
                        presets.push(Preset {
                            name: format!("Preset {}", presets.len() + 1),
                            prompt: "Improve the text below. Reply with the result only.\n\n\
                                     <text>\n{{text}}\n</text>"
                                .into(),
                            output: Output::Replace,
                            hotkey: String::new(),
                            route: String::new(),
                        });
                        self.selected = presets.len() - 1;
                    }
                    if !presets.is_empty() && ui.button("Duplicate").clicked() {
                        let mut copy = presets[self.selected].clone();
                        copy.name = format!("{} copy", copy.name);
                        copy.hotkey.clear();
                        presets.insert(self.selected + 1, copy);
                        self.selected += 1;
                    }
                    if !presets.is_empty() && ui.button("Remove").clicked() {
                        presets.remove(self.selected);
                        self.selected = self.selected.saturating_sub(1);
                    }
                });
                if ui.small_button("Restore defaults").clicked() {
                    *presets = prism_config::default_presets();
                    self.selected = 0;
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                let Some(p) = presets.get_mut(self.selected) else {
                    ui.weak("No presets.");
                    return;
                };
                egui::Grid::new("preset").num_columns(2).show(ui, |ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut p.name);
                    ui.end_row();
                    ui.label("Result");
                    egui::ComboBox::from_id_salt("output")
                        .selected_text(p.output.label())
                        .show_ui(ui, |ui| {
                            for o in Output::ALL {
                                ui.selectable_value(&mut p.output, o, o.label());
                            }
                        });
                    ui.end_row();
                    ui.label("Shortcut");
                    ui.add(
                        egui::TextEdit::singleline(&mut p.hotkey)
                            .hint_text("e.g. Control+Alt+g")
                            .desired_width(200.0),
                    );
                    ui.end_row();
                    ui.label("Model");
                    route_picker(ui, "preset-route", &mut p.route, true, &models, &defaults);
                    ui.end_row();
                });
                ui.label("Prompt");
                ui.add(
                    egui::TextEdit::multiline(&mut p.prompt)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(8),
                );
            });
        });

        ui.add_space(10.0);
        ui.label("Never change these terms (one per line)");
        ui.add(egui::TextEdit::multiline(&mut self.dictionary).desired_rows(3));

        egui::CollapsingHeader::new("Advanced").show(ui, |ui| {
            let a = &mut self.config.assistant;
            ui.label("System prompt, sent with every request");
            ui.add(
                egui::TextEdit::multiline(&mut a.system_prompt)
                    .desired_width(f32::INFINITY)
                    .desired_rows(2),
            );
            ui.label("Explain changes ({{original}} is the text before the change)");
            ui.add(
                egui::TextEdit::multiline(&mut a.explain_changes_prompt)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(4),
            );
        });
    }

    fn models_tab(&mut self, ui: &mut egui::Ui) {
        let models = Arc::clone(&self.models);
        let defaults = provider_defaults(&self.config);
        ui.horizontal(|ui| {
            ui.label("Default model for presets");
            route_picker(
                ui,
                "default-route",
                &mut self.config.assistant.default_route,
                false,
                &models,
                &defaults,
            );
        });

        ui.add_space(10.0);
        ui.heading("Local models (offline)");
        ui.weak(format!(
            "Downloaded once from Hugging Face into {}. Pick the one presets use.",
            paths::models_dir().display()
        ));
        let selected_uncensored =
            catalog::find(&self.config.providers.local.model).is_some_and(|m| m.uncensored);
        ui.checkbox(&mut self.show_uncensored, "Show uncensored models")
            .on_hover_text("Abliterated Gemma 4 builds by huihui-ai, with refusals removed");
        self.model_table(ui, self.show_uncensored || selected_uncensored);
        let local = &mut self.config.providers.local;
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
        ui.weak("Text goes to a provider only for presets that use it. Models come from the provider's own list.");
        let snapshot = self.synced().unwrap_or_else(|_| self.config.clone());
        for (i, name) in CLOUD_PROVIDERS.into_iter().enumerate() {
            let Some(cloud) = self.config.providers.cloud_mut(name) else {
                continue;
            };
            let state = match (cloud.key().is_some(), cloud.model.is_empty()) {
                (false, _) => "",
                (true, true) => "  · pick a model",
                (true, false) => "  ✓",
            };
            egui::CollapsingHeader::new(format!("{name}{state}"))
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
                                let list = models.lock().unwrap().get(name).cloned();
                                let ids = list.as_ref().and_then(|l| l.as_ref().ok());
                                let shown = if cloud.model.is_empty() {
                                    "none".to_string()
                                } else {
                                    cloud.model.clone()
                                };
                                egui::ComboBox::from_id_salt(("model", name))
                                    .selected_text(shown)
                                    .width(240.0)
                                    .show_ui(ui, |ui| match ids {
                                        Some(ids) => {
                                            for id in ids {
                                                ui.selectable_value(
                                                    &mut cloud.model,
                                                    id.clone(),
                                                    id,
                                                );
                                            }
                                        }
                                        None => {
                                            ui.weak("Fetch the list first.");
                                        }
                                    });
                                let can_fetch = cloud.key().is_some();
                                let fetch = ui
                                    .add_enabled(can_fetch, egui::Button::new("Fetch models"))
                                    .on_disabled_hover_text("Enter an API key first");
                                if fetch.clicked() {
                                    fetch_models(&models, &snapshot, name, ui.ctx());
                                }
                            });
                            ui.end_row();
                            ui.label("Extra request JSON");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.extra_json[i].1)
                                    .hint_text(r#"e.g. {"reasoning_effort":"low"}"#),
                            );
                            ui.end_row();
                        });
                    if let Some(Err(e)) = models.lock().unwrap().get(name) {
                        ui.colored_label(ERROR, e);
                    }
                });
        }

        ui.add_space(10.0);
        ui.heading("Generation");
        let a = &mut self.config.assistant;
        egui::Grid::new("generation").num_columns(2).show(ui, |ui| {
            ui.label("Temperature");
            ui.add(egui::Slider::new(&mut a.temperature, 0.0..=1.5));
            ui.end_row();
            ui.label("Max output tokens");
            ui.add(egui::DragValue::new(&mut a.max_output_tokens).range(64..=32768));
            ui.end_row();
            ui.label("Max input characters");
            ui.add(egui::DragValue::new(&mut a.max_input_chars).range(100..=200_000));
            ui.end_row();
            ui.label("Stop the daemon after idle (min)");
            ui.add(egui::DragValue::new(&mut a.idle_exit_minutes).range(0..=1440));
            ui.end_row();
        });
    }

    /// Every catalog model with its state and actions.
    fn model_table(&mut self, ui: &mut egui::Ui, uncensored: bool) {
        self.downloads
            .retain(|(_, d)| !d.lock().is_ok_and(|d| d.finished && d.error.is_none()));
        egui::Grid::new("models")
            .num_columns(4)
            .striped(true)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for m in catalog::MODELS
                    .iter()
                    .filter(|m| uncensored || !m.uncensored)
                {
                    let local = &mut self.config.providers.local;
                    let installed = m.is_installed();
                    ui.radio_value(&mut local.model, m.id.to_string(), m.label)
                        .on_hover_text(m.id);
                    ui.label(catalog::human_size(m.bytes));
                    let state = self
                        .downloads
                        .iter()
                        .find(|(id, _)| id == m.id)
                        .map(|(_, s)| Arc::clone(s));
                    match state {
                        Some(state) => {
                            let mut s = state.lock().unwrap();
                            if let Some(e) = s.error.clone() {
                                ui.colored_label(ERROR, e);
                                if ui.button("Retry").clicked() {
                                    drop(s);
                                    self.downloads.retain(|(id, _)| id != m.id);
                                    self.start_download(m, ui.ctx());
                                }
                            } else {
                                let fraction = s.done as f32 / s.total.max(1) as f32;
                                ui.add(
                                    egui::ProgressBar::new(fraction)
                                        .show_percentage()
                                        .desired_width(180.0),
                                );
                                if ui.button("Cancel").clicked() {
                                    s.cancel = true;
                                }
                                ui.ctx()
                                    .request_repaint_after(std::time::Duration::from_millis(250));
                            }
                        }
                        None if installed => {
                            ui.label("✓ Downloaded");
                            if self.confirm_delete.as_deref() == Some(m.id) {
                                ui.horizontal(|ui| {
                                    if ui.button("Really delete").clicked() {
                                        if let Err(e) = download::remove(m) {
                                            self.status = e;
                                        }
                                        self.confirm_delete = None;
                                    }
                                    if ui.button("Keep").clicked() {
                                        self.confirm_delete = None;
                                    }
                                });
                            } else if ui.button("Delete").clicked() {
                                self.confirm_delete = Some(m.id.to_string());
                            }
                        }
                        None => {
                            let partial = m.partial_bytes();
                            if partial > 0 {
                                ui.weak(format!("{} so far", catalog::human_size(partial)));
                            } else {
                                ui.label("");
                            }
                            let label = if partial > 0 { "Resume" } else { "Download" };
                            if ui.button(label).clicked() {
                                self.start_download(m, ui.ctx());
                            }
                        }
                    }
                    ui.end_row();
                }
            });
        if !catalog::MODELS
            .iter()
            .any(|m| m.id == self.config.providers.local.model)
        {
            ui.weak(format!(
                "Using a custom file: {}",
                self.config.providers.local.model
            ));
        }
    }

    fn start_download(&mut self, m: &'static catalog::Model, ctx: &egui::Context) {
        let state = Arc::new(Mutex::new(Download::default()));
        self.downloads.push((m.id.to_string(), Arc::clone(&state)));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = download::download(m, |done, total| {
                let mut s = state.lock().unwrap();
                s.done = done;
                s.total = total;
                !s.cancel
            });
            let mut s = state.lock().unwrap();
            s.finished = true;
            s.error = match result {
                Err(e) if s.cancel => Some(format!("Paused ({e}); resume later")),
                other => other.err(),
            };
            ctx.request_repaint();
        });
    }

    fn conversion_tab(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(
            &mut self.config.conversion.enabled,
            "Auto-convert text typed in the wrong input mode",
        );
        ui.weak(
            "Works between the input methods in your fcitx5 group: a keyboard layout for \
             English, Hangul (fcitx5-hangul) for Korean, and mozc or anthy (romaji) for \
             Japanese. It needs at least two of them.",
        );
        ui.add_space(6.0);
        let enabled = self.config.conversion.enabled;
        ui.add_enabled_ui(enabled, |ui| {
            let c = &mut self.config.conversion;
            ui.horizontal(|ui| {
                ui.label("Pause/resume shortcut");
                ui.add(egui::TextEdit::singleline(&mut c.toggle_hotkey).desired_width(200.0));
            });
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
                "Undo a conversion with the 한/영 or language key right after it",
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
            ui.weak("Japanese uses romaji input on the English layout.");

            ui.add_space(8.0);
            ui.label("Try it: type keys as if in English mode");
            ui.text_edit_singleline(&mut self.try_keys);
            if !self.try_keys.is_empty() {
                let layouts = self
                    .config
                    .core_settings(
                        Layouts {
                            latin: LatinLayout::Qwerty,
                            korean: prism_config::fcitx_hangul_layout(),
                        },
                        Langs::NONE,
                    )
                    .layouts;
                let detector =
                    Detector::new(Lexicon::global(), layouts).with_langs(Langs::of(&Lang::ALL));
                let out: Vec<String> = self
                    .try_keys
                    .split_whitespace()
                    .map(|w| {
                        let keys = layouts.latin.keys_for(w);
                        match detector.judge_word(&keys, Lang::Latin) {
                            Some(j) if j.lang == Lang::Kana => {
                                romaji::reading(&j.text).complete().unwrap_or(j.text)
                            }
                            Some(j) => j.text,
                            None => w.to_string(),
                        }
                    })
                    .collect();
                ui.label(RichText::new(out.join(" ")).strong());
            }

            ui.add_space(8.0);
            ui.label("Never convert these words (one per line)");
            ui.add(
                egui::TextEdit::multiline(&mut self.never_convert)
                    .desired_width(f32::INFINITY)
                    .desired_rows(3),
            );
            ui.weak("To turn conversion off in one program, use the Apps tab.");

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
                if let Some(name) = remove {
                    s.items.remove(&name);
                }
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_snippet.0)
                            .hint_text("name")
                            .desired_width(80.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_snippet.1).hint_text("expansion"),
                    );
                    if ui.button("Add").clicked() && !self.new_snippet.0.trim().is_empty() {
                        let (name, text) = std::mem::take(&mut self.new_snippet);
                        s.items.insert(name.trim().to_string(), text);
                    }
                });
            });
        });
    }

    fn apps_tab(&mut self, ui: &mut egui::Ui) {
        ui.label("Settings for one program override the global ones.");
        ui.weak(
            "Use the program name fcitx5 reports, such as firefox or org.gnome.TextEditor. \
             Some Wayland apps report no name; for those, the global settings apply.",
        );
        ui.add_space(6.0);
        let mut remove = None;
        egui::Grid::new("apps")
            .num_columns(4)
            .striped(true)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.strong("Program");
                ui.strong("Auto-conversion");
                ui.strong("Writing assistant");
                ui.label("");
                ui.end_row();
                for (i, rule) in self.config.apps.iter_mut().enumerate() {
                    ui.add_sized(
                        [220.0, 20.0],
                        egui::TextEdit::singleline(&mut rule.program).hint_text("program"),
                    );
                    override_combo(ui, ("conversion", i), &mut rule.conversion);
                    override_combo(ui, ("assistant", i), &mut rule.assistant);
                    if ui.small_button("Remove").clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
        if let Some(i) = remove {
            self.config.apps.remove(i);
        }
        if ui.button("Add program").clicked() {
            self.config.apps.push(prism_config::AppRule::default());
        }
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

/// What an empty model means for each provider, for labels.
fn provider_defaults(config: &Config) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let local = catalog::find(&config.providers.local.model)
        .map(|m| m.label.to_string())
        .unwrap_or_else(|| config.providers.local.model.clone());
    out.insert("local".to_string(), local);
    for name in CLOUD_PROVIDERS {
        let model = config
            .providers
            .cloud(name)
            .map(|c| c.model.clone())
            .unwrap_or_default();
        out.insert(name.to_string(), model);
    }
    out
}

/// Fetches a provider's models in the background, with the settings as shown.
fn fetch_models(store: &ModelLists, config: &Config, name: &str, ctx: &egui::Context) {
    let store = Arc::clone(store);
    let config = config.clone();
    let name = name.to_string();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = prism_ai::task::cloud_provider(&config, &name).and_then(|p| p.list_models());
        store.lock().unwrap().insert(name, result);
        ctx.request_repaint();
    });
}

/// Picks `provider[:model]`. With `allow_default`, an empty route means the default.
fn route_picker(
    ui: &mut egui::Ui,
    id: &str,
    route: &mut String,
    allow_default: bool,
    models: &ModelLists,
    defaults: &HashMap<String, String>,
) {
    let (mut provider, model) = split_route(route);
    let mut model = model.unwrap_or_default();
    if provider.is_empty() && !allow_default {
        provider = "local".into();
    }
    ui.horizontal(|ui| {
        let shown = if provider.is_empty() {
            "Default".to_string()
        } else {
            provider.clone()
        };
        egui::ComboBox::from_id_salt((id, "provider"))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                if allow_default {
                    ui.selectable_value(&mut provider, String::new(), "Default");
                }
                for p in PROVIDERS {
                    ui.selectable_value(&mut provider, p.to_string(), p);
                }
            });
        if provider.is_empty() {
            model.clear();
            return;
        }
        let fallback = defaults.get(&provider).cloned().unwrap_or_default();
        let fallback = if fallback.is_empty() {
            "no model chosen".to_string()
        } else {
            fallback
        };
        let choices: Vec<String> = if provider == "local" {
            catalog::MODELS.iter().map(|m| m.id.to_string()).collect()
        } else {
            models
                .lock()
                .unwrap()
                .get(&provider)
                .and_then(|l| l.as_ref().ok().cloned())
                .unwrap_or_default()
        };
        let shown = if model.is_empty() {
            format!("Provider's model ({fallback})")
        } else {
            model.clone()
        };
        egui::ComboBox::from_id_salt((id, "model"))
            .selected_text(shown)
            .width(240.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut model,
                    String::new(),
                    format!("Provider's model ({fallback})"),
                );
                for c in &choices {
                    ui.selectable_value(&mut model, c.clone(), c);
                }
                if choices.is_empty() && provider != "local" {
                    ui.weak("Fetch models in the Models tab for more.");
                }
            });
    });
    *route = if model.trim().is_empty() {
        provider
    } else {
        format!("{provider}:{}", model.trim())
    };
}

/// Picks an override: follow the global setting, on, or off.
fn override_combo(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut Option<bool>,
) {
    let label = |v: Option<bool>| match v {
        None => "Global",
        Some(true) => "On",
        Some(false) => "Off",
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(label(*value))
        .show_ui(ui, |ui| {
            for v in [None, Some(true), Some(false)] {
                ui.selectable_value(value, v, label(v));
            }
        });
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
                for (tab, label) in TABS {
                    ui.selectable_value(&mut self.tab, tab, label);
                }
            });
            ui.add_space(2.0);
        });
        let dirty = match self.synced() {
            Ok(c) => c != self.saved,
            Err(_) => true,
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
                    Tab::Presets => self.presets_tab(ui),
                    Tab::Models => self.models_tab(ui),
                    Tab::Conversion => self.conversion_tab(ui),
                    Tab::Apps => self.apps_tab(ui),
                    Tab::About => self.about_tab(ui),
                });
        });
    }
}
