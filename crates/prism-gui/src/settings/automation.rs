//! The Automation page: what starts something, and the blocks it then
//! runs, put together like building blocks. Values go from block to block
//! in variables written `{name}`. The page is a tree of screens: the list
//! of automations, one automation with its triggers and blocks, and what
//! automations share.

use iced::widget::{Column, Row, column, row};
use iced::{Alignment, Length};
use prism_config::automation::{
    Condition, On, RuleProblem, Step, Test, Trigger, combo_key, combo_keys,
};
use prism_config::{Assistant, Automation, Output, PROFILE_OFF, Popup, exec, paths};
use prism_core::{Lang, Layouts, snippet};

use super::bind::{Keys, msg, msg_if, text, whole};
use super::{El, Msg, Part, Settings, model_names};
use crate::{keys, ui};
use nokmagi::i18n::{t, tf};

/// The profile on screen.
macro_rules! profile {
    ($s:expr) => {
        $s.config.profiles[$s.profile]
    };
}

fn trigger_label(kind: &str) -> &'static str {
    match kind {
        "snippet" => "trigger.snippet",
        "hotkey" => "trigger.hotkey",
        "key" => "trigger.key",
        "combo" => "trigger.combo",
        "panel" => "trigger.panel",
        _ => "trigger.program",
    }
}

fn block_label(kind: &str) -> &'static str {
    match kind {
        "set" => "block.set",
        "date" => "block.date",
        "time" => "block.time",
        "random" => "block.random",
        "ask" => "block.ask",
        "ai" => "block.ai",
        "command" => "block.command",
        "only_if" => "block.only_if",
        "palette" => "block.palette",
        "switch_key" => "block.switch_key",
        "profile" => "block.profile",
        "mode" => "block.mode",
        "note" => "block.note",
        _ => "block.reply",
    }
}

fn trigger_icon(kind: &str) -> ui::Icon {
    match kind {
        "snippet" => ui::Icon::TEXT,
        "hotkey" => ui::Icon::KEYBOARD,
        "key" => ui::Icon::SHIFT,
        "combo" => ui::Icon::SQUARES,
        "panel" => ui::Icon::LIST,
        _ => ui::Icon::WINDOW,
    }
}

/// What starts an automation, the first of its triggers.
fn automation_icon(automation: Option<&Automation>) -> ui::Icon {
    automation
        .and_then(|automation| automation.triggers.first())
        .map_or(ui::Icon::LIGHTNING, |first| trigger_icon(first.on.kind()))
}

/// What a condition looks at (`TESTED`).
fn tested_icon(value: &str) -> ui::Icon {
    match value {
        "program" => ui::Icon::WINDOW,
        "mode" => ui::Icon::TRANSLATE,
        _ => ui::Icon::TEXT_BOX,
    }
}

fn block_icon(kind: &str) -> ui::Icon {
    match kind {
        "set" => ui::Icon::BRACES,
        "date" => ui::Icon::CALENDAR,
        "time" => ui::Icon::CLOCK,
        "random" => ui::Icon::SHUFFLE,
        "ask" => ui::Icon::QUESTION,
        "ai" => ui::Icon::CUBE,
        "command" => ui::Icon::CODE,
        "only_if" => ui::Icon::BRANCH,
        "palette" => ui::Icon::LIST,
        "switch_key" => ui::Icon::SWAP,
        "profile" => ui::Icon::SLIDERS,
        "mode" => ui::Icon::TRANSLATE,
        "note" => ui::Icon::NOTE,
        _ => ui::Icon::REPLY,
    }
}

fn kinds(list: &[&'static str], label: fn(&str) -> &'static str) -> Vec<(&'static str, String)> {
    list.iter().map(|k| (*k, t(label(k)).to_string())).collect()
}

fn tests_list() -> Vec<(Test, String)> {
    Test::ALL
        .map(|test| (test, t(test_label(test)).into()))
        .into()
}

fn test_label(test: Test) -> &'static str {
    match test {
        Test::Is => "test.is",
        Test::IsNot => "test.is_not",
        Test::Contains => "test.contains",
        Test::Matches => "test.matches",
        Test::Empty => "test.empty",
        Test::NotEmpty => "test.not_empty",
    }
}

fn output_label(output: Output) -> &'static str {
    match output {
        Output::Diff => "output.diff",
        Output::Replace => "output.replace",
        Output::Answer => "output.answer",
        Output::None => "output.none",
        Output::Insert => "output.insert",
        Output::Note => "block.note",
    }
}

/// Why a profile or input method block doesn't work.
fn place_problem(problem: RuleProblem) -> &'static str {
    match problem {
        RuleProblem::OtherBlocks => "place.other_blocks",
        RuleProblem::NoTrigger => "place.no_trigger",
        RuleProblem::OtherTrigger => "place.other_trigger",
        RuleProblem::NoKeys => "place.no_keys",
        RuleProblem::NoPlace => "place.no_place",
        RuleProblem::OtherCondition => "place.other_condition",
        RuleProblem::EmptyCondition => "place.empty_condition",
        RuleProblem::TwoPrograms => "place.two_programs",
        RuleProblem::TwoFields => "place.two_fields",
    }
}

/// A trigger's kind where there is little room.
fn trigger_name(on: &On) -> &'static str {
    match on {
        On::Key { .. } => t("automation.key"),
        On::Combo { .. } => t("automation.combo"),
        other => t(trigger_label(other.kind())),
    }
}

/// The variables a trigger's conditions can test.
const TESTED: [(&str, &str); 3] = [
    ("program", "trigger.program"),
    ("field", "automation.field"),
    ("mode", "automation.input_mode"),
];

/// What a kind of trigger is for.
fn trigger_about(kind: &str) -> &'static str {
    match kind {
        "snippet" => "trigger.snippet_about",
        "hotkey" => "trigger.hotkey_about",
        "key" => "trigger.key_about",
        "combo" => "trigger.combo_about",
        "panel" => "trigger.panel_about",
        _ => "trigger.program_about",
    }
}

/// The kinds of blocks, by what they are for.
const BLOCK_GROUPS: [(&str, &[&str]); 5] = [
    ("block_group.result", &["reply", "note", "palette"]),
    ("block_group.run", &["ai", "command", "ask"]),
    ("block_group.value", &["set", "date", "time", "random"]),
    ("block_group.decide", &["only_if"]),
    ("block_group.place", &["switch_key", "profile", "mode"]),
];

fn block_about(kind: &str) -> &'static str {
    match kind {
        "set" => "block.set_about",
        "date" => "block.date_about",
        "time" => "block.time_about",
        "random" => "block.random_about",
        "ask" => "block.ask_about",
        "ai" => "block.ai_about",
        "command" => "block.command_about",
        "only_if" => "block.only_if_about",
        "palette" => "block.palette_about",
        "switch_key" => "block.switch_key_about",
        "profile" => "block.profile_about",
        "mode" => "block.mode_about",
        "note" => "block.note_about",
        _ => "block.reply_about",
    }
}

/// The list is searched from this many automations on.
const SEARCHED_FROM: usize = 12;

/// The default profile, which holds what every profile shares.
macro_rules! base {
    ($s:expr) => {
        $s.config.profiles[$s.config.base_index()]
    };
}

/// Sets something every profile shares: in each of them, so that none
/// keeps a value of its own.
fn shared(s: &mut Settings, change: impl Fn(&mut prism_config::Profile)) {
    s.config.profiles.iter_mut().for_each(change);
}

/// A field of a block: where its text is in the block.
type Slot = fn(&mut Step) -> Option<&mut String>;

/// The name of the variable a block writes.
fn writes_to(step: &mut Step) -> Option<&mut String> {
    match step {
        Step::Set { name: into, .. }
        | Step::Date { into, .. }
        | Step::Time { into, .. }
        | Step::Random { into, .. }
        | Step::Ask { into, .. }
        | Step::Ai { into, .. }
        | Step::Command { into, .. } => Some(into),
        Step::OnlyIf(_)
        | Step::Reply { .. }
        | Step::Note { .. }
        | Step::Palette
        | Step::SwitchKey
        | Step::Profile { .. }
        | Step::Mode { .. } => None,
    }
}

/// The text a block is mainly about.
fn content(step: &mut Step) -> Option<&mut String> {
    Some(match step {
        Step::Set { value, .. } => value,
        Step::Date { format, .. } | Step::Time { format, .. } => format,
        Step::Random { options, .. } => options,
        Step::Ask { hint, .. } => hint,
        Step::Ai { prompt, .. } => prompt,
        Step::Command { command, .. } => command,
        Step::OnlyIf(condition) => &mut condition.to,
        Step::Reply { text, .. } | Step::Note { text } => text,
        Step::Profile { name } => name,
        Step::Mode { lang } => lang,
        Step::Palette | Step::SwitchKey => return None,
    })
}

fn tested(step: &mut Step) -> Option<&mut String> {
    match step {
        Step::OnlyIf(condition) => Some(&mut condition.value),
        _ => None,
    }
}

/// The screens of the Automation page.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum View {
    #[default]
    List,
    Add,
    /// The open automation, and the trigger or block selected in it.
    Editor(Option<Item>),
    /// What to add to the open automation: a trigger or a block.
    Pick(List),
    Secrets,
}

/// The lists whose entries can be put in another order.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum List {
    Automations,
    Triggers,
    Conditions,
    /// The one entry that says which profiles it runs in.
    Scope,
    Blocks,
    Models,
}

/// Whose conditions: a trigger's own, or the automation's.
#[derive(Clone, Copy)]
enum Tests {
    Trigger(Place),
    Automation(usize),
}

/// An entry of one of the lists.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Item {
    pub(super) list: List,
    pub(super) index: usize,
}

/// An entry being dragged, and the place in its list it is held over.
#[derive(Clone, Copy)]
pub(super) struct Drag {
    item: Item,
    over: usize,
}

/// Moves an entry of a list to another place.
fn shift<T>(list: &mut Vec<T>, from: usize, to: usize) -> bool {
    let moves = from != to && from.max(to) < list.len();
    if moves {
        let entry = list.remove(from);
        list.insert(to, entry);
    }
    moves
}

/// Where the entry at `index` is after the one at `from` moved to `to`.
fn shifted(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if from < index && index <= to {
        index - 1
    } else if to <= index && index < from {
        index + 1
    } else {
        index
    }
}

/// Which block, or which trigger, of which automation.
#[derive(Clone, Copy)]
struct Place {
    automation: usize,
    item: usize,
}

/// A ready-made automation, to use as it is or to change.
struct Recipe {
    title: &'static str,
    about: &'static str,
    /// Secrets it reads from `secrets.env`.
    secrets: &'static [&'static str],
    on: fn() -> On,
    steps: fn() -> Vec<Step>,
    /// The automations of a recipe that is more than one, or that has
    /// conditions.
    many: Option<fn() -> Vec<Automation>>,
}

/// The program name a new game's automations hold until the user puts
/// theirs.
const GAME: &str = "game-name";

fn none() -> Vec<Step> {
    Vec::new()
}

fn named(rules: Vec<prism_config::KeyRule>, names: [&str; 2]) -> Vec<Automation> {
    let named = rules.iter().zip(names).map(|(rule, name)| Automation {
        name: t(name).into(),
        ..Automation::from(rule)
    });
    named.collect()
}

/// Asks a tool the user is signed in to, about the text and what they
/// typed in the panel.
fn cli_tool() -> Vec<Step> {
    let mut command = Step::new("command");
    if let Step::Command {
        command: c,
        into,
        timeout,
        ..
    } = &mut command
    {
        *c = "claude -p {prompt} < /dev/null".into();
        *into = "result".into();
        *timeout = 300;
    }
    vec![
        Step::Ask {
            hint: "What should it do?".into(),
            into: "instruction".into(),
        },
        Step::Set {
            name: "prompt".into(),
            value: "{instruction}\n\n<text>\n{text}\n</text>\n\nReply with only the result, nothing else.".into(),
        },
        command,
        Step::Reply {
            text: "{result}".into(),
            show: Output::Replace,
        },
    ]
}

fn typed(text: &str) -> On {
    On::Snippet {
        text: text.into(),
        at_once: false,
    }
}

/// The command that reminds after a time typed as `{after}`, and prints
/// what the note says: when the reminder comes, or how to write a time. It
/// waits in the background, so nothing of Prism Type waits with it.
fn reminder() -> String {
    format!(
        "if echo {{after}} | grep -Eq '^[0-9]+[smhd]$'; then\n  \
         (sleep {{after}}; notify-send -u critical \"Prism Type\" \"{}\") > /dev/null 2>&1 &\n  \
         echo \"{}\"\n\
         else\n  \
         echo \"{}\"\n\
         fi",
        t("recipe.remind_me_due"),
        t("recipe.remind_me_set"),
        t("recipe.remind_me_bad_time"),
    )
}

/// Runs a command and gives its output as `show` says, or drops it.
fn runs(command: &str, show: Output) -> Vec<Step> {
    let into = if show == Output::None { "" } else { "result" };
    let mut steps = vec![Step::new("command")];
    if let Step::Command {
        command: c,
        into: i,
        ..
    } = &mut steps[0]
    {
        *c = command.into();
        *i = into.into();
    }
    if show != Output::None {
        let text = "{result}".into();
        steps.push(match show {
            Output::Note => Step::Note { text },
            show => Step::Reply { text, show },
        });
    }
    steps
}

