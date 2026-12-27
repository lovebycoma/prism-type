//! The settings window. Everything Prism Type does lives in a profile: the
//! sidebar picks one and lists its pages, then what every profile shares.

mod about;
mod automation;
mod bind;
mod conversion;
mod data;
mod general;
mod models;
mod profile;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::widget::{self, column, container, mouse_area, space};
use iced::{Alignment, Element, Length, Padding, Size, Subscription, Task};
use prism_config::recent::Recent;
use prism_config::{Config, PROFILE_OFF, Profile, paths};
use prism_core::{Lang, Layouts, Learned, TypedWords};

pub use bind::Msg;

/// What a page draws.
type El<'a> = Element<'a, Msg>;
use bind::{msg, msg_if};

use crate::i18n::{t, tf};
use crate::ui;

/// A part of a profile. The overview is the profile's own page.
#[derive(PartialEq, Clone, Copy)]
enum Part {
    Overview,
    Conversion,
    Prediction,
    Input,
    Learning,
}

/// A profile's pages. The feature pages show while their feature is on.
const PARTS: [(Part, &str); 5] = [
    (Part::Overview, "settings.overview"),
    (Part::Conversion, "common.auto_conversion"),
    (Part::Prediction, "common.word_suggestions"),
    (Part::Input, "common.input_method"),
    (Part::Learning, "settings.learning"),
];

impl Part {
    fn shown(self, profile: &Profile) -> bool {
        match self {
            Part::Overview | Part::Input => true,
            Part::Conversion => profile.conversion.enabled,
            Part::Prediction => profile.prediction.enabled,
            // Only features that learn something.
            Part::Learning => {
                profile.conversion.enabled
                    || profile.prediction.enabled
                    || profile.assistant.enabled
            }
        }
    }

    fn icon(self) -> ui::Icon {
        match self {
            Part::Overview => ui::Icon::Overview,
            Part::Conversion => ui::Icon::Languages,
            Part::Prediction => ui::Icon::Lightbulb,
            Part::Input => ui::Icon::Keyboard,
            Part::Learning => ui::Icon::GraduationCap,
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Page {
    General,
    Profile(Part),
    /// Shared by every profile: the automations, the models, and what was
    /// learned.
    Automations,
    Models,
    Data,
    About,
}

const SHARED: [(Page, &str); 3] = [
    (Page::Automations, "common.automations"),
    (Page::Models, "common.models"),
    (Page::Data, "common.learned_data"),
];

impl Page {
    fn icon(self) -> ui::Icon {
        match self {
            Page::General => ui::Icon::Settings,
            Page::Profile(part) => part.icon(),
            Page::Models => ui::Icon::Boxes,
            Page::Automations => ui::Icon::Zap,
            Page::Data => ui::Icon::Database,
            Page::About => ui::Icon::Info,
        }
    }
}

#[derive(Default)]
struct Download {
    done: u64,
    total: u64,
    error: Option<String>,
    finished: bool,
    cancel: bool,
}

type Pair = (String, String, u32, String);

/// The page's scrolling area, by name.
const PAGE: &str = "page";

/// How long typing must stop before the settings are saved, how long a
/// note about what happened stays, and how many saves can be taken back.
const SAVE_AFTER: Duration = Duration::from_millis(700);
const NOTE_FOR: Duration = Duration::from_secs(5);
const UNDO_STEPS: usize = 50;

/// How what a note tells about can be taken back.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Back {
    No,
    /// The last save of the settings.
    Save,
    /// The last removal of learned data.
    Removal,
}

/// What a message was, for saving.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Change {
    Typed,
    Clock,
    Other,
}

pub struct Settings {
    page: Page,
    /// How often what the window shows changed as a whole.
    screens: u32,
    /// The sidebar is put away, in a window wide enough to hold it.
    sidebar_hidden: bool,
    /// The sidebar is open over the page, in a window too narrow for both.
    drawer: bool,
    profile: usize,
    config: Config,
    saved: Config,
    /// The settings before each save, to take one back, and the ones
    /// taken back.
    undo: Vec<Config>,
    redo: Vec<Config>,
    /// When typing has stopped long enough to save.
    save_at: Option<Instant>,
    /// The date and time formats being written by hand, by their field.
    own_formats: std::collections::BTreeSet<String>,
    /// What the lists of learned data are searched for, by list.
    sought: std::collections::BTreeMap<&'static str, String>,
    /// A model or an automation being tried.
    trial: Option<crate::worker::Trial>,
    /// What just happened, shown for a while, and how to take it back.
    note: Option<(String, Instant, Back)>,
    /// A file of learned data as it was before the last removal from it;
    /// nothing if it didn't exist.
    erased: Option<(std::path::PathBuf, Option<Vec<u8>>)>,
    status: String,
    learned: Learned,
    typed: TypedWords,
    input_methods: Vec<String>,
    /// The keyboard fcitx5-hangul is set to, by its name.
    hangul_layout: Option<String>,
    /// What the keys type in each mode.
    layouts: Layouts,
    /// The fcitx5 group in use, read again and again on a thread, since
    /// it changes while the window is open.
    group: Arc<Mutex<Group>>,
    /// The window is not the one in use: nothing is read again meanwhile.
    away: Arc<AtomicBool>,
    /// The screen the Automation page shows, and the automation open in it.
    automation_view: automation::View,
    selected_automation: usize,
    /// The entry being dragged to another place in its list.
    dragged: Option<automation::Drag>,
    /// The secrets file's entries, read when the Automation page shows, and
    /// a name being added.
    secrets: Option<Vec<(String, String)>>,
    new_secret: String,
    /// A secret's value changed and isn't in the file yet.
    secrets_edited: bool,
    /// Why commands, or the secrets, can't be used, if they can't.
    commands_off: Option<String>,
    secrets_off: Option<String>,
    selected_model: usize,
    /// The .gguf files in the models folder with their sizes, read while
    /// the Models page shows.
    model_files: Vec<(std::path::PathBuf, u64)>,
    downloads: Vec<(String, Arc<Mutex<Download>>)>,
    confirm_delete: Option<String>,
    /// The random text being put together on the Automation page.
    new_word: (String, Lang),
    /// Esc is recorded as a key of a key rule instead of ending recording.
    purge_confirm: bool,
    /// Learned word pairs as (previous, next, count, the rest of the
    /// line: the day last seen), read when shown.
    pairs: Option<Vec<Pair>>,
    /// The addon's list of recent programs and fields, and when it was read.
    recent: Option<(std::time::Instant, Recent)>,
    /// The addon's instructions typed for automations, and when they were read.
    instructions: Option<(std::time::Instant, Vec<String>)>,
    /// A model link being typed, and why the last one didn't work.
    model_link: String,
    link_error: Option<String>,

