//! The result window the fcitx5 addon opens for a hotkey. The decision is
//! printed to stdout as JSON, once.

use std::io::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use iced::advanced::widget::{operate, operation::focusable};
use iced::keyboard::{self, key::Named};
use iced::widget::{self, Column, Row, column, container, text_editor};
use iced::{Alignment, Element, Length, Size, Subscription, Task};
use prism_ai::{RunResult, TaskRequest};
use prism_config::{Output, Profile};
use prism_diff::{self as diff, Piece};

use crate::worker::Job;
use nokmagi as ui;
use nokmagi::i18n::t;

/// What was typed for a preset's placeholders before the popup opened:
/// the instruction so far, and a snippet's values.
#[derive(Default, Clone)]
pub struct Given {
    pub instruction: String,
    pub values: Vec<(String, String)>,
}

/// What the popup opens with.
#[derive(Clone)]
pub struct Start {
    pub profile: Profile,
    pub preset: String,
    pub source: String,
    pub text: String,
    pub given: Given,
    /// A result that was already computed, e.g. in the input panel.
    pub result: Option<String>,
}

static DECIDED: AtomicBool = AtomicBool::new(false);

fn decide(decision: serde_json::Value) {
    if !DECIDED.swap(true, Ordering::SeqCst) {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "{decision}");
        let _ = out.flush();
    }
}

/// The answer for a window that was closed without one.
pub fn cancel() {
    decide(serde_json::json!({ "action": "cancel" }));
}

const INSTRUCTION: &str = "instruction";
const INPUT: &str = "input";

/// How often a running job is looked at, and how long the symbol shown
/// meanwhile takes for a turn.
const POLL: Duration = Duration::from_millis(50);
const TURN: Duration = Duration::from_millis(800);

/// The narrowest window the footer's buttons fit next to the status in.
const FOOTER_WIDTH: f32 = 600.0;

/// What happens in the window.
#[derive(Debug, Clone)]
pub enum Msg {
    /// A key was pressed anywhere in the window.
    Key(keyboard::Event),
    /// Enter was pressed, with the place of the field typed in, if any.
    Enter(Option<usize>),
    Switch(String),
    Instruction(String),
    Input(text_editor::Action),
    Edited(text_editor::Action),
    /// Takes or leaves a change of the diff.
    Toggle(usize),
    Original,
    Run,
    Explain,
    Copy,
    Apply,
    Close,
    /// Time passed while a job runs.
    Tick,
    Appearance(iced::theme::Mode),
}

pub struct Popup {
    profile: Profile,
    preset: String,
    output: Output,
    /// The answer is typed at the cursor and replaces nothing.
    inserts: bool,
    /// The preset asks for an instruction (`{{instruction}}`) first.
    asks: bool,
    /// The preset runs a command, which may need no text.
    command: bool,
    values: Vec<(String, String)>,
    /// The text the preset works on, unless it is typed here.
    text: String,
    /// No text came with the window: it is typed or pasted here.
    editable: bool,
    /// The text the running or finished job was given.
    source: String,
    job: Option<Job>,
    result: Option<RunResult>,
    pieces: Vec<Piece>,
    explanation: Option<Job>,
    explanation_text: String,
    error: Option<String>,
    show_original: bool,
    instruction: String,
    input: text_editor::Content,
    edited: text_editor::Content,
    /// How far the symbol of a running job has turned, 0 to 1.
    turn: f32,
    dark: bool,
    /// The appearance was given for a screenshot.
    fixed_look: bool,
}

/// No field is typed in any more.
fn unfocus() -> Task<Msg> {
    operate(focusable::unfocus())
}

/// How the window gives an answer: text typed at once elsewhere is text
/// to look over here.
fn shown(output: Output) -> Output {
    match output {
        Output::Insert => Output::Replace,
        Output::Note => Output::Answer,
        other => other,
    }
}

fn shown_piece(piece: &Piece) -> ui::Piece<'_> {
    match piece {
        Piece::Same(text) => ui::Piece::Same(text),
        Piece::Change { old, new, accepted } => ui::Piece::Change {
            old,
            new,
            accepted: *accepted,
        },
    }
}