const RECIPES: &[Recipe] = &[
    Recipe {
        title: "recipe.off_program",
        about: "recipe.off_program_about",
        many: None,
        secrets: &[],
        on: || On::Program {
            program: GAME.into(),
        },
        steps: || {
            vec![Step::Profile {
                name: PROFILE_OFF.into(),
            }]
        },
    },
    Recipe {
        title: "recipe.vim_terminal",
        about: "recipe.vim_terminal_about",
        many: Some(|| {
            named(
                prism_config::KeyRule::vim().into(),
                ["recipe.vim_terminal_commands", "recipe.vim_terminal_insert"],
            )
        }),
        secrets: &[],
        on: || On::Panel,
        steps: none,
    },
    Recipe {
        title: "recipe.games_chat",
        about: "recipe.games_chat_about",
        many: Some(|| {
            named(
                prism_config::KeyRule::game_chat(GAME, "").into(),
                ["recipe.games_chat_game", "recipe.games_chat_chat"],
            )
        }),
        secrets: &[],
        on: || On::Panel,
        steps: none,
    },
    Recipe {
        title: "recipe.ask_cli_tool",
        about: "recipe.ask_cli_tool_about",
        many: None,
        secrets: &[],
        on: || On::Panel,
        steps: cli_tool,
    },
    Recipe {
        title: "recipe.ask_ai_anywhere",
        about: "recipe.ask_ai_anywhere_about",
        many: None,
        secrets: &[],
        on: || typed(";ai {instruction:text} !"),
        steps: || {
            prism_config::default_automations()
                .into_iter()
                .find(|a| a.name == "Instruction")
                .map(|a| a.steps)
                .unwrap_or_default()
        },
    },
    Recipe {
        title: "recipe.send_webhook",
        about: "recipe.send_webhook_about",
        many: None,
        secrets: &["WEBHOOK_URL"],
        on: || On::Panel,
        steps: || {
            runs(
                "curl -fsS --data-urlencode text@- \"$WEBHOOK_URL\"",
                Output::None,
            )
        },
    },
    Recipe {
        title: "recipe.home_assistant_script",
        about: "recipe.home_assistant_script_about",
        many: None,
        secrets: &["HA_URL", "HA_TOKEN"],
        on: || typed(";ha {script:word}"),
        steps: || {
            runs(
                r#"curl -fsS -X POST -H "Authorization: Bearer $HA_TOKEN" -H "Content-Type: application/json" -d "{\"entity_id\": \"script.{script}\"}" "$HA_URL/api/services/script/turn_on""#,
                Output::None,
            )
        },
    },
    Recipe {
        title: "recipe.translate_offline",
        about: "recipe.translate_offline_about",
        many: None,
        secrets: &[],
        on: || On::Panel,
        steps: || runs("argos-translate -f ko -t en", Output::Replace),
    },
    Recipe {
        title: "recipe.look_up_word",
        about: "recipe.look_up_word_about",
        many: None,
        secrets: &[],
        on: || On::Panel,
        steps: || runs("sdcv -n --utf8-output {text}", Output::Answer),
    },
    Recipe {
        title: "recipe.calculate",
        about: "recipe.calculate_about",
        many: None,
        secrets: &[],
        on: || typed(";calc {sum:text}?"),
        steps: || runs("qalc -t '{sum}'", Output::Insert),
    },
    Recipe {
        title: "recipe.save_notes",
        about: "recipe.save_notes_about",
        many: None,
        secrets: &[],
        on: || On::Panel,
        steps: || runs(r#"{ cat; echo; } >> "$HOME/notes.md""#, Output::None),
    },
    Recipe {
        title: "recipe.notify",
        about: "recipe.notify_about",
        many: None,
        secrets: &[],
        on: || typed(";notify {message:text} !"),
        steps: || runs(r#"notify-send "Prism Type" {message}"#, Output::None),
    },
    Recipe {
        title: "recipe.remind_me",
        about: "recipe.remind_me_about",
        many: None,
        secrets: &[],
        on: || typed("!remind {after:word}"),
        steps: || runs(&reminder(), Output::Note),
    },
    Recipe {
        title: "recipe.date_stamp",
        about: "recipe.date_stamp_about",
        many: None,
        secrets: &[],
        on: || typed(";today"),
        steps: || {
            vec![
                Step::Date {
                    format: "yyyy-MM-dd".into(),
                    into: "date".into(),
                },
                Step::Reply {
                    text: "{date}".into(),
                    show: Output::Insert,
                },
            ]
        },
    },
];

impl Recipe {
    fn automations(&self) -> Vec<Automation> {
        match self.many {
            Some(many) => many(),
            None => vec![Automation {
                name: t(self.title).into(),
                triggers: vec![(self.on)().into()],
                steps: (self.steps)(),
                ..Automation::default()
            }],
        }
    }
}

/// The same bytes every time, so a preview of random text holds still.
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

/// What a date, time, or random block gives.
fn example(step: &Step) -> String {
    let written = step.variable().unwrap_or_default();
    snippet::render_with(&written, &prism_config::local_time(), &mut example_bytes())
}

/// Why typed text never starts anything, or not as it seems to.
fn typed_problem(text: &str) -> Option<String> {
    let mut chars = text.chars();
    let opener = chars.next()?;
    let name = chars.as_str();
    if opener.is_alphanumeric() || opener.is_whitespace() {
        return Some(t("typed.bad_opener").into());
    }
    if name.trim().is_empty() {
        return Some(t("typed.no_name").into());
    }
    if let Some(word) = snippet::unknown_kind(name) {
        return Some(tf("typed.bad_placeholder", &word));
    }
    if snippet::open_sentence(name) {
        return Some(t("typed.never_ends").into());
    }
    snippet::one_word_sentence(name).then(|| t("typed.one_word_only").into())
}

/// Whether text can name a variable: only these are read back.
fn names_variable(name: &str) -> bool {
    name.trim()
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

/// Whether text can run without a key that ends it.
fn can_run_at_once(text: &str) -> bool {
    !text.contains('{') && !text.trim().contains(char::is_whitespace)
}

/// The variables the conditions of a trigger can test.
fn tested_at(on: &On) -> &'static [(&'static str, &'static str)] {
    match on {
        On::Snippet { .. } => &TESTED[..2],
        _ => &TESTED,
    }
}

/// The first line of a text, as far as an entry shows it.
fn first_words(text: &str) -> String {
    let line = text.lines().find(|line| !line.trim().is_empty());
    line.unwrap_or_default().trim().chars().take(120).collect()
}

/// What the keys of combos type here.
#[derive(Clone, Copy)]
struct Board {
    layouts: Layouts,
    /// The fcitx5 group types Hangul.
    hangul: bool,
}

/// The jamo a combo's key types, for whoever knows the key by it.
fn combo_jamo(name: &str, board: &Board) -> Option<char> {
    let key = combo_key(name, &board.layouts).filter(|_| board.hangul)?;
    let typed = board.layouts.korean.compose(&key.to_string()).text;
    let mut typed = typed.chars();
    match (typed.next(), typed.next()) {
        (Some(c), None) if prism_core::hangul::is_jamo(c) => Some(c),
        _ => None,
    }
}

fn combo_key_label(name: &str) -> &str {
    if name == "space" { "Space" } else { name }
}

/// A combo as people read it: r+t (ㄱ+ㅅ).
fn combo_label(keys: &[String], board: &Board) -> String {
    let names: Vec<&str> = keys.iter().map(|k| combo_key_label(k)).collect();
    let names = names.join("+");
    let jamo: Option<Vec<String>> = keys
        .iter()
        .map(|k| combo_jamo(k, board).map(String::from))
        .collect();
    match jamo {
        Some(jamo) if !jamo.is_empty() => format!("{names} ({})", jamo.join("+")),
        _ => names,
    }
}

/// What a trigger waits for, in short.
fn trigger_summary(trigger: &Trigger, board: &Board) -> String {
    match &trigger.on {
        On::Snippet { text, .. } => {
            let text = text.trim();
            if !text.is_empty() && Automation::at_once(trigger) {
                format!("{text} ({})", t("automation.once"))
            } else {
                text.to_string()
            }
        }
        On::Hotkey { keys } => keys::label(keys),
        On::Key { keys } => {
            let keys: Vec<String> = keys.iter().map(|k| keys::label(k)).collect();
            keys.join(", ")
        }
        On::Combo { keys } => combo_label(keys, board),
        On::Panel => t("trigger.panel").into(),
        On::Program { program } if program.trim().is_empty() => t("automation.any_program").into(),
        On::Program { program } => program.trim().to_string(),
    }
}

fn condition_summary(condition: &Condition) -> String {
    let value = condition.value.trim();
    let name = TESTED.iter().find(|(name, _)| *name == value);
    let name = name.map_or(value, |(_, label)| t(label));
    let mut all = format!("{name} {}", t(test_label(condition.test)));
    if condition.test.compares() {
        all.push(' ');
        all.push_str(condition.to.trim());
    }
    all.trim().to_string()
}

/// What a block does, in short: the variable it writes, then its text.
fn block_summary(step: &Step) -> String {
    let text = match step {
        Step::Set { value, .. } => first_words(value),
        Step::Date { .. } | Step::Time { .. } => example(step),
        Step::Random { options, .. } => first_words(options),
        Step::Ask { hint, .. } => first_words(hint),
        Step::Ai { prompt, .. } => first_words(prompt),
        Step::Command { command, .. } => first_words(command),
        Step::OnlyIf(condition) => condition_summary(condition),
        Step::Reply { text, .. } | Step::Note { text } => first_words(text),
        Step::Profile { name } => match name.trim() {
            "" => t("automation.usual_profile").into(),
            name if name.eq_ignore_ascii_case(PROFILE_OFF) => t("automation.off").into(),
            name => name.into(),
        },
        Step::Mode { lang } => prism_config::lang_from_code(lang)
            .map(|lang| super::lang_label(lang).to_string())
            .unwrap_or_default(),
        Step::Palette | Step::SwitchKey => String::new(),
    };
    match step.writes() {
        Some(name) if text.is_empty() => format!("→ {name}"),
        Some(name) => format!("→ {name} · {text}"),
        None => text,
    }
}

/// What starts an automation, in short.
fn summary(automation: &Automation, board: &Board) -> String {
    if !automation.enabled {
        return t("automation.off").into();
    }
    let triggers: Vec<String> = automation
        .triggers
        .iter()
        .map(|trigger| trigger_summary(trigger, board))
        .filter(|text| !text.is_empty())
        .collect();
    let mut all = if triggers.is_empty() {
        t("automation.nothing_starts").to_string()
    } else {
        triggers.join(" · ")
    };
    let tests: Vec<String> = automation
        .conditions
        .iter()
        .map(condition_summary)
        .collect();
    if !tests.is_empty() {
        let tests = tests.join(&format!(" {} ", t("automation.list_and")));
        all.push_str(&format!(" · {}", tf("automation.only_when", &tests)));
    }
    if automation.only_sets_place() {
        let does: Vec<String> = automation.steps.iter().map(block_summary).collect();
        all.push_str(&format!(" → {}", does.join(", ")));
    } else if !automation.profiles.is_empty() {
        let names = automation.profiles.join(", ");
        all.push_str(&format!(" · {}", tf("automation.only_in", &names)));
    }
    all
}

const BAD_NAME: &str = "automation.bad_name";
const BAD_TEST: &str = "automation.bad_test";
const BAD_PATTERN: &str = "automation.bad_pattern";
const BAD_OPTIONS: &str = "automation.bad_options";
const NOT_ALONE: &str = "automation.not_alone";

fn known_options(options: &str) -> bool {
    options.contains('{') || random_parts(options).is_some()
}

/// What is wrong with a condition of a trigger.
fn condition_problem(condition: &Condition, on: &On) -> Option<&'static str> {
    let known = tested_at(on)
        .iter()
        .any(|(name, _)| *name == condition.value);
    if !known {
        return Some(BAD_TEST);
    }
    pattern_problem(condition).map(|_| BAD_PATTERN)
}

/// What is wrong with a block, if its fields say so.
fn block_problem(step: &Step, blocks: usize) -> Option<&'static str> {
    let name = match step {
        Step::OnlyIf(condition) => Some(condition.value.as_str()),
        _ => step.writes(),
    };
    if name.is_some_and(|name| !names_variable(name)) {
        return Some(BAD_NAME);
    }
    match step {
        Step::Random { options, .. } if !known_options(options) => Some(BAD_OPTIONS),
        Step::OnlyIf(condition) => pattern_problem(condition).map(|_| BAD_PATTERN),
        Step::Palette | Step::SwitchKey if blocks > 1 => Some(NOT_ALONE),
        Step::Command { my_shell: true, .. } if exec::my_shell().is_err() => Some(NO_SHELL),
        _ => None,
    }
}

const NO_SHELL: &str = "automation.no_shell";
const NO_MODEL: &str = "automation.no_model";

/// Names older prompts read that no block makes.
const GIVEN: [&str; 4] = ["instruction", "original", "language", "target_language"];

/// The variables block `index` reads that have no value there.
fn unknown_names(automation: &Automation, index: usize) -> Vec<String> {
    let known = automation.variables(index);
    let mut unknown: Vec<String> = Vec::new();
    let mut check = |name: &str| {
        let name = name.trim();
        let made = known.iter().any(|known| known == name) || GIVEN.contains(&name);
        if names_variable(name) && !made && !unknown.iter().any(|n| n == name) {
            unknown.push(name.to_string());
        }
    };
    let step = &automation.steps[index];
    if let Step::OnlyIf(condition) = step {
        check(&condition.value);
    }
    for template in step.templates() {
        let mut rest = template;
        while let Some(start) = rest.find('{') {
            // `${HOME}` is the shell's.
            let shell = rest[..start].ends_with('$');
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else { break };
            if !shell {
                check(&after[..end]);
            }
            rest = &after[end + 1..];
        }
    }
    unknown
}