    /// The appearance, and whether PRISM_GUI_THEME fixed it.
    dark: bool,
    fixed_look: bool,
    /// The field typed in, the multi-line fields on screen, and the
    /// shortcut being recorded.
    typing: Option<bind::Typing>,
    areas: bind::Areas,
    /// The multi-line field used last, and how it writes its text.
    edited: Option<(String, bind::Set)>,
    recording: Option<bind::Recording>,
    /// The message being applied replaced the whole config, so nothing in
    /// it is a profile's own change.
    replaced: bool,
    /// What the window does after the message being applied.
    tasks: Vec<Task<Msg>>,
}

fn initial_page() -> Page {
    let wanted = std::env::var("PRISM_GUI_TAB")
        .unwrap_or_default()
        .to_lowercase();
    match wanted.as_str() {
        "features" | "profile" | "profiles" => Page::Profile(Part::Overview),
        "automation" | "presets" | "actions" | "snippets" | "rules" | "apps" => Page::Automations,
        "models" | "ai" | "assistant" => Page::Models,
        "learning" => Page::Profile(Part::Learning),
        "input" => Page::Profile(Part::Input),
        "data" | "learned" | "privacy" => Page::Data,
        "conversion" | "auto" => Page::Profile(Part::Conversion),
        "suggestions" | "prediction" => Page::Profile(Part::Prediction),
        "about" => Page::About,
        _ => Page::General,
    }
}

fn lang_label(lang: Lang) -> &'static str {
    match lang {
        Lang::Latin => t("settings.english"),
        Lang::Hangul => t("settings.korean"),
        Lang::Kana => t("settings.japanese"),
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
        t("settings.no_name").to_string()
    } else {
        f.program.clone()
    }
}

/// The names a block can pick.
fn model_names(config: &Config) -> Vec<String> {
    config.models.iter().map(|m| m.name.clone()).collect()
}

/// A line one pixel thick down the side of a bar.
fn upright<'a>() -> Element<'a, Msg> {
    ui::bar(space().width(1).height(Length::Fill), ui::palette().line).into()
}

