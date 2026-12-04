//! The settings window. Everything Prism Type does lives in a profile; the
//! sidebar lists the profiles, and the selected one opens into its parts.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText, Sense};
use prism_ai::{catalog, download};
use prism_config::{
    AppRule, Assistant, CLOUD_PROVIDERS, Config, Output, PROFILE_OFF, PROVIDERS, Popup, Preset,
    Profile, lang_code, lang_from_code, paths, split_route,
};
use prism_core::{
    Detector, KoreanLayout, Lang, Langs, LatinLayout, Layouts, Learned, TypedWords,
    lexicon::Lexicon, romaji,
};

use crate::i18n::{t, tf};
use crate::keys;
use crate::theme::{self, card, divider, row, toggle};

/// A part of a profile. The overview is the profile's own page.
#[derive(PartialEq, Clone, Copy)]
enum Part {
    Overview,
    Ai,
    Conversion,
    Snippets,
    Prediction,
}

/// Feature pages under a profile, shown while their feature is on.
const PARTS: [(Part, &str); 4] = [
    (Part::Ai, "AI"),
    (Part::Conversion, "Auto-conversion"),
    (Part::Snippets, "Snippets"),
    (Part::Prediction, "Word suggestions"),
];

impl Part {
    fn shown(self, profile: &Profile) -> bool {
        match self {
            Part::Overview => true,
            Part::Ai => profile.assistant.enabled,
            Part::Conversion => profile.conversion.enabled,
            Part::Snippets => profile.snippets.enabled,
            Part::Prediction => profile.prediction.enabled,
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Page {
    General,
    Profile(Part),
    Apps,
    About,
}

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
    profile: usize,
    config: Config,
    saved: Config,
    status: String,
    learned: Learned,
    typed: TypedWords,
    input_methods: Vec<String>,
    selected_preset: usize,
    extra_json: Vec<(String, String)>,
    downloads: Vec<(String, Arc<Mutex<Download>>)>,
    confirm_delete: Option<String>,
    models: ModelLists,
    try_keys: String,
    new_snippet: (String, String),
    new_word: (String, Lang),
    new_typed: (String, Lang),
    purge_confirm: bool,
    /// Learned word pairs as (previous, next, count), read when shown.
    pairs: Option<Vec<(String, String, u32)>>,
    /// A model link being typed, and why the last one didn't work.
    model_link: String,
    link_error: Option<String>,
}

/// Learned word pairs from `pairs.tsv`, most used first.
fn read_pairs() -> Vec<(String, String, u32)> {
    let text = std::fs::read_to_string(paths::word_pairs_file()).unwrap_or_default();
    let mut pairs: Vec<(String, String, u32)> = text
        .lines()
        .filter_map(|line| {
            let mut f = line.split('\t');
            Some((
                f.next()?.to_string(),
                f.next()?.to_string(),
                f.next()?.trim().parse().ok()?,
            ))
        })
        .collect();
    pairs.sort_by_key(|p| std::cmp::Reverse(p.2));
    pairs
}

fn write_pairs(pairs: &[(String, String, u32)]) {
    let text: String = pairs
        .iter()
        .map(|(p, n, c)| format!("{p}\t{n}\t{c}\n"))
        .collect();
    let _ = prism_config::write_private(&paths::word_pairs_file(), text.as_bytes());
}

/// A multi-line list editor. Empty lines are kept while typing and dropped on save.
fn lines_editor(ui: &mut egui::Ui, list: &mut Vec<String>, rows: usize, hint: &str) {
    let mut text = list.join("\n");
    let edit = egui::TextEdit::multiline(&mut text)
        .hint_text(hint)
        .desired_width(f32::INFINITY)
        .desired_rows(rows);
    if ui.add(edit).changed() {
        *list = text.split('\n').map(str::to_string).collect();
    }
}

fn clean_lines(list: &mut Vec<String>) {
    list.retain(|l| !l.trim().is_empty());
    for l in list.iter_mut() {
        *l = l.trim().to_string();
    }
}

fn initial_page() -> Page {
    let wanted = std::env::var("PRISM_GUI_TAB")
        .unwrap_or_default()
        .to_lowercase();
    match wanted.as_str() {
        "features" | "profile" | "profiles" => Page::Profile(Part::Overview),
        "ai" | "presets" | "models" => Page::Profile(Part::Ai),
        "conversion" | "auto" => Page::Profile(Part::Conversion),
        "snippets" => Page::Profile(Part::Snippets),
        "suggestions" | "prediction" => Page::Profile(Part::Prediction),
        "apps" => Page::Apps,
        "about" => Page::About,
        _ => Page::General,
    }
}

fn lang_label(lang: Lang) -> &'static str {
    match lang {
        Lang::Latin => t("English"),
        Lang::Hangul => t("Korean"),
        Lang::Kana => t("Japanese"),
    }
}

/// A sidebar entry in the style of shadcn/ui: a neutral highlight when
/// selected or hovered, with sub-items indented.
fn nav_item(ui: &mut egui::Ui, text: &str, selected: bool, indent: f32, strong: bool) -> bool {
    let height = 34.0;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let ink = visuals.strong_text_color();
        let sub = indent > 0.0;
        // Sub-items are indented under their profile.
        let item = if sub {
            egui::Rect::from_min_max(
                rect.min + egui::vec2(14.0, 1.0),
                rect.max - egui::vec2(0.0, 1.0),
            )
        } else {
            rect
        };
        let fill = if selected {
            ink.gamma_multiply(if visuals.dark_mode { 0.12 } else { 0.08 })
        } else if response.hovered() {
            ink.gamma_multiply(if visuals.dark_mode { 0.07 } else { 0.05 })
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(item, 6.0, fill);
        let color = if selected || strong {
            ink
        } else {
            visuals.text_color()
        };
        let font = egui::FontId::proportional(if sub { 14.0 } else { 15.0 });
        let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
        let pos = egui::pos2(item.left() + 10.0, item.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley, color);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// A muted group heading in the sidebar.
fn nav_group(ui: &mut egui::Ui, text: &str) {
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(RichText::new(text).weak().size(12.0));
    });
    ui.add_space(4.0);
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
        let typed = TypedWords::parse(
            &std::fs::read_to_string(paths::typed_words_file()).unwrap_or_default(),
        );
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
            profile: config.profile_index(&config.profile).unwrap_or(0),
            saved: config.clone(),
            config,
            status,
            learned,
            typed,
            input_methods: prism_config::fcitx_input_methods(),
            selected_preset: 0,
            try_keys: String::new(),
            new_snippet: Default::default(),
            new_word: (String::new(), Lang::Hangul),
            new_typed: (String::new(), Lang::Hangul),
            extra_json,
            downloads: Vec::new(),
            confirm_delete: None,
            models: Default::default(),
            purge_confirm: false,
            pairs: None,
            model_link: String::new(),
            link_error: None,
        }
    }

    /// The config as it would be saved, or why it can't be.
    fn synced(&self) -> Result<Config, String> {
        let mut c = self.config.clone();
        for p in &mut c.profiles {
            clean_lines(&mut p.conversion.never_convert);
            clean_lines(&mut p.assistant.dictionary);
        }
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
        unique(
            c.profiles.iter().map(|p| p.name.clone()).collect(),
            "profile",
        )?;
        for p in &c.profiles {
            unique(p.presets.iter().map(|x| x.name.clone()).collect(), "preset")?;
        }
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

    fn add_profile(&mut self) {
        let base = self
            .config
            .profiles
            .get(self.profile)
            .cloned()
            .unwrap_or_default();
        let mut n = self.config.profiles.len() + 1;
        let name = loop {
            let candidate = tf("Profile {}", &n.to_string());
            if !self.config.profiles.iter().any(|p| p.name == candidate) {
                break candidate;
            }
            n += 1;
        };
        self.config.profiles.push(Profile { name, ..base });
        self.profile = self.config.profiles.len() - 1;
        self.page = Page::Profile(Part::Overview);
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(RichText::new("Prism Type").strong().size(18.0));
        });
        ui.add_space(16.0);
        if nav_item(ui, t("General"), self.page == Page::General, 0.0, false) {
            self.page = Page::General;
        }
        nav_group(ui, t("Profiles"));
        let default = self.config.profile.clone();
        for i in 0..self.config.profiles.len() {
            let name = self.config.profiles[i].name.clone();
            let label = if name.eq_ignore_ascii_case(&default) {
                format!("{name}  ★")
            } else {
                name
            };
            let open = self.profile == i && matches!(self.page, Page::Profile(_));
            let selected = open && self.page == Page::Profile(Part::Overview);
            if nav_item(ui, &label, selected, 0.0, open) {
                self.profile = i;
                self.page = Page::Profile(Part::Overview);
            }
            if open {
                for (part, text) in PARTS {
                    if !part.shown(&self.config.profiles[i]) {
                        continue;
                    }
                    if nav_item(ui, t(text), self.page == Page::Profile(part), 1.0, false) {
                        self.page = Page::Profile(part);
                    }
                }
            }
        }
        if nav_item(ui, &format!("+  {}", t("Add profile")), false, 0.0, false) {
            self.add_profile();
        }
        ui.add_space(18.0);
        if nav_item(ui, t("Apps"), self.page == Page::Apps, 0.0, false) {
            self.page = Page::Apps;
        }
        if nav_item(ui, t("About"), self.page == Page::About, 0.0, false) {
            self.page = Page::About;
        }
    }

    /// On narrow windows: pages in a wrapping row, and the profile picker.
    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let profile_page = matches!(self.page, Page::Profile(_));
            for (page, label) in [
                (Page::General, "General"),
                (Page::Profile(Part::Overview), "Profiles"),
                (Page::Apps, "Apps"),
                (Page::About, "About"),
            ] {
                let selected = match page {
                    Page::Profile(_) => profile_page,
                    other => self.page == other,
                };
                if ui
                    .add(
                        egui::Button::new(t(label))
                            .selected(selected)
                            .frame(selected),
                    )
                    .clicked()
                    && !selected
                {
                    self.page = page;
                }
            }
        });
    }

    /// The selected profile's name and parts, above its pages.
    /// On narrow windows the profile picker and its pages; then the page title.
    fn profile_header(&mut self, ui: &mut egui::Ui, narrow: bool, part: Part) {
        if narrow {
            self.profile_picker(ui);
        }
        let name = self.config.profiles[self.profile].name.clone();
        let (title, subtitle) = match part {
            Part::Overview => (
                name.clone(),
                t("What this profile does. Apps can each use a different profile.").to_string(),
            ),
            other => {
                let label = PARTS
                    .iter()
                    .find(|(p, _)| *p == other)
                    .map_or("", |(_, l)| l);
                (t(label).to_string(), tf("In the {} profile", &name))
            }
        };
        theme::page_title(ui, &title, &subtitle);
    }

    /// The profile and its pages as a row, on narrow windows without a sidebar.
    fn profile_picker(&mut self, ui: &mut egui::Ui) {
        let names: Vec<String> = self
            .config
            .profiles
            .iter()
            .map(|p| p.name.clone())
            .collect();
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("profile-pick")
                .selected_text(&names[self.profile])
                .show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut self.profile, i, n);
                    }
                });
            if ui
                .small_button("+")
                .on_hover_text(t("Add profile"))
                .clicked()
            {
                self.add_profile();
            }
        });
        ui.horizontal_wrapped(|ui| {
            let overview = (Part::Overview, names[self.profile].as_str());
            for (part, text) in std::iter::once(overview).chain(PARTS.map(|(p, x)| (p, t(x)))) {
                if !part.shown(&self.config.profiles[self.profile]) {
                    continue;
                }
                let selected = self.page == Page::Profile(part);
                if ui
                    .add(egui::Button::new(text).selected(selected).frame(selected))
                    .clicked()
                {
                    self.page = Page::Profile(part);
                }
            }
        });
        ui.add_space(16.0);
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
        });
        let langs = self.active_langs();
        card(ui, Some(t("Languages")), |ui| {
            theme::note(
                ui,
                t(
                    "Auto-conversion works between the input methods in your fcitx5 group. Languages without one are never loaded.",
                ),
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

    fn overview_page(&mut self, ui: &mut egui::Ui) {
        let default_name = self.config.profile.clone();
        let count = self.config.profiles.len();
        let mut renamed = None;
        let mut make_default = false;
        let mut duplicate = false;
        let mut remove = false;
        {
            let p = &mut self.config.profiles[self.profile];
            let is_default = p.name.eq_ignore_ascii_case(&default_name);
            card(ui, None, |ui| {
                let before = p.name.clone();
                row(ui, t("Name"), None, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(200.0));
                });
                if p.name != before {
                    renamed = Some((before, p.name.clone()));
                }
                row(
                    ui,
                    t("Default profile"),
                    Some(t("Used everywhere, unless an app has its own")),
                    |ui| {
                        let mut on = is_default;
                        ui.add_enabled_ui(!is_default, |ui| {
                            if toggle(ui, &mut on).changed() && on {
                                make_default = true;
                            }
                        });
                    },
                );
            });
            card(ui, Some(t("Features")), |ui| {
                row(
                    ui,
                    t("Writing assistant"),
                    Some(t("Presets on selected text, with hotkeys")),
                    |ui| toggle(ui, &mut p.assistant.enabled),
                );
                row(
                    ui,
                    t("Auto-conversion"),
                    Some(t("Fix words typed in the wrong input mode")),
                    |ui| toggle(ui, &mut p.conversion.enabled),
                );
                row(
                    ui,
                    t("Snippets"),
                    Some(t("Short names that expand to saved text")),
                    |ui| toggle(ui, &mut p.snippets.enabled),
                );
                row(
                    ui,
                    t("Word suggestions"),
                    Some(t(
                        "After a space and a pause, the words you often type next",
                    )),
                    |ui| toggle(ui, &mut p.prediction.enabled),
                );
            });
            card(ui, None, |ui| {
                ui.horizontal_wrapped(|ui| {
                    duplicate = ui.button(t("Duplicate")).clicked();
                    remove = ui
                        .add_enabled(count > 1, egui::Button::new(t("Delete profile")))
                        .clicked();
                });
                theme::note(ui, t("Apps use profiles in Apps."));
            });
        }
        let name = self.config.profiles[self.profile].name.clone();
        if make_default {
            self.config.profile = name.clone();
        }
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
        if duplicate {
            self.add_profile();
        }
        if remove {
            let old = self.config.profiles.remove(self.profile).name;
            self.profile = self.profile.saturating_sub(1);
            if self.config.profile.eq_ignore_ascii_case(&old) {
                self.config.profile = self.config.profiles[0].name.clone();
            }
            self.config
                .apps
                .retain(|r| !r.profile.eq_ignore_ascii_case(&old));
        }
    }

    fn presets_page(&mut self, ui: &mut egui::Ui) {
        let models = Arc::clone(&self.models);
        let defaults = provider_defaults(&self.config);
        let p = &mut self.config.profiles[self.profile];
        let a = &mut p.assistant;
        card(ui, None, |ui| {
            row(
                ui,
                t("Palette shortcut"),
                Some(t("Lists this profile's presets")),
                |ui| keys::field(ui, "palette", &mut a.palette_hotkey),
            );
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
        });

        let presets = &mut p.presets;
        if self.selected_preset >= presets.len() {
            self.selected_preset = presets.len().saturating_sub(1);
        }
        card(ui, Some(t("Presets")), |ui| {
            ui.with_layout(theme::split_layout(ui, 620.0), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(180.0);
                    let mut swap = None;
                    for (i, preset) in presets.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let mut item =
                                ui.selectable_label(self.selected_preset == i, &preset.name);
                            if !preset.hotkey.is_empty() {
                                item = item.on_hover_text(&preset.hotkey);
                            }
                            if item.clicked() {
                                self.selected_preset = i;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("↓").clicked() && i + 1 < presets.len() {
                                        swap = Some((i, i + 1));
                                    }
                                    if ui.small_button("↑").clicked() && i > 0 {
                                        swap = Some((i, i - 1));
                                    }
                                },
                            );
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
                                prompt: "Improve the text below.\n\n<text>\n{{text}}\n</text>"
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
                    if ui.button(t("Restore defaults")).clicked() {
                        *presets = prism_config::default_presets();
                        self.selected_preset = 0;
                    }
                });
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    let Some(preset) = presets.get_mut(self.selected_preset) else {
                        ui.label(RichText::new(t("No presets")).weak());
                        return;
                    };
                    egui::Grid::new("preset")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label(t("Name"));
                            ui.text_edit_singleline(&mut preset.name);
                            ui.end_row();
                            ui.label(t("Result"));
                            egui::ComboBox::from_id_salt("output")
                                .selected_text(t(preset.output.label()))
                                .show_ui(ui, |ui| {
                                    for o in Output::ALL {
                                        ui.selectable_value(&mut preset.output, o, t(o.label()));
                                    }
                                });
                            ui.end_row();
                            ui.label(t("Shortcut"));
                            keys::field(ui, ("preset", self.selected_preset), &mut preset.hotkey);
                            ui.end_row();
                            ui.label(t("Model"));
                            route_picker(
                                ui,
                                "preset-route",
                                &mut preset.route,
                                true,
                                &models,
                                &defaults,
                            );
                            ui.end_row();
                        });
                    ui.add_space(4.0);
                    ui.label(t("Prompt"));
                    ui.add(
                        egui::TextEdit::multiline(&mut preset.prompt)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .desired_rows(8),
                    );
                    theme::note(
                        ui,
                        t("Placeholders: {{text}}, {{language}} (of the text), {{your_language}}"),
                    );
                });
            });
        });

        let a = &mut p.assistant;
        card(ui, Some(t("Common prompt")), |ui| {
            theme::note(
                ui,
                t("Sent with every preset, before the preset's own prompt."),
            );
            ui.add(
                egui::TextEdit::multiline(&mut a.system_prompt)
                    .desired_width(f32::INFINITY)
                    .desired_rows(3),
            );
            if a.system_prompt != Assistant::default().system_prompt
                && ui.button(t("Restore default")).clicked()
            {
                a.system_prompt = Assistant::default().system_prompt;
            }
        });
        card(ui, Some(t("Never change these terms")), |ui| {
            lines_editor(
                ui,
                &mut a.dictionary,
                3,
                t("One per line, such as product names"),
            );
        });
        egui::CollapsingHeader::new(t("Advanced")).show(ui, |ui| {
            card(ui, None, |ui| {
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
        let models = Arc::clone(&self.models);
        let defaults = provider_defaults(&self.config);
        let a = &mut self.config.profiles[self.profile].assistant;
        card(ui, None, |ui| {
            row(
                ui,
                t("Default model for presets"),
                Some(t("A preset can pick its own model")),
                |ui| {
                    route_picker(
                        ui,
                        "default-route",
                        &mut a.default_route,
                        false,
                        &models,
                        &defaults,
                    );
                },
            );
        });
        card(ui, Some(t("Generation")), |ui| {
            row(
                ui,
                t("Strict reply format"),
                Some(t(
                    "Models must answer as JSON, so a confused model can't add chatter. Turn off for models that reject it.",
                )),
                |ui| toggle(ui, &mut a.structured_output),
            );
            row(ui, t("Temperature"), None, |ui| {
                ui.add(egui::Slider::new(&mut a.temperature, 0.0..=1.5));
            });
            row(ui, t("Max output tokens"), None, |ui| {
                ui.add(egui::DragValue::new(&mut a.max_output_tokens).range(64..=32768));
            });
            row(ui, t("Max input characters"), None, |ui| {
                ui.add(egui::DragValue::new(&mut a.max_input_chars).range(100..=200_000));
            });
        });

        card(ui, Some(t("Local models")), |ui| {
            theme::note(
                ui,
                &tf(
                    ".gguf files in {} show up here, downloaded or copied in.",
                    &paths::models_dir().display().to_string(),
                ),
            );
            self.local_models(ui);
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

        let snapshot = self.synced().unwrap_or_else(|_| self.config.clone());
        let command = &mut self.config.providers.command;
        card(ui, Some(t("CLI tool")), |ui| {
            theme::note(
                ui,
                t(
                    "Use an AI tool you're signed in to, such as Vibe or Claude Code with your subscription, without an API key. {prompt} is replaced by the prompt; without it, the prompt goes to the tool's input.",
                ),
            );
            row(ui, t("Command"), None, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut command.template)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(300.0),
                );
            });
            row(ui, t("Start from"), None, |ui| {
                for (label, template) in prism_ai::command::TEMPLATES.iter().rev() {
                    if ui.button(*label).clicked() {
                        command.template = template.to_string();
                    }
                }
            });
        });
        card(ui, Some(t("Cloud providers")), |ui| {
            theme::note(
                ui,
                t(
                    "Each API works with any service that speaks it: change the base URL, \
                     for example to Mistral or OpenRouter for the OpenAI-compatible API.",
                ),
            );
            for (i, name) in CLOUD_PROVIDERS.into_iter().enumerate() {
                let Some(cloud) = self.config.providers.cloud_mut(name) else {
                    continue;
                };
                let state = match (cloud.key().is_some(), cloud.model.is_empty()) {
                    (false, _) => String::new(),
                    (true, true) => format!("  · {}", t("pick a model")),
                    (true, false) => format!("  · {}", cloud.model),
                };
                let label = t(prism_config::provider_label(name));
                egui::CollapsingHeader::new(RichText::new(format!("{label}{state}")).strong())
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
                                ui.horizontal_wrapped(|ui| {
                                    let list = models.lock().unwrap().get(name).cloned();
                                    let ids = list.as_ref().and_then(|l| l.as_ref().ok());
                                    let shown = if cloud.model.is_empty() {
                                        t("None").to_string()
                                    } else {
                                        cloud.model.clone()
                                    };
                                    egui::ComboBox::from_id_salt(("model", name))
                                        .selected_text(shown)
                                        .width(220.0)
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
            }
        });
        card(ui, Some(t("Background service")), |ui| {
            row(
                ui,
                t("Stop the background service after idle (minutes)"),
                Some(t("0 keeps it running")),
                |ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.config.idle_exit_minutes).range(0..=1440),
                    );
                },
            );
        });
    }
    /// Downloaded model files, and a field to download another by link.
    fn local_models(&mut self, ui: &mut egui::Ui) {
        self.downloads
            .retain(|(_, d)| !d.lock().is_ok_and(|d| d.finished && d.error.is_none()));
        let files = catalog::files();
        let pending: Vec<(String, Arc<Mutex<Download>>)> = self
            .downloads
            .iter()
            .filter(|(id, _)| id.starts_with("link:"))
            .cloned()
            .collect();
        if !files.is_empty() || !pending.is_empty() {
            ui.add_space(8.0);
            egui::Grid::new("linked-models")
                .num_columns(3)
                .striped(true)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    for (path, bytes) in &files {
                        let id = path.to_string_lossy().to_string();
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        let local = &mut self.config.providers.local;
                        let chosen = catalog::resolve(&local.model).as_ref() == Some(path);
                        if ui.radio(chosen, name.as_ref()).on_hover_text(&id).clicked() {
                            local.model = name.to_string();
                        }
                        ui.label(RichText::new(catalog::human_size(*bytes)).weak());
                        if self.confirm_delete.as_deref() == Some(id.as_str()) {
                            ui.horizontal(|ui| {
                                if ui.button(t("Really delete")).clicked() {
                                    if let Err(e) = download::remove_file(path) {
                                        self.status = e;
                                    }
                                    self.confirm_delete = None;
                                }
                                if ui.button(t("Keep")).clicked() {
                                    self.confirm_delete = None;
                                }
                            });
                        } else if ui.button(t("Delete")).clicked() {
                            self.confirm_delete = Some(id);
                        }
                        ui.end_row();
                    }
                    for (id, state) in &pending {
                        let mut s = state.lock().unwrap();
                        ui.label(id.trim_start_matches("link:"));
                        if let Some(e) = s.error.clone() {
                            ui.colored_label(theme::error(ui), e);
                            ui.label("");
                        } else {
                            let label = if s.total > 0 {
                                format!(
                                    "{} / {}",
                                    catalog::human_size(s.done),
                                    catalog::human_size(s.total)
                                )
                            } else {
                                catalog::human_size(s.done)
                            };
                            ui.add(
                                egui::ProgressBar::new(s.done as f32 / s.total.max(1) as f32)
                                    .text(label)
                                    .desired_width(200.0),
                            );
                            if ui.button(t("Cancel")).clicked() {
                                s.cancel = true;
                            }
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(250));
                        }
                        ui.end_row();
                    }
                });
        }
        ui.add_space(8.0);
        ui.label(t("Download any GGUF model"));
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.model_link)
                    .hint_text("https://…/model.gguf")
                    .desired_width(320.0),
            );
            if ui.button(t("Download")).clicked() {
                match download::Link::parse(&self.model_link) {
                    Ok(link) => {
                        self.link_error = None;
                        self.model_link.clear();
                        self.start_link_download(link, ui.ctx());
                    }
                    Err(e) => self.link_error = Some(e),
                }
            }
        });
        match &self.link_error {
            Some(e) => {
                ui.colored_label(theme::error(ui), e);
            }
            None => {
                theme::note(ui, t("A direct https:// link to a .gguf file."));
            }
        }
    }

    fn start_link_download(&mut self, link: download::Link, ctx: &egui::Context) {
        let key = format!("link:{}", link.file);
        self.downloads.retain(|(id, _)| *id != key);
        let state = Arc::new(Mutex::new(Download::default()));
        self.downloads.push((key, Arc::clone(&state)));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = download::download_link(&link, |done, total| {
                let mut s = state.lock().unwrap();
                s.done = done;
                s.total = total;
                !s.cancel
            });
            let mut s = state.lock().unwrap();
            s.finished = true;
            s.error = match result {
                Err(_) if s.cancel => Some(t("Paused. Download it again to resume.").into()),
                other => other.err(),
            };
            ctx.request_repaint();
        });
    }

    fn snippets_page(&mut self, ui: &mut egui::Ui) {
        let now = prism_config::local_time();
        let s = &mut self.config.profiles[self.profile].snippets;
        card(ui, None, |ui| {
            row(
                ui,
                t("Expand snippets"),
                Some(&tf("Type {}name, then Space or Enter", &s.prefix)),
                |ui| toggle(ui, &mut s.enabled),
            );
            row(
                ui,
                t("Prefix"),
                Some(t("One character typed before the name")),
                |ui| {
                    ui.add(egui::TextEdit::singleline(&mut s.prefix).desired_width(30.0));
                },
            );
        });
        let prefix = s
            .prefix
            .chars()
            .next()
            .map(String::from)
            .unwrap_or_default();
        let preview = |ui: &mut egui::Ui, text: &str| {
            if text.contains('{') {
                let filled = prism_core::snippet::render(text, &now);
                ui.label(RichText::new(format!("→ {filled}")).weak().small());
            }
        };
        card(ui, Some(t("Your snippets")), |ui| {
            if s.items.is_empty() {
                ui.label(RichText::new(t("No snippets yet.")).weak());
            }
            let mut remove = None;
            for (i, (name, text)) in s.items.iter_mut().enumerate() {
                if i > 0 {
                    divider(ui);
                }
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{prefix}{name}"))
                            .monospace()
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(t("Remove")).clicked() {
                            remove = Some(name.clone());
                        }
                    });
                });
                ui.add(
                    egui::TextEdit::multiline(text)
                        .desired_rows(1)
                        .desired_width(f32::INFINITY),
                );
                preview(ui, text);
            }
            if let Some(name) = remove {
                s.items.remove(&name);
            }
        });
        let (new_name, new_text) = &mut self.new_snippet;
        card(ui, Some(t("Add a snippet")), |ui| {
            ui.add(
                egui::TextEdit::singleline(new_name)
                    .hint_text(t("name, such as sig"))
                    .desired_width(f32::INFINITY),
            );
            ui.add(
                egui::TextEdit::multiline(new_text)
                    .hint_text(t("Text to insert"))
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            preview(ui, new_text);
            let name: String = new_name.chars().filter(|c| !c.is_whitespace()).collect();
            let name = name.trim_start_matches(prefix.as_str()).to_string();
            let taken = s.items.contains_key(&name);
            if taken {
                ui.label(
                    RichText::new(t("A snippet with this name exists."))
                        .color(theme::error(ui))
                        .small(),
                );
            }
            if ui
                .add_enabled(!name.is_empty() && !taken, egui::Button::new(t("Add")))
                .clicked()
            {
                s.items.insert(name, std::mem::take(new_text));
                new_name.clear();
            }
        });
        card(ui, Some(t("Date and time")), |ui| {
            ui.label(RichText::new(t("Put these in a snippet's text:")).weak());
            for example in [
                "{date}",
                "{time}",
                "{date:yyyy mm dd}",
                "{date:yyyy.m.d (aaa)}",
                "{time:오전/오후 h:mm}",
                "{date:dddd, MMMM d}",
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(example).monospace());
                    ui.label(format!("→ {}", prism_core::snippet::render(example, &now)));
                });
            }
            ui.add_space(4.0);
            theme::note(
                ui,
                t(
                    "yyyy year · M or MM month · d or dd day · H or HH hour · h or hh 12-hour \
                     hour · m or mm minutes after an hour, otherwise the month · s or ss \
                     seconds · AM/PM · 오전/오후 · ddd or dddd weekday · aaa or aaaa 요일. \
                     Text in 'single quotes' stays as written.",
                ),
            );
        });
    }

    fn conversion_page(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.config.profiles[self.profile];
        let c = &mut p.conversion;
        card(ui, None, |ui| {
            row(ui, t("Pause/resume shortcut"), None, |ui| {
                keys::field(ui, "toggle", &mut c.toggle_hotkey)
            });
            row(
                ui,
                t("Convert while typing"),
                Some(t("Before the word ends, once the other language is clear")),
                |ui| toggle(ui, &mut c.midword),
            );
            if c.midword {
                row(ui, t("Keys before converting mid-word"), None, |ui| {
                    ui.add(egui::Slider::new(&mut c.midword_min_keys, 2..=6));
                });
            }
            row(ui, t("Convert when pressing Enter"), None, |ui| {
                toggle(ui, &mut c.convert_on_enter)
            });
            row(
                ui,
                t("Convert when you pause"),
                Some(t("A pause in typing counts like Space or a period")),
                |ui| toggle(ui, &mut c.convert_on_pause),
            );
            if c.convert_on_pause {
                row(ui, t("Pause (ms)"), None, |ui| {
                    ui.add(egui::Slider::new(&mut c.pause_ms, 200..=3000).step_by(100.0));
                });
            }
            row(
                ui,
                t("Leave code alone"),
                Some(t("build.sh, v2, URLs")),
                |ui| toggle(ui, &mut c.protect_code),
            );
            row(
                ui,
                t("Undo with the language key"),
                Some(t(
                    "한/영 or your fcitx5 trigger key right after a conversion",
                )),
                |ui| toggle(ui, &mut c.undo_with_language_key),
            );
            if c.undo_with_language_key {
                row(
                    ui,
                    t("Show what changed"),
                    Some(t("A brief note at the cursor after each conversion")),
                    |ui| toggle(ui, &mut c.show_undo_hint),
                );
            }
            row(ui, t("Undos before a word is left alone"), None, |ui| {
                ui.add(egui::Slider::new(&mut c.learn_after_reverts, 1..=10));
            });
        });
        card(ui, Some(t("Languages")), |ui| {
            theme::note(
                ui,
                t(
                    "Pairs conversion switches between, in both directions. A pair \
                     needs both input methods in your fcitx5 group.",
                ),
            );
            row(ui, t("English ↔ Korean"), None, |ui| {
                toggle(ui, &mut c.english_korean)
            });
            row(ui, t("English ↔ Japanese"), None, |ui| {
                toggle(ui, &mut c.english_japanese)
            });
            row(ui, t("Korean ↔ Japanese"), None, |ui| {
                toggle(ui, &mut c.korean_japanese)
            });
        });
        card(ui, Some(t("Fields")), |ui| {
            theme::note(
                ui,
                t(
                    "Turn conversion off in these fields. Apps say what a field is for; \
                     snippets still work.",
                ),
            );
            for (kind, label) in prism_config::FIELD_KINDS.iter().zip([
                t("Email addresses"),
                t("Numbers, phone numbers, dates, and times"),
                t("Web addresses"),
                t("Terminals"),
                t("Names"),
            ]) {
                let mut on = c.skip_fields.iter().any(|k| k == kind);
                if ui.checkbox(&mut on, label).changed() {
                    c.skip_fields.retain(|k| k != kind);
                    if on {
                        c.skip_fields.push(kind.to_string());
                    }
                }
            }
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
            row(ui, t("Korean layout"), None, |ui| {
                layout_combo(
                    ui,
                    "korean",
                    &mut c.korean_layout,
                    KoreanLayout::ALL.iter().map(|l| (l.id(), l.label())),
                )
            });
            theme::note(ui, t("Japanese uses romaji on the English layout."));
        });

        card(ui, Some(t("Learned words")), |ui| {
            theme::note(
                ui,
                t(
                    "Words you add win when a word reads well in two languages, unless the words before or after it clearly say otherwise.",
                ),
            );
            ui.add_space(4.0);
            let mut remove = None;
            for (word, lang) in c.words.iter_mut() {
                ui.horizontal_wrapped(|ui| {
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
                c.words.remove(&word);
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_word.0)
                        .hint_text(t("Word"))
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
                    c.words.insert(word, lang_code(self.new_word.1).to_string());
                    self.new_word.0.clear();
                }
            });
            theme::note(
                ui,
                t("Write the word the way it should end up: 뜸, github, ありがとう."),
            );
            ui.add_space(8.0);
            let threshold = c.learn_after_reverts;
            let mut undone: Vec<(String, u32)> = self
                .learned
                .iter()
                .filter(|(_, n)| *n >= threshold)
                .map(|(k, n)| (k.to_string(), n))
                .collect();
            undone.sort();
            let mut forget = None;
            egui::CollapsingHeader::new(tf(
                "Left alone after undos ({})",
                &undone.len().to_string(),
            ))
            .show(ui, |ui| {
                for (keys, count) in undone {
                    ui.horizontal(|ui| {
                        let hangul = KoreanLayout::Dubeolsik.compose(&keys).text;
                        ui.label(RichText::new(&keys).monospace());
                        ui.label(RichText::new(format!("{hangul}  ×{count}")).weak());
                        if ui.small_button(t("Remove")).clicked() {
                            forget = Some(keys.clone());
                        }
                    });
                }
            });
            if let Some(keys) = forget {
                self.learned.remove(&keys);
                let _ = prism_config::write_private(
                    &paths::learned_file(),
                    self.learned.serialize().as_bytes(),
                );
            }
            ui.add_space(4.0);
            ui.label(t("Never convert these words"));
            lines_editor(ui, &mut c.never_convert, 2, t("One per line"));
        });

        let typed = &mut self.typed;
        card(ui, Some(t("Learned from typing")), |ui| {
            row(
                ui,
                t("Learn words I type"),
                Some(t(
                    "Names and terms in no dictionary that you keep typing. Stored only on this computer.",
                )),
                |ui| toggle(ui, &mut c.learn_typed_words),
            );
            if c.learn_typed_words {
                row(ui, t("Learn after this many uses"), None, |ui| {
                    ui.add(egui::Slider::new(&mut c.learn_typed_after, 1..=5));
                });
            }
            let mut add = None;
            row(
                ui,
                t("Add a word"),
                Some(t("Known at once, in the language you pick")),
                |ui| {
                    if ui.button(t("Add")).clicked() && !self.new_typed.0.trim().is_empty() {
                        add = Some(self.new_typed.clone());
                    }
                    for lang in [Lang::Hangul, Lang::Latin] {
                        ui.selectable_value(&mut self.new_typed.1, lang, lang_label(lang));
                    }
                    ui.add(egui::TextEdit::singleline(&mut self.new_typed.0).desired_width(140.0));
                },
            );
            if let Some((word, lang)) = add {
                typed.add(&word, lang);
                self.new_typed.0.clear();
                let _ = prism_config::write_private(
                    &paths::typed_words_file(),
                    typed.serialize().as_bytes(),
                );
            }
            let after = c.learn_typed_after.max(1);
            let words: Vec<(String, Lang, u32)> = typed
                .sorted()
                .into_iter()
                .map(|(w, l, n)| (w.to_string(), l, n))
                .collect();
            let mut forget = None;
            let mut forget_all = false;
            // Known words act like dictionary words; the others are still
            // being counted.
            let (known, learning): (Vec<_>, Vec<_>) =
                words.iter().partition(|(_, _, n)| *n >= after);
            for (title, list, salt) in [
                (
                    tf("Known words ({})", &known.len().to_string()),
                    &known,
                    "typed-known",
                ),
                (
                    tf("Learning ({})", &learning.len().to_string()),
                    &learning,
                    "typed-learning",
                ),
            ] {
                egui::CollapsingHeader::new(title)
                    .id_salt(salt)
                    .show(ui, |ui| {
                        if list.is_empty() {
                            ui.label(RichText::new(t("None yet.")).weak());
                        }
                        for (word, lang, count) in list.iter() {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(word.as_str());
                                let uses = if *count >= TypedWords::ADDED {
                                    t("added").to_string()
                                } else {
                                    format!("×{count}")
                                };
                                ui.label(
                                    RichText::new(format!("{} {uses}", lang_label(*lang)))
                                        .weak()
                                        .small(),
                                );
                                if ui.small_button(t("Remove")).clicked() {
                                    forget = Some(word.clone());
                                }
                            });
                        }
                    });
            }
            if !words.is_empty() && ui.button(t("Forget all")).clicked() {
                forget_all = true;
            }
            if forget.is_some() || forget_all {
                match forget {
                    Some(word) => typed.remove(&word),
                    None => typed.clear(),
                }
                let _ = prism_config::write_private(
                    &paths::typed_words_file(),
                    typed.serialize().as_bytes(),
                );
            }
        });

        let profile = self.config.profiles[self.profile].clone();
        card(ui, Some(t("Try it")), |ui| {
            theme::note(ui, t("Type keys as if in English mode"));
            ui.add(egui::TextEdit::singleline(&mut self.try_keys).desired_width(f32::INFINITY));
            if !self.try_keys.is_empty() {
                let detected = Layouts {
                    latin: LatinLayout::Qwerty,
                    korean: prism_config::fcitx_hangul_layout(),
                };
                let layouts = Config::core_settings(detected, Langs::NONE, &profile).layouts;
                let known = self.typed.known(profile.conversion.learn_typed_after);
                let detector = Detector::new(Lexicon::global(), layouts)
                    .with_langs(Langs::of(&Lang::ALL))
                    .with_user_words(&known);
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
            theme::note(
                ui,
                t(
                    "Programs are matched by the name fcitx5 reports, as a regular expression over the whole name, ignoring case: firefox, org\\.gnome\\..*, code|codium. Some Wayland apps report no name; for those, the default profile applies.",
                ),
            );
            ui.add_space(6.0);
            let mut remove = None;
            egui::ScrollArea::horizontal()
                .id_salt("apps-scroll")
                .max_width(ui.available_width())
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
                                        [240.0, 24.0],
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

    fn prediction_page(&mut self, ui: &mut egui::Ui) {
        let w = &mut self.config.profiles[self.profile].prediction;
        card(ui, None, |ui| {
            row(ui, t("Wait before suggesting (ms)"), None, |ui| {
                ui.add(egui::Slider::new(&mut w.delay_ms, 200..=3000).step_by(100.0));
            });
            row(ui, t("Suggestions"), None, |ui| {
                ui.add(egui::Slider::new(&mut w.count, 1..=5));
            });
            row(
                ui,
                t("Insert the first suggestion"),
                Some(t("Alt+1 to Alt+9 pick any suggestion")),
                |ui| keys::field(ui, "accept", &mut w.accept_key),
            );
        });
        let pairs = self.pairs.get_or_insert_with(read_pairs);
        let mut remove = None;
        let mut forget = false;
        card(ui, Some(t("Learned word pairs")), |ui| {
            theme::note(
                ui,
                &tf(
                    "Learned from your typing and kept only in {}.",
                    &paths::word_pairs_file().display().to_string(),
                ),
            );
            if pairs.is_empty() {
                ui.label(RichText::new(t("Nothing learned yet.")).weak());
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt("pairs")
                .max_height(320.0)
                .show(ui, |ui| {
                    egui::Grid::new("pairs-grid")
                        .num_columns(3)
                        .striped(true)
                        .spacing([16.0, 4.0])
                        .show(ui, |ui| {
                            for (i, (prev, next, count)) in pairs.iter().enumerate() {
                                let prev = if prev == "^" {
                                    t("(sentence start)").to_string()
                                } else {
                                    prev.clone()
                                };
                                ui.label(format!("{prev} → {next}"));
                                ui.label(RichText::new(count.to_string()).weak());
                                if ui.small_button("×").on_hover_text(t("Forget")).clicked() {
                                    remove = Some(i);
                                }
                                ui.end_row();
                            }
                        });
                });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                forget = ui.button(t("Forget all")).clicked();
                if ui.button(t("Refresh")).clicked() {
                    *pairs = read_pairs();
                }
            });
        });
        if let Some(i) = remove {
            pairs.remove(i);
            write_pairs(pairs);
        }
        if forget {
            let _ = std::fs::remove_file(paths::word_pairs_file());
            pairs.clear();
        }
    }

    fn about_page(&mut self, ui: &mut egui::Ui) {
        theme::page_title(ui, &format!("Prism Type {}", env!("CARGO_PKG_VERSION")), "");
        card(ui, None, |ui| {
            ui.hyperlink_to("GitHub", "https://github.com/lovebycoma/prism-type");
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
        card(ui, Some(t("Troubleshooting")), |ui| {
            row(
                ui,
                t("Debug log"),
                Some(&tf(
                    "Records keys and actions in {}. It contains what you type; turn it off when done.",
                    &paths::runtime_dir().join("debug.log").display().to_string(),
                )),
                |ui| toggle(ui, &mut self.config.debug_log),
            );
        });
        card(ui, Some(t("Reset settings")), |ui| {
            ui.label(t("Puts every setting back to its default. API keys, downloaded models, and learned words stay. Takes effect when you save."));
            if ui.button(t("Reset settings")).clicked() {
                let providers = self.config.providers.clone();
                self.config = Config {
                    providers,
                    ..Config::default()
                };
                self.profile = 0;
            }
        });
        card(ui, Some(t("Remove everything")), |ui| {
            ui.label(t("Deletes settings, learned words, and downloaded models. Program files are removed by your package manager or `prism-type uninstall`."));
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
                self.typed = TypedWords::default();
                self.profile = 0;
                self.purge_confirm = false;
            }
        });
    }
}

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
    let local = config.providers.local.model.clone();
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
            t(prism_config::provider_label(&provider)).to_string()
        };
        egui::ComboBox::from_id_salt((id, "provider"))
            .selected_text(shown)
            .width(190.0)
            .show_ui(ui, |ui| {
                if allow_default {
                    ui.selectable_value(&mut provider, String::new(), t("Default"));
                }
                for p in PROVIDERS {
                    let label = t(prism_config::provider_label(p));
                    ui.selectable_value(&mut provider, p.to_string(), label);
                }
            });
        // A command-line tool has no model to pick here; its command does.
        if provider.is_empty() || provider == "command" {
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
            catalog::files()
                .iter()
                .filter_map(|(p, _)| Some(p.file_name()?.to_string_lossy().to_string()))
                .collect()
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
        if self.profile >= self.config.profiles.len() {
            if self.config.profiles.is_empty() {
                self.config.profiles.push(Profile::default());
            }
            self.profile = self.config.profiles.len() - 1;
        }
        let dirty = match self.synced() {
            Ok(c) => c != self.saved,
            Err(_) => true,
        };
        let fill = theme::sidebar_fill(ui);
        let narrow = ui.available_width() < 760.0;
        if narrow {
            egui::Panel::top("nav")
                .frame(
                    egui::Frame::new()
                        .fill(fill)
                        .inner_margin(egui::Margin::symmetric(10, 8)),
                )
                .show(ui, |ui| self.top_bar(ui));
        } else {
            egui::Panel::left("nav")
                .exact_size(240.0)
                .resizable(false)
                .frame(
                    egui::Frame::new()
                        .fill(fill)
                        .inner_margin(egui::Margin::symmetric(20, 28)),
                )
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| self.sidebar(ui));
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
                                    profile: self.profile,
                                    ..Settings::new()
                                };
                            }
                        });
                    });
                });
        }
        let margin = theme::page_margin(ui.available_width());
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .inner_margin(margin),
            )
            .show(ui, |ui| {
                let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
                // Screenshots of the lower part of long pages.
                if cfg!(feature = "screenshot")
                    && let Some(offset) = std::env::var("PRISM_GUI_SCROLL")
                        .ok()
                        .and_then(|v| v.parse().ok())
                {
                    scroll = scroll.vertical_scroll_offset(offset);
                }
                scroll.show(ui, |ui| {
                    ui.set_max_width(ui.available_width().min(880.0));
                    match self.page {
                        Page::General => self.general_page(ui),
                        Page::Profile(part) => {
                            // A page whose feature was turned off goes away.
                            let part = if part.shown(&self.config.profiles[self.profile]) {
                                part
                            } else {
                                self.page = Page::Profile(Part::Overview);
                                Part::Overview
                            };
                            self.profile_header(ui, narrow, part);
                            match part {
                                Part::Overview => self.overview_page(ui),
                                Part::Ai => {
                                    self.presets_page(ui);
                                    theme::group_title(
                                        ui,
                                        t("Models"),
                                        t("Downloaded models, API keys, and the background service, shared by all profiles."),
                                    );
                                    self.models_page(ui);
                                }
                                Part::Conversion => self.conversion_page(ui),
                                Part::Snippets => self.snippets_page(ui),
                                Part::Prediction => self.prediction_page(ui),
                            }
                        }
                        Page::Apps => self.apps_page(ui),
                        Page::About => self.about_page(ui),
                    }
                });
            });
    }
}