/// What is wrong with block `index` where it stands in its automation.
fn flow_problem(automation: &Automation, index: usize) -> Option<String> {
    let steps = &automation.steps;
    if steps[index].sets_place()
        && let Some(why) = automation.rule_problem()
    {
        return Some(t(place_problem(why)).into());
    }
    if let Some(why) = block_problem(&steps[index], steps.len()) {
        return Some(t(why).into());
    }
    if steps[..index].iter().any(|step| step.answer().is_some()) {
        return Some(t("automation.after_answer").into());
    }
    let unknown = unknown_names(automation, index);
    unknown
        .first()
        .map(|name| tf("automation.unknown_variable", &format!("{{{name}}}")))
}

/// Whether running it leaves anything behind: an answer, a command, the
/// list of automations, or another input method.
fn has_effect(automation: &Automation) -> bool {
    automation.runs_command()
        || (automation.steps.iter()).any(|step| step.answer().is_some() || step.sets_place())
        || automation.stands_alone()
}

const NO_TRIGGER: &str = "automation.no_trigger";
const NO_EFFECT: &str = "automation.no_effect";

/// Shortcuts programs use themselves.
const TAKEN_KEYS: [&str; 6] = [
    "control+c",
    "control+v",
    "control+x",
    "control+z",
    "control+a",
    "control+s",
];

/// The secrets file's entries, as the Secrets section edits them.
fn read_secrets() -> Vec<(String, String)> {
    std::fs::read_to_string(paths::secrets_file())
        .map(|text| exec::parse_secrets(&text))
        .unwrap_or_default()
}

/// Two fields next to each other.
fn pair<'a>(a: El<'a>, b: El<'a>) -> El<'a> {
    row![a, b].spacing(ui::GAP_PART).width(Length::Fill).into()
}

/// Things under each other that belong to one field.
fn close<'a>(children: Vec<El<'a>>) -> El<'a> {
    Column::with_children(children)
        .spacing(ui::GAP_CLOSE)
        .width(Length::Fill)
        .into()
}

/// A name on the left and controls at the line's end.
fn heading<'a>(title: &'static str, trailing: impl IntoIterator<Item = El<'a>>) -> El<'a> {
    let mut line = Row::new()
        .spacing(ui::GAP)
        .align_y(Alignment::Center)
        .push(ui::label(t(title)).width(Length::Fill));
    for control in trailing {
        line = line.push(control);
    }
    line.into()
}

impl Settings {
    /// Keeps the open automation one that exists, and reads the files the
    /// page shows.
    pub(super) fn automation_refresh(&mut self) {
        let all = &self.config.automations;
        if let View::Editor(selected) = self.automation_view {
            self.automation_view = match all.get(self.selected_automation) {
                Some(automation) => View::Editor(selected.filter(|item| {
                    item.index
                        < match item.list {
                            List::Triggers => automation.triggers.len(),
                            List::Conditions => automation.conditions.len(),
                            List::Scope => 1,
                            _ => automation.steps.len(),
                        }
                })),
                None => View::List,
            };
        }
        self.secrets.get_or_insert_with(read_secrets);
        let plain = |why: String| why.trim_start_matches("Prism: ").to_string();
        self.commands_off = prism_config::commands_refused(&paths::config_file()).map(plain);
        self.secrets_off = exec::secrets_refused(&paths::secrets_file()).map(plain);
    }

    /// Shows a screen of the page from its top. When the properties are next
    /// to the lists, another selection leaves the page where it is.
    pub(super) fn show(&mut self, view: View) {
        let screen = std::mem::replace(&mut self.automation_view, view);
        let beside = matches!((screen, view), (View::Editor(_), View::Editor(_)));
        if !beside || ui::stacked() {
            self.scroll_up();
        }
    }

    fn open_automation(&mut self, a: usize) {
        self.selected_automation = a;
        // Next to the lists, the first block's settings show at once.
        let first = (self.config.automations.get(a))
            .filter(|_| !ui::stacked())
            .and_then(|automation| {
                let list = match (automation.steps.len(), automation.triggers.len()) {
                    (0, 0) => return None,
                    (0, _) => List::Triggers,
                    _ => List::Blocks,
                };
                Some(Item { list, index: 0 })
            });
        self.show(View::Editor(first));
        self.scroll_up();
    }

    /// Goes one screen up, or ends a drag where it began.
    pub(super) fn automation_up(&mut self) {
        if self.dragged.take().is_some() {
            return;
        }
        match self.automation_view {
            View::List => {}
            View::Editor(Some(_)) if ui::stacked() => self.show(View::Editor(None)),
            View::Pick(_) => self.show(View::Editor(None)),
            _ => self.show(View::List),
        }
    }

    /// The name of the automation on screen, to find it again in settings
    /// that are read anew.
    pub(super) fn open_automation_name(&self) -> Option<String> {
        matches!(self.automation_view, View::Editor(_))
            .then(|| self.config.automations.get(self.selected_automation))
            .flatten()
            .map(|automation| automation.name.clone())
    }

    pub(super) fn reopen_automation(&mut self, name: Option<String>) {
        let Some(name) = name else { return };
        let found = self.config.automations.iter().position(|a| a.name == name);
        match found {
            Some(a) => self.selected_automation = a,
            None => self.automation_view = View::List,
        }
    }

