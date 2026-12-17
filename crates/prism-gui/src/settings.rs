//! The settings window. Everything Prism Type does lives in a profile; the
//! sidebar lists the profiles, and the selected one opens into its parts.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, Color32, RichText, Sense};
use prism_ai::{catalog, download};
use prism_config::recent::Recent;
use prism_config::{
    Assistant, Config, KeyRule, Model, ModelKind, Output, PROFILE_OFF, Popup, Preset, Profile,
    Rule, lang_code, lang_from_code, paths,
};
use prism_core::{KoreanLayout, Lang, LatinLayout, Learned, TypedWords};

use crate::i18n::{t, tf};
use crate::keys;
use crate::theme::{self, card, divider, row, row_for, toggle};

/// A part of a profile. The overview is the profile's own page.
#[derive(PartialEq, Clone, Copy)]
enum Part {
    Overview,
    Ai,
    Conversion,
    Snippets,
    Prediction,
    Input,
    Learning,
}

/// Feature pages under a profile, shown while their feature is on.
const PARTS: [(Part, &str); 6] = [
    (Part::Ai, "AI"),
    (Part::Conversion, "Auto-conversion"),
    (Part::Snippets, "Snippets"),
    (Part::Prediction, "Word suggestions"),
    (Part::Input, "Input method"),
    (Part::Learning, "Learning"),
];

impl Part {
    fn shown(self, profile: &Profile) -> bool {
        match self {
            Part::Overview => true,
            Part::Ai => profile.assistant.enabled,
            Part::Conversion => profile.conversion.enabled,
            Part::Snippets => profile.snippets.enabled,
            Part::Prediction => profile.prediction.enabled,
            Part::Input => true,
            // Only features that learn something.
            Part::Learning => profile.conversion.enabled || profile.prediction.enabled,
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Page {
    General,
    Profile(Part),
    /// Shared by every profile: the models, the rules, and what was learned.
    Models,
    Rules,
    Data,
    About,
}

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
    selected_model: usize,
    downloads: Vec<(String, Arc<Mutex<Download>>)>,
    confirm_delete: Option<String>,
    new_snippet: (String, String),
    /// The new snippet runs a command (the text field holds it), with the
    /// command's options.
    new_snippet_command: Option<prism_config::SnippetCommand>,
    /// A snippet's name while it is edited: the name it has and the text
    /// typed so far. It is renamed when the field is left.
    snippet_rename: Option<(String, String)>,
    /// The `{random}` variable being put together on the snippets page.
    random: prism_core::snippet::Random,
    new_word: (String, Lang),
    /// The key being recorded for each key rule.
    rule_keys: Vec<String>,
    /// Esc is recorded as a key of a key rule instead of ending recording.
    record_esc: bool,
    purge_confirm: bool,
    /// Learned word pairs as (previous, next, count, the rest of the
    /// line: the day last seen), read when shown.
    pairs: Option<Vec<Pair>>,
    /// The addon's list of recent programs and fields, and when it was read.
    recent: Option<(std::time::Instant, Recent)>,
    /// A model link being typed, and why the last one didn't work.
    model_link: String,
    link_error: Option<String>,
}

type Pair = (String, String, u32, String);

/// Days without use after which a kind of learned data is forgotten: what
/// is still being learned, and what is learned.
fn forget_rows(ui: &mut egui::Ui, learning: &mut u32, learned: &mut u32) {
    let days = |ui: &mut egui::Ui, value: &mut u32| {
        ui.add(
            egui::DragValue::new(value)
                .range(0..=3650)
                .suffix(format!(" {}", t("days"))),
        );
    };
    row(
        ui,
        t("Forget what is still being learned"),
        Some(t("After this many days without use. 0 keeps it.")),
        |ui| days(ui, learning),
    );
    row(
        ui,
        t("Forget what is learned"),
        Some(t(
            "After this many days without being typed or used. 0 keeps it.",
        )),
        |ui| days(ui, learned),
    );
}

/// Learned word pairs from `pairs.tsv`, most used first.
fn read_pairs() -> Vec<Pair> {
    let text = std::fs::read_to_string(paths::word_pairs_file()).unwrap_or_default();
    let mut pairs: Vec<Pair> = text
        .lines()
        .filter_map(|line| {
            let mut f = line.splitn(4, '\t');
            Some((
                f.next()?.to_string(),
                f.next()?.to_string(),
                f.next()?.trim().parse().ok()?,
                f.next().map(|day| format!("\t{day}")).unwrap_or_default(),
            ))
        })
        .collect();
    pairs.sort_by_key(|p| std::cmp::Reverse(p.2));
    pairs
}

fn write_pairs(pairs: &[Pair]) {
    let text: String = pairs
        .iter()
        .map(|(p, n, c, day)| format!("{p}\t{n}\t{c}{day}\n"))
        .collect();
    let _ = prism_config::write_private(&paths::word_pairs_file(), text.as_bytes());
}

/// The same bytes every time, so a `{random}` preview holds still.
fn example_bytes() -> impl FnMut(&mut [u8]) {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    move |bytes: &mut [u8]| {
        for b in bytes {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *b = (state >> 24) as u8;
        }
    }
}

/// A snippet name as typed in settings: the prefix and extra spaces off.
fn snippet_name(typed: &str, prefix: &str) -> String {
    let words: Vec<&str> = typed.split_whitespace().collect();
    words
        .join(" ")
        .trim_start_matches(prefix)
        .trim()
        .to_string()
}

/// A snippet's name, editable, with the prefix before it and a remove
/// button after it. Sets `remove` or `rename` when asked.
fn snippet_name_row(
    ui: &mut egui::Ui,
    name: &str,
    prefix: &str,
    names: &[String],
    renaming: &mut Option<(String, String)>,
    remove: &mut Option<String>,
    rename: &mut Option<(String, String)>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(prefix).monospace().strong());
        let editing = renaming.as_ref().is_some_and(|(of, _)| of == name);
        let mut typed = match renaming.as_ref() {
            Some((of, typed)) if of == name => typed.clone(),
            _ => name.to_string(),
        };
        let field = ui
            .add(
                egui::TextEdit::singleline(&mut typed)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(260.0),
            )
            .on_hover_text(t("Rename"));
        let wanted = snippet_name(&typed, prefix);
        let taken = wanted != name && names.contains(&wanted);
        if field.changed() {
            *renaming = Some((name.to_string(), typed));
        }
        if field.lost_focus() && editing {
            if !wanted.is_empty() && !taken && wanted != name {
                *rename = Some((name.to_string(), wanted));
            }
            *renaming = None;
        } else if editing && taken {
            ui.label(
                RichText::new(t("A snippet with this name exists."))
                    .color(theme::error(ui))
                    .small(),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::remove_button(ui) {
                *remove = Some(name.to_string());
            }
        });
    });
}

/// A command snippet's switches.
fn command_options(ui: &mut egui::Ui, c: &mut prism_config::SnippetCommand) {
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut c.run_only, t("Only run it, type nothing"));
        ui.checkbox(&mut c.root, t("Run as administrator (asks with polkit)"));
    });
    ui.add_enabled_ui(!c.run_only, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Stop typing its output after"));
            ui.add(
                egui::DragValue::new(&mut c.timeout)
                    .range(0..=3600)
                    .suffix(" s"),
            );
            ui.label(
                RichText::new(t("0 waits as long as it takes"))
                    .weak()
                    .small(),
            );
        });
    });
}

/// Says why a name with a sentence placeholder never expands.
fn open_sentence_warning(ui: &mut egui::Ui, name: &str) {
    if let Some(word) = prism_core::snippet::unknown_kind(name) {
        ui.label(
            RichText::new(tf(
                "{} is no placeholder: use {name}, {name:number}, {name:word}, or {name:text}",
                &word,
            ))
            .color(theme::error(ui))
            .small(),
        );
    } else if prism_core::snippet::open_sentence(name) {
        ui.label(
            RichText::new(t(
                "This never expands: a {name:text} placeholder needs a word after it, such as AI {prompt:text} !",
            ))
            .color(theme::error(ui))
            .small(),
        );
    } else if prism_core::snippet::one_word_sentence(name) {
        ui.label(
            RichText::new(t(
                "This takes one word before the end. For a whole sentence, use {name:text}, such as claude {prompt:text};",
            ))
            .color(theme::error(ui))
            .small(),
        );
    }
}