impl Settings {
    pub fn new() -> (Self, Task<Msg>) {
        let (config, status) = match Config::load() {
            Ok(c) => (c, String::new()),
            Err(e) => (Config::default(), tf("settings.config_error", &e)),
        };
        let learned =
            Learned::parse(&std::fs::read_to_string(paths::learned_file()).unwrap_or_default());
        let typed = TypedWords::parse(
            &std::fs::read_to_string(paths::typed_words_file()).unwrap_or_default(),
        );
        let forced = ui::forced_dark();
        let group = Group::read();
        let away = Arc::new(AtomicBool::new(false));
        let mut settings = Settings {
            page: initial_page(),
            screens: 0,
            sidebar_hidden: false,
            drawer: false,
            // PRISM_GUI_PROFILE opens another profile, for screenshots.
            profile: std::env::var("PRISM_GUI_PROFILE")
                .ok()
                .and_then(|name| config.profiles.iter().position(|p| p.name == name))
                .unwrap_or_else(|| config.base_index()),
            saved: config.clone(),
            undo: Vec::new(),
            redo: Vec::new(),
            save_at: None,
            own_formats: Default::default(),
            sought: Default::default(),
            trial: None,
            note: None,
            erased: None,
            config,
            status,
            learned,
            typed,
            input_methods: group.input_methods.clone(),
            hangul_layout: group.hangul.clone(),
            layouts: group.layouts,
            group: watch_group(group, away.clone()),
            away,
            automation_view: Default::default(),
            selected_automation: 0,
            dragged: None,
            secrets: None,
            new_secret: String::new(),
            secrets_edited: false,
            commands_off: None,
            secrets_off: None,
            selected_model: 0,
            model_files: Vec::new(),
            new_word: (String::new(), Lang::Hangul),
            downloads: Vec::new(),
            confirm_delete: None,
            purge_confirm: false,
            pairs: None,
            recent: None,
            instructions: None,
            model_link: String::new(),
            link_error: None,
            dark: forced.unwrap_or(false),
            fixed_look: forced.is_some(),
            typing: None,
            areas: bind::Areas::new(),
            edited: None,
            recording: None,
            replaced: false,
            tasks: Vec::new(),
        };
        settings.after();
        (settings, iced::system::theme().map(Msg::Appearance))
    }

    pub fn theme(&self) -> iced::Theme {
        ui::theme(self.dark)
    }

    /// The window's background, a shade the eye can't tell apart after
    /// each click, key, and scroll. The software renderer draws
    /// the window once for every part that changed, with a mask over
    /// everything else, which took up to half a second for a new page on
    /// a 4K screen; a new background makes it draw the window once. It
    /// also misses parts that changed (text in the same place as before),
    /// so the shade must differ however many changes come before a frame:
    /// with two shades, a click followed by a scroll came back to the first.
    pub fn style(&self, theme: &iced::Theme) -> iced::theme::Style {
        let mut style = iced::theme::Base::base(theme);
        style.background_color.b -= (self.screens % 64) as f32 * 1e-5;
        style
    }

