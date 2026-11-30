//! The settings window: a sidebar of pages, each a column of cards.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText};
use prism_ai::{catalog, download};
use prism_config::{
    AppRule, CLOUD_PROVIDERS, Config, Output, PROFILE_OFF, PROVIDERS, Popup, Preset, Profile,
    lang_code, lang_from_code, paths, split_route,
};
use prism_core::{
    Detector, KoreanLayout, Lang, Langs, LatinLayout, Layouts, Learned, lexicon::Lexicon, romaji,
};

use crate::i18n::{t, tf};
use crate::keys;
use crate::theme::{self, card, divider, row, toggle};

#[derive(PartialEq, Clone, Copy)]
enum Page {
    General,
    Profiles,
    Presets,
    Models,
    Conversion,
    Apps,
    About,
}

const PAGES: [(Page, &str); 7] = [
    (Page::General, "General"),
    (Page::Profiles, "Profiles"),
    (Page::Presets, "Presets"),
    (Page::Models, "Models"),
    (Page::Conversion, "Auto-conversion"),
    (Page::Apps, "Apps"),
    (Page::About, "About"),
];

type ModelList = Result<Vec<String>, String>;
type ModelLists = Arc<Mutex<HashMap<String, ModelList>>>;

#[derive(Default)]
struct Download {
    done: u64,
    total: u64,
    error: Option<String>,
    finished: bool,
    cancel: bool,
}

pub struct Settings {
    page: Page,
    config: Config,
    saved: Config,
    status: String,
    learned: Learned,
    input_methods: Vec<String>,
    selected_profile: usize,
    selected_preset: usize,
    dictionary: String,
    extra_json: Vec<(String, String)>,
    downloads: Vec<(String, Arc<Mutex<Download>>)>,
    show_uncensored: bool,
    confirm_delete: Option<String>,
    models: ModelLists,
    never_convert: String,
    try_keys: String,
    new_snippet: (String, String),
    new_word: (String, Lang),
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

fn initial_page() -> Page {
    let wanted = std::env::var("PRISM_GUI_TAB")
        .unwrap_or_default()
        .to_lowercase();
    PAGES
        .iter()
        .find(|(_, label)| !wanted.is_empty() && label.to_lowercase().starts_with(&wanted))
        .map(|(page, _)| *page)
        .unwrap_or(Page::General)
}

fn lang_label(lang: Lang) -> &'static str {
    match lang {
        Lang::Latin => t("English"),
        Lang::Hangul => t("Korean"),
        Lang::Kana => t("Japanese"),
    }
}