/// A snippet's text with its variables filled in, as an example.
fn snippet_example(text: &str, now: &prism_core::snippet::LocalTime) -> String {
    prism_core::snippet::render_with(text, now, &mut example_bytes())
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

/// A program's name for lists; some Wayland apps report none.
fn recent_name(f: &prism_config::recent::RecentField) -> String {
    if f.program.is_empty() {
        t("(no name)").to_string()
    } else {
        f.program.clone()
    }
}

fn initial_page() -> Page {
    let wanted = std::env::var("PRISM_GUI_TAB")
        .unwrap_or_default()
        .to_lowercase();
    match wanted.as_str() {
        "features" | "profile" | "profiles" => Page::Profile(Part::Overview),
        "ai" | "presets" => Page::Profile(Part::Ai),
        "models" => Page::Models,
        "learning" => Page::Profile(Part::Learning),
        "input" => Page::Profile(Part::Input),
        "data" | "learned" | "privacy" => Page::Data,
        "conversion" | "auto" => Page::Profile(Part::Conversion),
        "snippets" => Page::Profile(Part::Snippets),
        "suggestions" | "prediction" => Page::Profile(Part::Prediction),
        "rules" | "apps" => Page::Rules,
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
        Settings {
            page: initial_page(),
            // PRISM_GUI_PROFILE opens another profile, for screenshots.
            profile: std::env::var("PRISM_GUI_PROFILE")
                .ok()
                .and_then(|name| config.profiles.iter().position(|p| p.name == name))
                .unwrap_or_else(|| config.base_index()),
            saved: config.clone(),
            config,
            status,
            learned,
            typed,
            input_methods: prism_config::fcitx_input_methods(),
            selected_preset: 0,
            selected_model: 0,
            new_snippet: Default::default(),
            new_snippet_command: None,
            snippet_rename: None,
            random: Default::default(),
            new_word: (String::new(), Lang::Hangul),
            rule_keys: Vec::new(),
            record_esc: false,
            downloads: Vec::new(),
            confirm_delete: None,
            purge_confirm: false,
            pairs: None,
            recent: None,
            model_link: String::new(),
            link_error: None,
        }
    }

    /// The config as it would be saved, or why it can't be.
    fn synced(&self) -> Result<Config, String> {
        let mut c = self.config.clone();
        clean_lines(&mut c.never_convert);
        for p in &mut c.profiles {
            clean_lines(&mut p.assistant.dictionary);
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
        unique(model_names(&c), "model")?;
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

    /// Adds a profile: a copy of `from`, or one that follows the default
    /// profile in everything.
    fn add_profile(&mut self, from: Option<usize>) {
        let mut n = self.config.profiles.len() + 1;
        let name = loop {
            let candidate = tf("Profile {}", &n.to_string());
            if !self.config.profiles.iter().any(|p| p.name == candidate) {
                break candidate;
            }
            n += 1;
        };
        let profile = match from.and_then(|i| self.config.profiles.get(i)) {
            // A copy of the default profile follows it; any other copy keeps
            // what its original set itself.
            Some(p) if from != Some(self.config.base_index()) => Profile { name, ..p.clone() },
            _ => self.config.new_profile(&name),
        };
        self.config.profiles.push(profile);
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
            self.add_profile(None);
        }
        nav_group(ui, t("All profiles"));
        for (page, label) in [
            (Page::Models, "Models"),
            (Page::Rules, "Rules"),
            (Page::Data, "Learned data"),
        ] {
            if nav_item(ui, t(label), self.page == page, 0.0, false) {
                self.page = page;
            }
        }
        ui.add_space(18.0);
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
                (Page::Models, "Models"),
                (Page::Rules, "Rules"),
                (Page::Data, "Learned data"),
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
        let base = self.config.base_index();
        if self.profile != base {
            let default = self.config.profiles[base].name.clone();
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(tf(
                        "Follows {}. Settings marked ● are changed here; click a mark to follow again.",
                        &default,
                    ))
                    .weak()
                    .small(),
                );
            });
            ui.add_space(10.0);
        }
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
            theme::combo(
                ui,
                "profile-pick",
                &names[self.profile],
                theme::COMBO,
                |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut self.profile, i, n);
                    }
                },
            );
            if theme::icon_button(ui, "+")
                .on_hover_text(t("Add profile"))
                .clicked()
            {
                self.add_profile(None);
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
                    theme::combo(ui, "ui-language", shown, theme::COMBO, |ui| {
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
                    Some(t(
                        "Used where no rule picks another. The other profiles follow its settings.",
                    )),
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
                row_for(
                    ui,
                    "assistant.enabled",
                    t("Writing assistant"),
                    Some(t("Presets on selected text, with hotkeys")),
                    |ui| toggle(ui, &mut p.assistant.enabled),
                );
                row_for(
                    ui,
                    "conversion.enabled",
                    t("Auto-conversion"),
                    Some(t("Fix words typed in the wrong input mode")),
                    |ui| toggle(ui, &mut p.conversion.enabled),
                );
                row_for(
                    ui,
                    "snippets.enabled",
                    t("Snippets"),
                    Some(t("Short names that expand to saved text")),
                    |ui| toggle(ui, &mut p.snippets.enabled),
                );
                row_for(
                    ui,
                    "prediction.enabled",
                    t("Word suggestions"),
                    Some(t(
                        "After a space and a pause, the words you often type next",
                    )),
                    |ui| toggle(ui, &mut p.prediction.enabled),
                );
            });
            card(ui, None, |ui| {
                ui.horizontal_wrapped(|ui| {
                    duplicate = theme::button(ui, t("Duplicate")).clicked();
                    remove = theme::button_enabled(ui, count > 1, t("Delete profile")).clicked();
                });
                theme::note(ui, t("Rules decide where each profile is used."));
            });
        }
        let name = self.config.profiles[self.profile].name.clone();
        if make_default {
            self.config.set_default_profile(&name);
        }
        if let Some((old, new)) = renamed {
            if self.config.profile.eq_ignore_ascii_case(&old) {
                self.config.profile = new.clone();
            }
            for r in &mut self.config.rules {
                if r.profile.eq_ignore_ascii_case(&old) {
                    r.profile = new.clone();
                }
            }
        }
        if duplicate {
            self.add_profile(Some(self.profile));
        }
        if remove {
            let old = self.config.profiles.remove(self.profile).name;
            self.profile = self.profile.saturating_sub(1);
            if self.config.profile.eq_ignore_ascii_case(&old) {
                let first = self.config.profiles[0].name.clone();
                self.config.set_default_profile(&first);
            }
            // Rules that only picked this profile go; others keep the rest.
            for r in &mut self.config.rules {
                if r.profile.eq_ignore_ascii_case(&old) {
                    r.profile.clear();
                }
            }
            self.config
                .rules
                .retain(|r| !(r.profile.is_empty() && r.input_method.is_empty()));
        }
    }

    fn presets_page(&mut self, ui: &mut egui::Ui) {
        let names = model_names(&self.config);
        let p = &mut self.config.profiles[self.profile];
        let a = &mut p.assistant;
        card(ui, None, |ui| {
            row_for(
                ui,
                "assistant.palette_hotkey",
                t("Palette shortcut"),
                Some(t("Lists this profile's presets")),
                |ui| keys::field(ui, "palette", &mut a.palette_hotkey),
            );
            row_for(
                ui,
                "assistant.popup",
                t("Show results"),
                Some(t(
                    "Next to the cursor uses the input method's candidate window",
                )),
                |ui| {
                    ui.radio_value(&mut a.popup, Popup::Window, t("In a window"));
                    ui.radio_value(&mut a.popup, Popup::Panel, t("Next to the cursor"));
                },
            );
            row_for(
                ui,
                "assistant.default_route",
                t("Default model for presets"),
                Some(t("A preset can pick its own model")),
                |ui| model_picker(ui, "default-route", &mut a.default_route, false, &names),
            );
        });

        let presets = &mut p.presets;
        if self.selected_preset >= presets.len() {
            self.selected_preset = presets.len().saturating_sub(1);
        }
        card(ui, Some(t("Presets")), |ui| {
            theme::own_mark(ui, "presets");
            let side = theme::split_side(ui, 620.0);
            ui.with_layout(theme::split_layout(ui, 620.0), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(side);
                    let mut swap = None;
                    for (i, preset) in presets.iter().enumerate() {
                        let (mut item, moved) =
                            theme::ordered_item(ui, self.selected_preset == i, &preset.name);
                        if !preset.hotkey.is_empty() {
                            item = item.on_hover_text(&preset.hotkey);
                        }
                        if item.clicked() {
                            self.selected_preset = i;
                        }
                        match moved {
                            Some(true) if i + 1 < presets.len() => swap = Some((i, i + 1)),
                            Some(false) if i > 0 => swap = Some((i, i - 1)),
                            _ => {}
                        }
                    }
                    if let Some((a, b)) = swap {
                        presets.swap(a, b);
                        if self.selected_preset == a {
                            self.selected_preset = b;
                        }
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if theme::button(ui, t("Add")).clicked() {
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
                        if !presets.is_empty() && theme::button(ui, t("Duplicate")).clicked() {
                            let mut copy = presets[self.selected_preset].clone();
                            copy.name = tf("{} copy", &copy.name);
                            copy.hotkey.clear();
                            presets.insert(self.selected_preset + 1, copy);
                            self.selected_preset += 1;
                        }
                        if !presets.is_empty() && theme::button(ui, t("Remove")).clicked() {
                            presets.remove(self.selected_preset);
                            self.selected_preset = self.selected_preset.saturating_sub(1);
                        }
                    });
                    if theme::button(ui, t("Restore defaults")).clicked() {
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
                            theme::combo(
                                ui,
                                "output",
                                t(preset.output.label()),
                                theme::COMBO,
                                |ui| {
                                    for o in Output::ALL {
                                        ui.selectable_value(&mut preset.output, o, t(o.label()));
                                    }
                                },
                            );
                            ui.end_row();
                            ui.label(t("Shortcut"));
                            keys::field(ui, ("preset", self.selected_preset), &mut preset.hotkey);
                            ui.end_row();
                            ui.label(t("Model"));
                            model_picker(ui, "preset-route", &mut preset.route, true, &names);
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
            theme::own_mark(ui, "assistant.system_prompt");
            ui.add(
                egui::TextEdit::multiline(&mut a.system_prompt)
                    .desired_width(f32::INFINITY)
                    .desired_rows(3),
            );
            if a.system_prompt != Assistant::default().system_prompt
                && theme::button(ui, t("Restore default")).clicked()
            {
                a.system_prompt = Assistant::default().system_prompt;
            }
        });
        card(ui, Some(t("Never change these terms")), |ui| {
            theme::own_mark(ui, "assistant.dictionary");
            lines_editor(
                ui,
                &mut a.dictionary,
                3,
                t("One per line, such as product names"),
            );
        });
        {
            card(ui, Some(t("Generation")), |ui| {
                row_for(
                    ui,
                    "assistant.structured_output",
                    t("Strict reply format"),
                    Some(t(
                        "Models must answer as JSON, so a confused model can't add chatter. Turn off for models that reject it.",
                    )),
                    |ui| toggle(ui, &mut a.structured_output),
                );
                row_for(ui, "assistant.temperature", t("Temperature"), None, |ui| {
                    ui.add(egui::Slider::new(&mut a.temperature, 0.0..=1.5));
                });
                row_for(
                    ui,
                    "assistant.max_output_tokens",
                    t("Max output tokens"),
                    None,
                    |ui| {
                        ui.add(egui::DragValue::new(&mut a.max_output_tokens).range(64..=32768));
                    },
                );
                row_for(
                    ui,
                    "assistant.max_input_chars",
                    t("Max input characters"),
                    None,
                    |ui| {
                        ui.add(egui::DragValue::new(&mut a.max_input_chars).range(100..=200_000));
                    },
                );
            });
            card(ui, Some(t("Explain changes")), |ui| {
                theme::note(ui, t("{{original}} is the text before the change."));
                theme::own_mark(ui, "assistant.explain_changes_prompt");
                ui.add(
                    egui::TextEdit::multiline(&mut a.explain_changes_prompt)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(4),
                );
            });
        }
    }

    fn models_page(&mut self, ui: &mut egui::Ui) {
        theme::page_title(
            ui,
            t("Models"),
            t("The models presets run on. Every profile shares them."),
        );
        self.models_card(ui);

        card(ui, Some(t("Model files")), |ui| {
            theme::note(
                ui,
                &tf(
                    ".gguf files in {} show up here, downloaded or copied in.",
                    &paths::models_dir().display().to_string(),
                ),
            );
            self.local_models(ui);
        });

        let local = &mut self.config.providers.local;
        let idle = &mut self.config.idle_exit_minutes;
        {
            card(ui, Some(t("llama.cpp server")), |ui| {
                row(ui, t("Server program"), None, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut local.server).desired_width(220.0));
                });
                row(ui, t("Context size"), None, |ui| {
                    ui.add(
                        egui::DragValue::new(&mut local.context)
                            .range(512..=131072)
                            .speed(256),
                    );
                });
                row(ui, t("GPU layers"), None, |ui| {
                    ui.add(egui::DragValue::new(&mut local.gpu_layers).range(0..=999));
                });
                row(ui, t("Threads"), Some(t("0 is automatic")), |ui| {
                    ui.add(egui::DragValue::new(&mut local.threads).range(0..=256));
                });
                row(
                    ui,
                    t("Unload after idle (minutes)"),
                    Some(t("0 keeps the model loaded")),
                    |ui| {
                        ui.add(
                            egui::DragValue::new(&mut local.unload_after_minutes).range(0..=1440),
                        );
                    },
                );
                row(ui, t("Extra arguments"), None, |ui| {
                    let mut args = local.extra_args.join(" ");
                    if ui
                        .add(egui::TextEdit::singleline(&mut args).desired_width(220.0))
                        .changed()
                    {
                        local.extra_args = args.split_whitespace().map(str::to_string).collect();
                    }
                });
            });
            card(ui, Some(t("Background service")), |ui| {
                row(
                    ui,
                    t("Stop the background service after idle (minutes)"),
                    Some(t("0 keeps it running")),
                    |ui| {
                        ui.add(egui::DragValue::new(idle).range(0..=1440));
                    },
                );
            });
        }
    }

    /// The model list, edited like presets: a list on the left, the selected
    /// model's settings on the right.
    fn models_card(&mut self, ui: &mut egui::Ui) {
        let models = &mut self.config.models;
        if self.selected_model >= models.len() {
            self.selected_model = models.len().saturating_sub(1);
        }
        let mut renamed = None;
        let mut removed = None;
        card(ui, Some(t("Models")), |ui| {
            let side = theme::split_side(ui, 620.0);
            ui.with_layout(theme::split_layout(ui, 620.0), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(side);
                    let mut swap = None;
                    for (i, m) in models.iter().enumerate() {
                        let (item, moved) =
                            theme::ordered_item(ui, self.selected_model == i, &m.name);
                        if item.on_hover_text(t(m.kind.label())).clicked() {
                            self.selected_model = i;
                        }
                        match moved {
                            Some(true) if i + 1 < models.len() => swap = Some((i, i + 1)),
                            Some(false) if i > 0 => swap = Some((i, i - 1)),
                            _ => {}
                        }
                    }
                    if let Some((a, b)) = swap {
                        models.swap(a, b);
                        if self.selected_model == a {
                            self.selected_model = b;
                        } else if self.selected_model == b {
                            self.selected_model = a;
                        }
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.menu_button(t("Add"), |ui| {
                            for kind in ModelKind::ALL {
                                if theme::button(ui, t(kind.label())).clicked() {
                                    let name = prism_config::unique_name(
                                        t(kind.label()),
                                        models.iter().map(|m| m.name.as_str()),
                                    );
                                    models.push(Model::new(kind, &name));
                                    self.selected_model = models.len() - 1;
                                    ui.close();
                                }
                            }
                        });
                        if !models.is_empty() && theme::button(ui, t("Duplicate")).clicked() {
                            let i = self.selected_model;
                            let mut copy = models[i].clone();
                            copy.name = prism_config::unique_name(
                                &tf("{} copy", &copy.name),
                                models.iter().map(|m| m.name.as_str()),
                            );
                            models.insert(i + 1, copy);
                            self.selected_model += 1;
                        }
                        if !models.is_empty() && theme::button(ui, t("Remove")).clicked() {
                            let i = self.selected_model;
                            removed = Some(models.remove(i).name);
                            self.selected_model = i.saturating_sub(1);
                        }
                    });
                });
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    let i = self.selected_model;
                    let Some(m) = models.get_mut(i) else {
                        ui.label(
                            RichText::new(t("No models yet. Add one for presets to use.")).weak(),
                        );
                        return;
                    };
                    let old_name = m.name.clone();
                    egui::Grid::new("model")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label(t("Name"));
                            ui.text_edit_singleline(&mut m.name);
                            ui.end_row();
                            ui.label(t("Type"));
                            let mut kind = m.kind;
                            theme::combo(ui, "model-kind", t(kind.label()), 220.0, |ui| {
                                    for k in ModelKind::ALL {
                                        ui.selectable_value(&mut kind, k, t(k.label()));
                                    }
                                });
                            if kind != m.kind {
                                m.set_kind(kind);
                            }
                            ui.end_row();
                            match m.kind {
                                ModelKind::Local => {
                                    ui.label(t("File"));
                                    local_file_picker(ui, &mut m.model);
                                    ui.end_row();
                                }
                                ModelKind::Command => {
                                    ui.label(t("Command"));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut m.command)
                                            .font(egui::TextStyle::Monospace)
                                            .hint_text(prism_config::DEFAULT_COMMAND)
                                            .desired_width(300.0),
                                    );
                                    ui.end_row();
                                }
                                ModelKind::Removed => {}
                            }
                        });
                    match m.kind {
                        ModelKind::Local => theme::note(
                            ui,
                            t("Download or copy .gguf files in Model files below."),
                        ),
                        ModelKind::Command => theme::note(
                            ui,
                            t(
                                "Use an AI tool you're signed in to, such as Vibe or Claude Code with your subscription, without an API key. {prompt} is replaced by the prompt; without it, the prompt goes to the tool's input.",
                            ),
                        ),
                        ModelKind::Removed => {}
                    }
                    if m.name != old_name {
                        renamed = Some((old_name, m.name.clone()));
                    }
                });
            });
        });
        // Presets follow their model's new name, and fall back to the default
        // when it is removed.
        let retarget = |config: &mut Config, old: &str, new: &str| {
            for p in &mut config.profiles {
                let routes = std::iter::once(&mut p.assistant.default_route)
                    .chain(p.presets.iter_mut().map(|x| &mut x.route));
                for route in routes {
                    if route.trim().eq_ignore_ascii_case(old.trim()) && !old.trim().is_empty() {
                        *route = new.to_string();
                    }
                }
            }
        };
        if let Some((old, new)) = renamed {
            retarget(&mut self.config, &old, &new);
        }
        if let Some(old) = removed {
            retarget(&mut self.config, &old, "");
        }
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
            for (path, bytes) in &files {
                let id = path.to_string_lossy().to_string();
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let size = catalog::human_size(*bytes);
                // The buttons and the size keep their place; a long name is
                // cut short.
                theme::list_row_with(ui, &name, "", |ui| {
                    if self.confirm_delete.as_deref() == Some(id.as_str()) {
                        if theme::button(ui, t("Keep")).clicked() {
                            self.confirm_delete = None;
                        }
                        if theme::button(ui, t("Really delete")).clicked() {
                            if let Err(e) = download::remove_file(path) {
                                self.status = e;
                            }
                            self.confirm_delete = None;
                        }
                    } else if theme::button(ui, t("Delete")).clicked() {
                        self.confirm_delete = Some(id);
                    }
                    ui.label(RichText::new(size).weak());
                });
            }
            for (id, state) in &pending {
                let mut s = state.lock().unwrap();
                let name = id.trim_start_matches("link:");
                if let Some(e) = s.error.clone() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(name);
                        ui.colored_label(theme::error(ui), e);
                    });
                    continue;
                }
                let label = if s.total > 0 {
                    format!(
                        "{} / {}",
                        catalog::human_size(s.done),
                        catalog::human_size(s.total)
                    )
                } else {
                    catalog::human_size(s.done)
                };
                let part = s.done as f32 / s.total.max(1) as f32;
                theme::list_row_with(ui, name, "", |ui| {
                    if theme::button(ui, t("Cancel")).clicked() {
                        s.cancel = true;
                    }
                    ui.add(
                        egui::ProgressBar::new(part)
                            .text(label)
                            .desired_width(160.0),
                    );
                });
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
        ui.add_space(8.0);
        ui.label(t("Download any GGUF model"));
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.model_link)
                    .hint_text("https://…/model.gguf")
                    .desired_width(320.0),
            );
            if theme::button(ui, t("Download")).clicked() {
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
        let renaming = &mut self.snippet_rename;
        let s = &mut self.config.profiles[self.profile].snippets;
        card(ui, None, |ui| {
            row_for(
                ui,
                "snippets.prefix",
                t("Prefix"),
                Some(
                    &t("Before a name, such as {}sig or {}today date yyyymmdd, then Space or Enter")
                        .replace("{}", &s.prefix),
                ),
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut s.prefix)
                            .font(egui::TextStyle::Monospace)
                            .char_limit(1)
                            .desired_width(60.0),
                    );
                },
            );
            let on = !s.prefix.trim().is_empty();
            theme::row_when(
                ui,
                on,
                "snippets.pause_conversion",
                t("Pause auto-conversion in snippets"),
                Some(t(
                    "Words after a snippet's first word stay as typed until it ends",
                )),
                |ui| toggle(ui, &mut s.pause_conversion),
            );
        });
        let prefix = s
            .prefix
            .chars()
            .next()
            .map(String::from)
            .unwrap_or_default();
        // A placeholder has no value yet, so such a snippet shows none.
        let preview = |ui: &mut egui::Ui, name: &str, text: &str| {
            if text.contains('{') && !prism_core::snippet::has_placeholders(name) {
                let filled = snippet_example(text, &now);
                ui.label(RichText::new(format!("→ {filled}")).weak().small());
            }
        };
        let command_note = t(
            "Runs with /bin/sh as you, or as root when asked. What you type for a placeholder reaches the command as an argument, never as shell code, and a value that starts with - is refused, since the command could read it as an option. Without \"Only run it\", the output is typed where the snippet was.",
        );
        card(ui, Some(t("Your snippets")), |ui| {
            theme::own_mark(ui, "snippets.items");
            theme::own_mark(ui, "snippets.commands");
            if s.items.is_empty() && s.commands.is_empty() {
                ui.label(RichText::new(t("No snippets yet.")).weak());
            }
            if !s.commands.is_empty()
                && let Some(why) =
                    prism_config::commands_refused(&prism_config::paths::config_file())
            {
                ui.label(RichText::new(why.trim_start_matches("Prism: ")).color(theme::error(ui)));
            }
            let mut remove = None;
            let mut rename = None;
            let mut names: Vec<String> = s.items.keys().chain(s.commands.keys()).cloned().collect();
            names.sort();
            for (i, name) in names.iter().enumerate() {
                if i > 0 {
                    divider(ui);
                }
                snippet_name_row(
                    ui,
                    name,
                    &prefix,
                    &names,
                    renaming,
                    &mut remove,
                    &mut rename,
                );
                open_sentence_warning(ui, name);
                if let Some(text) = s.items.get_mut(name) {
                    ui.add(
                        egui::TextEdit::multiline(text)
                            .desired_rows(1)
                            .desired_width(f32::INFINITY),
                    );
                    preview(ui, name, text);
                } else if let Some(c) = s.commands.get_mut(name) {
                    ui.label(RichText::new(t("Runs a command")).weak().small())
                        .on_hover_text(command_note);
                    ui.add(
                        egui::TextEdit::multiline(&mut c.command)
                            .font(egui::TextStyle::Monospace)
                            .desired_rows(1)
                            .desired_width(f32::INFINITY),
                    );
                    command_options(ui, c);
                }
            }
            if let Some(name) = remove {
                s.items.remove(&name);
                s.commands.remove(&name);
            }
            if let Some((old, new)) = rename {
                if let Some(text) = s.items.remove(&old) {
                    s.items.insert(new, text);
                } else if let Some(c) = s.commands.remove(&old) {
                    s.commands.insert(new, c);
                }
            }
        });
        let (new_name, new_text) = &mut self.new_snippet;
        let new_command = &mut self.new_snippet_command;
        card(ui, Some(t("Add a snippet")), |ui| {
            ui.add(
                egui::TextEdit::singleline(new_name)
                    .hint_text(t("name, such as sig or today date {format}"))
                    .desired_width(f32::INFINITY),
            );
            let is_command = new_command.is_some();
            ui.add(
                egui::TextEdit::multiline(new_text)
                    .hint_text(if is_command {
                        t("Command, such as date +%F")
                    } else {
                        t("Text to insert")
                    })
                    .font(if is_command {
                        egui::TextStyle::Monospace
                    } else {
                        egui::TextStyle::Body
                    })
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            let mut wants_command = is_command;
            row(ui, t("Runs a command"), None, |ui| {
                toggle(ui, &mut wants_command)
            });
            if wants_command != is_command {
                *new_command = wants_command.then(Default::default);
            }
            if let Some(c) = new_command.as_mut() {
                theme::note(ui, command_note);
                command_options(ui, c);
            } else {
                preview(ui, new_name, new_text);
            }
            let name = snippet_name(new_name, &prefix);
            open_sentence_warning(ui, &name);
            let taken = s.items.contains_key(&name) || s.commands.contains_key(&name);
            if taken {
                ui.label(
                    RichText::new(t("A snippet with this name exists."))
                        .color(theme::error(ui))
                        .small(),
                );
            }
            if theme::button_enabled(ui, !name.is_empty() && !taken, t("Add")).clicked() {
                let text = std::mem::take(new_text);
                match new_command.take() {
                    Some(mut c) => {
                        c.command = text;
                        s.commands.insert(name, c);
                    }
                    None => {
                        s.items.insert(name, text);
                    }
                }
                new_name.clear();
            }
        });
        card(ui, Some(t("Placeholders")), |ui| {
            theme::note(
                ui,
                t(
                    "A word in braces in a name takes the word typed there, and the same braces in the text or command put it in. {name:number} takes only a number, {name:word} only letters and digits, and {name:text} a whole sentence, which needs a word after it that ends the sentence.",
                ),
            );
            for (name, text, typed) in [
                (
                    "today date {format}",
                    "{date:{format}}",
                    "today date yyyymmdd + Enter",
                ),
                (
                    "pw {length:number}",
                    "{random:{length} clear}",
                    "pw 16 + Enter",
                ),
                (
                    "ai {prompt:text} !",
                    "claude -p {prompt}",
                    "ai 이 문장 다듬어 줘! + Enter",
                ),
            ] {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(name).monospace().strong());
                    ui.label("→");
                    ui.label(RichText::new(text).monospace());
                });
                ui.label(
                    RichText::new(format!("{}: {prefix}{typed}", t("You type")))
                        .weak()
                        .small(),
                );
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
                    ui.label(format!("→ {}", snippet_example(example, &now)));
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
        let r = &mut self.random;
        card(ui, Some(t("Random text")), |ui| {
            theme::note(
                ui,
                t(
                    "New at every use, such as a password. Pick the options, then put the variable in a snippet's text.",
                ),
            );
            row(ui, t("Length"), None, |ui| {
                ui.add(egui::Slider::new(&mut r.length, 4..=64));
            });
            row(ui, t("Characters"), None, |ui| {
                ui.checkbox(&mut r.symbols, t("Symbols"));
                ui.checkbox(&mut r.digits, t("Digits"));
                ui.checkbox(&mut r.lower, t("Small letters"));
                ui.checkbox(&mut r.upper, t("Capitals"));
            });
            if r.digits {
                row(ui, t("Digits at least"), None, |ui| {
                    ui.add(egui::DragValue::new(&mut r.min_digits).range(0..=16));
                });
            }
            if r.symbols {
                row(ui, t("Symbols at least"), None, |ui| {
                    ui.add(egui::DragValue::new(&mut r.min_symbols).range(0..=16));
                });
            }
            row(
                ui,
                t("Leave out look-alike characters"),
                Some("0 O o 1 l I"),
                |ui| toggle(ui, &mut r.clear),
            );
            // Something must be left to draw from.
            if !(r.upper || r.lower || r.digits || r.symbols) {
                r.lower = true;
            }
            divider(ui);
            let variable = r.variable();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&variable).monospace().strong());
                if theme::button(ui, t("Copy")).clicked() {
                    ui.ctx().copy_text(variable.clone());
                }
                if theme::button(ui, t("Add to the new snippet")).clicked() {
                    self.new_snippet.1.push_str(&variable);
                }
            });
            ui.label(
                RichText::new(format!("→ {}", snippet_example(&variable, &now)))
                    .monospace()
                    .weak(),
            );
        });
    }

    fn conversion_page(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.config.profiles[self.profile];
        let c = &mut p.conversion;
        card(ui, None, |ui| {
            row_for(
                ui,
                "conversion.toggle_hotkey",
                t("Pause/resume shortcut"),
                None,
                |ui| keys::field(ui, "toggle", &mut c.toggle_hotkey),
            );
        });
        card(ui, Some(t("Languages")), |ui| {
            theme::note(
                ui,
                t(
                    "Pairs conversion switches between, in both directions. A pair \
                     needs both input methods in your fcitx5 group.",
                ),
            );
            row_for(
                ui,
                "conversion.english_korean",
                t("English ↔ Korean"),
                None,
                |ui| toggle(ui, &mut c.english_korean),
            );
            row_for(
                ui,
                "conversion.english_japanese",
                t("English ↔ Japanese"),
                None,
                |ui| toggle(ui, &mut c.english_japanese),
            );
            row_for(
                ui,
                "conversion.korean_japanese",
                t("Korean ↔ Japanese"),
                None,
                |ui| toggle(ui, &mut c.korean_japanese),
            );
        });
        card(ui, Some(t("Keyboard layouts")), |ui| {
            row_for(
                ui,
                "conversion.latin_layout",
                t("English layout"),
                None,
                |ui| {
                    layout_combo(
                        ui,
                        "latin",
                        &mut c.latin_layout,
                        LatinLayout::ALL.iter().map(|l| (l.id(), l.label())),
                    )
                },
            );
            row_for(
                ui,
                "conversion.korean_layout",
                t("Korean layout"),
                Some(t("Japanese uses romaji on the English layout.")),
                |ui| {
                    layout_combo(
                        ui,
                        "korean",
                        &mut c.korean_layout,
                        KoreanLayout::ALL.iter().map(|l| (l.id(), l.label())),
                    )
                },
            );
        });
        card(ui, Some(t("When to convert")), |ui| {
            row_for(
                ui,
                "conversion.midword",
                t("Convert while typing"),
                Some(t("Before the word ends, once the other language is clear")),
                |ui| toggle(ui, &mut c.midword),
            );
            theme::row_when(
                ui,
                c.midword,
                "conversion.midword_min_keys",
                t("Keys before converting mid-word"),
                None,
                |ui| {
                    ui.add(egui::Slider::new(&mut c.midword_min_keys, 2..=6));
                },
            );
            row_for(
                ui,
                "conversion.convert_on_enter",
                t("Convert when pressing Enter"),
                None,
                |ui| toggle(ui, &mut c.convert_on_enter),
            );
            row_for(
                ui,
                "conversion.convert_on_pause",
                t("Convert when you pause"),
                Some(t("A pause in typing counts like Space or a period")),
                |ui| toggle(ui, &mut c.convert_on_pause),
            );
            theme::row_when(
                ui,
                c.convert_on_pause,
                "conversion.pause_ms",
                t("Pause (ms)"),
                Some(t("How long a pause counts as the end of a word")),
                |ui| {
                    ui.add(egui::Slider::new(&mut c.pause_ms, 200..=3000).step_by(100.0));
                },
            );
            row_for(
                ui,
                "conversion.first_word_only",
                t("First word only"),
                Some(t(
                    "Only the first word after you come into a field converts, where the mode is unknown; after that 한/영 is up to you",
                )),
                |ui| toggle(ui, &mut c.first_word_only),
            );
            row_for(
                ui,
                "conversion.protect_code",
                t("Leave code alone"),
                Some(t("build.sh, v2, URLs")),
                |ui| toggle(ui, &mut c.protect_code),
            );
        });
        card(ui, Some(t("Undo")), |ui| {
            row_for(
                ui,
                "conversion.undo_with_language_key",
                t("Undo with the language key"),
                Some(t(
                    "한/영 or your fcitx5 trigger key right after a conversion",
                )),
                |ui| toggle(ui, &mut c.undo_with_language_key),
            );
            theme::row_when(
                ui,
                c.undo_with_language_key,
                "conversion.show_undo_hint",
                t("Show what changed"),
                Some(t("A brief note at the cursor after each conversion")),
                |ui| toggle(ui, &mut c.show_undo_hint),
            );
            row_for(
                ui,
                "conversion.lock_after_switch",
                t("Keep the mode you switch to"),
                Some(t(
                    "The first letter typed after 한/영 or another switch key is taken as meant, so that word stays in its mode; a Korean particle after it still converts (Code를)",
                )),
                |ui| toggle(ui, &mut c.lock_after_switch),
            );
        });
    }

    fn rules_page(&mut self, ui: &mut egui::Ui) {
        theme::page_title(
            ui,
            t("Rules"),
            t(
                "Which profile and input method each program and field starts with, and the keys that change them.",
            ),
        );
        let names: Vec<String> = self
            .config
            .profiles
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let langs: Vec<Lang> = self
            .active_langs()
            .into_iter()
            .filter(|(_, on, _)| *on)
            .map(|(lang, _, _)| lang)
            .collect();
        let mut default = self.config.profile.clone();
        card(ui, None, |ui| {
            row(
                ui,
                t("Default profile"),
                Some(t(
                    "Used where no rule picks another. The other profiles follow its settings.",
                )),
                |ui| profile_combo(ui, "default-profile", &mut default, &names, false, false),
            );
        });
        if !default.eq_ignore_ascii_case(&self.config.profile) {
            self.config.set_default_profile(&default);
        }
        card(ui, Some(t("Programs and fields")), |ui| {
            theme::note(
                ui,
                t(
                    "A rule applies where its program and field both match; an empty one matches all. Both are regular expressions over the whole name, ignoring case. Programs go by the name fcitx5 reports: firefox, org\\.gnome\\..*, code|codium. Some Wayland apps report none.",
                ),
            );
            theme::note(
                ui,
                t(
                    "A terminal reports its own name, not the program running in it. To give one program rules of its own, start it in a window with its own name: foot --app-id=nvim nvim, kitty --class yazi yazi. That name is then the program here and under Keys.",
                ),
            );
            theme::note(
                ui,
                &tf(
                    "Fields go by what the app says they are for: {}. number also covers phone numbers, dates, and times; text is any other field.",
                    &prism_config::FIELD_KINDS.join(", "),
                ),
            );
            theme::note(
                ui,
                t(
                    "The first matching rule that sets a profile decides the profile, and likewise for the input method, which is selected when focus arrives from another program or field kind.",
                ),
            );
            ui.add_space(6.0);
            let mut remove = None;
            let mut swap = None;
            let count = self.config.rules.len();
            egui::ScrollArea::horizontal()
                .id_salt("rules-scroll")
                .max_width(ui.available_width())
                .show(ui, |ui| {
                    egui::Grid::new("rules")
                        .num_columns(5)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            for title in ["Program", "Field", "Profile", "Starts in"] {
                                ui.label(RichText::new(t(title)).strong());
                            }
                            ui.label("");
                            ui.end_row();
                            for (i, rule) in self.config.rules.iter_mut().enumerate() {
                                pattern_field(ui, &mut rule.program, t("any program"), 190.0);
                                pattern_field(ui, &mut rule.field, t("any field"), 130.0);
                                profile_combo(
                                    ui,
                                    ("rule", i),
                                    &mut rule.profile,
                                    &names,
                                    true,
                                    true,
                                );
                                lang_combo(ui, ("rule-im", i), &mut rule.input_method, &langs);
                                ui.horizontal(|ui| {
                                    if theme::icon_button(ui, "↑").clicked() && i > 0 {
                                        swap = Some((i, i - 1));
                                    }
                                    if theme::icon_button(ui, "↓").clicked() && i + 1 < count {
                                        swap = Some((i, i + 1));
                                    }
                                    if theme::icon_button(ui, "×")
                                        .on_hover_text(t("Remove"))
                                        .clicked()
                                    {
                                        remove = Some(i);
                                    }
                                });
                                ui.end_row();
                            }
                        });
                });
            if let Some((a, b)) = swap {
                self.config.rules.swap(a, b);
            }
            if let Some(i) = remove {
                self.config.rules.remove(i);
            }
            if theme::button(ui, t("Add rule")).clicked() {
                self.config.rules.push(Rule::default());
            }
        });
        self.key_rules_card(ui, &names, &langs);
        let recent = self.recent();
        card(ui, Some(t("Recently used")), |ui| {
            row(
                ui,
                t("Remember where you typed last"),
                Some(t(
                    "The last 8 programs and fields, as fcitx5 reports them, with the profile each gets now. Names only, gone when you log out; turning this off clears the list.",
                )),
                |ui| toggle(ui, &mut self.config.recent_fields),
            );
            if !self.config.recent_fields {
                return;
            }
            divider(ui);
            if recent.fields.is_empty() {
                ui.label(RichText::new(t("Nothing yet. Type somewhere and come back.")).weak());
                return;
            }
            let matcher = prism_config::RuleMatcher::new(&self.config.rules);
            let mut add = None;
            theme::list(ui, "recent-fields", |ui| {
                for (i, f) in recent.fields.iter().enumerate() {
                    let kinds: Vec<&str> = f.kinds.iter().map(String::as_str).collect();
                    let detail = format!(
                        "{} → {}",
                        kinds.join(", "),
                        self.profile_label(&matcher, &f.program, &kinds)
                    );
                    if theme::list_row_with(ui, &recent_name(f), &detail, |ui| {
                        theme::button(ui, t("Add rule")).clicked()
                    }) {
                        add = Some(i);
                    }
                }
            });
            if let Some(f) = add.and_then(|i| recent.fields.get(i)) {
                let (program, field) = f.patterns();
                self.config.rules.push(Rule {
                    program,
                    field,
                    profile: self.config.profile.clone(),
                    ..Rule::default()
                });
            }
        });
    }

    /// The addon's list, read again at most once a second.
    fn recent(&mut self) -> Recent {
        let now = std::time::Instant::now();
        match &self.recent {
            Some((read, recent)) if now.duration_since(*read).as_secs() < 1 => recent.clone(),
            _ => {
                let recent = Recent::parse(
                    &std::fs::read_to_string(paths::recent_fields_file()).unwrap_or_default(),
                );
                self.recent = Some((now, recent.clone()));
                recent
            }
        }
    }

    /// The profile the rules pick for a program's field, as shown to users.
    fn profile_label(
        &self,
        matcher: &prism_config::RuleMatcher,
        program: &str,
        kinds: &[&str],
    ) -> String {
        match self.config.profile_for(&matcher.matched(program, kinds)) {
            Some(i) => self.config.profiles[i].name.clone(),
            None => t("Off").to_string(),
        }
    }

    fn prediction_page(&mut self, ui: &mut egui::Ui) {
        let w = &mut self.config.profiles[self.profile].prediction;
        card(ui, None, |ui| {
            row_for(ui, "prediction.count", t("Suggestions"), None, |ui| {
                ui.add(egui::Slider::new(&mut w.count, 1..=5));
            });
            row_for(
                ui,
                "prediction.accept_key",
                t("Insert the first suggestion"),
                Some(t("Alt+1 to Alt+9 pick any suggestion")),
                |ui| keys::field(ui, "accept", &mut w.accept_key),
            );
            row_for(
                ui,
                "prediction.delay_ms",
                t("Wait before suggesting (ms)"),
                None,
                |ui| {
                    ui.add(egui::Slider::new(&mut w.delay_ms, 200..=3000).step_by(100.0));
                },
            );
        });
    }

    /// Keys that change the profile of a program's fields from then on.
    fn key_rules_card(&mut self, ui: &mut egui::Ui, names: &[String], langs: &[Lang]) {
        card(ui, Some(t("Keys")), |ui| {
            theme::note(
                ui,
                t(
                    "A key here changes the profile of the matching programs and fields from then on, until another key changes it, and selects an input method if you pick one. The key still does its job. A key whose profile is already in use does nothing, not even to the input method, so one key in two rules switches back and forth.",
                ),
            );
            theme::note(
                ui,
                t(
                    "vim in a terminal: Esc turns Prism Type off and selects English for its commands; i, a, o turn it back on. A game: Enter turns it off and selects English; Enter again, or T, brings the usual profile back.",
                ),
            );
            theme::note(
                ui,
                t(
                    "fcitx5 sees the keys, not the program's mode, so the two can get out of step: a game's chat closed with the mouse, i inside a vim command. The next key of a rule sets it right.",
                ),
            );
            let count = self.config.key_rules.len();
            self.rule_keys.resize(count, String::new());
            let mut remove = None;
            let mut swap = None;
            for (i, rule) in self.config.key_rules.iter_mut().enumerate() {
                divider(ui);
                ui.horizontal_wrapped(|ui| {
                    pattern_field(ui, &mut rule.program, t("any program"), 170.0);
                    pattern_field(ui, &mut rule.field, t("any field"), 120.0);
                    if theme::icon_button(ui, "↑").clicked() && i > 0 {
                        swap = Some((i, i - 1));
                    }
                    if theme::icon_button(ui, "↓").clicked() && i + 1 < count {
                        swap = Some((i, i + 1));
                    }
                    if theme::icon_button(ui, "×")
                        .on_hover_text(t("Remove"))
                        .clicked()
                    {
                        remove = Some(i);
                    }
                });
                ui.add_space(4.0);
                let mut add = Vec::new();
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("Keys"));
                    let mut gone = None;
                    for (k, key) in rule.keys.iter().enumerate() {
                        if theme::chip(ui, &keys::label(key)).clicked() {
                            gone = Some(k);
                        }
                    }
                    if let Some(k) = gone {
                        rule.keys.remove(k);
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if keys::field_named(
                        ui,
                        ("key-rule", i),
                        &mut self.rule_keys[i],
                        t("Add a key"),
                        self.record_esc,
                    ) && !self.rule_keys[i].is_empty()
                    {
                        add.push(plain_key(&std::mem::take(&mut self.rule_keys[i])));
                    }
                });
                for key in add {
                    if !rule.keys.contains(&key) {
                        rule.keys.push(key);
                    }
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("Profile"));
                    profile_combo_named(
                        ui,
                        ("key-rule-profile", i),
                        &mut rule.profile,
                        names,
                        Some(t("The usual one")),
                        true,
                    );
                    ui.add_space(8.0);
                    ui.label(t("Input method"));
                    lang_combo(ui, ("key-rule-im", i), &mut rule.input_method, langs);
                });
            }
            if let Some((a, b)) = swap {
                self.config.key_rules.swap(a, b);
                self.rule_keys.swap(a, b);
            }
            if let Some(i) = remove {
                self.config.key_rules.remove(i);
                self.rule_keys.remove(i);
            }
            divider(ui);
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, t("Add key rule")).clicked() {
                    self.config.key_rules.push(KeyRule::default());
                }
                if theme::button(ui, t("Add vim in a terminal")).clicked() {
                    self.config.key_rules.extend(KeyRule::vim());
                }
                if theme::button(ui, t("Add a game's chat"))
                    .on_hover_text(t("Put the game's program name in both rules."))
                    .clicked()
                {
                    self.config
                        .key_rules
                        .extend(KeyRule::game_chat("game-name", ""));
                }
                // Esc ends recording a key unless this is on. The switch
                // and its label wrap together.
                ui.allocate_ui(egui::vec2(0.0, theme::CONTROL), |ui| {
                    ui.horizontal(|ui| {
                        toggle(ui, &mut self.record_esc);
                        ui.add(egui::Label::new(t("Record Esc too")).extend())
                            .on_hover_text(t(
                                "While this is on, Esc pressed in \"Add a key\" is added as a key instead of ending the recording. Click elsewhere to end it.",
                            ));
                    });
                });
            });
        });
    }

    /// What follows the input method itself, with any feature on or off.
    fn input_page(&mut self, ui: &mut egui::Ui) {
        let input = &mut self.config.profiles[self.profile].input;
        card(ui, None, |ui| {
            row_for(
                ui,
                "input.show_mode",
                t("Show the input mode"),
                Some(t(
                    "A, 한, or あ at the cursor when you come into a field and when you type again after a long pause",
                )),
                |ui| toggle(ui, &mut input.show_mode),
            );
            ui.add_space(4.0);
            theme::note(
                ui,
                t(
                    "fcitx5 can show the mode itself when you switch or come into a field (fcitx5 settings, Global options, Behavior), for every program alike. This one also shows after a long pause and follows the profile. Use only one of the two: with both on, fcitx5's own label (en) shows instead of A.",
                ),
            );
        });
    }

    /// What this profile learns from typing, one card per feature that is
    /// on. What was learned is on the Learned data page.
    fn learning_page(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.config.profiles[self.profile];
        theme::note(
            ui,
            t(
                "What is learned from your typing stays in files on this computer. See and remove it under Learned data.",
            ),
        );
        ui.add_space(8.0);
        if p.conversion.enabled {
            let c = &mut p.conversion;
            card(ui, Some(t("Auto-conversion")), |ui| {
                row_for(
                    ui,
                    "conversion.learn_typed_words",
                    t("Learn words I type"),
                    Some(t(
                        "Names and terms in no dictionary that you keep typing, and the reading you choose with the switch key for keys that are a word in two languages.",
                    )),
                    |ui| toggle(ui, &mut c.learn_typed_words),
                );
                theme::row_when(
                    ui,
                    c.learn_typed_words,
                    "conversion.learn_typed_after",
                    t("Learn after this many uses"),
                    None,
                    |ui| {
                        ui.add(egui::Slider::new(&mut c.learn_typed_after, 1..=5));
                    },
                );
                row_for(
                    ui,
                    "conversion.learn_reverts",
                    t("Learn from conversions I undo"),
                    Some(t(
                        "A word you undo several times is left alone from then on.",
                    )),
                    |ui| toggle(ui, &mut c.learn_reverts),
                );
                theme::row_when(
                    ui,
                    c.learn_reverts,
                    "conversion.learn_after_reverts",
                    t("Undos before a word is left alone"),
                    None,
                    |ui| {
                        ui.add(egui::Slider::new(&mut c.learn_after_reverts, 1..=10));
                    },
                );
            });
        }
        if p.prediction.enabled {
            let w = &mut p.prediction;
            card(ui, Some(t("Word suggestions")), |ui| {
                row_for(
                    ui,
                    "prediction.learn",
                    t("Learn word pairs I type"),
                    Some(t(
                        "Which word you type after which. With this off, suggestions come only from pairs learned before.",
                    )),
                    |ui| toggle(ui, &mut w.learn),
                );
            });
        }
    }

    /// Words added by hand, shared by every profile.
    fn words_card(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.config;
        card(ui, Some(t("Your words")), |ui| {
            theme::note(
                ui,
                t(
                    "Words you add win when a word reads well in two languages, unless the words before or after it clearly say otherwise.",
                ),
            );
            ui.add_space(4.0);
            let mut remove = None;
            for (word, lang) in c.words.iter_mut() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(word.as_str()).size(theme::BODY));
                    ui.label(RichText::new("→").weak());
                    let mut chosen = lang_from_code(lang).unwrap_or(Lang::Latin);
                    theme::combo(
                        ui,
                        ("word", word.as_str()),
                        lang_label(chosen),
                        110.0,
                        |ui| {
                            for l in Lang::ALL {
                                ui.selectable_value(&mut chosen, l, lang_label(l));
                            }
                        },
                    );
                    *lang = lang_code(chosen).to_string();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::remove_button(ui) {
                            remove = Some(word.clone());
                        }
                    });
                });
            }
            if let Some(word) = remove {
                c.words.remove(&word);
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_word.0)
                        .hint_text(t("Word"))
                        .desired_width(180.0),
                );
                theme::combo(
                    ui,
                    "new-word-lang",
                    lang_label(self.new_word.1),
                    110.0,
                    |ui| {
                        for l in Lang::ALL {
                            ui.selectable_value(&mut self.new_word.1, l, lang_label(l));
                        }
                    },
                );
                let word = self.new_word.0.trim().to_string();
                if theme::button_enabled(ui, !word.is_empty(), t("Add")).clicked() {
                    c.words.insert(word, lang_code(self.new_word.1).to_string());
                    self.new_word.0.clear();
                }
            });
            theme::note(
                ui,
                t("Write the word the way it should end up: 뜸, github, ありがとう."),
            );
            divider(ui);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(t("Never convert these words")).size(theme::BODY));
            });
            ui.add_space(4.0);
            lines_editor(ui, &mut c.never_convert, 2, t("One per line"));
        });
    }

    /// The names of the profiles that learn something, for the data page.
    fn learning_in(&self, learns: impl Fn(&Profile) -> bool) -> String {
        let names: Vec<&str> = self
            .config
            .profiles
            .iter()
            .filter(|p| learns(p))
            .map(|p| p.name.as_str())
            .collect();
        if names.is_empty() {
            t("Learning is off in every profile.").to_string()
        } else {
            tf("Learning is on in: {}", &names.join(", "))
        }
    }

    /// Everything learned from typing, one card per file, all alike: what
    /// it is, who learns it, where it is kept, its entries, and a way to
    /// forget one or all of them.
    fn data_page(&mut self, ui: &mut egui::Ui) {
        theme::page_title(
            ui,
            t("Learned data"),
            t(
                "What Prism Type learned from your typing. It stays in files on this computer and is never sent anywhere.",
            ),
        );
        self.words_card(ui);
        let base = &self.config.profiles[self.config.base_index()].conversion;
        let (typed_after, undo_after) = (base.learn_typed_after.max(1), base.learn_after_reverts);
        let mut forgetting = self.config.forget;

        // Words typed and kept.
        let status = self.learning_in(|p| p.conversion.enabled && p.conversion.learn_typed_words);
        let typed = &mut self.typed;
        let mut words: Vec<(String, Lang, u32)> = typed
            .sorted()
            .into_iter()
            .map(|(w, l, n)| (w.to_string(), l, n))
            .collect();
        let known = |typed: &TypedWords, w: &str, n: u32| n >= typed_after || typed.is_chosen(w);
        words.sort_by_key(|(w, _, n)| !known(typed, w, *n));
        let mut forget = None;
        let mut forget_all = false;
        card(ui, Some(t("Words you type")), |ui| {
            row(
                ui,
                &tf("{} words", &words.len().to_string()),
                Some(&format!(
                    "{} {status}",
                    t(
                        "Words in no dictionary that you typed and kept; once known, they count as dictionary words."
                    ),
                )),
                |ui| {
                    forget_all =
                        theme::button_enabled(ui, !words.is_empty(), t("Forget all")).clicked();
                },
            );
            theme::path(ui, &paths::typed_words_file());
            forget_rows(
                ui,
                &mut forgetting.typed_learning_days,
                &mut forgetting.typed_learned_days,
            );
            if !words.is_empty() {
                divider(ui);
                theme::list(ui, "typed", |ui| {
                    for (word, lang, count) in &words {
                        let state = if *count >= TypedWords::ADDED {
                            t("added").to_string()
                        } else if typed.is_chosen(word) {
                            t("chosen").to_string()
                        } else if *count >= typed_after {
                            format!("{} ×{count}", t("known"))
                        } else {
                            format!("{} ×{count}", t("learning"))
                        };
                        let detail = format!("{} · {state}", lang_label(*lang));
                        if theme::list_row(ui, word, &detail) {
                            forget = Some(word.clone());
                        }
                    }
                });
            }
        });
        if forget.is_some() || forget_all {
            match forget {
                Some(word) => typed.remove(&word),
                None if forget_all => typed.clear(),
                None => {}
            }
            let _ = prism_config::write_private(
                &paths::typed_words_file(),
                typed.serialize().as_bytes(),
            );
        }

        // Conversions undone.
        let status = self.learning_in(|p| p.conversion.enabled && p.conversion.learn_reverts);
        let mut undone: Vec<(String, u32)> = self
            .learned
            .iter()
            .map(|(k, n)| (k.to_string(), n))
            .collect();
        undone.sort();
        let mut forget = None;
        let mut forget_all = false;
        card(ui, Some(t("Conversions you undid")), |ui| {
            row(
                ui,
                &tf("{} words", &undone.len().to_string()),
                Some(&format!(
                    "{} {status}",
                    t(
                        "How often you undid the conversion of a word; undone often enough, it is left alone."
                    ),
                )),
                |ui| {
                    forget_all =
                        theme::button_enabled(ui, !undone.is_empty(), t("Forget all")).clicked();
                },
            );
            theme::path(ui, &paths::learned_file());
            forget_rows(
                ui,
                &mut forgetting.reverts_learning_days,
                &mut forgetting.reverts_learned_days,
            );
            if !undone.is_empty() {
                divider(ui);
                theme::list(ui, "undone", |ui| {
                    for (keys, count) in &undone {
                        let hangul = KoreanLayout::Dubeolsik.compose(keys).text;
                        let state = if *count >= undo_after {
                            t("left alone")
                        } else {
                            t("counting")
                        };
                        let detail = format!("{hangul} · {state} ×{count}");
                        if theme::list_row(ui, keys, &detail) {
                            forget = Some(keys.clone());
                        }
                    }
                });
            }
        });
        if forget.is_some() || forget_all {
            match forget {
                Some(keys) => self.learned.remove(&keys),
                None => self.learned = Learned::default(),
            }
            let _ = prism_config::write_private(
                &paths::learned_file(),
                self.learned.serialize().as_bytes(),
            );
        }

        // Word pairs.
        let status = self.learning_in(|p| p.prediction.enabled && p.prediction.learn);
        let pairs = self.pairs.get_or_insert_with(read_pairs);
        let mut remove = None;
        let mut forget_all = false;
        card(ui, Some(t("Word pairs")), |ui| {
            row(
                ui,
                &tf("{} pairs", &pairs.len().to_string()),
                Some(&format!(
                    "{} {status}",
                    t("Which word you typed after which, for word suggestions."),
                )),
                |ui| {
                    forget_all =
                        theme::button_enabled(ui, !pairs.is_empty(), t("Forget all")).clicked();
                    if theme::button(ui, t("Refresh")).clicked() {
                        *pairs = read_pairs();
                    }
                },
            );
            theme::path(ui, &paths::word_pairs_file());
            forget_rows(
                ui,
                &mut forgetting.pairs_learning_days,
                &mut forgetting.pairs_learned_days,
            );
            if !pairs.is_empty() {
                divider(ui);
                theme::list(ui, "pairs", |ui| {
                    for (i, (prev, next, count, _)) in pairs.iter().enumerate() {
                        let prev = if prev == "^" {
                            t("(sentence start)")
                        } else {
                            prev.as_str()
                        };
                        if theme::list_row(ui, &format!("{prev} → {next}"), &format!("×{count}"))
                        {
                            remove = Some(i);
                        }
                    }
                });
            }
        });
        if let Some(i) = remove {
            pairs.remove(i);
            write_pairs(pairs);
        }
        if forget_all {
            let _ = std::fs::remove_file(paths::word_pairs_file());
            pairs.clear();
        }
        self.config.forget = forgetting;

        let recent = self.recent();
        card(ui, Some(t("Programs you used")), |ui| {
            let mut forget_all = false;
            row(
                ui,
                &tf("{} programs and fields", &recent.fields.len().to_string()),
                Some(if self.config.recent_fields {
                    t(
                        "Where you typed last, shown with the rules so one can be written for it. Names only, never text, and gone when you log out. Turned off in Rules.",
                    )
                } else {
                    t("Not recorded; it is turned on in Rules.")
                }),
                |ui| {
                    forget_all =
                        theme::button_enabled(ui, !recent.fields.is_empty(), t("Forget all"))
                            .clicked();
                },
            );
            theme::path(ui, &paths::recent_fields_file());
            if !recent.fields.is_empty() {
                divider(ui);
                theme::list(ui, "recent-data", |ui| {
                    for f in &recent.fields {
                        ui.horizontal(|ui| {
                            ui.label(recent_name(f));
                            ui.label(RichText::new(f.kinds.join(", ")).weak().size(theme::SMALL));
                        });
                    }
                });
            }
            if forget_all {
                // An empty file, not a missing one: the addon sees it change.
                let _ = prism_config::write_private(&paths::recent_fields_file(), b"");
                self.recent = None;
            }
        });

        // The debug log holds typed text too, while it is on.
        let log = paths::runtime_dir().join("debug.log");
        let size = std::fs::metadata(&log).map_or(0, |m| m.len());
        card(ui, Some(t("Debug log")), |ui| {
            let state = if self.config.debug_log {
                t("Recording is on; turn it off in About when done.")
            } else {
                t("Recording is off; it is turned on in About.")
            };
            row(
                ui,
                &tf("{} KB", &size.div_ceil(1024).to_string()),
                Some(&format!(
                    "{} {state}",
                    t(
                        "Keys and actions recorded to find a bug. It contains what you typed and is removed when you log out."
                    ),
                )),
                |ui| {
                    if theme::button_enabled(ui, size > 0, t("Forget all")).clicked() {
                        self.status = match std::fs::write(&log, "") {
                            Ok(()) => t("Debug log cleared").into(),
                            Err(e) => tf("Could not clear the debug log: {}", &e.to_string()),
                        };
                    }
                },
            );
            theme::path(ui, &log);
        });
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
            for (label, path) in [
                (t("Settings"), paths::config_file()),
                (t("Data"), paths::data_dir()),
                (t("Models"), paths::models_dir()),
                (t("Runtime"), paths::runtime_dir()),
            ] {
                row(ui, label, None, |ui| theme::path(ui, &path));
            }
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
            let log = paths::runtime_dir().join("debug.log");
            let size = std::fs::metadata(&log).map_or(0, |m| m.len());
            row(
                ui,
                t("Recorded log"),
                Some(&if size == 0 {
                    t("Empty.").to_string()
                } else {
                    tf(
                        "{} KB. Copy adds the version and desktop, for an issue report.",
                        &size.div_ceil(1024).to_string(),
                    )
                }),
                |ui| {
                    if theme::button_enabled(ui, size > 0, t("Copy")).clicked() {
                        match debug_report(&log) {
                            Ok(text) => {
                                ui.ctx().copy_text(text);
                                self.status = t("Debug log copied").into();
                            }
                            Err(e) => self.status = e,
                        }
                    }
                    if theme::button_enabled(ui, size > 0, t("Clear")).clicked() {
                        self.status = match std::fs::write(&log, "") {
                            Ok(()) => t("Debug log cleared").into(),
                            Err(e) => tf("Could not clear the debug log: {}", &e.to_string()),
                        };
                    }
                },
            );
        });
        let mut reset = false;
        let mut purge = false;
        card(ui, Some(t("Start over")), |ui| {
            row(
                ui,
                t("Reset settings"),
                Some(t(
                    "Puts every setting back to its default. Models, downloaded files, and learned words stay. Takes effect when you save.",
                )),
                |ui| {
                    reset = theme::button(ui, t("Reset settings")).clicked();
                },
            );
            row(
                ui,
                t("Remove everything"),
                Some(t(
                    "Deletes settings, learned words, and downloaded models. Program files are removed by your package manager or `prism-type uninstall`.",
                )),
                |ui| {
                    let button = egui::Button::new(
                        RichText::new(t("Delete all Prism Type data")).color(Color32::WHITE),
                    )
                    .fill(theme::error(ui));
                    purge = ui.add_enabled(self.purge_confirm, button).clicked();
                    ui.checkbox(&mut self.purge_confirm, t("I understand"));
                },
            );
        });
        if reset {
            self.config = Config {
                models: std::mem::take(&mut self.config.models),
                providers: self.config.providers.clone(),
                ..Config::default()
            };
            self.profile = 0;
        }
        {
            if purge {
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
                self.pairs = None;
            }
        }
    }
}