    /// Keys for shortcuts and Ctrl+S, the system's appearance, and, while
    /// the page shows something that changes on its own, the clock.
    pub fn subscription(&self) -> Subscription<Msg> {
        let keys = iced::event::listen_with(|event, status, _| match event {
            // Esc in a field only leaves the field.
            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                ..
            }) if status == iced::event::Status::Captured => None,
            iced::Event::Keyboard(event @ iced::keyboard::Event::KeyPressed { .. }) => {
                Some(Msg::Key(event))
            }
            _ => None,
        });
        // A drag ends wherever the button is let go, or the pointer leaves.
        let drop = if self.dragged.is_some() {
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(
                    iced::mouse::Event::ButtonReleased(_) | iced::mouse::Event::CursorLeft,
                ) => Some(msg(Settings::drop_dragged)),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        let look = iced::system::theme_changes().map(Msg::Appearance);
        let clock = if self.watching() {
            iced::time::every(std::time::Duration::from_millis(400)).map(|_| Msg::Tick)
        } else {
            Subscription::none()
        };
        let close = iced::window::close_requests().map(Msg::Close);
        // A window left for another reads nothing until it is back.
        let focus = iced::event::listen_with(|event, _, _| match event {
            iced::Event::Window(iced::window::Event::Focused) => {
                Some(msg(|s| s.away.store(false, Ordering::Relaxed)))
            }
            iced::Event::Window(iced::window::Event::Unfocused) => {
                Some(msg(|s| s.away.store(true, Ordering::Relaxed)))
            }
            _ => None,
        });
        Subscription::batch([keys, drop, look, clock, close, focus])
    }

    /// Whether the page shows something that changes on its own.
    fn watching(&self) -> bool {
        let downloading = self.downloads.iter().any(|(_, download)| {
            download
                .lock()
                .is_ok_and(|d| !d.finished && d.error.is_none())
        });
        let busy = downloading
            || self.trial.as_ref().is_some_and(|trial| trial.running())
            || self.save_at.is_some()
            || self.note.is_some();
        // Files and the fcitx5 group may change under the pages that show
        // them, which only matters while the window is the one in use.
        let shows = matches!(
            self.page,
            Page::General | Page::Profile(_) | Page::Models | Page::Data | Page::About
        );
        busy || (shows && !self.away.load(Ordering::Relaxed))
    }

    /// Runs after every message: keeps the page and the profile on screen
    /// ones that exist, and reads what the page shows from files. Drawing
    /// can't do either: it only reads the settings.
    fn after(&mut self) {
        if let Some(trial) = &mut self.trial {
            trial.poll();
        }
        if self.profile >= self.config.profiles.len() {
            if self.config.profiles.is_empty() {
                self.config.profiles.push(Profile::default());
            }
            self.profile = self.config.profiles.len() - 1;
        }
        // A page whose feature was turned off goes away.
        if let Page::Profile(part) = self.page
            && !part.shown(&self.config.profiles[self.profile])
        {
            self.page = Page::Profile(Part::Overview);
        }
        if let Ok(group) = self.group.lock()
            && (group.input_methods != self.input_methods
                || group.hangul != self.hangul_layout
                || group.layouts != self.layouts)
        {
            self.input_methods.clone_from(&group.input_methods);
            self.hangul_layout.clone_from(&group.hangul);
            self.layouts = group.layouts;
            // The clock alone doesn't draw the window anew.
            self.screens = self.screens.wrapping_add(1);
        }
        // What the profiles and the engine read of the automations.
        self.config.distribute();
        if self.page != Page::Automations {
            self.automation_view = Default::default();
        }
        match self.page {
            Page::Automations => {
                self.automation_refresh();
                self.read_recent();
            }
            Page::Models => self.models_refresh(),
            Page::Data => {
                self.read_recent();
                self.read_instructions();
                self.data_refresh();
            }
            _ => {}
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
                    return Err(tf("settings.needs_name", t(what)));
                }
                if !seen.insert(key) {
                    return Err(tf("settings.same_name", name.trim()));
                }
            }
            Ok(())
        };
        unique(
            c.profiles.iter().map(|p| p.name.clone()).collect(),
            "settings.a_profile",
        )?;
        unique(
            c.automations.iter().map(|x| x.name.clone()).collect(),
            "settings.an_automation",
        )?;
        unique(model_names(&c), "settings.a_model")?;
        if c.profiles
            .iter()
            .any(|p| p.name.trim().eq_ignore_ascii_case(PROFILE_OFF))
        {
            return Err(t("settings.name_reserved").into());
        }
        Ok(c)
    }

    fn dirty(&self) -> bool {
        self.secrets_edited
            || match self.synced() {
                Ok(c) => c != self.saved,
                Err(_) => true,
            }
    }

    /// Whether the screen's changes wait for Save or for the screen to be
    /// left: an automation's command typed halfway must never run.
    pub(super) fn drafting(&self) -> bool {
        self.page == Page::Automations && !matches!(self.automation_view, automation::View::List)
    }

    fn save(&mut self) {
        self.save_at = None;
        match self.synced().and_then(|c| c.save().map(|_| c)) {
            Ok(c) => {
                let before = std::mem::replace(&mut self.saved, c);
                if before != self.saved {
                    self.undo.push(before);
                    if self.undo.len() > UNDO_STEPS {
                        self.undo.remove(0);
                    }
                    self.redo.clear();
                }
                match self.save_secrets() {
                    Ok(()) => self.tell(t("settings.saved"), Back::Save),
                    Err(e) => self.status = e,
                }
            }
            Err(e) => self.status = tf("settings.not_saved", &e),
        }
    }

    /// Tries a request against the daemon, which reads the saved settings.
    pub(super) fn try_out(&mut self, what: String, request: prism_ai::TaskRequest) {
        if self.dirty() {
            self.save();
        }
        self.trial = Some(crate::worker::Trial::start(what, request));
    }

    /// How the trial of `what` goes, if it is the one tried last.
    pub(super) fn trial_of<'a>(&'a self, what: &str) -> Option<Element<'a, Msg>> {
        let trial = self.trial.as_ref().filter(|trial| trial.what == what)?;
        Some(match &trial.result {
            None if trial.streamed().is_empty() => {
                ui::working(t("settings.model_waiting"), trial.turn)
            }
            None => ui::quote(trial.streamed().to_string()),
            Some(Ok(done)) => column![
                ui::success(tf(
                    "settings.model_answered",
                    &format!("{:.1}", done.elapsed_ms as f32 / 1000.0)
                )),
                ui::quote(done.text.clone())
            ]
            .spacing(8)
            .into(),
            Some(Err(e)) => ui::callout(ui::Tone::Danger, e.clone()),
        })
    }

    pub(super) fn close(&mut self) {
        if self.dirty() && self.synced().is_ok() {
            self.save();
        }
    }

    /// Shows what just happened for a while.
    pub(super) fn tell(&mut self, text: &str, back: Back) {
        self.note = Some((text.to_string(), Instant::now() + NOTE_FOR, back));
    }

    /// Keeps a file of learned data as it is, before something is removed
    /// from it.
    pub(super) fn keep_file(&mut self, path: &std::path::Path) {
        self.erased = Some((path.to_path_buf(), std::fs::read(path).ok()));
    }

    /// Puts the file back as it was before the last removal.
    fn restore_file(&mut self) {
        let Some((path, bytes)) = self.erased.take() else {
            return;
        };
        let done = match bytes {
            Some(bytes) => prism_config::write_private(&path, &bytes),
            None => std::fs::remove_file(&path),
        };
        if let Err(e) = done {
            self.status = tf("settings.not_saved", &e.to_string());
            return;
        }
        self.read_learned();
        self.tell(t("settings.undone"), Back::No);
    }

    /// Reads what was learned from its files.
    fn read_learned(&mut self) {
        let read = |path| std::fs::read_to_string(path).unwrap_or_default();
        self.learned = Learned::parse(&read(paths::learned_file()));
        self.typed = TypedWords::parse(&read(paths::typed_words_file()));
        self.pairs = None;
        self.recent = None;
        self.instructions = None;
    }

    /// Saves what changed: at once, or once typing has stopped. A screen
    /// that drafts is saved when it is left.
    pub(super) fn autosave(&mut self, change: Change, drafted: bool) {
        let now = Instant::now();
        if !self.status.is_empty() {
            let status = std::mem::take(&mut self.status);
            self.tell(&status, Back::No);
        }
        if self.note.as_ref().is_some_and(|(_, until, _)| *until < now) {
            self.note = None;
        }
        let Ok(config) = self.synced() else { return };
        if config == self.saved && !self.secrets_edited {
            self.save_at = None;
            return;
        }
        if self.drafting() {
            return;
        }
        match change {
            Change::Typed if !drafted => self.save_at = Some(now + SAVE_AFTER),
            Change::Clock if self.save_at.is_some_and(|at| at > now) => {}
            _ => self.save(),
        }
    }

    /// Takes the last save back, or with `again` the last one taken back.
    pub(super) fn step_back(&mut self, again: bool) {
        if self.drafting() {
            return;
        }
        if self.dirty() {
            self.save();
        }
        let (from, to) = if again {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        let Some(config) = from.pop() else { return };
        if let Err(e) = config.save() {
            from.push(config);
            self.status = tf("settings.not_saved", &e);
            return;
        }
        to.push(std::mem::replace(&mut self.saved, config.clone()));
        self.config = config;
        self.replaced = true;
        let back = if again { Back::No } else { Back::Save };
        self.tell(
            t(if again {
                "settings.redone"
            } else {
                "settings.undone"
            }),
            back,
        );
    }

    /// Goes back to the saved settings, on the page that is open.
    fn revert(&mut self) {
        let (config, status) = match Config::load() {
            Ok(c) => (c, String::new()),
            Err(e) => (Config::default(), tf("settings.config_error", &e)),
        };
        let open = self.open_automation_name();
        self.replaced = true;
        self.save_at = None;
        self.saved = config.clone();
        self.config = config;
        self.status = status;
        self.secrets = None;
        self.secrets_edited = false;
        self.pairs = None;
        self.reopen_automation(open);
    }

    fn active_langs(&self) -> [(Lang, bool, &'static str); 3] {
        let has = |test: &dyn Fn(&str) -> bool| self.input_methods.iter().any(|n| test(n));
        [
            (
                Lang::Latin,
                has(&|n| n.starts_with("keyboard-")),
                "common.keyboard_layout",
            ),
            (
                Lang::Hangul,
                has(&|n| n == "hangul" || n == "semoe"),
                "fcitx5-hangul",
            ),
            (Lang::Kana, has(&|n| n == "mozc"), "fcitx5-mozc"),
        ]
    }

    /// The languages the fcitx5 group has.
    fn langs(&self) -> Vec<Lang> {
        self.active_langs()
            .into_iter()
            .filter(|(_, on, _)| *on)
            .map(|(lang, _, _)| lang)
            .collect()
    }

    fn profile_names(&self) -> Vec<String> {
        self.config
            .profiles
            .iter()
            .map(|p| p.name.clone())
            .collect()
    }

    /// Adds a profile: a copy of `from`, or one that follows the default
    /// profile in everything.
    fn add_profile(&mut self, from: Option<usize>) {
        let mut n = self.config.profiles.len() + 1;
        let name = loop {
            let candidate = tf("settings.profile_number", &n.to_string());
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

    fn open(&mut self, page: Page) {
        self.page = page;
        self.drawer = false;
        self.automation_view = Default::default();
        self.scroll_up();
    }

    fn scroll_up(&mut self) {
        self.run(widget::operation::scroll_to(
            PAGE,
            widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
        ));
    }

    /// Scrolls the page down, for screenshots of the lower part of a page.
    #[cfg(feature = "screenshot")]
    pub fn scroll_to(offset: f32) -> Msg {
        msg(move |s| {
            s.run(widget::operation::scroll_to(
                PAGE,
                widget::scrollable::AbsoluteOffset { x: 0.0, y: offset },
            ))
        })
    }

    /// A row for a profile setting (`section.key`), marked when the profile
    /// on screen sets it itself instead of following the default profile.
    fn row<'a>(&self, key: &str, label: &str) -> ui::Row<'a, Msg> {
        ui::row(label).mark(self.follow(key))
    }

    /// The message that makes the profile on screen follow the default
    /// profile in `key` again, if it sets it itself.
    fn follow(&self, key: &str) -> Option<Msg> {
        let reset = key.to_string();
        msg_if(self.sets(key), move |s| {
            s.config.reset_override(s.profile, &reset)
        })
    }

    /// Whether the profile on screen sets `key` itself (`section.` for any
    /// key of a section).
    fn sets(&self, key: &str) -> bool {
        if self.profile == self.config.base_index() || !matches!(self.page, Page::Profile(_)) {
            return false;
        }
        let own = &self.config.profiles[self.profile].overrides;
        own.contains(key) || (key.ends_with('.') && own.iter().any(|k| k.starts_with(key)))
    }

    /// The pages of the profile on screen.
    fn parts(&self) -> Vec<(Part, &'static str)> {
        let profile = &self.config.profiles[self.profile];
        PARTS
            .into_iter()
            .filter(|(part, _)| part.shown(profile))
            .collect()
    }

    fn profile_select<'a>(&self) -> ui::Select<'a, Option<usize>, Msg> {
        let default = self.config.profile.clone();
        let mut choices: Vec<(Option<usize>, String)> = self
            .config
            .profiles
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let name = if p.name.eq_ignore_ascii_case(&default) {
                    format!("{} · {}", p.name, t("settings.default"))
                } else {
                    p.name.clone()
                };
                (Some(i), name)
            })
            .collect();
        choices.push((None, format!("+ {}", t("settings.add_profile"))));
        let shown = self.config.profiles[self.profile].name.clone();
        self.select(
            shown,
            Some(Some(self.profile)),
            choices,
            |s, picked| match picked {
                Some(i) => {
                    s.drawer = false;
                    s.profile = i;
                    s.show(Default::default());
                    if !matches!(s.page, Page::Profile(_)) {
                        s.open(Page::Profile(Part::Overview));
                    }
                }
                None => s.add_profile(None),
            },
        )
    }

    fn nav<'a>(&self, page: Page, text: &'static str) -> Element<'a, Msg> {
        ui::nav_item(page.icon(), t(text), self.page == page)
            .on_press(msg(move |s| s.open(page)))
            .into()
    }

    fn sidebar(&self, narrow: bool) -> Element<'_, Msg> {
        let p = ui::palette();
        let name = widget::text("Prism Type")
            .size(16)
            .font(ui::semibold())
            .color(p.ink)
            .width(Length::Fill);
        let head = widget::row![name, self.sidebar_button(narrow)].align_y(Alignment::Center);
        let mut nav = column![
            container(head).padding(Padding::from([0, 2]).left(10).bottom(8)),
            self.nav(Page::General, "common.general"),
            ui::nav_heading(t("common.profile")),
            container(self.profile_select().width(Length::Fill))
                .padding(Padding::from([0, 2]).bottom(6))
                .width(Length::Fill),
        ]
        .spacing(2)
        .padding([12, 12]);
        for (part, text) in self.parts() {
            nav = nav.push(self.nav(Page::Profile(part), text));
        }
        nav = nav.push(ui::nav_heading(t("settings.all_profiles")));
        for (page, text) in SHARED {
            nav = nav.push(self.nav(page, text));
        }
        nav = nav
            .push(space().height(18))
            .push(self.nav(Page::About, "settings.about"));
        ui::bar(ui::scroll(nav), p.sidebar)
            .width(ui::SIDEBAR)
            .height(Length::Fill)
            .into()
    }

    /// Opens and closes the sidebar: over the page in a narrow window,
    /// beside it in a wide one.
    fn sidebar_button<'a>(&self, narrow: bool) -> Element<'a, Msg> {
        let open = if narrow {
            self.drawer
        } else {
            !self.sidebar_hidden
        };
        let hint = if open {
            "settings.hide_menu"
        } else {
            "settings.show_menu"
        };
        let press = msg(move |s| {
            if narrow {
                s.drawer = !s.drawer;
            } else {
                s.sidebar_hidden = !s.sidebar_hidden;
            }
        });
        ui::icon_button(ui::Icon::PanelLeft, t(hint), Some(press))
    }

    /// What floats over the page's end: why the settings can't be saved,
    /// a draft's buttons, or what just happened.
    fn notice(&self, dirty: bool) -> Option<Element<'_, Msg>> {
        let revert = || {
            ui::button(t("settings.revert"))
                .on_press(msg(|s| s.revert()))
                .into()
        };
        if let Some(problem) = self.synced().err() {
            return Some(ui::floating(ui::error(problem), vec![revert()]));
        }
        if dirty && self.drafting() {
            let save = ui::primary_button(t("settings.save")).on_press(msg(|s| s.save()));
            return Some(ui::floating(
                ui::label(t("settings.not_saved_yet")),
                vec![revert(), ui::tip(save, "Ctrl+S")],
            ));
        }
        let (text, _, back) = self.note.as_ref()?;
        let undo = match back {
            Back::Save if !self.undo.is_empty() && !self.drafting() => {
                Some(msg(|s| s.step_back(false)))
            }
            Back::Removal if self.erased.is_some() => Some(msg(Settings::restore_file)),
            _ => None,
        };
        let undo = undo.map(|undo| ui::button(t("common.undo")).on_press(undo).into());
        Some(ui::floating(
            ui::label(text.as_str()),
            undo.into_iter().collect(),
        ))
    }

    /// The addon writes the file as instructions run; read at most once a
    /// second while shown.
    fn read_instructions(&mut self) {
        let now = std::time::Instant::now();
        if !matches!(&self.instructions, Some((read, _)) if now.duration_since(*read).as_secs() < 1)
        {
            let list = prism_config::instructions::parse(
                &std::fs::read_to_string(paths::instructions_file()).unwrap_or_default(),
            );
            self.instructions = Some((now, list));
        }
    }

    fn instructions(&self) -> &[String] {
        self.instructions.as_ref().map_or(&[], |(_, list)| list)
    }

    /// The addon's list, read again at most once a second.
    fn read_recent(&mut self) {
        let now = std::time::Instant::now();
        if !matches!(&self.recent, Some((read, _)) if now.duration_since(*read).as_secs() < 1) {
            let recent = Recent::parse(
                &std::fs::read_to_string(paths::recent_fields_file()).unwrap_or_default(),
            );
            self.recent = Some((now, recent));
        }
    }

    fn recent(&self) -> Recent {
        self.recent
            .as_ref()
            .map(|(_, recent)| recent.clone())
            .unwrap_or_default()
    }

    /// The header of a profile's page: the page's name, and whose it is.
    fn profile_page<'a>(&self, part: Part) -> ui::Page<'a, Msg> {
        let name = self.config.profiles[self.profile].name.clone();
        let base = self.config.base_index();
        let follows = (self.profile != base)
            .then(|| tf("settings.follows", &self.config.profiles[base].name));
        match part {
            Part::Overview => ui::page(name)
                .subtitle(follows.unwrap_or_else(|| t("settings.profile_about").to_string())),
            other => {
                let label = PARTS
                    .iter()
                    .find(|(p, _)| *p == other)
                    .map_or("", |(_, l)| l);
                let whose = tf("settings.in_profile", &name);
                ui::page(t(label)).subtitle(match follows {
                    Some(follows) => format!("{whose} {follows}"),
                    None => whose,
                })
            }
        }
    }

    pub fn view(&self) -> Element<'_, Msg> {
        widget::responsive(move |size| self.window(size)).into()
    }

    fn window(&self, size: Size) -> Element<'_, Msg> {
        let narrow = size.width < ui::NARROW;
        let beside = !narrow && !self.sidebar_hidden;
        let side = if narrow { 16.0 } else { 36.0 };
        let room = if beside {
            size.width - ui::SIDEBAR - 1.0 - 2.0 * side
        } else {
            size.width - 2.0 * side
        };
        let width = ui::PAGE_WIDTH;
        ui::set_look(ui::Look {
            dark: self.dark,
            room: room.min(width),
        });
        let p = ui::palette();
        let dirty = self.dirty();
        let page = match self.page {
            Page::General => self.general_page(),
            Page::Profile(Part::Overview) => self.overview_page(),
            Page::Automations => self.automation_page(),
            Page::Profile(Part::Conversion) => self.conversion_page(),
            Page::Profile(Part::Prediction) => self.prediction_page(),
            Page::Profile(Part::Input) => self.input_page(),
            Page::Profile(Part::Learning) => self.learning_page(),
            Page::Models => self.models_page(),
            Page::Data => self.data_page(),
            Page::About => self.about_page(),
        };
        let column = container(container(page).max_width(width))
            .center_x(Length::Fill)
            .padding(
                Padding::from([0.0, side])
                    .top(if beside { 32 } else { 12 })
                    .bottom(48),
            );
        // Without the sidebar beside it, the page has the button that
        // brings it back above it.
        let opener = (!beside).then(|| {
            container(self.sidebar_button(narrow)).padding(Padding::from([8, 10]).bottom(0))
        });
        let content = widget::Column::new().push(opener).push(column![
            ui::scroll(column)
                .id(PAGE)
                .on_scroll(|_| Msg::Scrolled)
                .height(Length::Fill)
        ]);
        let content: Element<'_, Msg> = match self.notice(dirty) {
            Some(notice) => widget::Stack::new()
                .push(content)
                .push(
                    container(notice)
                        .center_x(Length::Fill)
                        .align_bottom(Length::Fill)
                        .padding(16),
                )
                .into(),
            None => content.into(),
        };
        let all: Element<'_, Msg> = if beside {
            widget::Row::new()
                .push(self.sidebar(narrow))
                .push(upright())
                .push(content)
                .into()
        } else if narrow && self.drawer {
            // The sidebar over the page; a click beside it puts it away.
            let rest = mouse_area(ui::scrim()).on_press(msg(|s| s.drawer = false));
            let drawer = widget::Row::new()
                .push(self.sidebar(narrow))
                .push(upright())
                .push(rest);
            widget::Stack::new().push(content).push(drawer).into()
        } else {
            content
        };
        // A click on nothing leaves the field that was typed in.
        let window = mouse_area(
            ui::bar(all, p.page)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Msg::Settle);
        if self.dragged.is_some() {
            window.on_release(msg(Settings::drop_dragged)).into()
        } else {
            window.into()
        }
    }
}