    pub(super) fn automation_page(&self) -> El<'_> {
        let top = || {
            (
                t("common.automations").to_string(),
                msg(|s| s.show(View::List)),
            )
        };
        let screen = |name: &'static str| ui::subpage(ui::crumbs(vec![top()], t(name)));
        match self.automation_view {
            View::List => ui::page(t("common.automations"))
                .subtitle(t("automation.about"))
                .push_maybe(self.automations_off())
                .push(self.automations())
                .push(
                    self.automation_main().push(
                        ui::entry(
                            t("automation.secrets"),
                            t("automation.secrets_about"),
                            msg(|s| s.show(View::Secrets)),
                        )
                        .plain(),
                    ),
                ),
            View::Add => screen("common.add")
                .push(ui::tiles(vec![empty_automation()]))
                .push(self.recipes()),
            View::Editor(selected) => match self.config.automations.get(self.selected_automation) {
                Some(automation) => self.editor_screen(top(), automation, selected),
                None => screen("common.automation"),
            },
            View::Pick(list) => {
                let open = self.config.automations.get(self.selected_automation);
                let name = open.map_or("", |automation| automation.name.trim());
                let name = if name.is_empty() {
                    t("automation.new_automation")
                } else {
                    name
                };
                let back = (name.to_string(), msg(|s| s.show(View::Editor(None))));
                let triggers = list == List::Triggers;
                let title = if triggers {
                    "automation.add_trigger"
                } else {
                    "automation.add_block"
                };
                let page = ui::subpage(ui::crumbs(vec![top(), back], t(title)));
                if triggers {
                    let kinds = On::KINDS.iter().map(|kind| {
                        ui::entry(
                            t(trigger_label(kind)),
                            t(trigger_about(kind)),
                            msg(move |s| s.add_trigger(kind)),
                        )
                        .icon(trigger_icon(kind))
                        .opens()
                        .into()
                    });
                    page.push(ui::tiles(kinds.collect()))
                } else {
                    BLOCK_GROUPS.iter().fold(page, |page, (group, kinds)| {
                        let kinds = kinds.iter().map(|kind| {
                            ui::entry(
                                t(block_label(kind)),
                                t(block_about(kind)),
                                msg(move |s| s.add_step(kind)),
                            )
                            .icon(block_icon(kind))
                            .opens()
                            .into()
                        });
                        page.push(ui::tiles(kinds.collect()).title(t(group)))
                    })
                }
            }
            View::Secrets => screen("automation.secrets").push(self.secrets_section()),
        }
        .into()
    }

    /// Says so when no profile runs automations.
    fn automations_off(&self) -> Option<ui::Section<'_, Msg>> {
        let on = |p: &prism_config::Profile| p.assistant.enabled || p.snippets.enabled;
        if self.config.profiles.iter().any(on) {
            return None;
        }
        let open = ui::button(t("common.choose_features"))
            .on_press(msg(|s| s.open(super::Page::Profile(Part::Overview))));
        Some(
            ui::section().push(
                ui::row(t("automation.all_off"))
                    .description(t("automation.all_off_about"))
                    .control(open),
            ),
        )
    }

    fn automation_main(&self) -> ui::Section<'_, Msg> {
        let p = &base!(self);
        let popup = self.segmented(
            &p.assistant.popup,
            &[
                (Popup::Panel, t("automation.results_at_cursor").into()),
                (Popup::Window, t("automation.results_in_window").into()),
            ],
            |s, popup| shared(s, |p| p.assistant.popup = popup),
        );
        let pause = self.switch(p.snippets.pause_conversion, |s, on| {
            shared(s, |p| p.snippets.pause_conversion = on)
        });
        let combo = self.number(
            "automations.combo_ms",
            p.assistant.combo_ms.into(),
            whole(10, 1000).step(10.0).unit("ms"),
            |s, ms| shared(s, |p| p.assistant.combo_ms = ms as _),
        );
        let held = self.combo_keys_on();
        let held = if held.is_empty() {
            t("automation.combo_delay_unused").to_string()
        } else {
            tf("automation.combo_delay_about", &held.join(", "))
        };
        ui::section()
            .title(t("automation.options"))
            .description(t("automation.options_about"))
            .push(
                ui::row(t("automation.show_results"))
                    .description(t("automation.show_results_about"))
                    .wide(popup),
            )
            .push(
                ui::row(t("automation.pause_conversion"))
                    .description(t("automation.pause_conversion_about"))
                    .control(pause),
            )
            .push(
                ui::row(t("automation.combo_delay"))
                    .description(held)
                    .control(combo),
            )
    }

    fn board(&self) -> Board {
        Board {
            layouts: self.layouts,
            hangul: self.langs().contains(&Lang::Hangul),
        }
    }

    /// The keys that combos hold back as things are.
    fn combo_keys_on(&self) -> Vec<String> {
        let mut held: Vec<String> = Vec::new();
        let on = |a: &&Automation| {
            let profiles = &self.config.profiles;
            let runs = |p: &prism_config::Profile| p.assistant.enabled && a.runs_in(&p.name);
            a.enabled && profiles.iter().any(runs)
        };
        for automation in self.config.automations.iter().filter(on) {
            for (keys, _) in automation.combos() {
                if combo_keys(keys, &self.layouts).is_none() {
                    continue;
                }
                for key in keys {
                    let label = combo_label(std::slice::from_ref(key), &self.board());
                    if !held.contains(&label) {
                        held.push(label);
                    }
                }
            }
        }
        held
    }

    fn automations(&self) -> El<'_> {
        let add =
            ui::add_button(t("automation.new_automation")).on_press(msg(|s| s.show(View::Add)));
        let all = &self.config.automations;
        let sought = self.sought.get("automations").map_or("", String::as_str);
        let search = (all.len() > SEARCHED_FROM).then(|| {
            self.input(
                "sought.automations",
                sought,
                text().hint(t("common.search")),
                |s, text| {
                    s.sought.insert("automations", text);
                },
            )
            .width(Length::Fill)
        });
        let wanted = sought.trim().to_lowercase();
        let mut rows: Vec<El<'_>> = Vec::new();
        for (index, automation) in all.iter().enumerate() {
            let about = summary(automation, &self.board());
            if !wanted.is_empty()
                && !automation.name.to_lowercase().contains(&wanted)
                && !about.to_lowercase().contains(&wanted)
            {
                continue;
            }
            let on = self.switch(automation.enabled, move |s, on| {
                s.with_automation(index, |x| x.enabled = on)
            });
            let entry = ui::entry(
                automation.name.clone(),
                about,
                msg(move |s| s.open_automation(index)),
            )
            .icon(automation_icon(Some(automation)))
            .opens()
            .problem(self.automation_problem(index, automation))
            .trailing(on);
            let list = List::Automations;
            // A filtered list shows no places to drop on.
            rows.push(if wanted.is_empty() {
                self.draggable(Item { list, index }, entry)
            } else {
                entry.into()
            });
        }
        if rows.is_empty() {
            rows.push(ui::empty(t(if all.is_empty() {
                "automation.no_automations_yet"
            } else {
                "automation.nothing_found"
            })));
        }
        ui::tiles(rows)
            .title(tf("automation.count", &all.len().to_string()))
            .trailing(add)
            .search(search)
            .lands(self.landing(List::Automations))
            .into()
    }

    /// The gap between a list's entries where the one being dragged would
    /// land, none while it is over its own place.
    pub(super) fn landing(&self, list: List) -> Option<usize> {
        let Drag { item, over } = self.dragged.filter(|drag| drag.item.list == list)?;
        (over != item.index).then_some(if over < item.index { over } else { over + 1 })
    }

    /// An entry with a grip.
    pub(super) fn draggable<'a>(&self, item: Item, entry: ui::Entry<'a, Msg>) -> El<'a> {
        let over = item.index;
        let entry = entry.grip(msg(move |s| s.dragged = Some(Drag { item, over })));
        let Some(drag) = self.dragged.filter(|drag| drag.item.list == item.list) else {
            return entry.into();
        };
        ui::drop_place(
            entry.lifted(drag.item == item),
            msg(move |s| {
                if let Some(drag) = &mut s.dragged {
                    drag.over = over;
                }
            }),
        )
    }

    /// Adds an automation under a name no other has, and opens it.
    fn add_automation(&mut self, mut automation: Automation) {
        let all = &mut self.config.automations;
        automation.name =
            prism_config::unique_name(&automation.name, all.iter().map(|a| a.name.as_str()));
        all.push(automation);
        let last = all.len() - 1;
        self.open_automation(last);
    }

    fn with_tests(&mut self, tests: Tests, change: impl FnOnce(&mut Vec<Condition>)) {
        match tests {
            Tests::Trigger(at) => self.with_trigger(at, |trigger| change(&mut trigger.when)),
            Tests::Automation(a) => self.with_automation(a, |x| change(&mut x.conditions)),
        }
    }

    fn add_condition(&mut self) {
        let mut index = 0;
        self.with_automation(self.selected_automation, |automation| {
            index = automation.conditions.len();
            automation.conditions.push(Condition {
                value: "program".into(),
                ..Condition::default()
            });
        });
        self.select_item(List::Conditions, index);
    }

    fn with_automation(&mut self, a: usize, change: impl FnOnce(&mut Automation)) {
        if let Some(automation) = self.config.automations.get_mut(a) {
            change(automation);
        }
    }

    fn with_trigger(&mut self, at: Place, change: impl FnOnce(&mut Trigger)) {
        self.with_automation(at.automation, |automation| {
            if let Some(trigger) = automation.triggers.get_mut(at.item) {
                change(trigger);
            }
        });
    }

    fn with_step(&mut self, at: Place, change: impl FnOnce(&mut Step)) {
        self.with_automation(at.automation, |automation| {
            if let Some(step) = automation.steps.get_mut(at.item) {
                change(step);
            }
        });
    }

    /// Moves an entry of a list; what is selected stays selected.
    fn reorder(&mut self, item: Item, to: usize) {
        let from = item.index;
        let all = &mut self.config.automations;
        let moved = if item.list == List::Automations {
            shift(all, from, to)
        } else if item.list == List::Models {
            let moved = shift(&mut self.config.models, from, to);
            if moved {
                self.selected_model = shifted(self.selected_model, from, to);
            }
            moved
        } else {
            all.get_mut(self.selected_automation)
                .is_some_and(|open| match item.list {
                    List::Triggers => shift(&mut open.triggers, from, to),
                    List::Conditions => shift(&mut open.conditions, from, to),
                    _ => shift(&mut open.steps, from, to),
                })
        };
        if moved
            && let View::Editor(Some(selected)) = &mut self.automation_view
            && selected.list == item.list
        {
            selected.index = shifted(selected.index, from, to);
        }
    }

    /// Lets go of the entry being dragged, over the place it was last held
    /// over.
    pub(super) fn drop_dragged(&mut self) {
        if let Some(Drag { item, over }) = self.dragged.take() {
            self.reorder(item, over);
        }
    }

    /// Removes a trigger or a block and selects the one in its place, or
    /// goes back to the lists where they have a screen of their own.
    fn remove_item(&mut self, item: Item) {
        fn take<T>(list: &mut Vec<T>, index: usize) -> usize {
            if index < list.len() {
                list.remove(index);
            }
            list.len()
        }
        let mut left = 0;
        self.with_automation(self.selected_automation, |automation| {
            left = match item.list {
                List::Triggers => take(&mut automation.triggers, item.index),
                List::Conditions => take(&mut automation.conditions, item.index),
                _ => take(&mut automation.steps, item.index),
            };
        });
        let next = (left > 0 && !ui::stacked()).then(|| Item {
            index: item.index.min(left - 1),
            ..item
        });
        self.show(View::Editor(next));
    }

    fn select_item(&mut self, list: List, index: usize) {
        self.show(View::Editor(Some(Item { list, index })));
    }

    fn duplicate_automation(&mut self) {
        let a = self.selected_automation;
        let all = &mut self.config.automations;
        let Some(mut copy) = all.get(a).cloned() else {
            return;
        };
        copy.name = prism_config::unique_name(
            &tf("common.copy_of", &copy.name),
            all.iter().map(|x| x.name.as_str()),
        );
        // One shortcut starts one automation.
        for trigger in &mut copy.triggers {
            if let On::Hotkey { keys } = &mut trigger.on {
                keys.clear();
            }
        }
        all.insert(a + 1, copy);
        self.open_automation(a + 1);
    }

    fn remove_automation(&mut self) {
        let a = self.selected_automation;
        let all = &mut self.config.automations;
        if a < all.len() {
            all.remove(a);
            self.show(View::List);
        }
    }

    /// Gives an automation left without a name, or with another's, a name
    /// of its own.
    fn settle_name(&mut self, a: usize) {
        let all = &mut self.config.automations;
        let Some(name) = all.get(a).map(|x| x.name.trim().to_string()) else {
            return;
        };
        let base = if name.is_empty() {
            t("automation.new_automation")
        } else {
            &name
        };
        let others = all.iter().enumerate().filter(|(i, _)| *i != a);
        let settled = prism_config::unique_name(base, others.map(|(_, x)| x.name.as_str()));
        all[a].name = settled;
    }

    fn add_trigger(&mut self, kind: &str) {
        let mut index = 0;
        self.with_automation(self.selected_automation, |automation| {
            index = automation.triggers.len();
            automation.triggers.push(On::new(kind).into());
        });
        self.select_item(List::Triggers, index);
    }

    /// Adds a block at the end, in front of a last answer: nothing runs
    /// after that.
    fn add_step(&mut self, kind: &str) {
        let mut index = 0;
        self.with_automation(self.selected_automation, |automation| {
            let steps = &mut automation.steps;
            let mut step = Step::new(kind);
            let answers = step.answer().is_some();
            if let Step::Reply { text, .. } | Step::Note { text } = &mut step
                && let Some(made) = steps.iter().rev().find_map(Step::writes)
            {
                *text = format!("{{{made}}}");
            }
            let answered = steps.last().is_some_and(|last| last.answer().is_some());
            index = steps.len();
            if answered && !answers {
                index -= 1;
            }
            steps.insert(index, step);
        });
        self.select_item(List::Blocks, index);
    }

    /// One automation: its triggers and blocks on the left, and what is
    /// selected of them on the right, or on a screen of its own when the
    /// two don't fit next to each other.
    fn editor_screen<'a>(
        &'a self,
        top: (String, Msg),
        automation: &'a Automation,
        selected: Option<Item>,
    ) -> ui::Page<'a, Msg> {
        let commands_off = self
            .commands_off
            .as_ref()
            .filter(|_| automation.runs_command())
            .map(|why| ui::callout(ui::Tone::Danger, why.as_str()));
        let name = match automation.name.trim() {
            "" => t("automation.new_automation"),
            name => name,
        };
        let mut properties = selected.and_then(|item| self.properties(item, automation));
        if ui::stacked()
            && let Some(item) = selected
            && let Some(properties) = properties.take()
        {
            let back = (name.to_string(), msg(|s| s.show(View::Editor(None))));
            return ui::subpage(ui::crumbs(vec![top, back], item_title(item, automation)))
                .push_maybe(commands_off)
                .push(properties);
        }
        let page = ui::subpage(ui::crumbs(vec![top], name)).push_maybe(commands_off);
        let page = page.push(ui::section().push(self.automation_head(automation)));
        let flow = self.flow(automation, selected);
        match properties {
            Some(properties) => page.push(ui::split(flow, properties)),
            None => page.push(flow),
        }
    }

    /// The name of the open automation, and what is done to it as a whole.
    fn automation_head<'a>(&'a self, automation: &'a Automation) -> El<'a> {
        let a = self.selected_automation;
        let name = self.input(
            &format!("auto-{}-{a}-name", self.profile),
            &automation.name,
            text().on_blur(move |s| s.settle_name(a)),
            move |s, name| s.with_automation(a, |x| x.name = name),
        );
        let on = ui::tip(
            self.switch(automation.enabled, move |s, on| {
                s.with_automation(a, |x| x.enabled = on)
            }),
            t("automation.on"),
        );
        let more = ui::more(
            vec![
                (false, t("common.duplicate").to_string()),
                (true, t("common.remove").to_string()),
            ],
            |remove| {
                if remove {
                    msg(Self::remove_automation)
                } else {
                    msg(Self::duplicate_automation)
                }
            },
        );
        let line = row![name.width(Length::Fill), on, more]
            .spacing(ui::GAP_PART)
            .align_y(Alignment::Center);
        ui::block().push(ui::field(t("common.name"), line)).into()
    }

    /// The triggers and the blocks of an automation, in short.
    fn flow<'a>(&'a self, automation: &'a Automation, selected: Option<Item>) -> El<'a> {
        let entry = |item: Item, title: &str, detail: String| {
            let Item { list, index } = item;
            ui::entry(title, detail, msg(move |s| s.select_item(list, index)))
                .selected(selected == Some(item))
        };
        let triggers = automation
            .triggers
            .iter()
            .enumerate()
            .map(|(index, trigger)| {
                let summary = match trigger.on {
                    On::Panel => String::new(),
                    _ => Some(trigger_summary(trigger, &self.board()))
                        .filter(|text| !text.is_empty())
                        .unwrap_or_else(|| t("common.not_set").into()),
                };
                let tests: Vec<String> = trigger.when.iter().map(condition_summary).collect();
                let tests = tests.join(&format!(" {} ", t("automation.list_and")));
                let at = Place {
                    automation: self.selected_automation,
                    item: index,
                };
                let list = List::Triggers;
                let mut entry = entry(Item { list, index }, trigger_name(&trigger.on), summary)
                    .icon(trigger_icon(trigger.on.kind()));
                if !tests.is_empty() {
                    let when = tf("automation.only_when", &tests);
                    entry = entry.sign(ui::Icon::BRANCH, ui::palette().muted, when);
                }
                let entry = entry.problem(self.trigger_problem(at, trigger));
                self.draggable(Item { list, index }, entry)
            });
        let add = |label, press| ui::add_button(t(label)).on_press(press);
        let add_trigger = add(
            "automation.add_trigger",
            msg(|s| s.show(View::Pick(List::Triggers))),
        );
        let mut triggers: Vec<El<'a>> = triggers.collect();
        if triggers.is_empty() {
            triggers.push(ui::callout(ui::Tone::Info, t(NO_TRIGGER)));
        }
        let blocks = automation.steps.iter().enumerate().map(|(index, step)| {
            let list = List::Blocks;
            let name = t(block_label(step.kind()));
            let entry = entry(Item { list, index }, name, block_summary(step))
                .icon(block_icon(step.kind()))
                .problem(flow_problem(automation, index).or_else(|| self.model_problem(step)));
            self.draggable(Item { list, index }, entry)
        });
        let add_block = add(
            "automation.add_block",
            msg(|s| s.show(View::Pick(List::Blocks))),
        );
        let mut blocks: Vec<El<'a>> = blocks.collect();
        if !has_effect(automation) {
            blocks.push(ui::callout(ui::Tone::Info, t(NO_EFFECT)));
        }
        // One that picks the profile itself runs whatever the profile is.
        let names = match automation.profiles.as_slice() {
            names if !names.is_empty() && !automation.only_sets_place() => names.join(", "),
            _ => t("automation.every_profile").to_string(),
        };
        let list = List::Scope;
        let scope: El<'a> = entry(Item { list, index: 0 }, t("automation.profiles"), names)
            .icon(ui::Icon::SLIDERS)
            .into();
        let tests = automation.conditions.iter().enumerate().map(|(index, c)| {
            let list = List::Conditions;
            let name = TESTED.iter().find(|(name, _)| *name == c.value.trim());
            let name = name.map_or(c.value.trim(), |(_, label)| t(label));
            let mut about = t(test_label(c.test)).to_string();
            if c.test.compares() {
                about = format!("{about} {}", c.to.trim());
            }
            let entry = entry(Item { list, index }, name, about)
                .icon(tested_icon(c.value.trim()))
                .problem(bad_pattern(c).map(|_| t(BAD_PATTERN).to_string()));
            self.draggable(Item { list, index }, entry)
        });
        let add_condition = add("automation.add_condition", msg(Self::add_condition));
        column![
            ui::tiles(triggers)
                .title(t("automation.when"))
                .description(t("automation.when_about"))
                .lands(self.landing(List::Triggers))
                .adds(add_trigger),
            ui::tiles(std::iter::once(scope).chain(tests).collect())
                .title(t("automation.conditions"))
                .description(t("automation.conditions_about"))
                // The profiles come first and stay there.
                .lands(self.landing(List::Conditions).map(|gap| gap + 1))
                .adds(add_condition),
            ui::tiles(blocks)
                .title(t("automation.do"))
                .description(t("automation.do_about"))
                .lands(self.landing(List::Blocks))
                .adds(add_block),
        ]
        .spacing(ui::GAP_GROUP)
        .into()
    }

    fn properties<'a>(&'a self, item: Item, automation: &'a Automation) -> Option<El<'a>> {
        let at = Place {
            automation: self.selected_automation,
            item: item.index,
        };
        match item.list {
            List::Automations | List::Models => None,
            List::Scope => Some(self.scope_panel(automation)),
            List::Conditions => {
                let condition = automation.conditions.get(item.index)?;
                let value = condition.value.trim();
                let name = TESTED.iter().find(|(name, _)| *name == value);
                let name = name.map_or(value, |(_, label)| t(label));
                let panel = self
                    .item_panel(item, name)
                    .icon(tested_icon(value))
                    .about(t("automation.condition"));
                let tests = Tests::Automation(at.automation);
                Some(
                    panel
                        .push(self.condition(tests, item.index, condition, &TESTED, false))
                        .into(),
                )
            }
            List::Triggers => {
                let trigger = automation.triggers.get(item.index)?;
                Some(self.trigger_panel(at, trigger))
            }
            List::Blocks => {
                automation.steps.get(item.index)?;
                Some(self.block_panel(at, automation))
            }
        }
    }

    /// The head of the selected entry's properties. Its place in the list
    /// is changed by dragging it there.
    fn item_panel<'a>(&self, item: Item, title: &str) -> ui::Panel<'a, Msg> {
        ui::panel(title).trailing(ui::remove_button(msg(move |s| s.remove_item(item))))
    }

    /// What is wrong with a trigger, the first thing its fields tell.
    fn trigger_problem(&self, at: Place, trigger: &Trigger) -> Option<String> {
        let own = match &trigger.on {
            On::Snippet { text, .. } => self.text_problem(at, text),
            On::Program { program } => {
                prism_config::rule_pattern_error(program).map(|_| t(BAD_PATTERN).into())
            }
            On::Hotkey { keys } => self.hotkey_problem(at, keys),
            On::Key { keys } if keys.iter().all(|key| key.trim().is_empty()) => {
                Some(t("automation.no_key_yet").into())
            }
            On::Combo { keys } => self.combo_problem(at, keys),
            _ => None,
        };
        own.or_else(|| {
            let mut conditions = trigger.when.iter();
            conditions
                .find_map(|condition| condition_problem(condition, &trigger.on))
                .map(|why| t(why).into())
        })
    }

    /// Why a shortcut can't be used as it is: none yet, one that
    /// something else has, or one programs need.
    fn hotkey_problem(&self, at: Place, keys: &str) -> Option<String> {
        let wanted = keys.trim().to_lowercase();
        if wanted.is_empty() {
            return Some(t("automation.no_shortcut_yet").into());
        }
        let p = &profile!(self);
        let same =
            |on: &On| matches!(on, On::Hotkey { keys } if keys.trim().to_lowercase() == wanted);
        if let Some(other) = self.starts_elsewhere(at, same) {
            return Some(tf("automation.shortcut_taken", &other));
        }
        if p.conversion.toggle_hotkey.trim().to_lowercase() == wanted {
            return Some(t("automation.shortcut_pauses_conversion").into());
        }
        TAKEN_KEYS
            .contains(&wanted.as_str())
            .then(|| t("automation.shortcut_of_programs").into())
    }

    /// The automation with a trigger like that one, but another, in a profile
    /// this one runs in too.
    fn starts_elsewhere(&self, at: Place, same: impl Fn(&On) -> bool) -> Option<String> {
        let own = self.config.automations.get(at.automation);
        let meets = |other: &Automation| {
            own.is_none_or(|own| {
                own.profiles.is_empty()
                    || other.profiles.is_empty()
                    || own.profiles.iter().any(|name| other.runs_in(name))
            })
        };
        let all = self.config.automations.iter().enumerate();
        let mut all = all.filter(|(_, other)| other.enabled && meets(other));
        all.find_map(|(a, other)| {
            let mut triggers = other.triggers.iter().enumerate();
            triggers
                .any(|(item, trigger)| (a, item) != (at.automation, at.item) && same(&trigger.on))
                .then(|| other.name.clone())
        })
    }

    /// Why a combo can't be used as it is.
    fn combo_problem(&self, at: Place, keys: &[String]) -> Option<String> {
        let Some(own) = combo_keys(keys, &self.layouts) else {
            return Some(t("automation.combo_too_short").into());
        };
        let same = |on: &On| {
            matches!(on, On::Combo { keys }
                if combo_keys(keys, &self.layouts).as_ref() == Some(&own))
        };
        let other = self.starts_elsewhere(at, same)?;
        Some(tf("automation.combo_taken", &other))
    }

    fn text_problem(&self, at: Place, typed: &str) -> Option<String> {
        typed_problem(typed).or_else(|| {
            let taken = !typed.trim().is_empty() && self.typed_elsewhere(at, typed);
            taken.then(|| t("automation.text_taken").into())
        })
    }

    /// A model block can't answer without a model.
    fn model_problem(&self, step: &Step) -> Option<String> {
        let Step::Ai { model, .. } = step else {
            return None;
        };
        let names = model_names(&self.config);
        let model = model.trim();
        if names.is_empty() {
            Some(t(NO_MODEL).into())
        } else if !model.is_empty() && !names.iter().any(|n| n.eq_ignore_ascii_case(model)) {
            Some(tf("automation.model_gone", model))
        } else {
            None
        }
    }

    fn automation_problem(&self, a: usize, automation: &Automation) -> Option<String> {
        let mut triggers = automation.triggers.iter().enumerate();
        let in_trigger = triggers.find_map(|(item, trigger)| {
            let at = Place {
                automation: a,
                item,
            };
            self.trigger_problem(at, trigger)
        });
        in_trigger
            .or_else(|| (0..automation.steps.len()).find_map(|i| flow_problem(automation, i)))
            .or_else(|| automation.steps.iter().find_map(|s| self.model_problem(s)))
            .or_else(|| automation.triggers.is_empty().then(|| t(NO_TRIGGER).into()))
            .or_else(|| (!has_effect(automation)).then(|| t(NO_EFFECT).into()))
    }

    fn trigger_panel<'a>(&'a self, at: Place, trigger: &'a Trigger) -> El<'a> {
        let key = |part: &str| {
            format!(
                "auto-{}-{}-trigger-{}-{part}",
                self.profile, at.automation, at.item
            )
        };
        let kind = trigger.on.kind();
        let picker = self.select(
            t(trigger_label(kind)),
            Some(kind),
            kinds(&On::KINDS, trigger_label),
            move |s, kind| {
                s.with_trigger(at, |trigger| {
                    if trigger.on.kind() != kind {
                        trigger.on = On::new(kind);
                    }
                })
            },
        );
        let item = Item {
            list: List::Triggers,
            index: at.item,
        };
        let panel = self
            .item_panel(item, trigger_name(&trigger.on))
            .icon(trigger_icon(kind))
            .about(t("automation.trigger"))
            .push(ui::field(
                t("automation.started_by"),
                picker.width(Length::Fill),
            ));
        let panel = match &trigger.on {
            On::Snippet { text: value, .. } => {
                let field = self
                    .input(&key("text"), value, text().hint(";sig"), move |s, typed| {
                        s.with_trigger(at, |trigger| {
                            if let On::Snippet { text, .. } = &mut trigger.on {
                                *text = typed;
                            }
                        })
                    })
                    .font(ui::mono_font())
                    .size(ui::CODE);
                let mut all: Vec<El<'a>> = vec![field.into()];
                if let Some(problem) = self.text_problem(at, value) {
                    all.push(ui::error(problem).into());
                }
                all.push(ui::note(t("typed.text_about")).into());
                let one_word = can_run_at_once(value);
                let at_once = self.switch(Automation::at_once(trigger), move |s, on| {
                    s.with_trigger(at, |trigger| {
                        if let On::Snippet { at_once, .. } = &mut trigger.on {
                            *at_once = on;
                        }
                    })
                });
                let about = if one_word {
                    "typed.at_once_about"
                } else {
                    "typed.at_once_not_here"
                };
                panel.push(close(all)).push(close(vec![
                    ui::when_on(one_word, heading("typed.at_once", [at_once])),
                    ui::note(t(about)).into(),
                ]))
            }
            On::Hotkey { keys } => {
                let field = self.shortcut(
                    &key("keys"),
                    keys,
                    t("common.not_set"),
                    Keys::Shortcut,
                    move |s, binding| {
                        s.with_trigger(at, |trigger| {
                            if let On::Hotkey { keys } = &mut trigger.on {
                                *keys = binding;
                            }
                        })
                    },
                );
                panel.push(close(vec![
                    field,
                    ui::note(t("automation.shortcut_about")).into(),
                ]))
            }
            On::Key { keys } => {
                let mut chips: Vec<El<'a>> = keys
                    .iter()
                    .enumerate()
                    .map(|(k, key)| {
                        let remove = msg(move |s| {
                            s.with_trigger(at, |trigger| {
                                if let On::Key { keys } = &mut trigger.on
                                    && k < keys.len()
                                {
                                    keys.remove(k);
                                }
                            })
                        });
                        ui::chip(keys::label(key), remove)
                    })
                    .collect();
                chips.push(self.shortcut(
                    &key("key"),
                    "",
                    t("automation.add_key"),
                    Keys::Key,
                    move |s, binding| {
                        let key = keys::plain_key(&binding);
                        s.with_trigger(at, |trigger| {
                            if let On::Key { keys } = &mut trigger.on
                                && !key.is_empty()
                                && !keys.contains(&key)
                            {
                                keys.push(key);
                            }
                        })
                    },
                ));
                panel.push(close(vec![
                    ui::line(chips),
                    ui::note(t("automation.add_key_about")).into(),
                ]))
            }
            On::Combo { keys } => {
                let mut chips: Vec<El<'a>> = keys
                    .iter()
                    .enumerate()
                    .map(|(k, key)| {
                        let remove = msg(move |s| {
                            s.with_trigger(at, |trigger| {
                                if let On::Combo { keys } = &mut trigger.on
                                    && k < keys.len()
                                {
                                    keys.remove(k);
                                }
                            })
                        });
                        let label = combo_label(std::slice::from_ref(key), &self.board());
                        ui::chip(label, remove)
                    })
                    .collect();
                chips.push(self.shortcut(
                    &key("combo"),
                    "",
                    t("automation.add_keys"),
                    Keys::Places,
                    move |s, place| {
                        let Some(place) = place.chars().next() else {
                            return;
                        };
                        let name = match s.layouts.latin.output(place) {
                            ' ' => "space".to_string(),
                            typed => typed.to_string(),
                        };
                        s.with_trigger(at, |trigger| {
                            if let On::Combo { keys } = &mut trigger.on
                                && !keys.contains(&name)
                            {
                                keys.push(name.clone());
                            }
                        })
                    },
                ));
                let mut all: Vec<El<'a>> = vec![ui::line(chips)];
                if !keys.is_empty()
                    && let Some(problem) = self.combo_problem(at, keys)
                {
                    all.push(ui::error(problem).into());
                }
                all.push(ui::note(t("automation.add_keys_about")).into());
                let delay = base!(self).assistant.combo_ms.to_string();
                panel.push(close(all)).push(ui::callout(
                    ui::Tone::Info,
                    tf("automation.combo_waits", &delay),
                ))
            }
            On::Panel => panel.push(ui::note(t("automation.panel_about"))),
            On::Program { program } => panel.push(close(vec![
                self.pattern_field(
                    &key("program"),
                    t("trigger.program"),
                    program,
                    "firefox|chromium",
                    move |s, typed| {
                        s.with_trigger(at, |trigger| {
                            if let On::Program { program } = &mut trigger.on {
                                *program = typed;
                            }
                        })
                    },
                ),
                ui::note(t("automation.program_about")).into(),
                self.program_picks(move |s, name| {
                    s.with_trigger(at, |trigger| {
                        if let On::Program { program } = &mut trigger.on {
                            *program = escape(&name);
                        }
                    })
                }),
            ])),
        };
        panel.push(self.conditions(at, trigger)).into()
    }

    /// The programs typed in last, to click, or how to get them.
    fn program_picks<'a>(
        &self,
        set: impl Fn(&mut Settings, String) + Send + Sync + Clone + 'static,
    ) -> El<'a> {
        let picks: Vec<El<'a>> = self
            .programs_used()
            .map(|name| {
                let set = set.clone();
                let of = name.clone();
                ui::variable(name, msg(move |s| set(s, of.clone())))
            })
            .collect();
        if picks.is_empty() {
            self.recent_offer()
        } else {
            ui::field(t("automation.recently_used"), ui::line(picks))
        }
    }

    /// Whether another trigger that is on is typed the same.
    fn typed_elsewhere(&self, at: Place, wanted: &str) -> bool {
        let all = self.config.automations.iter().enumerate();
        all.filter(|(_, automation)| automation.enabled)
            .flat_map(|(a, automation)| {
                let triggers = automation.triggers.iter().enumerate();
                triggers.map(move |(i, trigger)| ((a, i), trigger))
            })
            .filter(|(place, _)| *place != (at.automation, at.item))
            .any(|(_, trigger)| {
                matches!(&trigger.on, On::Snippet { text, .. } if text.trim() == wanted.trim())
            })
    }

    /// The tests that must hold for a trigger to start anything.
    fn conditions<'a>(&'a self, at: Place, trigger: &'a Trigger) -> El<'a> {
        let known = tested_at(&trigger.on);
        let tests = Tests::Trigger(at);
        let add = ui::add_button(t("automation.add_condition")).on_press(msg(move |s| {
            s.with_tests(tests, |all| {
                all.push(Condition {
                    value: "program".into(),
                    ..Condition::default()
                })
            })
        }));
        if trigger.when.is_empty() {
            return close(vec![
                add.into(),
                ui::note(t("automation.trigger_conditions_about")).into(),
            ]);
        }
        let rows = trigger
            .when
            .iter()
            .enumerate()
            .map(|(c, condition)| self.condition(tests, c, condition, known, true));
        let mut all = Column::with_children(rows).spacing(ui::GAP_PART);
        if trigger.when.len() > 1 {
            all = all.push(ui::note(t("automation.all_must_hold")));
        }
        ui::field(t("automation.trigger_conditions"), all.push(add))
    }

    fn condition<'a>(
        &'a self,
        tests: Tests,
        c: usize,
        condition: &'a Condition,
        known: &[(&'static str, &'static str)],
        removable: bool,
    ) -> El<'a> {
        let change = move |s: &mut Settings, change: &dyn Fn(&mut Condition)| {
            s.with_tests(tests, |all| {
                if let Some(condition) = all.get_mut(c) {
                    change(condition);
                }
            })
        };
        let value = condition.value.as_str();
        let shown = TESTED
            .iter()
            .find(|(name, _)| *name == value)
            .map_or(value, |(_, label)| t(label));
        let choices = known
            .iter()
            .map(|(name, label)| (name.to_string(), t(label).to_string()))
            .collect();
        let variable = self.select(shown, Some(value.to_string()), choices, move |s, name| {
            change(s, &|condition| condition.value = name.clone())
        });
        let test = self.select(
            t(test_label(condition.test)),
            Some(condition.test),
            tests_list(),
            move |s, test| change(s, &|condition| condition.test = test),
        );
        let mut line = row![variable.width(Length::Fill), test.width(Length::Fill)]
            .spacing(ui::GAP)
            .align_y(Alignment::Center);
        if removable {
            line = line.push(ui::remove_button(msg(move |s| {
                s.with_tests(tests, |all| {
                    if c < all.len() {
                        all.remove(c);
                    }
                })
            })));
        }
        let mut all: Vec<El<'a>> = vec![line.into()];
        if condition.test.compares() {
            let hint = match value {
                "field" => prism_config::FIELD_KINDS.join(", "),
                "mode" => "en, ko, ja".into(),
                _ => "firefox".into(),
            };
            let key = match tests {
                Tests::Trigger(at) => {
                    format!("auto-{}-trigger-{}-when-{c}", at.automation, at.item)
                }
                Tests::Automation(a) => format!("auto-{a}-when-{c}"),
            };
            all.push(
                self.input(&key, &condition.to, text().hint(hint), move |s, to| {
                    change(s, &|condition| condition.to = to.clone())
                })
                .into(),
            );
            // What it can be, to click instead of typing a name from memory.
            let known: Vec<(String, String)> = match value {
                "field" => (prism_config::FIELD_KINDS.iter())
                    .map(|kind| (kind.to_string(), kind.to_string()))
                    .collect(),
                "mode" => [Lang::Latin, Lang::Hangul, Lang::Kana]
                    .into_iter()
                    .filter(|lang| self.langs().contains(lang))
                    .map(|lang| {
                        let code = prism_config::lang_code(lang).to_string();
                        (code, super::lang_label(lang).to_string())
                    })
                    .collect(),
                _ => self
                    .programs_used()
                    .map(|name| (name.clone(), name))
                    .collect(),
            };
            let pattern = condition.test == Test::Matches;
            let picks = known.into_iter().map(|(written, shown)| {
                let written = if pattern { escape(&written) } else { written };
                ui::variable(
                    shown,
                    msg(move |s| change(s, &|condition| condition.to = written.clone())),
                )
            });
            let picks: Vec<El<'a>> = picks.collect();
            if !picks.is_empty() {
                all.push(ui::line(picks));
            } else if value == "program" {
                all.push(self.recent_offer());
            }
        }
        if !known.iter().any(|(name, _)| *name == value) {
            all.push(ui::error(t(BAD_TEST)).into());
        }
        all.extend(bad_pattern(condition));
        close(all)
    }

    /// The programs typed in last, newest first, each once.
    fn programs_used(&self) -> impl Iterator<Item = String> {
        let mut seen: Vec<String> = Vec::new();
        if self.config.recent_fields {
            for field in self.recent().fields {
                if !field.program.is_empty() && !seen.contains(&field.program) {
                    seen.push(field.program);
                }
            }
        }
        seen.into_iter()
    }

    /// How to get program names to pick from, while there are none.
    fn recent_offer<'a>(&self) -> El<'a> {
        if self.config.recent_fields {
            return ui::note(t("automation.recent_empty")).into();
        }
        let on = ui::button(t("automation.recent_fields"))
            .on_press(msg(|s| s.config.recent_fields = true));
        close(vec![
            ui::note(t("automation.recent_fields_about")).into(),
            on.into(),
        ])
    }

    /// The profiles an automation runs in.
    fn scope_panel<'a>(&'a self, automation: &'a Automation) -> El<'a> {
        let a = self.selected_automation;
        let picks = automation.only_sets_place();
        let every = picks || automation.profiles.is_empty();
        let first = self.config.profile.clone();
        let line = |name: String, control: El<'a>| -> El<'a> {
            row![ui::label(name).width(Length::Fill), control]
                .spacing(ui::GAP)
                .align_y(Alignment::Center)
                .into()
        };
        let all = self.switch(every, move |s, on| {
            let first = first.clone();
            s.with_automation(a, |x| {
                x.profiles = if on { Vec::new() } else { vec![first] };
            })
        });
        let mut panel = ui::panel(t("automation.profiles"))
            .icon(ui::Icon::SLIDERS)
            .about(t("automation.condition"))
            .push(ui::note(t(if picks {
                "automation.scope_unused"
            } else {
                "automation.scope_about"
            })))
            .push(ui::when_on(
                !picks,
                line(t("automation.every_profile").to_string(), all),
            ));
        for name in self.profile_names() {
            let of = name.clone();
            let on = self.switch(automation.runs_in(&name), move |s, on| {
                let of = of.clone();
                s.with_automation(a, |x| {
                    x.profiles.retain(|n| !n.trim().eq_ignore_ascii_case(&of));
                    if on {
                        x.profiles.push(of);
                    }
                })
            });
            panel = panel.push(ui::when_on(!every, line(name, on)));
        }
        panel.into()
    }

    /// A pattern over program names or field kinds.
    pub(super) fn pattern_field<'a>(
        &self,
        key: &str,
        name: &'static str,
        value: &str,
        hint: &str,
        set: impl Fn(&mut Settings, String) + Send + Sync + 'static,
    ) -> El<'a> {
        let field = ui::field(name, self.input(key, value, text().hint(hint), set));
        match prism_config::rule_pattern_error(value) {
            Some(why) => Column::new()
                .spacing(ui::GAP_CLOSE)
                .push(field)
                .push(ui::tip(ui::error(t(BAD_PATTERN)), why))
                .into(),
            None => field,
        }
    }

    /// Picks a profile. `unset` names the empty choice, when there is one,
    /// and `off` adds the one that turns Prism Type off.
    fn profile_picker<'a>(
        &self,
        value: &str,
        unset: Option<&str>,
        off: bool,
        set: impl Fn(&mut Settings, String) + Send + Sync + 'static,
    ) -> ui::Select<'a, String, Msg> {
        let names = self.profile_names();
        let value = value.trim();
        let known = names.iter().find(|n| n.eq_ignore_ascii_case(value));
        let (shown, current) = if value.eq_ignore_ascii_case(PROFILE_OFF) {
            (t("automation.off").to_string(), PROFILE_OFF.to_string())
        } else if value.is_empty() {
            (
                unset.unwrap_or(t("automation.no_change")).to_string(),
                String::new(),
            )
        } else if let Some(name) = known {
            (name.clone(), name.clone())
        } else {
            (tf("automation.missing", value), value.to_string())
        };
        let mut choices: Vec<(String, String)> = Vec::new();
        if let Some(unset) = unset {
            choices.push((String::new(), unset.to_string()));
        }
        if off {
            choices.push((PROFILE_OFF.to_string(), t("automation.off").to_string()));
        }
        choices.extend(names.into_iter().map(|n| (n.clone(), n)));
        self.select(shown, Some(current), choices, set)
    }

    /// Picks the language whose input method is selected, among the
    /// group's.
    fn lang_picker<'a>(
        &self,
        value: &str,
        set: impl Fn(&mut Settings, String) + Send + Sync + 'static,
    ) -> ui::Select<'a, Lang, Msg> {
        let langs = self.langs();
        let current = prism_config::lang_from_code(value);
        // A language no longer in the group stays listed while picked.
        let choices = Lang::ALL
            .into_iter()
            .filter(|lang| langs.contains(lang) || current == Some(*lang))
            .map(|lang| (lang, super::lang_label(lang).to_string()))
            .collect();
        self.select(
            current.map_or(t("common.not_set"), super::lang_label),
            current,
            choices,
            move |s, lang| set(s, prism_config::lang_code(lang).to_string()),
        )
    }

    /// A one-line field of a block.
    fn step_input<'a>(
        &self,
        at: Place,
        part: &str,
        value: &str,
        hint: &str,
        slot: Slot,
    ) -> iced::widget::TextInput<'a, Msg> {
        self.input(
            &self.step_key(at, part),
            value,
            text().hint(hint),
            move |s, typed| s.set_step(at, slot, typed),
        )
    }

    fn step_key(&self, at: Place, part: &str) -> String {
        format!(
            "auto-{}-{}-step-{}-{part}",
            self.profile, at.automation, at.item
        )
    }

    fn set_step(&mut self, at: Place, slot: Slot, typed: String) {
        self.with_step(at, |step| {
            if let Some(field) = slot(step) {
                *field = typed;
            }
        });
    }

    /// The variable a block writes to.
    fn step_into<'a>(
        &self,
        at: Place,
        name: &'static str,
        value: &str,
        hint: &str,
        slot: Slot,
    ) -> El<'a> {
        let field = ui::field(
            name,
            self.step_input(at, "into", value, hint, slot)
                .font(ui::mono_font())
                .size(ui::CODE),
        );
        if names_variable(value) {
            return field;
        }
        close(vec![field, ui::error(t(BAD_NAME)).into()])
    }

    fn block_panel<'a>(&'a self, at: Place, automation: &'a Automation) -> El<'a> {
        let step = &automation.steps[at.item];
        let item = Item {
            list: List::Blocks,
            index: at.item,
        };
        let panel = self
            .item_panel(item, t(block_label(step.kind())))
            .icon(block_icon(step.kind()))
            .about(t("automation.block"));
        let save_as =
            |value: &str| self.step_into(at, t("automation.save_as"), value, "", writes_to);
        let panel = match step {
            Step::Set { name, value } => panel.push(pair(
                self.step_into(
                    at,
                    t("automation.variable"),
                    name,
                    t("automation.name_hint"),
                    writes_to,
                ),
                ui::field(
                    t("automation.value"),
                    self.step_input(at, "value", value, "", content),
                ),
            )),
            Step::Date { format, into } | Step::Time { format, into } => {
                let date = matches!(step, Step::Date { .. });
                let spot = Spot { at };
                let mut made = self.format_controls(spot, date, format).into_iter();
                let panel = panel.push(pair(made.next().unwrap_or_else(gap), save_as(into)));
                made.fold(panel, ui::Panel::push)
                    .push(ui::note(t(FORMAT_LETTERS)))
            }
            Step::Random { options, into } => {
                let spot = Spot { at };
                let mut made = self.random_controls(spot, options).into_iter();
                let panel = panel.push(pair(made.next().unwrap_or_else(gap), save_as(into)));
                made.fold(panel, ui::Panel::push)
            }
            Step::Ask { into, hint } => {
                let hint = self.step_input(at, "hint", hint, t("common.instruction_hint"), content);
                panel
                    .push(pair(ui::field(t("automation.hint"), hint), save_as(into)))
                    .push(ui::note(t("automation.hint_about")))
            }
            Step::Ai {
                prompt,
                model,
                into,
            } => {
                let prompt = self.code(
                    &self.step_key(at, "prompt"),
                    prompt,
                    text().rows(4, 14),
                    move |s, typed| s.set_step(at, content, typed),
                );
                let model = self
                    .model_picker(model, true, move |s, name| {
                        s.with_step(at, |step| {
                            if let Step::Ai { model, .. } = step {
                                *model = name;
                            }
                        })
                    })
                    .width(Length::Fill);
                let panel = panel
                    .push(close(vec![
                        ui::field(t("automation.prompt"), prompt),
                        ui::note(t("automation.prompt_about")).into(),
                    ]))
                    .push(pair(ui::field(t("automation.model"), model), save_as(into)));
                match self.model_problem(step) {
                    Some(why) => {
                        let models = ui::button(t("common.models"))
                            .on_press(msg(|s| s.open(super::Page::Models)));
                        panel.push(ui::error(why)).push(models)
                    }
                    None => panel,
                }
            }
            Step::Command {
                command,
                my_shell,
                root,
                timeout,
                into,
            } => {
                let command = self.code(
                    &self.step_key(at, "command"),
                    command,
                    text()
                        .rows(2, 12)
                        .hint(r#"notify-send "Prism Type" {text}"#),
                    move |s, typed| s.set_step(at, content, typed),
                );
                let login = exec::my_shell();
                let shell_name = |mine: bool| match (mine, &login) {
                    (false, _) => "sh".to_string(),
                    (true, Ok(shell)) => tf("automation.my_shell", shell.name()),
                    (true, Err(_)) => t("automation.my_shell_unknown").to_string(),
                };
                let shell = self.select(
                    shell_name(*my_shell),
                    Some(*my_shell),
                    [false, true].map(|mine| (mine, shell_name(mine))).into(),
                    move |s, mine| {
                        s.with_step(at, |step| {
                            if let Step::Command { my_shell, .. } = step {
                                *my_shell = mine;
                            }
                        })
                    },
                );
                let mut shell = vec![ui::field(t("automation.shell"), shell)];
                if *my_shell {
                    shell.push(match &login {
                        Ok(_) => ui::note(t("automation.my_shell_about")).into(),
                        Err(_) => ui::error(t(NO_SHELL)).into(),
                    });
                }
                let root = self.switch(*root, move |s, on| {
                    s.with_step(at, |step| {
                        if let Step::Command { root, .. } = step {
                            *root = on;
                        }
                    })
                });
                let limit = self.number(
                    &self.step_key(at, "timeout"),
                    *timeout as f64,
                    whole(0, 3600).step(5.0).unit("automation.seconds"),
                    move |s, v| {
                        s.with_step(at, |step| {
                            if let Step::Command { timeout, .. } = step {
                                *timeout = v as _;
                            }
                        })
                    },
                );
                let waits = !into.trim().is_empty();
                panel
                    .push(close(vec![
                        ui::field(t("automation.command"), command),
                        ui::note(t("automation.command_about")).into(),
                    ]))
                    .push(close(shell))
                    .push(close(vec![
                        self.step_into(at, t("automation.save_output"), into, "", writes_to),
                        ui::note(t("automation.save_output_about")).into(),
                    ]))
                    .push(ui::when_on(waits, heading("automation.timeout", [limit])))
                    .push(heading("automation.run_as_root", [root]))
            }
            Step::OnlyIf(condition) => {
                let test = self
                    .select(
                        t(test_label(condition.test)),
                        Some(condition.test),
                        tests_list(),
                        move |s, test| {
                            s.with_step(at, |step| {
                                if let Step::OnlyIf(condition) = step {
                                    condition.test = test;
                                }
                            })
                        },
                    )
                    .width(Length::Fill);
                let mut panel = panel.push(pair(
                    self.step_into(
                        at,
                        t("automation.variable"),
                        &condition.value,
                        "result",
                        tested,
                    ),
                    ui::field(t("automation.test"), test),
                ));
                if condition.test.compares() {
                    let value = self.step_input(at, "to", &condition.to, "", content);
                    let mut field = vec![ui::field(t("automation.value"), value)];
                    field.extend(bad_pattern(condition));
                    panel = panel.push(close(field));
                }
                panel.push(ui::note(t("automation.only_if_about")))
            }
            Step::Reply { text: value, show } => {
                let area = self.area(
                    &self.step_key(at, "text"),
                    value,
                    text().rows(2, 12).hint("{result}"),
                    move |s, typed| s.set_step(at, content, typed),
                );
                let choices = Output::SHOWN
                    .map(|output| (output, t(output_label(output)).to_string()))
                    .into();
                let show = self.select(
                    t(output_label(*show)),
                    Some(*show),
                    choices,
                    move |s, output| {
                        s.with_step(at, |step| {
                            if let Step::Reply { show, .. } = step {
                                *show = output;
                            }
                        })
                    },
                );
                panel
                    .push(ui::field(t("automation.answer"), area))
                    .push(ui::field(t("automation.show_answer"), show))
                    .push(ui::note(t("automation.show_answer_about")))
            }
            Step::Note { text: value } => {
                let area = self.area(
                    &self.step_key(at, "text"),
                    value,
                    text().rows(1, 6).hint("{result}"),
                    move |s, typed| s.set_step(at, content, typed),
                );
                panel
                    .push(ui::field(t("automation.note"), area))
                    .push(ui::note(t("automation.note_about")))
            }
            Step::Profile { name } => {
                let picker = self.profile_picker(
                    name,
                    Some(t("automation.usual_profile")),
                    true,
                    move |s, picked| {
                        s.with_step(at, |step| {
                            if let Step::Profile { name } = step {
                                *name = picked;
                            }
                        })
                    },
                );
                let panel = panel
                    .push(ui::field(t("common.profile"), picker.width(Length::Fill)))
                    .push(ui::note(t("automation.use_profile_about")));
                place_note(panel, automation)
            }
            Step::Mode { lang } => {
                let picker = self.lang_picker(lang, move |s, picked| {
                    s.with_step(at, |step| {
                        if let Step::Mode { lang } = step {
                            *lang = picked;
                        }
                    })
                });
                let panel = panel.push(ui::field(
                    t("common.input_method"),
                    picker.width(Length::Fill),
                ));
                place_note(panel, automation)
            }
            Step::Palette | Step::SwitchKey => {
                let panel = panel.push(ui::note(t(if *step == Step::Palette {
                    "automation.palette_about"
                } else {
                    "automation.switch_key_about"
                })));
                match block_problem(step, automation.steps.len()) {
                    Some(why) => panel.push(ui::error(t(why))),
                    None => panel,
                }
            }
        };
        if step.templates().is_empty() {
            return panel.into();
        }
        let known = automation.variables(at.item).into_iter().map(|name| {
            let written = format!("{{{name}}}");
            ui::variable(written.clone(), Msg::Insert(written))
        });
        panel
            .push(ui::field(
                t("automation.variables"),
                ui::line(known.collect()),
            ))
            .into()
    }

    /// Picks a model by name. An empty route means the profile's default,
    /// or the first model for the default itself.
    fn model_picker<'a>(
        &self,
        route: &str,
        allow_default: bool,
        set: impl Fn(&mut Settings, String) + Send + Sync + 'static,
    ) -> ui::Select<'a, String, Msg> {
        let names = model_names(&self.config);
        let empty = match names.first() {
            _ if allow_default => t("automation.default_model").to_string(),
            Some(first) => tf("automation.first_model", first),
            None => t("automation.no_models_yet").to_string(),
        };
        let route = route.trim();
        let known = names.iter().find(|n| n.eq_ignore_ascii_case(route));
        let current = known.cloned().unwrap_or_else(|| route.to_string());
        let mut choices = vec![(String::new(), empty)];
        choices.extend(names.into_iter().map(|n| (n.clone(), n)));
        self.select(tf("automation.missing", route), Some(current), choices, set)
    }

    /// The automation that a recipe made, or one that is named like it.
    fn made_by(&self, recipe: &Recipe) -> Option<usize> {
        let made = recipe.automations();
        let mut all = self.config.automations.iter();
        all.position(|a| made.iter().any(|made| a.name == made.name) || a.name == recipe.title)
    }

    fn add_recipe(&mut self, recipe: &Recipe) {
        let made = recipe.automations();
        let several = made.len() > 1;
        for automation in made {
            self.add_automation(automation);
        }
        if several {
            self.show(View::List);
        }
        // Names the recipe reads wait for their values under Secrets.
        let secrets = self.secrets.get_or_insert_with(read_secrets);
        for name in recipe.secrets {
            if !secrets.iter().any(|(n, _)| n == name) {
                secrets.push((name.to_string(), String::new()));
            }
        }
    }

    fn recipes(&self) -> ui::Tiles<'_, Msg> {
        let entries = RECIPES.iter().map(|recipe| {
            let mut about = t(recipe.about).to_string();
            if !recipe.secrets.is_empty() {
                about.push('\n');
                about.push_str(&tf("automation.needs_secrets", &recipe.secrets.join(", ")));
            }
            let added = self.made_by(recipe);
            // One that is there already is opened instead.
            let press = msg(move |s| match added {
                Some(a) => s.open_automation(a),
                None => s.add_recipe(recipe),
            });
            let entry = ui::entry(t(recipe.title), about, press)
                .icon(automation_icon(recipe.automations().first()))
                .opens();
            match added {
                Some(_) => entry.trailing(ui::badge(t("automation.added"), false)),
                None => entry,
            }
            .into()
        });
        ui::tiles(entries.collect())
            .title(t("automation.recipes"))
            .description(t("automation.recipes_about"))
    }

    /// Writes the secrets that have a value, once one was changed.
    pub(super) fn save_secrets(&mut self) -> Result<(), String> {
        if !self.secrets_edited {
            return Ok(());
        }
        let filled: Vec<(String, String)> = self
            .secrets
            .iter()
            .flatten()
            .filter(|(_, v)| !v.is_empty())
            .cloned()
            .collect();
        let path = paths::secrets_file();
        let text = exec::serialize_secrets(&filled);
        if !text.is_empty() || path.exists() {
            prism_config::write_private(&path, text.as_bytes())
                .map_err(|e| tf("automation.cannot_save_secrets", &e.to_string()))?;
        }
        self.secrets_edited = false;
        Ok(())
    }

    fn new_secret_name(&self) -> Option<String> {
        let name = self.new_secret.trim();
        let known = self.secrets.iter().flatten().any(|(n, _)| n == name);
        (exec::valid_name(name) && !known).then(|| name.to_string())
    }

    fn add_secret(&mut self) {
        if let Some(name) = self.new_secret_name() {
            self.secrets
                .get_or_insert_with(read_secrets)
                .push((name, String::new()));
            self.new_secret.clear();
        }
    }

    fn secrets_section(&self) -> ui::Section<'_, Msg> {
        let mut section = ui::section().description(t("automation.secrets_page_about"));
        if let Some(why) = &self.secrets_off {
            section = section.push(ui::block().push(ui::callout(ui::Tone::Danger, why.as_str())));
        }
        for (name, value) in self.secrets.iter().flatten() {
            section = section.push(self.secret_row(name, value));
        }
        let field = self
            .input(
                "new-secret",
                &self.new_secret,
                text().hint("NAME").on_enter(Self::add_secret),
                |s, name| s.new_secret = name,
            )
            .font(ui::mono_font())
            .size(ui::CODE);
        let add = ui::add_button(t("common.add"))
            .on_press_maybe(msg_if(self.new_secret_name().is_some(), Self::add_secret));
        section.push(
            ui::block()
                .push(
                    row![field.width(Length::Fill), add]
                        .spacing(ui::GAP)
                        .align_y(Alignment::Center),
                )
                .push(ui::path(&paths::secrets_file(), |path| {
                    msg(move |s| s.copy(path.clone()))
                })),
        )
    }

    fn secret_row<'a>(&self, name: &str, value: &str) -> El<'a> {
        let of = name.to_string();
        let field = self.input(
            &format!("secret-{name}"),
            value,
            text().hint(t("automation.value_hint")).masked(),
            move |s, value| {
                if let Some(entry) = s.secrets.iter_mut().flatten().find(|(n, _)| *n == of) {
                    entry.1 = value;
                    s.secrets_edited = true;
                }
            },
        );
        let of = name.to_string();
        let remove = ui::remove_button(msg(move |s| {
            if let Some(secrets) = &mut s.secrets {
                secrets.retain(|(n, _)| *n != of);
            }
            s.secrets_edited = true;
        }));
        let control = row![field.width(Length::Fill), remove]
            .spacing(ui::GAP)
            .align_y(Alignment::Center);
        let name = ui::mono(name.to_string()).width(Length::Fill);
        let block = ui::block();
        if ui::stacked() {
            block.push(name).push(control).into()
        } else {
            block
                .push(
                    row![name, control]
                        .spacing(ui::GAP_PART)
                        .align_y(Alignment::Center),
                )
                .into()
        }
    }

    pub(super) fn ai_section(&self) -> ui::Section<'_, Msg> {
        let a = &base!(self).assistant;
        let model = self.model_picker(&a.default_route, false, |s, route| {
            shared(s, |p| p.assistant.default_route = route.clone())
        });
        let system = self.area(
            "assistant.system_prompt",
            &a.system_prompt,
            text().rows(3, 12),
            |s, text| shared(s, |p| p.assistant.system_prompt = text.clone()),
        );
        let restore: Option<El<'_>> =
            (a.system_prompt != Assistant::default().system_prompt).then(|| {
                ui::button(t("automation.restore_default"))
                    .on_press(msg(|s| {
                        shared(s, |p| {
                            p.assistant.system_prompt = Assistant::default().system_prompt
                        });
                    }))
                    .into()
            });
        // Empty lines are kept while typing and dropped on save.
        let terms = self.area(
            "assistant.dictionary",
            &a.dictionary.join("\n"),
            text().hint(t("automation.terms_hint")).rows(3, 12),
            |s, text| {
                let terms: Vec<String> = text.split('\n').map(str::to_string).collect();
                shared(s, |p| p.assistant.dictionary = terms.clone());
            },
        );
        let explain = self.code(
            "assistant.explain_changes_prompt",
            &a.explain_changes_prompt,
            text().rows(4, 14),
            |s, text| shared(s, |p| p.assistant.explain_changes_prompt = text.clone()),
        );
        ui::section()
            .title(t("automation.how_models_asked"))
            .description(t("automation.how_models_asked_about"))
            .push(
                ui::row(t("automation.default_model"))
                    .description(t("automation.default_model_about"))
                    .wide(model),
            )
            .push(
                ui::block()
                    .push(heading("automation.common_prompt", restore))
                    .push(ui::note(t("automation.common_prompt_about")))
                    .push(system),
            )
            .push(
                ui::block()
                    .push(heading("automation.terms", None))
                    .push(terms),
            )
            .push(
                ui::block()
                    .push(heading("common.explain_changes", None))
                    .push(ui::note(t("automation.explain_changes_about")))
                    .push(explain),
            )
    }

    pub(super) fn generation_section(&self) -> ui::Section<'_, Msg> {
        let a = &base!(self).assistant;
        let mut degrees = whole(0, 1).step(0.05).decimals(2);
        degrees.max = 1.5;
        let temperature = self.number(
            "assistant.temperature",
            // Written as a decimal, 0.2 and not the f32 nearest to it.
            (a.temperature as f64 * 100.0).round() / 100.0,
            degrees,
            |s, v| {
                shared(s, |p| {
                    p.assistant.temperature = ((v * 100.0).round() / 100.0) as f32
                })
            },
        );
        let tokens = self.number(
            "assistant.max_output_tokens",
            a.max_output_tokens as f64,
            whole(64, 32768).step(256.0),
            |s, v| shared(s, |p| p.assistant.max_output_tokens = v as _),
        );
        let chars = self.number(
            "assistant.max_input_chars",
            a.max_input_chars as f64,
            whole(100, 200_000).step(1000.0),
            |s, v| shared(s, |p| p.assistant.max_input_chars = v as _),
        );
        let strict = self.switch(a.structured_output, |s, on| {
            shared(s, |p| p.assistant.structured_output = on)
        });
        ui::section()
            .title(t("automation.generation"))
            .push(
                ui::row(t("automation.strict_reply_format"))
                    .description(t("automation.strict_reply_format_about"))
                    .control(strict),
            )
            .push(ui::row(t("automation.temperature")).control(temperature))
            .push(ui::row(t("automation.max_output_tokens")).control(tokens))
            .push(ui::row(t("automation.max_input_characters")).control(chars))
    }

    /// Changes a date, time, or random text block's format or options.
    fn set_made(&mut self, spot: Spot, change: impl FnOnce(&mut String)) {
        self.with_step(spot.at, |step| {
            if let Some(text) = content(step) {
                change(text);
            }
        });
    }

    fn set_random(&mut self, spot: Spot, change: impl Fn(&mut String, &mut snippet::Random)) {
        self.set_made(spot, |options| {
            let Some((mut length, mut r)) = random_parts(options) else {
                return;
            };
            change(&mut length, &mut r);
            // Something must be left to draw from.
            if !(r.upper || r.lower || r.digits || r.symbols) {
                r.lower = true;
            }
            *options = random_written(&length, &r);
        });
    }

    fn made_key(&self, spot: Spot, part: &str) -> String {
        self.step_key(spot.at, part)
    }

    /// The controls for a date or time format: a choice of common ones
    /// first, then the format itself.
    fn format_controls<'a>(&self, spot: Spot, date: bool, format: &str) -> Vec<El<'a>> {
        let formats: &[&str] = if date { &DATE_FORMATS } else { &TIME_FORMATS };
        let made = |format: &str| {
            let format = format.to_string();
            let into = String::new();
            example(&if date {
                Step::Date { format, into }
            } else {
                Step::Time { format, into }
            })
        };
        // No format is the first one: the block's own default.
        let own = self.made_key(spot, "own");
        let written = formats.contains(&format) || format.is_empty();
        let known = written && !self.own_formats.contains(&own);
        let format = if format.is_empty() {
            formats[0]
        } else {
            format
        };
        let mut choices: Vec<(String, String)> = formats
            .iter()
            .map(|known| (known.to_string(), made(known)))
            .collect();
        choices.push((String::new(), t("automation.my_own").into()));
        let shown = if known {
            made(format)
        } else {
            t("automation.my_own").into()
        };
        let pick = self
            .select(
                shown,
                Some(if known {
                    format.to_string()
                } else {
                    String::new()
                }),
                choices,
                move |s, to: String| {
                    if to.is_empty() {
                        s.own_formats.insert(own.clone());
                    } else {
                        s.own_formats.remove(&own);
                        s.set_made(spot, |format| *format = to);
                    }
                },
            )
            .width(Length::Fill);
        let mut controls = vec![ui::field(t("automation.looks_like"), pick)];
        if !known {
            let hint = if date { "yyyy-MM-dd" } else { "HH:mm" };
            let own = self
                .input(
                    &self.made_key(spot, "format"),
                    format,
                    text().hint(hint),
                    move |s, typed| s.set_made(spot, |format| *format = typed),
                )
                .font(ui::mono_font())
                .size(ui::CODE);
            controls.push(ui::field(t("automation.format"), own));
            controls.push(ui::note(t(FORMAT_LETTERS)).into());
            controls.push(ui::note(format!("→ {}", made(format))).into());
        }
        controls
    }

    /// The controls for random text: its length first, then what it is
    /// made of.
    fn random_controls<'a>(&self, spot: Spot, options: &str) -> Vec<El<'a>> {
        let Some((length, r)) = random_parts(options) else {
            let field = self
                .input(
                    &self.made_key(spot, "options"),
                    options,
                    text().hint("16 lower digits"),
                    move |s, typed| s.set_made(spot, |options| *options = typed),
                )
                .font(ui::mono_font())
                .size(ui::CODE);
            let again = ui::button(t("automation.pick_options_again")).on_press(msg(move |s| {
                s.set_made(spot, |options| {
                    *options = random_options(&snippet::Random::default())
                })
            }));
            return vec![
                ui::field(t("automation.options"), field),
                ui::error(t(BAD_OPTIONS)).into(),
                again.into(),
            ];
        };
        let kind = |label: &'static str, on: bool, set: fn(&mut snippet::Random, bool)| -> El<'a> {
            ui::checkbox(t(label), on, move |on| {
                msg(move |s| s.set_random(spot, |_, r| set(r, on)))
            })
        };
        let kinds = Row::with_children([
            kind("automation.capitals", r.upper, |r, on| r.upper = on),
            kind("automation.small_letters", r.lower, |r, on| r.lower = on),
            kind("automation.digits", r.digits, |r, on| r.digits = on),
            kind("automation.symbols", r.symbols, |r, on| r.symbols = on),
        ])
        .spacing(ui::GAP_GROUP)
        .wrap();
        let most = snippet::Random::MAX_LENGTH;
        let length_field = self
            .input(
                &self.made_key(spot, "length"),
                &length,
                text().hint("16"),
                move |s, typed| {
                    let typed = typed.trim().to_string();
                    let number = typed
                        .parse::<usize>()
                        .is_ok_and(|n| (1..=most).contains(&n));
                    let variable = typed
                        .strip_prefix('{')
                        .and_then(|rest| rest.strip_suffix('}'))
                        .is_some_and(|name| !name.is_empty() && names_variable(name));
                    if number || variable {
                        s.set_random(spot, |length, _| *length = typed.clone());
                    }
                },
            )
            .font(ui::mono_font())
            .size(ui::CODE);
        let least = |part: &str, value: usize, set: fn(&mut snippet::Random, usize)| {
            self.number(
                &self.made_key(spot, part),
                value as f64,
                whole(0, 16),
                move |s, v| s.set_random(spot, |_, r| set(r, v as usize)),
            )
        };
        let digits = least("min-digits", r.min_digits, |r, v| r.min_digits = v);
        let symbols = least("min-symbols", r.min_symbols, |r, v| r.min_symbols = v);
        let clear = ui::checkbox(
            format!("{} (0 O o 1 l I)", t("automation.unambiguous")),
            r.clear,
            move |on| msg(move |s| s.set_random(spot, |_, r| r.clear = on)),
        );
        let options = random_written(&length, &r);
        let mut controls = vec![
            ui::field(t("automation.length"), length_field),
            ui::note(t("automation.length_about")).into(),
            ui::field(t("automation.characters"), kinds),
            pair(
                ui::when_on(r.digits, ui::field(t("automation.min_digits"), digits)),
                ui::when_on(r.symbols, ui::field(t("automation.min_symbols"), symbols)),
            ),
            clear,
        ];
        if !options.contains('{') {
            let into = String::new();
            let made = example(&Step::Random { options, into });
            controls.push(
                ui::mono(format!("→ {made}"))
                    .color(ui::palette().muted)
                    .into(),
            );
        }
        controls
    }
}