/// Picks a profile. `allow_unset` adds an empty choice that leaves the
/// profile to other rules, and `allow_off` one that turns Prism Type off.
fn profile_combo(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    names: &[String],
    allow_unset: bool,
    allow_off: bool,
) {
    let unset = allow_unset.then(|| t("No change"));
    profile_combo_named(ui, id, value, names, unset, allow_off);
}

/// A profile picker; `unset` names the empty choice, when there is one.
fn profile_combo_named(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    names: &[String],
    unset: Option<&str>,
    allow_off: bool,
) {
    let off = value.eq_ignore_ascii_case(PROFILE_OFF);
    let shown = if off {
        t("Off").to_string()
    } else if value.trim().is_empty() {
        unset.unwrap_or(t("No change")).to_string()
    } else if names.iter().any(|n| n.eq_ignore_ascii_case(value.trim())) {
        value.clone()
    } else {
        tf("{} (missing)", value)
    };
    theme::combo(ui, id, shown, 150.0, |ui| {
        if let Some(unset) = unset {
            ui.selectable_value(value, String::new(), unset);
        }
        if allow_off {
            ui.selectable_value(value, PROFILE_OFF.to_string(), t("Off"));
        }
        for name in names {
            ui.selectable_value(value, name.clone(), name);
        }
    });
}