impl Settings {
    pub fn new() -> Self {
        let (config, status) = match Config::load() {
            Ok(c) => (c, String::new()),
            Err(e) => (
                Config::default(),
                tf("Config error, showing defaults: {}", &e),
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
        Settings {
            page: initial_page(),
            never_convert: lines(&config.conversion.never_convert),
            dictionary: lines(&config.assistant.dictionary),
            selected_profile: config.profile_index(&config.profile).unwrap_or(0),
            saved: config.clone(),
            config,
            status,
            learned,
            input_methods: prism_config::fcitx_input_methods(),
            selected_preset: 0,
            try_keys: String::new(),
            new_snippet: Default::default(),
            new_word: (String::new(), Lang::Hangul),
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
                    .map_err(|e| format!("{provider} JSON: {e}"))?
            };
            if let Some(cloud) = c.providers.cloud_mut(provider) {
                cloud.extra = extra;
            }
        }
        let unique = |names: Vec<String>, what: &str| -> Result<(), String> {
            let mut seen = std::collections::HashSet::new();
            for name in names {
                let key = name.trim().to_lowercase();
                if key.is_empty() {
                    return Err(tf("Every {} needs a name.", t(what)));
                }
                if !seen.insert(key) {
                    return Err(tf("Two are named \"{}\".", name.trim()));
                }
            }
            Ok(())
        };
        unique(c.presets.iter().map(|p| p.name.clone()).collect(), "preset")?;
        unique(
            c.profiles.iter().map(|p| p.name.clone()).collect(),
            "profile",
        )?;
        if c.profiles
            .iter()
            .any(|p| p.name.trim().eq_ignore_ascii_case(PROFILE_OFF))
        {
            return Err(t("\"off\" is reserved; pick another profile name.").into());
        }
        Ok(c)
    }

    fn save(&mut self) {
        match self.synced().and_then(|c| c.save().map(|_| c)) {
            Ok(c) => {
                self.config = c.clone();
                self.saved = c;
                self.status = t("Saved").into();
            }
            Err(e) => self.status = tf("Not saved: {}", &e),
        }
    }

    fn save_learned(&mut self) {
        let _ = prism_config::write_private(
            &paths::learned_file(),
            self.learned.serialize().as_bytes(),
        );
    }

    /// Languages auto-conversion can use, from the fcitx5 profile.
    fn active_langs(&self) -> [(Lang, bool, &'static str); 3] {
        let has = |test: &dyn Fn(&str) -> bool| self.input_methods.iter().any(|n| test(n));
        [
            (
                Lang::Latin,
                has(&|n| n.starts_with("keyboard-")),
                "a keyboard layout",
            ),
            (Lang::Hangul, has(&|n| n == "hangul"), "fcitx5-hangul"),
            (Lang::Kana, has(&|n| n == "mozc"), "fcitx5-mozc"),
        ]
    }

    fn general_page(&mut self, ui: &mut egui::Ui) {
        theme::page_title(
            ui,
            t("General"),
            t("Prism Type fixes text typed in the wrong input mode and runs writing presets."),
        );
        card(ui, None, |ui| {
            row(
                ui,
                t("Enable Prism Type"),
                Some(t(
                    "Turns everything off inside fcitx5. Also in fcitx5's addon settings.",
                )),
                |ui| toggle(ui, &mut self.config.enabled),
            );
            divider(ui);
            let names: Vec<String> = self
                .config
                .profiles
                .iter()
                .map(|p| p.name.clone())
                .collect();
            row(
                ui,
                t("Profile"),
                Some(t("Used everywhere, unless an app has its own")),
                |ui| {
                    profile_combo(
                        ui,
                        "global-profile",
                        &mut self.config.profile,
                        &names,
                        false,
                    )
                },
            );
        });
        let enabled = self.config.enabled;
        ui.add_enabled_ui(enabled, |ui| {
            if let Some(p) = self.config.global_profile_mut() {
                card(ui, Some(t("Features in this profile")), |ui| {
                    row(
                        ui,
                        t("Writing assistant"),
                        Some(t("Presets on selected text, with hotkeys")),
                        |ui| toggle(ui, &mut p.assistant),
                    );
                    divider(ui);
                    row(
                        ui,
                        t("Auto-conversion"),
                        Some(t("Fix words typed in the wrong input mode")),
                        |ui| toggle(ui, &mut p.conversion),
                    );
                });
            }
        });
        let langs = self.active_langs();
        card(ui, Some(t("Languages")), |ui| {
            ui.label(
                RichText::new(t(
                    "Auto-conversion works between the input methods in your fcitx5 group. \
                     Languages without one are never loaded.",
                ))
                .weak()
                .small(),
            );
            ui.add_space(4.0);
            for (lang, on, needs) in langs {
                ui.horizontal(|ui| {
                    if on {
                        ui.colored_label(theme::success(ui), "●");
                        ui.label(lang_label(lang));
                        ui.label(RichText::new(t("in use")).weak());
                    } else {
                        ui.label(RichText::new("○").weak());
                        ui.label(lang_label(lang));
                        ui.label(RichText::new(tf("off: add {}", t(needs))).weak());
                    }
                });
            }
        });
        card(ui, Some(t("Appearance")), |ui| {
            row(
                ui,
                t("Language of this window"),
                Some(t("Applies after reopening the window")),
                |ui| {
                    let choices = [
                        ("auto", t("Automatic")),
                        ("en", "English"),
                        ("ko", "한국어"),
                    ];
                    let shown = choices
                        .iter()
                        .find(|(id, _)| *id == self.config.ui_language)
                        .map(|(_, l)| *l)
                        .unwrap_or(t("Automatic"));
                    egui::ComboBox::from_id_salt("ui-language")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            for (id, label) in choices {
                                ui.selectable_value(
                                    &mut self.config.ui_language,
                                    id.to_string(),
                                    label,
                                );
                            }
                        });
                },
            );
        });
    }