/// Why a condition's pattern can't be used.
fn pattern_problem(condition: &Condition) -> Option<String> {
    (condition.test == Test::Matches)
        .then(|| prism_config::rule_pattern_error(&condition.to))
        .flatten()
}

fn bad_pattern<'a>(condition: &Condition) -> Option<El<'a>> {
    pattern_problem(condition).map(|why| ui::tip(ui::error(t(BAD_PATTERN)), why))
}

/// A name as a pattern that matches only it.
fn escape(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if r"\.+*?()|[]{}^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// What makes a profile or input method block work, or why it doesn't.
fn place_note<'a>(panel: ui::Panel<'a, Msg>, automation: &Automation) -> ui::Panel<'a, Msg> {
    match automation.rule_problem() {
        Some(why) => panel.push(ui::error(t(place_problem(why)))),
        None => panel.push(ui::note(t("automation.place_about"))),
    }
}

fn empty_automation<'a>() -> El<'a> {
    let add = msg(|s| {
        s.add_automation(Automation {
            name: t("automation.new_automation").into(),
            ..Automation::default()
        })
    });
    ui::entry(
        t("automation.empty_automation"),
        t("automation.empty_automation_about"),
        add,
    )
    .icon(ui::Icon::LIGHTNING)
    .opens()
    .into()
}