/// The fcitx5 group in use: its input methods, and what the General page
/// says beside the Korean one.
#[derive(Clone, Default, PartialEq)]
struct Group {
    input_methods: Vec<String>,
    hangul: Option<String>,
    layouts: Layouts,
}

impl Group {
    fn read() -> Self {
        let group = prism_config::fcitx_group(current_group().as_deref());
        let layouts = prism_config::group_layouts(&group);
        let input_methods: Vec<String> = group.into_iter().map(|(name, _)| name).collect();
        // The first of the two in the group is the one conversion follows.
        let korean = (input_methods.iter()).find(|n| *n == "hangul" || *n == "semoe");
        let hangul = if korean.is_some_and(|n| n == "semoe") {
            // fcitx5-semoe has one keyboard; only Old Hangul, which keeps
            // it out of conversion, is worth saying.
            let conf =
                std::fs::read_to_string(prism_config::fcitx_semoe_conf()).unwrap_or_default();
            match prism_core::semoe::Options::from_conf(&conf) {
                Some(_) => None,
                None => Some(t("settings.old_hangul_no_conversion").to_string()),
            }
        } else {
            Some(prism_config::fcitx_hangul_layout().label().to_string())
        };
        Group {
            input_methods,
            hangul,
            layouts,
        }
    }
}

/// The name of fcitx5's current group, asked of fcitx5 itself: its profile
/// only has it as of the last save. None without fcitx5-remote or fcitx5.
fn current_group() -> Option<String> {
    // A picture is of the scratch profile, not of this computer's fcitx5.
    if cfg!(feature = "screenshot") {
        return None;
    }
    let output = std::process::Command::new("fcitx5-remote")
        .arg("-q")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (output.status.success() && !name.is_empty()).then_some(name)
}

/// Keeps reading the group in use on a thread, for as long as the window
/// lives and is the one in use.
fn watch_group(first: Group, away: Arc<AtomicBool>) -> Arc<Mutex<Group>> {
    let shared = Arc::new(Mutex::new(first));
    let weak = Arc::downgrade(&shared);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let Some(shared) = weak.upgrade() else {
                return;
            };
            if away.load(Ordering::Relaxed) {
                continue;
            }
            let group = Group::read();
            if let Ok(mut held) = shared.lock() {
                *held = group;
            }
        }
    });
    shared
}