    fn profiles_page(&mut self, ui: &mut egui::Ui) {
        theme::page_title(
            ui,
            t("Profiles"),
            t(
                "A profile decides what Prism Type does. Pick one for everything, and others for single apps.",
            ),
        );
        let preset_names: Vec<String> =
            self.config.presets.iter().map(|p| p.name.clone()).collect();
        let profiles = &mut self.config.profiles;
        if profiles.is_empty() {
            profiles.push(Profile::default());
        }
        self.selected_profile = self.selected_profile.min(profiles.len() - 1);
        let mut renamed: Option<(String, String)> = None;
        let mut removed: Option<String> = None;
        card(ui, None, |ui| {
            ui.with_layout(theme::split_layout(ui, 620.0), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    for (i, p) in profiles.iter().enumerate() {
                        let text = if p.name.eq_ignore_ascii_case(&self.config.profile) {
                            format!("{}  ★", p.name)
                        } else {
                            p.name.clone()
                        };
                        if ui
                            .selectable_label(self.selected_profile == i, text)
                            .clicked()
                        {
                            self.selected_profile = i;
                        }
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(t("Add")).clicked() {
                            let mut p = profiles[self.selected_profile].clone();
                            p.name = tf("Profile {}", &(profiles.len() + 1).to_string());
                            profiles.push(p);
                            self.selected_profile = profiles.len() - 1;
                        }
                        if profiles.len() > 1 && ui.button(t("Remove")).clicked() {
                            removed = Some(profiles.remove(self.selected_profile).name);
                            self.selected_profile = self.selected_profile.saturating_sub(1);
                        }
                    });
                    ui.label(RichText::new(t("★ is used everywhere")).weak().small());
                });
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    let p = &mut profiles[self.selected_profile];
                    let before = p.name.clone();
                    row(ui, t("Name"), None, |ui| {
                        ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(200.0));
                    });
                    if p.name != before {
                        renamed = Some((before, p.name.clone()));
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new(t("Auto-conversion")).strong());
                    row(ui, t("On"), None, |ui| toggle(ui, &mut p.conversion));
                    ui.add_enabled_ui(p.conversion, |ui| {
                        row(
                            ui,
                            t("Convert while typing"),
                            Some(t("Before the word ends, once the other language is clear")),
                            |ui| toggle(ui, &mut p.midword),
                        );
                        if p.midword {
                            row(ui, t("Keys before converting mid-word"), None, |ui| {
                                ui.add(egui::Slider::new(&mut p.midword_min_keys, 2..=6));
                            });
                        }
                        row(ui, t("Convert when pressing Enter"), None, |ui| {
                            toggle(ui, &mut p.convert_on_enter)
                        });
                        row(
                            ui,
                            t("Leave code alone"),
                            Some(t("build.sh, v2, URLs")),
                            |ui| toggle(ui, &mut p.protect_code),
                        );
                        row(
                            ui,
                            t("Undo with the language key"),
                            Some(t(
                                "한/영 or your fcitx5 trigger key right after a conversion",
                            )),
                            |ui| toggle(ui, &mut p.undo_with_language_key),
                        );
                        row(ui, t("Expand snippets"), None, |ui| {
                            toggle(ui, &mut p.snippets)
                        });
                    });
                    divider(ui);
                    ui.label(RichText::new(t("Writing assistant")).strong());
                    row(ui, t("On"), None, |ui| toggle(ui, &mut p.assistant));
                    ui.add_enabled_ui(p.assistant, |ui| {
                        let mut all = p.presets.is_empty();
                        row(ui, t("Offer every preset"), None, |ui| {
                            if toggle(ui, &mut all).changed() {
                                p.presets = if all {
                                    Vec::new()
                                } else {
                                    preset_names.clone()
                                };
                            }
                        });
                        if !all {
                            ui.horizontal_wrapped(|ui| {
                                for name in &preset_names {
                                    let mut on =
                                        p.presets.iter().any(|x| x.eq_ignore_ascii_case(name));
                                    if ui.checkbox(&mut on, name).changed() {
                                        if on {
                                            p.presets.push(name.clone());
                                        } else {
                                            p.presets.retain(|x| !x.eq_ignore_ascii_case(name));
                                        }
                                    }
                                }
                            });
                        }
                    });
                });
            });
        });
        // Keep references to a renamed or removed profile working.
        if let Some((old, new)) = renamed {
            if self.config.profile.eq_ignore_ascii_case(&old) {
                self.config.profile = new.clone();
            }
            for r in &mut self.config.apps {
                if r.profile.eq_ignore_ascii_case(&old) {
                    r.profile = new.clone();
                }
            }
        }
        if let Some(old) = removed {
            if self.config.profile.eq_ignore_ascii_case(&old) {
                self.config.profile = self.config.profiles[0].name.clone();
            }
            self.config
                .apps
                .retain(|r| !r.profile.eq_ignore_ascii_case(&old));
        }
    }

    fn presets_page(&mut self, ui: &mut egui::Ui) {
        theme::page_title(
            ui,
            t("Presets"),
            t("A preset fills its prompt with your text and sends it to a model."),
        );
        let a = &mut self.config.assistant;
        card(ui, None, |ui| {
            row(
                ui,
                t("Palette shortcut"),
                Some(t("Lists the presets the app's profile offers")),
                |ui| keys::field(ui, "palette", &mut a.palette_hotkey),
            );
            divider(ui);
            row(
                ui,
                t("Show results"),
                Some(t(
                    "Next to the cursor uses the input method's candidate window",
                )),
                |ui| {
                    ui.radio_value(&mut a.popup, Popup::Window, t("In a window"));
                    ui.radio_value(&mut a.popup, Popup::Panel, t("Next to the cursor"));
                },
            );
            divider(ui);
            row(
                ui,
                t("Your language"),
                Some(&tf(
                    "For explanations and translations. Now {}",
                    &a.your_language(),
                )),
                |ui| {
                    ui.add(egui::TextEdit::singleline(&mut a.language).desired_width(110.0))
                        .on_hover_text(t("A name or code such as ko, ja, en, or auto"));
                },
            );
            divider(ui);
            let target = a.target_language(Some(&a.your_language()));
            row(
                ui,
                t("Translate your language to"),
                Some(&tf("Now {}", &target)),
                |ui| {
                    ui.add(egui::TextEdit::singleline(&mut a.translate_to).desired_width(110.0));
                },
            );
        });

        let models = Arc::clone(&self.models);
        let defaults = provider_defaults(&self.config);
        let presets = &mut self.config.presets;
        if self.selected_preset >= presets.len() {
            self.selected_preset = presets.len().saturating_sub(1);
        }
        card(ui, Some(t("Your presets")), |ui| {
            ui.with_layout(theme::split_layout(ui, 620.0), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    let mut swap = None;
                    for (i, p) in presets.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let mut item = ui.selectable_label(self.selected_preset == i, &p.name);
                            if !p.hotkey.is_empty() {
                                item = item.on_hover_text(&p.hotkey);
                            }
                            if item.clicked() {
                                self.selected_preset = i;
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
                        if self.selected_preset == a {
                            self.selected_preset = b;
                        }
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(t("Add")).clicked() {
                            presets.push(Preset {
                                name: tf("Preset {}", &(presets.len() + 1).to_string()),
                                prompt: "Improve the text below. Reply with the result only.\n\n\
                                         <text>\n{{text}}\n</text>"
                                    .into(),
                                output: Output::Replace,
                                hotkey: String::new(),
                                route: String::new(),
                            });
                            self.selected_preset = presets.len() - 1;
                        }
                        if !presets.is_empty() && ui.button(t("Duplicate")).clicked() {
                            let mut copy = presets[self.selected_preset].clone();
                            copy.name = tf("{} copy", &copy.name);
                            copy.hotkey.clear();
                            presets.insert(self.selected_preset + 1, copy);
                            self.selected_preset += 1;
                        }
                        if !presets.is_empty() && ui.button(t("Remove")).clicked() {
                            presets.remove(self.selected_preset);
                            self.selected_preset = self.selected_preset.saturating_sub(1);
                        }
                    });
                    if ui.small_button(t("Restore defaults")).clicked() {
                        *presets = prism_config::default_presets();
                        self.selected_preset = 0;
                    }
                });
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    let Some(p) = presets.get_mut(self.selected_preset) else {
                        ui.label(RichText::new(t("No presets")).weak());
                        return;
                    };
                    egui::Grid::new("preset").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label(t("Name"));
                        ui.text_edit_singleline(&mut p.name);
                        ui.end_row();
                        ui.label(t("Result"));
                        egui::ComboBox::from_id_salt("output")
                            .selected_text(t(p.output.label()))
                            .show_ui(ui, |ui| {
                                for o in Output::ALL {
                                    ui.selectable_value(&mut p.output, o, t(o.label()));
                                }
                            });
                        ui.end_row();
                        ui.label(t("Shortcut"));
                        keys::field(ui, ("preset", self.selected_preset), &mut p.hotkey);
                        ui.end_row();
                        ui.label(t("Model"));
                        route_picker(ui, "preset-route", &mut p.route, true, &models, &defaults);
                        ui.end_row();
                    });
                    ui.add_space(4.0);
                    ui.label(t("Prompt"));
                    ui.add(
                        egui::TextEdit::multiline(&mut p.prompt)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(8),
                    );
                    ui.label(
                        RichText::new(t(
                            "Placeholders: {{text}}, {{language}} (of the text), {{your_language}}, \
                             {{target_language}}",
                        ))
                        .weak()
                        .small(),
                    );
                });
            });
        });

        card(ui, Some(t("Never change these terms")), |ui| {
            ui.label(
                RichText::new(t("One per line, such as product names"))
                    .weak()
                    .small(),
            );
            ui.add(
                egui::TextEdit::multiline(&mut self.dictionary)
                    .desired_width(f32::INFINITY)
                    .desired_rows(3),
            );
        });

        egui::CollapsingHeader::new(t("Advanced")).show(ui, |ui| {
            let a = &mut self.config.assistant;
            card(ui, None, |ui| {
                ui.label(t("System prompt, sent with every request"));
                ui.add(
                    egui::TextEdit::multiline(&mut a.system_prompt)
                        .desired_width(f32::INFINITY)
                        .desired_rows(2),
                );
                ui.add_space(6.0);
                ui.label(t(
                    "Explain changes ({{original}} is the text before the change)",
                ));
                ui.add(
                    egui::TextEdit::multiline(&mut a.explain_changes_prompt)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(4),
                );
            });
        });
    }

    fn models_page(&mut self, ui: &mut egui::Ui) {
        theme::page_title(
            ui,
            t("Models"),
            t(
                "Local models run offline. Cloud providers are used only by presets you route to them.",
            ),
        );
        let models = Arc::clone(&self.models);
        let defaults = provider_defaults(&self.config);
        card(ui, None, |ui| {
            row(ui, t("Default model for presets"), None, |ui| {
                route_picker(
                    ui,
                    "default-route",
                    &mut self.config.assistant.default_route,
                    false,
                    &models,
                    &defaults,
                );
            });
        });

        let selected_uncensored =
            catalog::find(&self.config.providers.local.model).is_some_and(|m| m.uncensored);
        card(ui, Some(t("Local models")), |ui| {
            ui.label(
                RichText::new(tf(
                    "Downloaded once from Hugging Face into {}",
                    &paths::models_dir().display().to_string(),
                ))
                .weak()
                .small(),
            );
            row(
                ui,
                t("Show uncensored models"),
                Some(t(
                    "Abliterated Gemma 4 builds by huihui-ai, with refusals removed",
                )),
                |ui| toggle(ui, &mut self.show_uncensored),
            );
            divider(ui);
            self.model_table(ui, self.show_uncensored || selected_uncensored);
            let local = &mut self.config.providers.local;
            egui::CollapsingHeader::new(t("llama.cpp server")).show(ui, |ui| {
                egui::Grid::new("local")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label(t("Server program"));
                        ui.text_edit_singleline(&mut local.server);
                        ui.end_row();
                        ui.label(t("Context size"));
                        ui.add(
                            egui::DragValue::new(&mut local.context)
                                .range(512..=131072)
                                .speed(256),
                        );
                        ui.end_row();
                        ui.label(t("GPU layers"));
                        ui.add(egui::DragValue::new(&mut local.gpu_layers).range(0..=999));
                        ui.end_row();
                        ui.label(t("Threads (0 = automatic)"));
                        ui.add(egui::DragValue::new(&mut local.threads).range(0..=256));
                        ui.end_row();
                        ui.label(t("Unload after idle (minutes)"));
                        ui.add(
                            egui::DragValue::new(&mut local.unload_after_minutes).range(0..=1440),
                        );
                        ui.end_row();
                        ui.label(t("Extra arguments"));
                        let mut args = local.extra_args.join(" ");
                        if ui.text_edit_singleline(&mut args).changed() {
                            local.extra_args =
                                args.split_whitespace().map(str::to_string).collect();
                        }
                        ui.end_row();
                    });
            });
        });

        ui.add_space(4.0);
        ui.label(RichText::new(t("Cloud providers")).strong().size(15.5));
        let snapshot = self.synced().unwrap_or_else(|_| self.config.clone());
        for (i, name) in CLOUD_PROVIDERS.into_iter().enumerate() {
            let Some(cloud) = self.config.providers.cloud_mut(name) else {
                continue;
            };
            let state = match (cloud.key().is_some(), cloud.model.is_empty()) {
                (false, _) => String::new(),
                (true, true) => format!("  · {}", t("pick a model")),
                (true, false) => format!("  · {}", cloud.model),
            };
            card(ui, None, |ui| {
                egui::CollapsingHeader::new(RichText::new(format!("{name}{state}")).strong())
                    .id_salt(name)
                    .show(ui, |ui| {
                        egui::Grid::new(("cloud", name))
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(t("API key"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut cloud.api_key)
                                        .password(true)
                                        .hint_text(tf("or set ${}", &cloud.api_key_env)),
                                );
                                ui.end_row();
                                ui.label(t("Base URL"));
                                ui.text_edit_singleline(&mut cloud.base_url);
                                ui.end_row();
                                ui.label(t("Model"));
                                ui.horizontal(|ui| {
                                    let list = models.lock().unwrap().get(name).cloned();
                                    let ids = list.as_ref().and_then(|l| l.as_ref().ok());
                                    let shown = if cloud.model.is_empty() {
                                        t("None").to_string()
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
                                                ui.label(
                                                    RichText::new(t("Fetch the list first."))
                                                        .weak(),
                                                );
                                            }
                                        });
                                    let fetch = ui
                                        .add_enabled(
                                            cloud.key().is_some(),
                                            egui::Button::new(t("Fetch models")),
                                        )
                                        .on_disabled_hover_text(t("Enter an API key first"));
                                    if fetch.clicked() {
                                        fetch_models(&models, &snapshot, name, ui.ctx());
                                    }
                                });
                                ui.end_row();
                                ui.label(t("Extra request JSON"));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.extra_json[i].1)
                                        .hint_text(r#"{"reasoning_effort":"low"}"#),
                                );
                                ui.end_row();
                            });
                        if let Some(Err(e)) = models.lock().unwrap().get(name) {
                            ui.colored_label(theme::error(ui), e);
                        }
                    });
            });
        }

        let a = &mut self.config.assistant;
        card(ui, Some(t("Generation")), |ui| {
            row(
                ui,
                t("Strict reply format"),
                Some(t(
                    "Models must answer as JSON, so a confused model can't add chatter. Turn off for models that reject it.",
                )),
                |ui| toggle(ui, &mut a.structured_output),
            );
            divider(ui);
            row(ui, t("Temperature"), None, |ui| {
                ui.add(egui::Slider::new(&mut a.temperature, 0.0..=1.5));
            });
            divider(ui);
            row(ui, t("Max output tokens"), None, |ui| {
                ui.add(egui::DragValue::new(&mut a.max_output_tokens).range(64..=32768));
            });
            divider(ui);
            row(ui, t("Max input characters"), None, |ui| {
                ui.add(egui::DragValue::new(&mut a.max_input_chars).range(100..=200_000));
            });
            divider(ui);
            row(
                ui,
                t("Stop the background service after idle (minutes)"),
                Some(t("0 keeps it running")),
                |ui| {
                    ui.add(egui::DragValue::new(&mut a.idle_exit_minutes).range(0..=1440));
                },
            );
        });
    }

    /// Every catalog model with its state and actions.
    fn model_table(&mut self, ui: &mut egui::Ui, uncensored: bool) {
        self.downloads
            .retain(|(_, d)| !d.lock().is_ok_and(|d| d.finished && d.error.is_none()));
        egui::ScrollArea::horizontal()
            .id_salt("models-scroll")
            .show(ui, |ui| {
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
                            ui.label(RichText::new(catalog::human_size(m.bytes)).weak());
                            let state = self
                                .downloads
                                .iter()
                                .find(|(id, _)| id == m.id)
                                .map(|(_, s)| Arc::clone(s));
                            match state {
                                Some(state) => {
                                    let mut s = state.lock().unwrap();
                                    if let Some(e) = s.error.clone() {
                                        ui.colored_label(theme::error(ui), e);
                                        if ui.button(t("Retry")).clicked() {
                                            drop(s);
                                            self.downloads.retain(|(id, _)| id != m.id);
                                            self.start_download(m, ui.ctx());
                                        }
                                    } else {
                                        let fraction = s.done as f32 / s.total.max(1) as f32;
                                        ui.add(
                                            egui::ProgressBar::new(fraction)
                                                .show_percentage()
                                                .desired_width(160.0),
                                        );
                                        if ui.button(t("Cancel")).clicked() {
                                            s.cancel = true;
                                        }
                                        ui.ctx().request_repaint_after(
                                            std::time::Duration::from_millis(250),
                                        );
                                    }
                                }
                                None if installed => {
                                    ui.colored_label(theme::success(ui), t("Downloaded"));
                                    if self.confirm_delete.as_deref() == Some(m.id) {
                                        ui.horizontal(|ui| {
                                            if ui.button(t("Really delete")).clicked() {
                                                if let Err(e) = download::remove(m) {
                                                    self.status = e;
                                                }
                                                self.confirm_delete = None;
                                            }
                                            if ui.button(t("Keep")).clicked() {
                                                self.confirm_delete = None;
                                            }
                                        });
                                    } else if ui.button(t("Delete")).clicked() {
                                        self.confirm_delete = Some(m.id.to_string());
                                    }
                                }
                                None => {
                                    let partial = m.partial_bytes();
                                    if partial > 0 {
                                        ui.label(
                                            RichText::new(tf(
                                                "{} so far",
                                                &catalog::human_size(partial),
                                            ))
                                            .weak(),
                                        );
                                    } else {
                                        ui.label("");
                                    }
                                    let label = if partial > 0 {
                                        t("Resume")
                                    } else {
                                        t("Download")
                                    };
                                    if ui.button(label).clicked() {
                                        self.start_download(m, ui.ctx());
                                    }
                                }
                            }
                            ui.end_row();
                        }
                    });
            });
        if !catalog::MODELS
            .iter()
            .any(|m| m.id == self.config.providers.local.model)
        {
            ui.label(
                RichText::new(tf(
                    "Using a custom file: {}",
                    &self.config.providers.local.model,
                ))
                .weak(),
            );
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
                Err(_) if s.cancel => Some(t("Paused. Resume later.").into()),
                other => other.err(),
            };
            ctx.request_repaint();
        });
    }

    fn conversion_page(&mut self, ui: &mut egui::Ui) {
        theme::page_title(
            ui,
            t("Auto-conversion"),
            t(
                "Words typed in the wrong input mode are fixed as you type. Profiles decide where it runs and how.",
            ),
        );
        let c = &mut self.config.conversion;
        card(ui, None, |ui| {
            row(ui, t("Pause/resume shortcut"), None, |ui| {
                keys::field(ui, "toggle", &mut c.toggle_hotkey)
            });
            divider(ui);
            row(ui, t("Undos before a word is left alone"), None, |ui| {
                ui.add(egui::Slider::new(&mut c.learn_after_reverts, 1..=10));
            });
        });
        card(ui, Some(t("Keyboard layouts")), |ui| {
            row(ui, t("English layout"), None, |ui| {
                layout_combo(
                    ui,
                    "latin",
                    &mut c.latin_layout,
                    LatinLayout::ALL.iter().map(|l| (l.id(), l.label())),
                )
            });
            divider(ui);
            row(ui, t("Korean layout"), None, |ui| {
                layout_combo(
                    ui,
                    "korean",
                    &mut c.korean_layout,
                    KoreanLayout::ALL.iter().map(|l| (l.id(), l.label())),
                )
            });
            ui.label(
                RichText::new(t("Japanese uses romaji on the English layout."))
                    .weak()
                    .small(),
            );
        });

        self.words_card(ui);

        card(ui, Some(t("Try it")), |ui| {
            ui.label(
                RichText::new(t("Type keys as if in English mode"))
                    .weak()
                    .small(),
            );
            ui.add(egui::TextEdit::singleline(&mut self.try_keys).desired_width(f32::INFINITY));
            if !self.try_keys.is_empty() {
                let layouts = Layouts {
                    latin: LatinLayout::from_id(&self.config.conversion.latin_layout)
                        .unwrap_or(LatinLayout::Qwerty),
                    korean: KoreanLayout::from_id(&self.config.conversion.korean_layout)
                        .unwrap_or_else(prism_config::fcitx_hangul_layout),
                };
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
                ui.label(RichText::new(out.join(" ")).strong().size(17.0));
            }
        });

        let s = &mut self.config.snippets;
        card(ui, Some(t("Snippets")), |ui| {
            ui.label(
                RichText::new(tf(
                    "Type {}name then space. Profiles turn them on or off.",
                    &s.prefix,
                ))
                .weak()
                .small(),
            );
            row(ui, t("Prefix"), None, |ui| {
                ui.add(egui::TextEdit::singleline(&mut s.prefix).desired_width(30.0));
            });
            divider(ui);
            let mut remove = None;
            let prefix = s.prefix.clone();
            for (name, text) in s.items.iter_mut() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{prefix}{name}")).monospace());
                    ui.text_edit_singleline(text);
                    if ui.small_button(t("Remove")).clicked() {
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
                        .hint_text(t("name"))
                        .desired_width(90.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_snippet.1).hint_text(t("expansion")),
                );
                if ui.button(t("Add")).clicked() && !self.new_snippet.0.trim().is_empty() {
                    let (name, text) = std::mem::take(&mut self.new_snippet);
                    s.items.insert(name.trim().to_string(), text);
                }
            });
        });
    }

    /// Learned words: ones you added with a language, and ones you undid.
    fn words_card(&mut self, ui: &mut egui::Ui) {
        card(ui, Some(t("Learned words")), |ui| {
            ui.label(
                RichText::new(t(
                    "Words you add win when a word reads well in two languages, unless the \
                     words before or after it clearly say otherwise.",
                ))
                .weak()
                .small(),
            );
            ui.add_space(4.0);
            let words = &mut self.config.conversion.words;
            let mut remove = None;
            for (word, lang) in words.iter_mut() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(word.as_str()).strong());
                    ui.label("→");
                    let mut chosen = lang_from_code(lang).unwrap_or(Lang::Latin);
                    egui::ComboBox::from_id_salt(("word", word.as_str()))
                        .selected_text(lang_label(chosen))
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            for l in Lang::ALL {
                                ui.selectable_value(&mut chosen, l, lang_label(l));
                            }
                        });
                    *lang = lang_code(chosen).to_string();
                    if ui.small_button(t("Remove")).clicked() {
                        remove = Some(word.clone());
                    }
                });
            }
            if let Some(word) = remove {
                words.remove(&word);
            }
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_word.0)
                        .hint_text(t("word, e.g. 뜸 or github"))
                        .desired_width(180.0),
                );
                egui::ComboBox::from_id_salt("new-word-lang")
                    .selected_text(lang_label(self.new_word.1))
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for l in Lang::ALL {
                            ui.selectable_value(&mut self.new_word.1, l, lang_label(l));
                        }
                    });
                let word = self.new_word.0.trim().to_string();
                if ui
                    .add_enabled(!word.is_empty(), egui::Button::new(t("Add")))
                    .clicked()
                {
                    words.insert(word, lang_code(self.new_word.1).to_string());
                    self.new_word.0.clear();
                }
            });
            ui.label(
                RichText::new(t(
                    "Write the word the way it should end up: 뜸, github, ありがとう.",
                ))
                .weak()
                .small(),
            );
            ui.add_space(8.0);
            let threshold = self.config.conversion.learn_after_reverts;
            let mut undone: Vec<(String, u32)> = self
                .learned
                .iter()
                .filter(|(_, n)| *n >= threshold)
                .map(|(k, n)| (k.to_string(), n))
                .collect();
            undone.sort();
            egui::CollapsingHeader::new(tf(
                "Left alone after undos ({})",
                &undone.len().to_string(),
            ))
            .show(ui, |ui| {
                let mut remove = None;
                for (keys, count) in undone {
                    ui.horizontal(|ui| {
                        let hangul = KoreanLayout::Dubeolsik.compose(&keys).text;
                        ui.label(RichText::new(&keys).monospace());
                        ui.label(RichText::new(format!("{hangul}  ×{count}")).weak());
                        if ui.small_button(t("Remove")).clicked() {
                            remove = Some(keys.clone());
                        }
                    });
                }
                if let Some(keys) = remove {
                    self.learned.remove(&keys);
                    self.save_learned();
                }
            });
            ui.add_space(4.0);
            ui.label(t("Never convert these words"));
            ui.add(
                egui::TextEdit::multiline(&mut self.never_convert)
                    .hint_text(t("One per line"))
                    .desired_width(f32::INFINITY)
                    .desired_rows(2),
            );
        });
    }

    fn apps_page(&mut self, ui: &mut egui::Ui) {
        theme::page_title(
            ui,
            t("Apps"),
            t("Matching programs use their own profile, or nothing at all."),
        );
        let names: Vec<String> = self
            .config
            .profiles
            .iter()
            .map(|p| p.name.clone())
            .collect();
        card(ui, None, |ui| {
            ui.label(
                RichText::new(t(
                    "Programs are matched by the name fcitx5 reports, as a regular expression \
                     over the whole name, ignoring case: firefox, org\\.gnome\\..*, code|codium. \
                     Some Wayland apps report no name; for those, the global profile applies.",
                ))
                .weak()
                .small(),
            );
            ui.add_space(6.0);
            let mut remove = None;
            egui::ScrollArea::horizontal()
                .id_salt("apps-scroll")
                .show(ui, |ui| {
                    egui::Grid::new("apps")
                        .num_columns(3)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new(t("Program")).strong());
                            ui.label(RichText::new(t("Profile")).strong());
                            ui.label("");
                            ui.end_row();
                            for (i, rule) in self.config.apps.iter_mut().enumerate() {
                                ui.vertical(|ui| {
                                    ui.add_sized(
                                        [260.0, 24.0],
                                        egui::TextEdit::singleline(&mut rule.program)
                                            .hint_text(t("program or pattern")),
                                    );
                                    if let Some(e) = prism_config::app_pattern_error(&rule.program)
                                    {
                                        ui.colored_label(
                                            theme::error(ui),
                                            t("Not a valid pattern; matching the exact name"),
                                        )
                                        .on_hover_text(e);
                                    }
                                });
                                profile_combo(ui, ("app", i), &mut rule.profile, &names, true);
                                if ui.small_button(t("Remove")).clicked() {
                                    remove = Some(i);
                                }
                                ui.end_row();
                            }
                        });
                });
            if let Some(i) = remove {
                self.config.apps.remove(i);
            }
            if ui.button(t("Add program")).clicked() {
                self.config.apps.push(AppRule {
                    program: String::new(),
                    profile: PROFILE_OFF.into(),
                });
            }
        });
    }

    fn about_page(&mut self, ui: &mut egui::Ui) {
        theme::page_title(ui, &format!("Prism Type {}", env!("CARGO_PKG_VERSION")), "");
        card(ui, None, |ui| {
            ui.label(t("Free and open source under the MIT license."));
            ui.label(t(
                "Conversion and local models run entirely on this computer. Nothing is collected.",
            ));
        });
        card(ui, Some(t("Files")), |ui| {
            egui::Grid::new("paths")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    for (label, path) in [
                        (t("Settings"), paths::config_file()),
                        (t("Data"), paths::data_dir()),
                        (t("Models"), paths::models_dir()),
                        (t("Runtime"), paths::runtime_dir()),
                    ] {
                        ui.label(label);
                        ui.label(
                            RichText::new(path.display().to_string())
                                .monospace()
                                .small(),
                        );
                        ui.end_row();
                    }
                });
        });
        card(ui, Some(t("Remove everything")), |ui| {
            ui.label(t(
                "Deletes settings, learned words, and downloaded models. Program files are \
                 removed by your package manager or `prism-type uninstall`.",
            ));
            ui.checkbox(&mut self.purge_confirm, t("I understand"));
            let button = egui::Button::new(
                RichText::new(t("Delete all Prism Type data")).color(Color32::WHITE),
            )
            .fill(theme::error(ui));
            if ui.add_enabled(self.purge_confirm, button).clicked() {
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
                    t("All data deleted.").into()
                } else {
                    errors.join("; ")
                };
                self.config = Config::default();
                self.saved = self.config.clone();
                self.learned = Learned::default();
                self.purge_confirm = false;
            }
        });
    }
}