/// A trigger's or block's name, as the way to it shows it.
fn item_title(item: Item, automation: &Automation) -> String {
    let i = item.index;
    let title = match item.list {
        List::Blocks => automation
            .steps
            .get(i)
            .map(|step| format!("{} {}", i + 1, t(block_label(step.kind())))),
        List::Conditions => Some(t("automation.condition").into()),
        List::Scope => Some(t("automation.profiles").into()),
        _ => automation
            .triggers
            .get(i)
            .map(|trigger| trigger_name(&trigger.on).into()),
    };
    title.unwrap_or_default()
}

/// The block whose format or options the controls write.
#[derive(Clone, Copy)]
struct Spot {
    at: Place,
}

fn gap<'a>() -> El<'a> {
    iced::widget::space().into()
}

const DATE_FORMATS: [&str; 6] = [
    "yyyy-MM-dd",
    "yyyy.M.d",
    "yyyy.M.d (aaa)",
    "yyyy년 M월 d일",
    "M/d/yyyy",
    "dddd, MMMM d",
];

const TIME_FORMATS: [&str; 4] = ["HH:mm", "HH:mm:ss", "h:mm AM/PM", "오전/오후 h:mm"];

const FORMAT_LETTERS: &str = "automation.format_letters";

/// A random text block's options as the page shows them: the length as
/// written, which may be a variable, and the rest.
fn random_parts(options: &str) -> Option<(String, snippet::Random)> {
    let options = options.trim();
    let (first, rest) = options.split_once(' ').unwrap_or((options, ""));
    if first.starts_with('{') && first.ends_with('}') && !rest.contains('{') {
        return Some((first.to_string(), snippet::Random::parse(rest)?));
    }
    if options.contains('{') {
        return None;
    }
    let r = snippet::Random::parse(options)?;
    Some((r.length.to_string(), r))
}