/// A rule's pattern over program names or field kinds.
fn pattern_field(ui: &mut egui::Ui, value: &mut String, hint: &str, width: f32) {
    ui.vertical(|ui| {
        ui.add_sized(
            [width, 24.0],
            egui::TextEdit::singleline(value).hint_text(hint),
        );
        if let Some(e) = prism_config::rule_pattern_error(value) {
            ui.colored_label(
                theme::error(ui),
                t("Not a valid pattern; matching the exact name"),
            )
            .on_hover_text(e);
        }
    });
}

/// A recorded key as key rules name it: Shift with a letter is the capital.
fn plain_key(recorded: &str) -> String {
    match recorded.strip_prefix("Shift+") {
        Some(letter) if letter.len() == 1 && letter.as_bytes()[0].is_ascii_lowercase() => {
            letter.to_ascii_uppercase()
        }
        _ => recorded.to_string(),
    }
}

/// Picks the language a rule's fields start in, among the group's; empty
/// leaves the input method alone.
fn lang_combo(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    langs: &[Lang],
) {
    let current = lang_from_code(value);
    let shown = current.map_or(t("No change"), lang_label);
    theme::combo(ui, id, shown, 110.0, |ui| {
        ui.selectable_value(value, String::new(), t("No change"));
        // A language no longer in the group stays listed while picked.
        for lang in Lang::ALL {
            if langs.contains(&lang) || current == Some(lang) {
                ui.selectable_value(value, lang_code(lang).to_string(), lang_label(lang));
            }
        }
    });
}