/// Picks a profile by name; with `allow_off`, also "Off".
fn profile_combo(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    names: &[String],
    allow_off: bool,
) {
    let off = value.eq_ignore_ascii_case(PROFILE_OFF);
    let shown = if off {
        t("Off").to_string()
    } else {
        value.clone()
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .width(160.0)
        .show_ui(ui, |ui| {
            if allow_off {
                ui.selectable_value(value, PROFILE_OFF.to_string(), t("Off"));
            }
            for name in names {
                ui.selectable_value(value, name.clone(), name);
            }
        });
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
    let model_width = (ui.available_width() - 130.0).clamp(140.0, 240.0);
    ui.horizontal_wrapped(|ui| {
        let shown = if provider.is_empty() {
            t("Default").to_string()
        } else {
            provider.clone()
        };
        egui::ComboBox::from_id_salt((id, "provider"))
            .selected_text(shown)
            .width(110.0)
            .show_ui(ui, |ui| {
                if allow_default {
                    ui.selectable_value(&mut provider, String::new(), t("Default"));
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
            t("no model chosen").to_string()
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
        let provider_model = tf("Provider's model ({})", &fallback);
        let shown = if model.is_empty() {
            provider_model.clone()
        } else {
            model.clone()
        };
        egui::ComboBox::from_id_salt((id, "model"))
            .selected_text(shown)
            .width(model_width)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut model, String::new(), provider_model);
                for c in &choices {
                    ui.selectable_value(&mut model, c.clone(), c);
                }
                if choices.is_empty() && provider != "local" {
                    ui.label(RichText::new(t("Fetch models in Models for more.")).weak());
                }
            });
    });
    *route = if model.trim().is_empty() {
        provider
    } else {
        format!("{provider}:{}", model.trim())
    };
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
        .unwrap_or(t("Automatic (from fcitx5)"));
    egui::ComboBox::from_id_salt(id)
        .selected_text(current)
        .width(220.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(value, "auto".to_string(), t("Automatic (from fcitx5)"));
            for (i, label) in options {
                ui.selectable_value(value, i.to_string(), label);
            }
        });
}