fn random_written(length: &str, random: &snippet::Random) -> String {
    match length.parse() {
        Ok(length) => random_options(&snippet::Random { length, ..*random }),
        Err(_) => {
            let rest = random_options(&snippet::Random {
                length: 1,
                ..*random
            });
            format!("{length}{}", rest.strip_prefix('1').unwrap_or(""))
        }
    }
}

/// The options as a random text block takes them.
fn random_options(random: &snippet::Random) -> String {
    let written = random.variable();
    let options = written
        .strip_prefix("{random:")
        .and_then(|rest| rest.strip_suffix('}'));
    // Nothing to say is the default, named by its length.
    options.map_or_else(|| random.length.to_string(), str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_config::Config;
    use prism_config::automation::Typed;

    #[test]
    fn recipes_are_whole_automations() {
        let mut config = Config::default();
        let all: Vec<Automation> = RECIPES.iter().flat_map(Recipe::automations).collect();
        for (i, automation) in all.iter().enumerate() {
            assert!(!automation.steps.is_empty(), "{}", automation.name);
            assert!(
                !all[..i].iter().any(|a| a.name == automation.name),
                "{}",
                automation.name
            );
            for (text, _) in automation.snippets() {
                assert_eq!(typed_problem(text), None, "{text}");
            }
        }
        config.automations = all.clone();
        let back = Config::parse(&config.to_toml().unwrap()).unwrap();
        assert_eq!(back.automations, all);
    }

    #[test]
    fn a_reminder_says_when_the_time_is_wrong() {
        let recipe = RECIPES.iter().find(|r| r.title == "recipe.remind_me");
        let automation = recipe.unwrap().automations().remove(0);
        let Typed::Command {
            command, printed, ..
        } = automation.typed()
        else {
            panic!("it runs without the panel");
        };
        assert_eq!(printed, snippet::Printed::Shown);
        for after in ["45x", "30", "m", "1m2", "-1m", "$(date)"] {
            let (script, args) = snippet::command_script(
                &command,
                &snippet::Shell::default(),
                &[("after".into(), after.into())],
                &snippet::LocalTime::from_unix(0),
                &mut |_| (),
            );
            let mut sh = std::process::Command::new("sh");
            // Nothing to remind with, should a wrong time get through.
            sh.arg("-c")
                .arg(format!("notify-send() {{ :; }}; {script}"));
            let out = sh.arg("prism-type").args(args).output().unwrap();
            let said = String::from_utf8(out.stdout).unwrap();
            assert_eq!(said.trim(), t("recipe.remind_me_bad_time"), "{after}");
        }
    }

    #[test]
    fn typed_text_that_never_starts_is_told() {
        for text in ["sig", "1x", " ;sig", ";", ";ai {x:text}", ";a {x:any}"] {
            assert!(typed_problem(text).is_some(), "{text}");
        }
        for text in ["", ";sig", "!due {days:number}"] {
            assert_eq!(typed_problem(text), None, "{text}");
        }
    }

    #[test]
    fn the_selection_follows_a_move() {
        let list: Vec<usize> = (0..5).collect();
        for from in 0..5 {
            for to in 0..5 {
                let mut moved = list.clone();
                assert_eq!(shift(&mut moved, from, to), from != to);
                for index in 0..5 {
                    assert_eq!(moved[shifted(index, from, to)], index, "{from} {to}");
                }
            }
        }
        assert!(!shift(&mut list.clone(), 1, 5));
    }

    #[test]
    fn random_options_keep_a_length_from_a_variable() {
        assert_eq!(random_written("{n}", &snippet::Random::default()), "{n}");
        let (length, r) = random_parts("{n} lower digits").unwrap();
        assert_eq!(length, "{n}");
        assert_eq!(random_written(&length, &r), "{n} lower digits");
    }

    #[test]
    fn random_options_read_back() {
        let all = snippet::Random::default();
        let some = snippet::Random {
            length: 16,
            upper: false,
            symbols: false,
            clear: true,
            ..all
        };
        for random in [all, some] {
            let options = random_options(&random);
            assert_eq!(snippet::Random::parse(&options), Some(random), "{options}");
        }
    }
}