impl Popup {
    pub fn new(start: Start) -> (Self, Task<Msg>) {
        let forced = ui::forced_dark();
        let mut popup = Popup {
            preset: String::new(),
            output: Output::default(),
            inserts: false,
            asks: false,
            command: false,
            values: start.given.values,
            editable: start.source == "none" || start.text.trim().is_empty(),
            input: text_editor::Content::with_text(&start.text),
            text: start.text,
            source: String::new(),
            job: None,
            result: None,
            pieces: Vec::new(),
            explanation: None,
            explanation_text: String::new(),
            error: None,
            show_original: false,
            instruction: start.given.instruction,
            edited: text_editor::Content::new(),
            turn: 0.0,
            dark: forced.unwrap_or(false),
            fixed_look: forced.is_some(),
            profile: start.profile,
        };
        popup.pick(&start.preset);
        match start.result {
            Some(result) => {
                popup.source = popup.text.clone();
                popup.show(RunResult {
                    text: result,
                    ..Default::default()
                });
            }
            None if !popup.editable => {
                popup.start();
            }
            None => {}
        }
        let focus = if popup.needs_instruction() {
            widget::operation::focus(INSTRUCTION)
        } else if popup.editable && popup.result.is_none() {
            widget::operation::focus(INPUT)
        } else {
            Task::none()
        };
        let look = iced::system::theme().map(Msg::Appearance);
        (popup, Task::batch([focus, look]))
    }

    pub fn theme(&self) -> iced::Theme {
        ui::theme(self.dark)
    }