impl eframe::App for Settings {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let dirty = match self.synced() {
            Ok(c) => c != self.saved,
            Err(_) => true,
        };
        let fill = theme::sidebar_fill(ui);
        if ui.available_width() >= 760.0 {
            egui::Panel::left("nav")
                .exact_size(200.0)
                .resizable(false)
                .frame(
                    egui::Frame::new()
                        .fill(fill)
                        .inner_margin(egui::Margin::symmetric(12, 16)),
                )
                .show(ui, |ui| {
                    ui.label(RichText::new("Prism Type").strong().size(18.0));
                    ui.add_space(14.0);
                    for (page, label) in PAGES {
                        let selected = self.page == page;
                        let text = RichText::new(t(label)).size(15.0);
                        let button = egui::Button::new(if selected { text.strong() } else { text })
                            .selected(selected)
                            .frame(selected)
                            .min_size(egui::vec2(ui.available_width(), 34.0));
                        if ui.add(button).clicked() {
                            self.page = page;
                        }
                    }
                });
        } else {
            // Narrow windows: the pages become a wrapping row at the top.
            egui::Panel::top("nav")
                .frame(
                    egui::Frame::new()
                        .fill(fill)
                        .inner_margin(egui::Margin::symmetric(10, 8)),
                )
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (page, label) in PAGES {
                            let selected = self.page == page;
                            let button = egui::Button::new(t(label))
                                .selected(selected)
                                .frame(selected);
                            if ui.add(button).clicked() {
                                self.page = page;
                            }
                        }
                    });
                });
        }
        if dirty || !self.status.is_empty() {
            egui::Panel::bottom("save")
                .frame(
                    egui::Frame::new()
                        .fill(fill)
                        .inner_margin(egui::Margin::symmetric(16, 10)),
                )
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if dirty {
                            ui.label(t("Unsaved changes"));
                        }
                        ui.label(RichText::new(&self.status).weak());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let save_key = ui
                                .ctx()
                                .input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S));
                            let save = egui::Button::new(
                                RichText::new(format!("{}  Ctrl+S", t("Save")))
                                    .color(Color32::WHITE),
                            )
                            .fill(theme::accent(ui));
                            if ui.add_enabled(dirty, save).clicked() || (save_key && dirty) {
                                self.save();
                            }
                            if ui
                                .add_enabled(dirty, egui::Button::new(t("Revert")))
                                .clicked()
                            {
                                *self = Settings {
                                    page: self.page,
                                    ..Settings::new()
                                };
                            }
                        });
                    });
                });
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(if ui.available_width() < 560.0 {
                        egui::Margin::symmetric(10, 10)
                    } else {
                        egui::Margin::symmetric(24, 16)
                    }),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width().min(880.0));
                        match self.page {
                            Page::General => self.general_page(ui),
                            Page::Profiles => self.profiles_page(ui),
                            Page::Presets => self.presets_page(ui),
                            Page::Models => self.models_page(ui),
                            Page::Conversion => self.conversion_page(ui),
                            Page::Apps => self.apps_page(ui),
                            Page::About => self.about_page(ui),
                        }
                    });
            });
    }
}
