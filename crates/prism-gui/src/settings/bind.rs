//! Controls bound to the settings: each shows a value and writes what the
//! user picks or types back as a message, and `Settings::update` applies
//! it and tracks what a profile sets itself.

use std::cell::RefCell;
use std::fmt;
use std::sync::Arc;

use iced::widget::{self, text_editor};
use iced::{Alignment, Element, Length, Task, keyboard};

use super::{Change, Settings};
use crate::i18n::t;
use crate::keys;
use crate::ui;

/// Changes the settings.
pub(super) type Act = Arc<dyn Fn(&mut Settings) + Send + Sync>;
/// Writes a field's text into the settings.
pub(super) type Set = Arc<dyn Fn(&mut Settings, String) + Send + Sync>;

/// What happens in the settings window.
#[derive(Clone)]
pub enum Msg {
    /// A control changed the settings.
    Do(Act),
    /// Text typed into the one-line field `key`.
    Typed {
        key: String,
        text: String,
        set: Set,
        blur: Option<Act>,
    },
    /// Enter in a one-line field.
    Enter(Act),
    /// Something done in the multi-line field `key`.
    Edit {
        key: String,
        action: text_editor::Action,
        set: Set,
    },
    /// Text to put where the cursor is in the multi-line field used last.
    Insert(String),
    /// The shortcut field `key` was clicked.
    Record {
        key: String,
        keys: Keys,
        set: Set,
    },
    /// A key was pressed anywhere in the window.
    Key(keyboard::Event),
    /// A click outside any control: the field typed in was left.
    Settle,
    /// Time passed: files other programs write are read again.
    Tick,
    /// The page was scrolled.
    Scrolled,
    /// The window is asked to close.
    Close(iced::window::Id),
    Appearance(iced::theme::Mode),
}

impl fmt::Debug for Msg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Msg::Do(_) => "Do",
            Msg::Typed { .. } => "Typed",
            Msg::Enter(_) => "Enter",
            Msg::Edit { .. } => "Edit",
            Msg::Insert(_) => "Insert",
            Msg::Record { .. } => "Record",
            Msg::Key(_) => "Key",
            Msg::Settle => "Settle",
            Msg::Tick => "Tick",
            Msg::Appearance(_) => "Appearance",
            Msg::Scrolled => "Scrolled",
            Msg::Close(_) => "Close",
        })
    }
}

/// A message that changes the settings.
pub(super) fn msg(act: impl Fn(&mut Settings) + Send + Sync + 'static) -> Msg {
    Msg::Do(Arc::new(act))
}

/// The same, for a button that is off unless `on`.
pub(super) fn msg_if(on: bool, act: impl Fn(&mut Settings) + Send + Sync + 'static) -> Option<Msg> {
    on.then(|| msg(act))
}

/// The one-line field being typed in. It shows what was typed, which the
/// settings may hold in another form (trimmed, split, or not at all).
pub(super) struct Typing {
    key: String,
    text: String,
    /// What the settings held when the text was first shown; a change
    /// from elsewhere shows instead of the text.
    seen: RefCell<Option<String>>,
    blur: Option<Act>,
}

/// A multi-line field's text and cursor.
pub(super) struct Area {
    content: text_editor::Content,
}

pub(super) type Areas = elsa::FrozenMap<String, Box<Area>>;

/// The shortcut being recorded.
pub(super) struct Recording {
    key: String,
    keys: Keys,
    set: Set,
}

/// What a shortcut field records.
#[derive(Clone, Copy, PartialEq)]
pub enum Keys {
    /// One shortcut; Esc leaves it as it was.
    Shortcut,
    /// One key, Esc too.
    Key,
    /// Keys by where they are, one after another or together, until Esc,
    /// Enter, or a click elsewhere: the setting gets the US QWERTY character
    /// of each.
    Places,
}

/// How a text field looks and what its keys do.
#[derive(Default, Clone)]
pub(super) struct Text {
    hint: String,
    masked: bool,
    rows: (usize, usize),
    enter: Option<Act>,
    blur: Option<Act>,
}