    /// The system's appearance, and the clock while a job runs, since
    /// nothing else wakes the window then.
    pub fn subscription(&self) -> Subscription<Msg> {
        let clock = if self.job.is_some() || self.explanation.is_some() {
            iced::time::every(POLL).map(|_| Msg::Tick)
        } else {
            Subscription::none()
        };
        Subscription::batch([iced::system::theme_changes().map(Msg::Appearance), clock])
    }

    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        match message {
            Msg::Key(event) => {
                return match self.key(&event) {
                    // Only the fields know which of them is typed in.
                    Some(Msg::Enter(_)) if !control(&event) => {
                        operate(focusable::count()).map(|count| Msg::Enter(count.focused))
                    }
                    Some(message) => self.update(message),
                    None => Task::none(),
                };
            }
            Msg::Enter(typing) => return self.enter(typing),
            Msg::Switch(preset) => return self.switch_to(&preset),
            Msg::Instruction(text) => self.instruction = text,
            Msg::Input(action) => self.input.perform(action),
            Msg::Edited(action) => self.edited.perform(action),
            Msg::Toggle(i) => {
                if let Some(Piece::Change { accepted, .. }) = self.pieces.get_mut(i) {
                    *accepted = !*accepted;
                }
            }
            Msg::Original => self.show_original = !self.show_original,
            Msg::Run => {
                self.start();
            }
            Msg::Explain => self.explain(),
            Msg::Copy => return iced::clipboard::write(self.result_text()),
            Msg::Apply => return self.finish(true),
            Msg::Close => return self.finish(false),
            Msg::Tick => self.poll(),
            Msg::Appearance(mode) => {
                if !self.fixed_look {
                    self.dark = mode == iced::theme::Mode::Dark;
                }
            }
        }
        Task::none()
    }

    /// The automations the window offers: those the input panel lists.
    fn listed(&self) -> impl Iterator<Item = &prism_config::Automation> {
        let all = self.profile.automations.iter();
        all.filter(|a| a.enabled && a.panel().is_some() && !a.stands_alone())
    }

    /// Another automation for the same text and instruction.
    fn pick(&mut self, preset: &str) {
        let found = self.profile.automation(preset);
        self.preset = found.map(|a| a.name.clone()).unwrap_or_default();
        self.output = found.map(|a| shown(a.output())).unwrap_or_default();
        self.inserts = found.is_some_and(|a| a.output() == Output::Insert);
        self.asks = found.is_some_and(|a| a.ask().is_some());
        self.command = found.is_some_and(|a| !a.needs_text());
        self.clear();
    }

    /// Drops what came of the last run.
    fn clear(&mut self) {
        self.job = None;
        self.result = None;
        self.pieces.clear();
        self.explanation = None;
        self.explanation_text.clear();
        self.error = None;
    }

    fn switch_to(&mut self, preset: &str) -> Task<Msg> {
        if self.preset == preset {
            return Task::none();
        }
        self.pick(preset);
        if !self.start() && self.needs_instruction() {
            return widget::operation::focus(INSTRUCTION);
        }
        Task::none()
    }

    /// Whether the preset waits for an instruction before it can run.
    fn needs_instruction(&self) -> bool {
        self.asks && self.instruction.trim().is_empty()
    }

    fn can_start(&self) -> bool {
        !self.preset.is_empty() && !self.needs_instruction()
    }

    /// Starts the preset; false when it can't run yet.
    fn start(&mut self) -> bool {
        let text = if self.editable {
            self.input.text()
        } else {
            self.text.clone()
        };
        // An instruction alone may ask for new text.
        if !self.can_start() || (text.trim().is_empty() && !self.asks && !self.command) {
            return false;
        }
        self.clear();
        self.job = Some(Job::start(TaskRequest {
            profile: Some(self.profile.name.clone()),
            preset: self.preset.clone(),
            text: text.clone(),
            instruction: self.asks.then(|| self.instruction.trim().to_string()),
            values: self.values.clone(),
            ..Default::default()
        }));
        self.source = text;
        true
    }

    fn show(&mut self, result: RunResult) {
        // The run knows best how its answer is given: a block may have ended it.
        if let Some(show) = result.show {
            self.output = shown(show);
            self.inserts = show == Output::Insert;
        }
        if self.output == Output::Diff {
            self.pieces = diff::pieces(&self.source, &result.text);
        }
        self.edited = text_editor::Content::with_text(&result.text);
        self.result = Some(result);
        self.error = None;
    }

    fn explain(&mut self) {
        self.explanation_text.clear();
        self.explanation = Some(Job::start(TaskRequest {
            profile: Some(self.profile.name.clone()),
            preset: self.preset.clone(),
            text: self.result_text(),
            original: Some(self.source.clone()),
            ..Default::default()
        }));
    }

    fn poll(&mut self) {
        self.turn = (self.turn + POLL.as_secs_f32() / TURN.as_secs_f32()).fract();
        if let Some(job) = &mut self.job {
            match job.poll() {
                Some(Ok(result)) => {
                    self.job = None;
                    self.show(result);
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
                    self.explanation_text = format!("{}: {e}", t("popup.error"));
                    self.explanation = None;
                }
                None => self.explanation_text.clone_from(&job.streamed),
            }
        }
    }

    /// The text to apply: the accepted changes, or the edited result.
    fn result_text(&self) -> String {
        match self.output {
            Output::Diff if !self.pieces.is_empty() => diff::result(&self.pieces),
            Output::Replace => self.edited.text(),
            _ => self
                .result
                .as_ref()
                .map(|r| r.text.clone())
                .unwrap_or_default(),
        }
    }

    /// There is a result that can replace the text.
    fn can_apply(&self) -> bool {
        self.result.is_some()
            && self.job.is_none()
            && !matches!(self.output, Output::Answer | Output::Note | Output::None)
    }

    fn can_explain(&self) -> bool {
        self.output == Output::Diff && self.can_apply()
    }

    fn finish(&self, apply: bool) -> Task<Msg> {
        if apply {
            let mut answer = serde_json::json!({ "action": "apply", "text": self.result_text() });
            if self.inserts {
                answer["show"] = "insert".into();
            }
            decide(answer);
        } else {
            cancel();
        }
        iced::exit()
    }

    /// What a key does in this window, if anything.
    fn key(&self, event: &keyboard::Event) -> Option<Msg> {
        let keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        if *key == keyboard::Key::Named(Named::Escape) {
            return Some(Msg::Close);
        }
        let letter = key.to_latin(*physical_key).map(|c| c.to_ascii_lowercase());
        if modifiers.alt() && !modifiers.control() {
            let place = letter?.to_digit(10)?.checked_sub(1)?;
            let preset = self.listed().nth(place as usize)?;
            return Some(Msg::Switch(preset.name.clone()));
        }
        if *key == keyboard::Key::Named(Named::Enter) {
            return Some(Msg::Enter(None));
        }
        if !modifiers.control() {
            return None;
        }
        match letter? {
            'c' if modifiers.shift() && self.result.is_some() => Some(Msg::Copy),
            'e' if !modifiers.shift() && self.can_explain() => Some(Msg::Explain),
            'r' if !modifiers.shift() && self.job.is_none() => Some(Msg::Run),
            _ => None,
        }
    }

    /// Enter applies the result or runs the preset, unless a field is typed
    /// in: there it runs the instruction or starts a new line.
    fn enter(&mut self, typing: Option<usize>) -> Task<Msg> {
        match typing {
            // The instruction is the window's first field.
            Some(0) if self.asks => {
                if self.start() {
                    // The next Enter applies the result.
                    return unfocus();
                }
            }
            Some(_) => {}
            None if self.can_apply() => return self.finish(true),
            None => {
                if self.job.is_none() && self.result.is_none() {
                    self.start();
                }
            }
        }
        Task::none()
    }

    fn presets(&self) -> Element<'_, Msg> {
        let tabs = self.listed().enumerate().map(|(i, preset)| {
            let key = (i < 9).then(|| (i + 1).to_string());
            ui::tab(preset.name.as_str(), key, self.preset == preset.name)
                .on_press(Msg::Switch(preset.name.clone()))
                .into()
        });
        Row::with_children(tabs).spacing(ui::GAP).wrap().into()
    }

    fn working<'a>(&self, streamed: &'a str) -> Element<'a, Msg> {
        let mut all = Column::new()
            .spacing(ui::GAP)
            .width(Length::Fill)
            .push(ui::working(t("popup.working"), self.turn));
        if !streamed.is_empty() {
            all = all.push(ui::prose(streamed));
        }
        all.into()
    }

    fn result(&self) -> Option<Element<'_, Msg>> {
        let muted = ui::palette().muted;
        if let Some(error) = &self.error {
            return Some(ui::callout(ui::Tone::Danger, error.as_str()));
        }
        if let Some(job) = &self.job {
            return Some(self.working(&job.streamed));
        }
        let result = self.result.as_ref()?;
        let body: Element<'_, Msg> = match self.output {
            Output::Diff if diff::changes(&self.pieces) == 0 => column![
                ui::success(t("popup.no_changes_needed")),
                ui::prose(self.source.as_str()).color(muted)
            ]
            .spacing(ui::GAP)
            .into(),
            Output::Diff => column![
                ui::note(t("popup.click_to_accept")),
                ui::diff(self.pieces.iter().map(shown_piece), Msg::Toggle)
            ]
            .spacing(ui::GAP)
            .into(),
            Output::Answer | Output::Note => ui::prose(result.text.as_str()).into(),
            Output::None => ui::success(t("popup.done")),
            Output::Replace | Output::Insert => {
                area(&self.edited, 16).on_action(Msg::Edited).into()
            }
        };
        let mut all = Column::new()
            .spacing(ui::GAP_PART)
            .width(Length::Fill)
            .push(body);
        if self.explanation.is_some() && self.explanation_text.is_empty() {
            all = all.push(ui::divider()).push(self.working(""));
        } else if !self.explanation_text.is_empty() {
            all = all
                .push(ui::divider())
                .push(ui::prose(self.explanation_text.as_str()).color(muted));
        }
        Some(all.into())
    }

    fn status(&self) -> String {
        match &self.result {
            Some(r) if !r.model.is_empty() => format!(
                "{} · {} · {:.1}s",
                r.provider,
                r.model,
                r.elapsed_ms as f32 / 1000.0
            ),
            _ => String::new(),
        }
    }

    fn footer(&self, width: f32) -> Element<'_, Msg> {
        let when = |on: bool, message: Msg| on.then_some(message);
        let mut buttons = Row::new()
            .spacing(ui::GAP)
            .push(ui::tip(
                ui::button(t("popup.close")).on_press(Msg::Close),
                "Esc",
            ))
            .push(ui::tip(
                ui::button(t("popup.retry")).on_press_maybe(when(self.job.is_none(), Msg::Run)),
                "Ctrl+R",
            ));
        if self.can_explain() {
            buttons = buttons.push(ui::tip(
                ui::button(t("common.explain_changes")).on_press(Msg::Explain),
                "Ctrl+E",
            ));
        }
        buttons = buttons
            .push(ui::tip(
                ui::button(t("common.copy")).on_press_maybe(when(self.result.is_some(), Msg::Copy)),
                "Ctrl+Shift+C",
            ))
            .push(
                ui::primary_button(format!("{}  ↵", t("popup.apply")))
                    .on_press_maybe(when(self.can_apply(), Msg::Apply)),
            );
        let status = self.status();
        let all: Element<'_, Msg> = if width >= FOOTER_WIDTH {
            Row::new()
                .spacing(ui::GAP)
                .align_y(Alignment::Center)
                .push(ui::status_line(status))
                .push(buttons)
                .into()
        } else {
            let mut all = Column::new().spacing(ui::GAP).width(Length::Fill);
            if !status.is_empty() {
                all = all.push(ui::status_line(status));
            }
            all.push(container(buttons.wrap().align_x(iced::Right)).align_right(Length::Fill))
                .into()
        };
        ui::bar(all, ui::palette().sidebar)
            .padding([ui::PAD_Y, ui::PAD_X])
            .width(Length::Fill)
            .into()
    }

    /// The text the preset works on: typed here, or shown.
    fn before(&self) -> Element<'_, Msg> {
        let mut all = Column::new().spacing(ui::GAP).width(Length::Fill);
        if self.editable {
            let run = (self.can_start() && self.job.is_none()).then_some(Msg::Run);
            all = all
                .push(
                    area(&self.input, 12)
                        .id(INPUT)
                        .placeholder(t("popup.text_hint"))
                        .on_action(Msg::Input),
                )
                .push(ui::button(t("popup.run")).on_press_maybe(run));
        } else if self.preset.is_empty() {
            all = all
                .push(ui::note(t("popup.pick_above")))
                .push(ui::prose(self.text.as_str()));
        } else {
            all = all.spacing(ui::GAP_CLOSE).push(ui::disclosure(
                t("popup.original"),
                self.show_original,
                Msg::Original,
            ));
            if self.show_original {
                all = all.push(ui::quote(self.text.as_str()));
            }
        }
        all.into()
    }

    pub fn view(&self) -> Element<'_, Msg> {
        ui::keys(widget::responsive(move |size| self.window(size)), |event| {
            let message = self.key(event)?;
            // A field typed in needs its Enter too.
            let ends = !matches!(message, Msg::Enter(_)) || control(event);
            Some((Msg::Key(event.clone()), ends))
        })
    }

    fn window(&self, size: Size) -> Element<'_, Msg> {
        ui::set_look(ui::Look {
            dark: self.dark,
            room: size.width - 2.0 * ui::PAD_X,
        });
        let p = ui::palette();
        let mut head = Column::new()
            .spacing(ui::GAP_PART)
            .width(Length::Fill)
            .push(self.presets());
        if self.asks {
            head = head.push(
                ui::input(t("common.instruction_hint"), &self.instruction)
                    .id(INSTRUCTION)
                    .on_input(Msg::Instruction),
            );
        }
        let mut body = Column::new()
            .spacing(ui::GAP_GROUP)
            .padding(ui::PAD_X)
            .width(Length::Fill)
            .push(self.before());
        if let Some(result) = self.result() {
            body = body.push(result);
        }
        let all = column![
            ui::bar(head, p.sidebar)
                .padding([ui::PAD_Y, ui::PAD_X])
                .width(Length::Fill),
            ui::divider(),
            ui::scroll(body).height(Length::Fill),
            ui::divider(),
            self.footer(size.width),
        ];
        ui::bar(all, p.page)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