/// The names presets can pick.
fn model_names(config: &Config) -> Vec<String> {
    config.models.iter().map(|m| m.name.clone()).collect()
}

/// Picks a GGUF file from the models folder.
fn local_file_picker(ui: &mut egui::Ui, model: &mut String) {
    let files: Vec<String> = catalog::files()
        .iter()
        .filter_map(|(p, _)| Some(p.file_name()?.to_string_lossy().to_string()))
        .collect();
    let shown = if model.is_empty() {
        t("None").to_string()
    } else {
        model.clone()
    };
    // File names are long; the picker gives way in a narrow window.
    let width = 260.0_f32.min(ui.available_width() - 30.0).max(120.0);
    theme::combo(ui, "local-file", shown, width, |ui| {
        for f in &files {
            ui.selectable_value(model, f.clone(), f);
        }
        if files.is_empty() {
            ui.label(RichText::new(t("No model files yet.")).weak());
        }
    });
}

/// Picks a model by name. With `allow_default`, empty means the profile's
/// default; otherwise it means the first model.
fn model_picker(
    ui: &mut egui::Ui,
    id: &str,
    route: &mut String,
    allow_default: bool,
    names: &[String],
) {
    let empty = match names.first() {
        _ if allow_default => t("Default").to_string(),
        Some(first) => tf("First model ({})", first),
        None => t("No models yet").to_string(),
    };
    let shown = if route.trim().is_empty() {
        empty.clone()
    } else if names.iter().any(|n| n.eq_ignore_ascii_case(route.trim())) {
        route.clone()
    } else {
        tf("{} (missing)", route)
    };
    theme::combo(ui, id, shown, 220.0, |ui| {
        ui.selectable_value(route, String::new(), empty);
        for n in names {
            ui.selectable_value(route, n.clone(), n);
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
        .unwrap_or(t("Automatic (from fcitx5)"));
    theme::combo(ui, id, current, 220.0, |ui| {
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
                            if theme::button_enabled(ui, dirty, t("Revert")).clicked() {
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
                // The margin is inside the scroll area, so the scroll bar
                // sits at the window's edge.
                egui::Frame::new().fill(ui.visuals().panel_fill),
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
                    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                        ui.set_max_width(ui.available_width().min(880.0));
                        // Profiles other than the default one mark what they set
                        // themselves, and edits keep that up to date.
                        let before = self.config.clone();
                        let own = (self.profile != self.config.base_index())
                            .then(|| self.config.profiles[self.profile].overrides.clone());
                        theme::set_own(own.filter(|_| matches!(self.page, Page::Profile(_))));
                        let shown = self.profile;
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
                                    Part::Ai => self.presets_page(ui),
                                    Part::Conversion => self.conversion_page(ui),
                                    Part::Snippets => self.snippets_page(ui),
                                    Part::Prediction => self.prediction_page(ui),
                                    Part::Input => self.input_page(ui),
                                    Part::Learning => self.learning_page(ui),
                                }
                            }
                            Page::Models => self.models_page(ui),
                            Page::Rules => self.rules_page(ui),
                            Page::Data => self.data_page(ui),
                            Page::About => self.about_page(ui),
                        }
                        theme::set_own(None);
                        self.config.track_overrides(&before);
                        if let Some(key) = theme::take_reset() {
                            self.config.reset_override(shown, &key);
                        }
                    });
                });
            });
    }
}

/// Lines of the debug log a copy takes, from the end; enough for one bug and
/// small enough to paste into an issue.
const REPORT_LINES: usize = 3000;

/// The end of the debug log with the version and desktop on top, for an
/// issue report.
fn debug_report(log: &std::path::Path) -> Result<String, String> {
    let text = std::fs::read_to_string(log)
        .map_err(|e| tf("Could not read the debug log: {}", &e.to_string()))?;
    let lines: Vec<&str> = text.lines().collect();
    let tail = &lines[lines.len().saturating_sub(REPORT_LINES)..];
    let env = |name| std::env::var(name).unwrap_or_else(|_| "?".into());
    Ok(format!(
        "Prism Type {} · {} · {}\n{}\n",
        env!("CARGO_PKG_VERSION"),
        env("XDG_CURRENT_DESKTOP"),
        env("XDG_SESSION_TYPE"),
        tail.join("\n")
    ))
}