pub(super) fn text() -> Text {
    Text {
        rows: (2, 12),
        ..Text::default()
    }
}

impl Text {
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    pub fn masked(mut self) -> Self {
        self.masked = true;
        self
    }

    /// The fewest and the most rows a multi-line field shows.
    pub fn rows(mut self, min: usize, max: usize) -> Self {
        self.rows = (min, max);
        self
    }

    pub fn on_enter(mut self, f: impl Fn(&mut Settings) + Send + Sync + 'static) -> Self {
        self.enter = Some(Arc::new(f));
        self
    }

    /// Runs when the field is left: at the next thing done in the window.
    pub fn on_blur(mut self, f: impl Fn(&mut Settings) + Send + Sync + 'static) -> Self {
        self.blur = Some(Arc::new(f));
        self
    }
}

/// A number field's range and how it is written.
#[derive(Clone, Copy)]
pub(super) struct Number {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub decimals: usize,
    pub unit: &'static str,
}

pub(super) fn whole(min: u32, max: u32) -> Number {
    Number {
        min: min as f64,
        max: max as f64,
        step: 1.0,
        decimals: 0,
        unit: "",
    }
}

impl Number {
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }

    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = decimals;
        self
    }

    pub fn unit(mut self, unit: &'static str) -> Self {
        self.unit = unit;
        self
    }

    fn write(&self, value: f64) -> String {
        format!("{value:.*}", self.decimals)
    }
}

/// GPUI's name of a key, which `keys` reads: `a`, `enter`, `f5`, `up`.
fn key_name(key: &keyboard::Key) -> String {
    match key {
        keyboard::Key::Character(c) => c.to_lowercase(),
        keyboard::Key::Named(named) => {
            let name = format!("{named:?}").to_lowercase();
            name.strip_prefix("arrow").unwrap_or(&name).to_string()
        }
        keyboard::Key::Unidentified => String::new(),
    }
}

/// The US QWERTY character of the key at that place, without Shift. `name`
/// stands in where the window system doesn't say which key it is.
fn place_of(physical: &keyboard::key::Physical, name: &str) -> Option<char> {
    let keyboard::key::Physical::Code(code) = physical else {
        let mut chars = name.chars();
        return match (chars.next(), chars.next()) {
            (Some(c), None) if c.is_ascii_graphic() => {
                Some(prism_core::layout::unshifted(c).unwrap_or(c))
            }
            _ => (name == "space").then_some(' '),
        };
    };
    let code = format!("{code:?}");
    let named = code.strip_prefix("Key").or(code.strip_prefix("Digit"));
    if let Some(c) = named
        .filter(|n| n.len() == 1)
        .and_then(|n| n.chars().next())
    {
        return Some(c.to_ascii_lowercase());
    }
    Some(match code.as_str() {
        "Space" => ' ',
        "Minus" => '-',
        "Equal" => '=',
        "BracketLeft" => '[',
        "BracketRight" => ']',
        "Semicolon" => ';',
        "Quote" => '\'',
        "Backquote" => '`',
        "Backslash" => '\\',
        "Comma" => ',',
        "Period" => '.',
        "Slash" => '/',
        _ => return None,
    })
}