fn control(event: &keyboard::Event) -> bool {
    matches!(event, keyboard::Event::KeyPressed { modifiers, .. } if modifiers.control())
}

/// A text field that grows with its text, up to `rows` lines.
fn area(
    content: &text_editor::Content,
    rows: usize,
) -> widget::TextEditor<'_, iced::advanced::text::highlighter::PlainText, Msg> {
    let line = ui::BODY * 1.45;
    ui::editor(content)
        .line_height(1.45)
        .min_height(4.0 * line + 18.0)
        .max_height(rows as f32 * line + 18.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_left_as_it_is_applies_unchanged() {
        for text in ["", "a", "a\n", "a\n\n b\t c\n", "a\r\nb"] {
            let content: text_editor::Content = text_editor::Content::with_text(text);
            assert_eq!(content.text(), text);
        }
    }

    #[cfg(feature = "screenshot")]
    #[test]
    fn the_windows_keys_never_reach_the_field_typed_in() {
        use iced::keyboard::{Key, Location, Modifiers, key};

        let press = |key: Key, modifiers, text: Option<&str>| {
            iced::Event::Keyboard(keyboard::Event::KeyPressed {
                modified_key: key.clone(),
                key,
                physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
                location: Location::Standard,
                modifiers,
                text: text.map(Into::into),
                repeat: false,
            })
        };
        let (popup, _) = Popup::new(Start {
            profile: Profile::default(),
            preset: String::new(),
            source: "none".into(),
            text: String::new(),
            given: Given::default(),
            result: None,
        });
        let sent = |event| {
            let mut window = iced_test::simulator(popup.view());
            window
                .click(iced_test::selector::id(INPUT))
                .expect("the text field is there");
            let _ = window.simulate([event]);
            window
                .into_messages()
                .filter(|m| !matches!(m, Msg::Input(action) if !action.is_edit()))
                .collect::<Vec<_>>()
        };
        let one = Key::Character("1".into());
        let enter = Key::Named(key::Named::Enter);
        let alt = sent(press(one.clone(), Modifiers::ALT, Some("1")));
        assert!(matches!(alt[..], [Msg::Key(_)]), "{alt:?}");
        let run = sent(press(enter.clone(), Modifiers::CTRL, None));
        assert!(matches!(run[..], [Msg::Key(_)]), "{run:?}");
        let typed = sent(press(one, Modifiers::empty(), Some("1")));
        assert!(matches!(typed[..], [Msg::Input(_)]), "{typed:?}");
        let line = sent(press(enter, Modifiers::empty(), None));
        assert!(matches!(line[..], [Msg::Key(_), Msg::Input(_)]), "{line:?}");
    }
}