impl Settings {
    /// Applies a message. What a profile sets itself is tracked here, so
    /// no control has to.
    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        if matches!(message, Msg::Scrolled) {
            self.screens = self.screens.wrapping_add(1);
            return Task::none();
        }
        // Typing changes one field, and the clock mostly nothing.
        let whole = !matches!(message, Msg::Typed { .. } | Msg::Edit { .. } | Msg::Tick);
        let change = match message {
            Msg::Typed { .. } | Msg::Edit { .. } | Msg::Insert(_) => Change::Typed,
            Msg::Tick | Msg::Appearance(_) => Change::Clock,
            _ => Change::Other,
        };
        let drafted = self.drafting();
        let before = self.config.clone();
        match message {
            Msg::Do(act) => {
                self.settle();
                act(self);
                self.areas = Areas::new();
            }
            Msg::Typed {
                key,
                text,
                set,
                blur,
            } => {
                if self.typing.as_ref().is_some_and(|typing| typing.key != key) {
                    self.settle();
                }
                self.recording = None;
                set(self, text.clone());
                self.typing = Some(Typing {
                    key,
                    text,
                    seen: RefCell::new(None),
                    blur,
                });
                self.areas = Areas::new();
            }
            Msg::Enter(act) => {
                act(self);
                self.areas = Areas::new();
            }
            Msg::Insert(text) => {
                self.settle();
                let field = self
                    .edited
                    .clone()
                    .filter(|(key, _)| self.areas.as_mut().contains_key(key));
                match field {
                    Some((key, set)) => {
                        let paste = text_editor::Edit::Paste(Arc::new(text));
                        return self.update(Msg::Edit {
                            key,
                            action: text_editor::Action::Edit(paste),
                            set,
                        });
                    }
                    // No field to put it in: it can be pasted instead.
                    None => {
                        self.copy(text);
                        self.tell(t("common.copied"), super::Back::No);
                    }
                }
            }
            Msg::Edit { key, action, set } => {
                self.settle();
                self.edited = Some((key.clone(), Arc::clone(&set)));
                let edit = action.is_edit();
                let text = self.areas.as_mut().get_mut(&key).map(|area| {
                    area.content.perform(action);
                    area.content.text()
                });
                if let Some(text) = text
                    && edit
                {
                    set(self, text);
                    // The other fields may show what this one wrote.
                    self.areas.as_mut().retain(|other, _| *other == key);
                }
            }
            Msg::Record { key, keys, set } => {
                let stop = self.recording.as_ref().is_some_and(|r| r.key == key);
                self.settle();
                if !stop {
                    self.recording = Some(Recording { key, keys, set });
                    // Keys pressed for the shortcut must not land in a field.
                    self.unfocus();
                }
            }
            Msg::Key(event) => self.key(event),
            Msg::Settle => self.settle(),
            Msg::Tick | Msg::Scrolled => {}
            // What was typed last, or drafted, is saved on the way out.
            Msg::Close(window) => {
                self.settle();
                self.close();
                self.run(iced::window::close(window));
            }
            Msg::Appearance(mode) => {
                if !self.fixed_look {
                    self.dark = mode == iced::theme::Mode::Dark;
                }
            }
        }
        if !std::mem::take(&mut self.replaced) {
            self.config.track_overrides(&before);
        }
        self.after();
        self.autosave(change, drafted);
        if whole {
            self.screens = self.screens.wrapping_add(1);
        }
        Task::batch(std::mem::take(&mut self.tasks))
    }

    /// Something for the window to do after this message.
    pub(super) fn run(&mut self, task: Task<Msg>) {
        self.tasks.push(task);
    }

    pub(super) fn copy(&mut self, text: String) {
        self.run(iced::clipboard::write(text));
    }

    fn unfocus(&mut self) {
        self.run(iced::advanced::widget::operate(
            iced::advanced::widget::operation::focusable::unfocus(),
        ));
    }

    /// The field typed in was left, and no shortcut is recorded any more.
    fn settle(&mut self) {
        self.recording = None;
        if let Some(typing) = self.typing.take()
            && let Some(blur) = typing.blur
        {
            // A save may follow at once, and it checks every profile.
            let before = self.config.clone();
            blur(self);
            self.config.track_overrides(&before);
        }
    }

    /// A key pressed in the window: a shortcut being recorded, Ctrl+S, or
    /// Esc for one level up.
    fn key(&mut self, event: keyboard::Event) {
        let keyboard::Event::KeyPressed {
            key,
            modified_key,
            physical_key,
            modifiers,
            text,
            ..
        } = event
        else {
            return;
        };
        let name = key_name(&key);
        let Some(recording) = &self.recording else {
            let save = name == "s" && modifiers.control() && !modifiers.alt() && !modifiers.shift();
            let ctrl = modifiers.control() && !modifiers.alt();
            if save && self.dirty() {
                self.settle();
                self.save();
            } else if ctrl && (name == "z" || name == "y") {
                self.settle();
                self.step_back(name == "y" || modifiers.shift());
            } else if name == "escape" && self.drawer {
                self.drawer = false;
            } else if name == "escape" {
                self.settle();
                self.automation_up();
            }
            return;
        };
        let plain = !(modifiers.control() || modifiers.alt() || modifiers.shift());
        let set = Arc::clone(&recording.set);
        if recording.keys == Keys::Places {
            if name == "escape" || name == "enter" {
                self.recording = None;
            } else if let Some(place) = place_of(&physical_key, &name) {
                set(self, place.to_string());
            }
            return;
        }
        let typed = match &modified_key {
            keyboard::Key::Character(c) => Some(c.to_string()),
            _ => text.map(|text| text.to_string()),
        };
        if name == "escape" && recording.keys == Keys::Shortcut {
            self.recording = None;
        } else if name == "backspace" && plain {
            self.recording = None;
            set(self, String::new());
        } else if let Some(binding) = keys::binding(keys::Press {
            key: &name,
            typed: typed.as_deref(),
            control: modifiers.control() || modifiers.logo(),
            alt: modifiers.alt(),
            shift: modifiers.shift(),
        }) {
            self.recording = None;
            set(self, binding);
        }
    }

    pub(super) fn switch<'a>(
        &self,
        on: bool,
        set: impl Fn(&mut Settings, bool) + Send + Sync + 'static,
    ) -> Element<'a, Msg> {
        let set = Arc::new(set);
        ui::toggle(
            on,
            Some(move |on| {
                let set = Arc::clone(&set);
                msg(move |s| set(s, on))
            }),
        )
        .into()
    }

    /// A switch that shows a state and can't be flipped.
    pub(super) fn fixed_switch<'a>(&self, on: bool) -> Element<'a, Msg> {
        ui::toggle(on, None::<fn(bool) -> Msg>).into()
    }

    pub(super) fn select<'a, T: Clone + PartialEq + Send + Sync + 'static>(
        &self,
        shown: impl Into<String>,
        current: Option<T>,
        choices: Vec<(T, String)>,
        set: impl Fn(&mut Settings, T) + Send + Sync + 'static,
    ) -> ui::Select<'a, T, Msg> {
        let set = Arc::new(set);
        ui::select(shown, current, choices, move |value: T| {
            let set = Arc::clone(&set);
            msg(move |s| set(s, value.clone()))
        })
    }

    pub(super) fn segmented<'a, T: Clone + PartialEq + Send + Sync + 'static>(
        &self,
        current: &T,
        choices: &[(T, String)],
        set: impl Fn(&mut Settings, T) + Send + Sync + 'static,
    ) -> Element<'a, Msg> {
        let set = Arc::new(set);
        ui::segmented(current, choices, move |value: T| {
            let set = Arc::clone(&set);
            msg(move |s| set(s, value.clone()))
        })
    }

    /// What the field `key` shows: the text being typed into it, or
    /// what the settings hold.
    fn shown(&self, key: &str, value: &str) -> String {
        if let Some(typing) = &self.typing
            && typing.key == key
        {
            let mut seen = typing.seen.borrow_mut();
            if seen.get_or_insert_with(|| value.to_string()) == value {
                return typing.text.clone();
            }
        }
        value.to_string()
    }

    /// A one-line text field. `key` names it among the window's fields.
    pub(super) fn input<'a>(
        &self,
        key: &str,
        value: &str,
        look: Text,
        set: impl Fn(&mut Settings, String) + Send + Sync + 'static,
    ) -> widget::TextInput<'a, Msg> {
        let set: Set = Arc::new(set);
        let (key, blur) = (key.to_string(), look.blur);
        let shown = self.shown(&key, value);
        let field = ui::input(&look.hint, &shown)
            .secure(look.masked)
            .on_input(move |text| Msg::Typed {
                key: key.clone(),
                text,
                set: Arc::clone(&set),
                blur: blur.clone(),
            });
        match look.enter {
            Some(enter) => field.on_submit(Msg::Enter(enter)),
            None => field,
        }
    }

    fn editor<'a>(
        &'a self,
        key: &str,
        value: &str,
        look: Text,
        set: impl Fn(&mut Settings, String) + Send + Sync + 'static,
    ) -> widget::TextEditor<'a, iced::advanced::text::highlighter::PlainText, Msg> {
        let area = match self.areas.get(key) {
            Some(area) => area,
            None => self.areas.insert(
                key.to_string(),
                Box::new(Area {
                    content: text_editor::Content::with_text(value),
                }),
            ),
        };
        let set: Set = Arc::new(set);
        let key = key.to_string();
        let line = ui::BODY * 1.45;
        ui::editor(&area.content)
            .placeholder(look.hint)
            .line_height(1.45)
            .min_height(look.rows.0 as f32 * line + 18.0)
            .max_height(look.rows.1 as f32 * line + 18.0)
            .on_action(move |action| Msg::Edit {
                key: key.clone(),
                action,
                set: Arc::clone(&set),
            })
    }

    /// A text field of several lines that grows with its text.
    pub(super) fn area<'a>(
        &'a self,
        key: &str,
        value: &str,
        look: Text,
        set: impl Fn(&mut Settings, String) + Send + Sync + 'static,
    ) -> Element<'a, Msg> {
        self.editor(key, value, look, set).into()
    }

    /// The same, in the monospace face: prompts, commands.
    pub(super) fn code<'a>(
        &'a self,
        key: &str,
        value: &str,
        look: Text,
        set: impl Fn(&mut Settings, String) + Send + Sync + 'static,
    ) -> Element<'a, Msg> {
        self.editor(key, value, look, set)
            .font(ui::mono_font())
            .size(ui::CODE)
            .into()
    }

    /// A number: typed, or stepped with the buttons around it.
    pub(super) fn number<'a>(
        &self,
        key: &str,
        value: f64,
        number: Number,
        set: impl Fn(&mut Settings, f64) + Send + Sync + 'static,
    ) -> Element<'a, Msg> {
        let set = Arc::new(set);
        let typed = Arc::clone(&set);
        let field = self.input(key, &number.write(value), text(), move |s, text| {
            if let Ok(value) = text.trim().parse::<f64>()
                && (number.min..=number.max).contains(&value)
            {
                typed(s, value);
            }
        });
        let step = |by: f64, icon: ui::Icon, hint: &'static str| {
            let set = Arc::clone(&set);
            let next = (value + by).clamp(number.min, number.max);
            ui::icon_button(icon, t(hint), msg_if(next != value, move |s| set(s, next)))
        };
        let width = 34.0 + 9.0 * number.write(number.max).len() as f32;
        let mut line = widget::Row::new()
            .spacing(ui::GAP_CLOSE)
            .align_y(Alignment::Center)
            .push(step(-number.step, ui::Icon::Minus, "common.decrease"))
            .push(field.width(width).align_x(Alignment::Center))
            .push(step(number.step, ui::Icon::Plus, "common.increase"));
        if !number.unit.is_empty() {
            line = line.push(ui::note(t(number.unit)));
        }
        line.into()
    }

    /// A shortcut: click it, then press the keys. `empty` shows while it
    /// holds none.
    pub(super) fn shortcut<'a>(
        &self,
        key: &str,
        value: &str,
        empty: &str,
        keys: Keys,
        set: impl Fn(&mut Settings, String) + Send + Sync + 'static,
    ) -> Element<'a, Msg> {
        let set: Set = Arc::new(set);
        let recording = self.recording.as_ref().is_some_and(|r| r.key == key);
        let shown = if recording {
            t("common.press_keys").to_string()
        } else if value.is_empty() {
            empty.to_string()
        } else {
            keys::label(value)
        };
        let field = ui::key_field(shown, recording, value.is_empty()).on_press(Msg::Record {
            key: key.to_string(),
            keys,
            set: Arc::clone(&set),
        });
        let mut line = widget::Row::new()
            .spacing(ui::GAP_CLOSE)
            .align_y(Alignment::Center)
            .push(field);
        if !value.is_empty() && !recording {
            line = line.push(ui::icon_button(
                ui::Icon::Close,
                t("common.remove"),
                Some(msg(move |s| set(s, String::new()))),
            ));
        }
        line.width(Length::Shrink).into()
    }
}
