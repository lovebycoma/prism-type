//! The Automation page: what starts something, and the blocks it then
//! runs, put together like building blocks. Values go from block to block
//! in variables written `{name}`. The page is a tree of screens: the list
//! of automations, one automation with its triggers and blocks, and what
//! automations share.

use iced::widget::{Column, Row, column, row};
use iced::{Alignment, Length};
use prism_config::automation::{Condition, On, Step, Test, Trigger};
use prism_config::{Assistant, Automation, Output, PROFILE_OFF, Popup, exec, paths};
use prism_core::{Lang, snippet};

use super::bind::{msg, msg_if, text, whole};
use super::{El, Msg, Part, Settings, model_names};
use crate::i18n::{t, tf};
use crate::{keys, ui};

/// The profile on screen.
macro_rules! profile {
    ($s:expr) => {
        $s.config.profiles[$s.profile]
    };
}

fn trigger_label(kind: &str) -> &'static str {
    match kind {
        "snippet" => "Typed text",
        "hotkey" => "Shortcut",
        "key" => "Key (still reaches the program)",
        "panel" => "Input panel",
        _ => "Program",
    }
}

fn block_label(kind: &str) -> &'static str {
    match kind {
        "set" => "Set a variable",
        "date" => "Date",
        "time" => "Time",
        "random" => "Random text",
        "ask" => "Ask for text",
        "ai" => "Ask a model",
        "command" => "Run a command",
        "only_if" => "Only if",
        "palette" => "List the automations",
        "profile" => "Use a profile",
        "mode" => "Select an input method",
        _ => "Give the answer",
    }
}

fn kinds(list: &[&'static str], label: fn(&str) -> &'static str) -> Vec<(&'static str, String)> {
    list.iter().map(|k| (*k, t(label(k)).to_string())).collect()
}

fn tests_list() -> Vec<(Test, String)> {
    Test::ALL.map(|test| (test, t(test.label()).into())).into()
}

/// A trigger's kind where there is little room.
fn trigger_name(on: &On) -> &'static str {
    match on {
        On::Key { .. } => t("Key"),
        other => t(trigger_label(other.kind())),
    }
}

/// The variables a trigger's conditions can test.
const TESTED: [(&str, &str); 3] = [
    ("program", "Program"),
    ("field", "Field"),
    ("mode", "Input mode"),
];

/// What a kind of trigger is for.
fn trigger_about(kind: &str) -> &'static str {
    match kind {
        "snippet" => "Text you type in any field, such as ;sig",
        "hotkey" => "A key combination that only Prism Type gets",
        "key" => "A key that also does its usual job in the program",
        "panel" => "Picked from the list next to the cursor",
        _ => "Coming into a program from another one",
    }
}

/// The kinds of blocks, by what they are for.
const BLOCK_GROUPS: [(&str, &[&str]); 5] = [
    ("Give a result", &["reply", "palette"]),
    ("Ask and run", &["ai", "command", "ask"]),
    ("Make a value", &["set", "date", "time", "random"]),
    ("Decide", &["only_if"]),
    ("Profile and input method", &["profile", "mode"]),
];

fn block_about(kind: &str) -> &'static str {
    match kind {
        "set" => "Keeps a text under a name for the blocks after it",
        "date" => "Today's date, in a format you choose",
        "time" => "The time now, in a format you choose",
        "random" => "Random letters and digits, such as a password",
        "ask" => "Asks you for a line of text before the rest runs",
        "ai" => "Sends a prompt to a model on this computer and keeps its answer",
        "command" => "Runs a shell command and keeps what it prints",
        "only_if" => "Goes on only when a variable is as you say",
        "palette" => "Opens the list of automations next to the cursor",
        "profile" => "Changes the profile where you are, or turns Prism Type off there",
        "mode" => "Switches to English, Korean, or Japanese input",
        _ => "Types the answer at the cursor, replaces the text, or shows it first",
    }
}

/// The list is searched from this many automations on.
const SEARCHED_FROM: usize = 12;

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
        | Step::Palette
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
        Step::Reply { text, .. } => text,
        Step::Profile { name } => name,
        Step::Mode { lang } => lang,
        Step::Palette => return None,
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
    list: List,
    index: usize,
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
        steps.push(Step::Reply {
            text: "{result}".into(),
            show,
        });
    }
    steps
}

const RECIPES: &[Recipe] = &[
    Recipe {
        title: "Off in a program",
        about: "Turns Prism Type off while you are in one program, such as a game. Put the program's name in the trigger.",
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
        title: "Vim in a terminal",
        about: "Esc turns Prism Type off and selects English for Vim's commands; i, a, and o turn it back on.",
        many: Some(|| {
            named(
                prism_config::KeyRule::vim().into(),
                ["Vim commands", "Vim insert mode"],
            )
        }),
        secrets: &[],
        on: || On::Panel,
        steps: none,
    },
    Recipe {
        title: "A game's chat",
        about: "Enter turns Prism Type off and selects English in a game; Enter again, or T, brings the usual profile back. Put the game's program name in both automations.",
        many: Some(|| {
            named(
                prism_config::KeyRule::game_chat(GAME, "").into(),
                ["Game", "Game chat"],
            )
        }),
        secrets: &[],
        on: || On::Panel,
        steps: none,
    },
    Recipe {
        title: "Ask a CLI tool",
        about: "Asks a tool you are signed in to, such as Claude Code, about the selected text or the current line. For another tool, change the command: codex exec {prompt}, vibe -p {prompt}, agy -p {prompt}, opencode run {prompt}.",
        many: None,
        secrets: &[],
        on: || On::Panel,
        steps: cli_tool,
    },
    Recipe {
        title: "Ask AI anywhere",
        about: "Type ;ai, what you want, and ! to ask a model, about the text on the line or for new text, such as ;ai write a short thank-you note !",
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
        title: "Send to a webhook",
        about: "Posts the selected text or the current line to the address in WEBHOOK_URL (Slack, Discord, ntfy, n8n).",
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
        title: "Home Assistant script",
        about: "Type ;ha and a script's name to run it, such as ;ha lights_off. Needs HA_URL and a long-lived HA_TOKEN.",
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
        title: "Translate offline",
        about: "Translates Korean into English on this computer with argos-translate and its ko→en package; change -f and -t for other languages.",
        many: None,
        secrets: &[],
        on: || On::Panel,
        steps: || runs("argos-translate -f ko -t en", Output::Replace),
    },
    Recipe {
        title: "Look up a word",
        about: "Shows the dictionary entry of the selected word next to the cursor, with sdcv and a StarDict dictionary.",
        many: None,
        secrets: &[],
        on: || On::Panel,
        steps: || runs("sdcv -n --utf8-output {text}", Output::Answer),
    },
    Recipe {
        title: "Calculate",
        about: "Type ;calc and a sum or a conversion ending in ? to type its result, such as ;calc 12*7.5? or ;calc 1 GiB to MB?. Needs qalc (libqalculate).",
        many: None,
        secrets: &[],
        on: || typed(";calc {sum:text}?"),
        steps: || runs("qalc -t '{sum}'", Output::Insert),
    },
    Recipe {
        title: "Save to notes",
        about: "Adds the selected text or the current line to ~/notes.md.",
        many: None,
        secrets: &[],
        on: || On::Panel,
        steps: || runs(r#"{ cat; echo; } >> "$HOME/notes.md""#, Output::None),
    },
    Recipe {
        title: "Notify",
        about: "Type ;notify, a message, and ! to show it as a desktop notification.",
        many: None,
        secrets: &[],
        on: || typed(";notify {message:text} !"),
        steps: || runs(r#"notify-send "Prism Type" {message}"#, Output::None),
    },
    Recipe {
        title: "Date stamp",
        about: "Type ;today to type today's date.",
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
        return Some(
            t("Start it with a mark such as ; or !, not a letter, digit, or space.").into(),
        );
    }
    if name.trim().is_empty() {
        return Some(t("Put a name after the mark, such as ;sig").into());
    }
    if let Some(word) = snippet::unknown_kind(name) {
        return Some(tf(
            "{} is no placeholder: use {name}, {name:number}, {name:word}, or {name:text}",
            &word,
        ));
    }
    if snippet::open_sentence(name) {
        return Some(
            t("This never starts: {name:text} needs text after it, such as ;ai {prompt:text} !")
                .into(),
        );
    }
    snippet::one_word_sentence(name).then(|| {
        t("This takes one word before the end. For a whole sentence, use {name:text}, such as ;ai {prompt:text};")
            .into()
    })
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

/// What a trigger waits for, in short.
fn trigger_summary(trigger: &Trigger) -> String {
    match &trigger.on {
        On::Snippet { text, .. } => {
            let text = text.trim();
            if !text.is_empty() && Automation::at_once(trigger) {
                format!("{text} ({})", t("at once"))
            } else {
                text.to_string()
            }
        }
        On::Hotkey { keys } => keys::label(keys),
        On::Key { keys } => {
            let keys: Vec<String> = keys.iter().map(|k| keys::label(k)).collect();
            keys.join(", ")
        }
        On::Panel => t("Input panel").into(),
        On::Program { program } if program.trim().is_empty() => t("any program").into(),
        On::Program { program } => program.trim().to_string(),
    }
}

fn condition_summary(condition: &Condition) -> String {
    let value = condition.value.trim();
    let name = TESTED.iter().find(|(name, _)| *name == value);
    let name = name.map_or(value, |(_, label)| t(label));
    let mut all = format!("{name} {}", t(condition.test.label()));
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
        Step::Reply { text, .. } => first_words(text),
        Step::Profile { name } => match name.trim() {
            "" => t("The usual one").into(),
            name if name.eq_ignore_ascii_case(PROFILE_OFF) => t("Off").into(),
            name => name.into(),
        },
        Step::Mode { lang } => prism_config::lang_from_code(lang)
            .map(|lang| super::lang_label(lang).to_string())
            .unwrap_or_default(),
        Step::Palette => String::new(),
    };
    match step.writes() {
        Some(name) if text.is_empty() => format!("→ {name}"),
        Some(name) => format!("→ {name} · {text}"),
        None => text,
    }
}

/// What starts an automation, in short.
fn summary(automation: &Automation) -> String {
    if !automation.enabled {
        return t("Off").into();
    }
    let triggers: Vec<String> = automation
        .triggers
        .iter()
        .map(trigger_summary)
        .filter(|text| !text.is_empty())
        .collect();
    let mut all = if triggers.is_empty() {
        t("Nothing starts it").to_string()
    } else {
        triggers.join(" · ")
    };
    let tests: Vec<String> = automation
        .conditions
        .iter()
        .map(condition_summary)
        .collect();
    if !tests.is_empty() {
        let tests = tests.join(&format!(" {} ", t("and")));
        all.push_str(&format!(" · {}", tf("Only when {}", &tests)));
    }
    if automation.only_sets_place() {
        let does: Vec<String> = automation.steps.iter().map(block_summary).collect();
        all.push_str(&format!(" → {}", does.join(", ")));
    } else if !automation.profiles.is_empty() {
        let names = automation.profiles.join(", ");
        all.push_str(&format!(" · {}", tf("only in {}", &names)));
    }
    all
}

const BAD_NAME: &str = "Only letters, digits, - and _.";
const BAD_TEST: &str = "Typed text can only test the program and the field.";
const BAD_PATTERN: &str = "Not a valid pattern; matching the exact name";
const BAD_OPTIONS: &str = "These options can't be read.";
const NOT_ALONE: &str = "The other blocks of this automation don't run.";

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
        Step::Palette if blocks > 1 => Some(NOT_ALONE),
        _ => None,
    }
}

const NO_MODEL: &str = "No model yet: add one on the Models page.";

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
        return Some(t(why.label()).into());
    }
    if let Some(why) = block_problem(&steps[index], steps.len()) {
        return Some(t(why).into());
    }
    if steps[..index]
        .iter()
        .any(|step| matches!(step, Step::Reply { .. }))
    {
        return Some(t("Never runs: the answer above ends the automation.").into());
    }
    let unknown = unknown_names(automation, index);
    unknown
        .first()
        .map(|name| tf("No block before this one makes {}.", &format!("{{{name}}}")))
}

/// Whether running it leaves anything behind: an answer, a command, or
/// the list of automations.
fn has_effect(automation: &Automation) -> bool {
    automation.runs_command()
        || (automation.steps.iter())
            .any(|step| matches!(step, Step::Reply { .. } | Step::Palette) || step.sets_place())
}

const NO_TRIGGER: &str = "Nothing starts it yet: add a trigger.";
const NO_EFFECT: &str =
    "Nothing comes of it yet: add a block that gives the answer or runs a command.";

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
    row![a, b].spacing(12).width(Length::Fill).into()
}

/// Things under each other that belong to one field.
fn close<'a>(children: Vec<El<'a>>) -> El<'a> {
    Column::with_children(children)
        .spacing(6)
        .width(Length::Fill)
        .into()
}

/// A name on the left and controls at the line's end.
fn heading<'a>(title: &'static str, trailing: impl IntoIterator<Item = El<'a>>) -> El<'a> {
    let mut line = Row::new()
        .spacing(8)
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
        let top = || (t("Automations").to_string(), msg(|s| s.show(View::List)));
        let screen = |name: &'static str| ui::subpage(ui::crumbs(vec![top()], t(name)));
        match self.automation_view {
            View::List => ui::page(t("Automations"))
                .subtitle(t(
                    "When something happens and the conditions hold, the blocks run. Every profile shares the list.",
                ))
                .push_maybe(self.automations_off())
                .push(self.automations())
                .push(shared_screens()),
            View::Add => screen("Add")
                .push(ui::section().push(empty_automation()))
                .push(self.recipes()),
            View::Editor(selected) => match self.config.automations.get(self.selected_automation) {
                Some(automation) => self.editor_screen(top(), automation, selected),
                None => screen("Automation"),
            },
            View::Pick(list) => {
                let open = self.config.automations.get(self.selected_automation);
                let name = open.map_or("", |automation| automation.name.trim());
                let name = if name.is_empty() { t("New automation") } else { name };
                let back = (name.to_string(), msg(|s| s.show(View::Editor(None))));
                let triggers = list == List::Triggers;
                let title = if triggers { "Add trigger" } else { "Add block" };
                let page = ui::subpage(ui::crumbs(vec![top(), back], t(title)));
                if triggers {
                    let section = On::KINDS.iter().fold(ui::section(), |section, kind| {
                        section.push(
                            ui::entry(
                                t(trigger_label(kind)),
                                t(trigger_about(kind)),
                                msg(move |s| s.add_trigger(kind)),
                            )
                            .opens(),
                        )
                    });
                    page.push(section)
                } else {
                    BLOCK_GROUPS.iter().fold(page, |page, (group, kinds)| {
                        let section = ui::section().title(t(group));
                        page.push(kinds.iter().fold(section, |section, kind| {
                            section.push(
                                ui::entry(
                                    t(block_label(kind)),
                                    t(block_about(kind)),
                                    msg(move |s| s.add_step(kind)),
                                )
                                .opens(),
                            )
                        }))
                    })
                }
            }
            View::Secrets => screen("Secrets").push(self.secrets_section()),
        }
        .into()
    }

    /// A profile's settings for the automations that run in it.
    pub(super) fn automation_settings_page(&self) -> El<'_> {
        self.profile_page(Part::Automation)
            .push(self.automation_main())
            .push(self.ai_section())
            .push(self.generation_section())
            .into()
    }

    /// Says so when no profile runs automations.
    fn automations_off(&self) -> Option<ui::Section<'_, Msg>> {
        let on = |p: &prism_config::Profile| p.assistant.enabled || p.snippets.enabled;
        if self.config.profiles.iter().any(on) {
            return None;
        }
        let open = ui::button(t("Choose features"))
            .on_press(msg(|s| s.open(super::Page::Profile(Part::Overview))));
        Some(
            ui::section().push(
                ui::row(t("Automations are off in every profile"))
                    .description(t(
                        "Only those that change the profile or the input method work until a profile turns them on.",
                    ))
                    .control(open),
            ),
        )
    }

    fn automation_main(&self) -> ui::Section<'_, Msg> {
        let p = &profile!(self);
        let popup = self.segmented(
            &p.assistant.popup,
            &[
                (Popup::Panel, t("Next to the cursor").into()),
                (Popup::Window, t("In a window").into()),
            ],
            |s, popup| profile!(s).assistant.popup = popup,
        );
        let pause = self.switch(p.snippets.pause_conversion, |s, on| {
            profile!(s).snippets.pause_conversion = on
        });
        ui::section()
            .push(
                self.row("assistant.popup", t("Show results"))
                    .description(t(
                        "Next to the cursor uses the input method's candidate window",
                    ))
                    .wide(popup),
            )
            .push(
                self.row(
                    "snippets.pause_conversion",
                    t("Pause auto-conversion in typed triggers"),
                )
                .description(t(
                    "Words after a trigger's first word stay as typed until it ends",
                ))
                .control(pause),
            )
    }

    fn automations(&self) -> ui::Section<'_, Msg> {
        let add = ui::primary_button(t("New automation")).on_press(msg(|s| s.show(View::Add)));
        let mut section = ui::section()
            .title(tf(
                "{} automations",
                &self.config.automations.len().to_string(),
            ))
            .trailing(add);
        let all = &self.config.automations;
        if all.is_empty() {
            return section.push(ui::empty(t("No automations yet.")));
        }
        let sought = self.sought.get("automations").map_or("", String::as_str);
        if all.len() > SEARCHED_FROM {
            let field = self.input(
                "sought.automations",
                sought,
                text().hint(t("Search")),
                |s, text| {
                    s.sought.insert("automations", text);
                },
            );
            section = section.push(ui::block().push(field.width(Length::Fill)));
        }
        let wanted = sought.trim().to_lowercase();
        let mut found = false;
        for (index, automation) in all.iter().enumerate() {
            let about = summary(automation);
            if !wanted.is_empty()
                && !automation.name.to_lowercase().contains(&wanted)
                && !about.to_lowercase().contains(&wanted)
            {
                continue;
            }
            found = true;
            let on = self.switch(automation.enabled, move |s, on| {
                s.with_automation(index, |x| x.enabled = on)
            });
            let entry = ui::entry(
                automation.name.clone(),
                about,
                msg(move |s| s.open_automation(index)),
            )
            .opens()
            .problem(self.automation_problem(index, automation))
            .trailing(on);
            let list = List::Automations;
            // A filtered list shows no places to drop on.
            section = section.push(if wanted.is_empty() {
                self.draggable(Item { list, index }, entry)
            } else {
                entry.into()
            });
        }
        if !found {
            section = section.push(ui::empty(t("Nothing found.")));
        }
        section
    }

    /// An entry with a grip. While one of its list is dragged, a line shows
    /// where that would land.
    fn draggable<'a>(&self, item: Item, entry: ui::Entry<'a, Msg>) -> El<'a> {
        let over = item.index;
        let entry = entry.grip(msg(move |s| s.dragged = Some(Drag { item, over })));
        let Some(drag) = self.dragged.filter(|drag| drag.item.list == item.list) else {
            return entry.into();
        };
        let from = drag.item.index;
        let lands = (drag.over == over && over != from).then_some(if over < from {
            ui::Edge::Top
        } else {
            ui::Edge::Bottom
        });
        ui::drop_place(
            entry.lifted(drag.item == item),
            lands,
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
            &tf("{} copy", &copy.name),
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
            t("New automation")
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
            if let Step::Reply { text, .. } = &mut step
                && let Some(made) = steps.iter().rev().find_map(Step::writes)
            {
                *text = format!("{{{made}}}");
            }
            let answered = matches!(steps.last(), Some(Step::Reply { .. }));
            index = steps.len();
            if answered && kind != "reply" {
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
            "" => t("New automation"),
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
                .push(ui::section().push(ui::block().push(properties)));
        }
        let page = ui::subpage(ui::crumbs(vec![top], name)).push_maybe(commands_off);
        let section = ui::section().push(self.automation_head(automation));
        let flow = self.flow(automation, selected);
        if ui::stacked() {
            return page.push(section.push(ui::side(flow)));
        }
        let hint = if automation.triggers.is_empty() && automation.steps.is_empty() {
            "Add a trigger that starts it, and blocks for what it does."
        } else {
            "Pick a trigger or a block to see its settings."
        };
        let main = properties.unwrap_or_else(|| ui::note(t(hint)).into());
        page.push(section.push(ui::split(flow, main)))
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
            t("On"),
        );
        let more = ui::more(
            vec![
                (false, t("Duplicate").to_string()),
                (true, t("Remove").to_string()),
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
            .spacing(12)
            .align_y(Alignment::Center);
        ui::block().push(ui::field(t("Name"), line)).into()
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
                    _ => Some(trigger_summary(trigger))
                        .filter(|text| !text.is_empty())
                        .unwrap_or_else(|| t("Not set").into()),
                };
                let tests: Vec<String> = trigger.when.iter().map(condition_summary).collect();
                let tests = tests.join(&format!(" {} ", t("and")));
                let at = Place {
                    automation: self.selected_automation,
                    item: index,
                };
                let list = List::Triggers;
                let entry = entry(Item { list, index }, trigger_name(&trigger.on), summary)
                    .conditions((!tests.is_empty()).then(|| tf("Only when {}", &tests)))
                    .problem(self.trigger_problem(at, trigger));
                self.draggable(Item { list, index }, entry)
            });
        let add_trigger =
            ui::button(t("Add trigger")).on_press(msg(|s| s.show(View::Pick(List::Triggers))));
        let mut triggers: Vec<El<'a>> = triggers.collect();
        if triggers.is_empty() {
            triggers.push(ui::callout(ui::Tone::Info, t(NO_TRIGGER)));
        }
        let blocks = automation.steps.iter().enumerate().map(|(index, step)| {
            let list = List::Blocks;
            let name = t(block_label(step.kind()));
            let entry = entry(Item { list, index }, name, block_summary(step))
                .number(index + 1)
                .problem(flow_problem(automation, index).or_else(|| self.model_problem(step)));
            self.draggable(Item { list, index }, entry)
        });
        let add_block =
            ui::button(t("Add block")).on_press(msg(|s| s.show(View::Pick(List::Blocks))));
        let mut blocks: Vec<El<'a>> = blocks.collect();
        if !has_effect(automation) {
            blocks.push(ui::callout(ui::Tone::Info, t(NO_EFFECT)));
        }
        let scope = if automation.only_sets_place() {
            None
        } else {
            let names = match automation.profiles.as_slice() {
                [] => t("Every profile").to_string(),
                names => names.join(", "),
            };
            let list = List::Scope;
            Some(entry(Item { list, index: 0 }, t("Profiles"), names).into())
        };
        let tests = automation.conditions.iter().enumerate().map(|(index, c)| {
            let list = List::Conditions;
            let name = TESTED.iter().find(|(name, _)| *name == c.value.trim());
            let name = name.map_or(c.value.trim(), |(_, label)| t(label));
            let mut about = t(c.test.label()).to_string();
            if c.test.compares() {
                about = format!("{about} {}", c.to.trim());
            }
            let entry = entry(Item { list, index }, name, about)
                .problem(bad_pattern(c).map(|_| t(BAD_PATTERN).to_string()));
            self.draggable(Item { list, index }, entry)
        });
        let add_condition = ui::button(t("Add condition")).on_press(msg(Self::add_condition));
        column![
            ui::side_list(
                t("When"),
                t("Any one of these starts it."),
                triggers,
                add_trigger,
            ),
            ui::side_list(
                t("Conditions"),
                t("All must hold, whichever trigger starts it."),
                scope.into_iter().chain(tests).collect(),
                add_condition,
            ),
            ui::side_list(
                t("Do"),
                t("Blocks run from top to bottom and pass values on in variables."),
                blocks,
                add_block,
            ),
        ]
        .spacing(20)
        .into()
    }

    fn properties<'a>(&'a self, item: Item, automation: &'a Automation) -> Option<El<'a>> {
        let at = Place {
            automation: self.selected_automation,
            item: item.index,
        };
        match item.list {
            List::Automations => None,
            List::Scope => Some(self.scope_panel(automation)),
            List::Conditions => {
                let condition = automation.conditions.get(item.index)?;
                let panel = self.item_panel(item, automation.conditions.len(), t("Condition"));
                let tests = Tests::Automation(at.automation);
                Some(
                    panel
                        .push(self.condition(tests, item.index, condition, &TESTED, false))
                        .into(),
                )
            }
            List::Triggers => {
                let trigger = automation.triggers.get(item.index)?;
                Some(self.trigger_panel(at, trigger, automation.triggers.len()))
            }
            List::Blocks => {
                automation.steps.get(item.index)?;
                Some(self.block_panel(at, automation))
            }
        }
    }

    /// The head of the selected entry's properties, with the buttons that
    /// move it and remove it.
    fn item_panel<'a>(&self, item: Item, count: usize, title: &str) -> ui::Panel<'a, Msg> {
        let i = item.index;
        ui::panel(title)
            .trailing(ui::icon_button(
                ui::Icon::ArrowUp,
                t("Move up"),
                msg_if(i > 0, move |s| s.reorder(item, i - 1)),
            ))
            .trailing(ui::icon_button(
                ui::Icon::ArrowDown,
                t("Move down"),
                msg_if(i + 1 < count, move |s| s.reorder(item, i + 1)),
            ))
            .trailing(ui::remove_button(msg(move |s| s.remove_item(item))))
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
                Some(t("No key yet.").into())
            }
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
            return Some(t("No shortcut yet.").into());
        }
        let p = &profile!(self);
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
        let other = all.find_map(|(a, other)| {
            let mut triggers = other.triggers.iter().enumerate();
            triggers
                .any(|(item, trigger)| {
                    (a, item) != (at.automation, at.item)
                        && matches!(&trigger.on, On::Hotkey { keys } if keys.trim().to_lowercase() == wanted)
                })
                .then(|| other.name.clone())
        });
        if let Some(other) = other {
            return Some(tf("{} already has this shortcut.", &other));
        }
        if p.conversion.toggle_hotkey.trim().to_lowercase() == wanted {
            return Some(t("Pausing auto-conversion already has this shortcut.").into());
        }
        TAKEN_KEYS
            .contains(&wanted.as_str())
            .then(|| t("Programs use this shortcut themselves, and would no longer get it.").into())
    }

    fn text_problem(&self, at: Place, typed: &str) -> Option<String> {
        typed_problem(typed).or_else(|| {
            let taken = !typed.trim().is_empty() && self.typed_elsewhere(at, typed);
            taken.then(|| t("Another trigger has the same text.").into())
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
            Some(tf("The model {} is gone: choose another.", model))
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

    fn trigger_panel<'a>(&'a self, at: Place, trigger: &'a Trigger, count: usize) -> El<'a> {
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
            .item_panel(item, count, trigger_name(&trigger.on))
            .push(ui::field(t("Started by"), picker.width(Length::Fill)));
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
                    .size(13);
                let mut all: Vec<El<'a>> = vec![field.into()];
                if let Some(problem) = self.text_problem(at, value) {
                    all.push(ui::error(problem).into());
                }
                all.push(
                    ui::note(t(
                        "Type it in any field, then Space or Enter. Its first character opens it, so it is no letter or digit. {name} takes one word, {name:number} a number, {name:word} letters and digits, and {name:text} a sentence, which needs text after it to end it. Each becomes a variable.",
                    ))
                    .into(),
                );
                let one_word = can_run_at_once(value);
                let at_once = self.switch(Automation::at_once(trigger), move |s, on| {
                    s.with_trigger(at, |trigger| {
                        if let On::Snippet { at_once, .. } = &mut trigger.on {
                            *at_once = on;
                        }
                    })
                });
                let about = if one_word {
                    "Without Space or Enter."
                } else {
                    "Only for one word without {name} parts: longer text needs its end."
                };
                panel.push(close(all)).push(close(vec![
                    ui::when_on(one_word, heading("Run as soon as it is typed", [at_once])),
                    ui::note(t(about)).into(),
                ]))
            }
            On::Hotkey { keys } => {
                let field = self.shortcut(
                    &key("keys"),
                    keys,
                    t("Not set"),
                    false,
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
                    ui::note(t("The program never sees these keys.")).into(),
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
                    t("Add a key"),
                    true,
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
                    ui::note(t(
                        "The keys still reach the program. Esc is added like any key; click elsewhere to stop adding.",
                    ))
                    .into(),
                ]))
            }
            On::Panel => panel.push(ui::note(t(
                "Listed in the input panel and in the result window.",
            ))),
            On::Program { program } => panel.push(close(vec![
                self.pattern_field(
                    &key("program"),
                    t("Program"),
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
                ui::note(t(
                    "Starts when you come into the program from another one. Empty is any program. A pattern such as firefox|chromium names several.",
                ))
                .into(),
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
            ui::field(t("Recently used"), ui::line(picks))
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
        let add = ui::button(t("Add condition")).on_press(msg(move |s| {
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
                ui::note(t("Only for this trigger. Conditions for all of them are in the list on the left.")).into(),
            ]);
        }
        let rows = trigger
            .when
            .iter()
            .enumerate()
            .map(|(c, condition)| self.condition(tests, c, condition, known, true));
        let mut all = Column::with_children(rows).spacing(12);
        if trigger.when.len() > 1 {
            all = all.push(ui::note(t("All must hold.")));
        }
        ui::field(t("Only when"), all.push(add))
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
            t(condition.test.label()),
            Some(condition.test),
            tests_list(),
            move |s, test| change(s, &|condition| condition.test = test),
        );
        let mut line = row![variable.width(Length::Fill), test.width(Length::Fill)]
            .spacing(8)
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
            return ui::note(t(
                "Type something in the program and come back: its name will be here to pick.",
            ))
            .into();
        }
        let on = ui::button(t("Remember where I typed last"))
            .on_press(msg(|s| s.config.recent_fields = true));
        close(vec![
            ui::note(t(
                "Prism Type can keep the names of the last 8 programs you typed in, to pick from here. Names only, never text, and gone when you log out.",
            ))
            .into(),
            on.into(),
        ])
    }

    /// The profiles an automation runs in.
    fn scope_panel<'a>(&'a self, automation: &'a Automation) -> El<'a> {
        let a = self.selected_automation;
        let every = automation.profiles.is_empty();
        let first = self.config.profile.clone();
        let line = |name: String, control: El<'a>| -> El<'a> {
            row![ui::label(name).width(Length::Fill), control]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
        };
        let all = self.switch(every, move |s, on| {
            let first = first.clone();
            s.with_automation(a, |x| {
                x.profiles = if on { Vec::new() } else { vec![first] };
            })
        });
        let mut panel = ui::panel(t("Profiles"))
            .push(ui::note(t("The profiles this automation runs in.")))
            .push(line(t("Every profile").to_string(), all));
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
                .spacing(6)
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
            (t("Off").to_string(), PROFILE_OFF.to_string())
        } else if value.is_empty() {
            (unset.unwrap_or(t("No change")).to_string(), String::new())
        } else if let Some(name) = known {
            (name.clone(), name.clone())
        } else {
            (tf("{} (missing)", value), value.to_string())
        };
        let mut choices: Vec<(String, String)> = Vec::new();
        if let Some(unset) = unset {
            choices.push((String::new(), unset.to_string()));
        }
        if off {
            choices.push((PROFILE_OFF.to_string(), t("Off").to_string()));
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
            current.map_or(t("Not set"), super::lang_label),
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
                .size(13),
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
            .item_panel(item, automation.steps.len(), t(block_label(step.kind())))
            .number(at.item + 1);
        let save_as = |value: &str| self.step_into(at, t("Save as"), value, "", writes_to);
        let panel = match step {
            Step::Set { name, value } => panel.push(pair(
                self.step_into(at, t("Variable"), name, t("name"), writes_to),
                ui::field(t("Value"), self.step_input(at, "value", value, "", content)),
            )),
            Step::Date { format, into } | Step::Time { format, into } => {
                let date = matches!(step, Step::Date { .. });
                let spot = Spot { at, token: None };
                let mut made = self.format_controls(spot, date, format).into_iter();
                let panel = panel.push(pair(made.next().unwrap_or_else(gap), save_as(into)));
                made.fold(panel, ui::Panel::push)
                    .push(ui::note(t(FORMAT_LETTERS)))
            }
            Step::Random { options, into } => {
                let spot = Spot { at, token: None };
                let mut made = self.random_controls(spot, options).into_iter();
                let panel = panel.push(pair(made.next().unwrap_or_else(gap), save_as(into)));
                made.fold(panel, ui::Panel::push)
            }
            Step::Ask { into, hint } => {
                let hint = self.step_input(
                    at,
                    "hint",
                    hint,
                    t("What to do with the text, e.g. fix the spelling"),
                    content,
                );
                panel.push(pair(ui::field(t("Hint"), hint), save_as(into)))
                    .push(ui::note(t(
                        "Asked in the input panel before the rest runs. A typed trigger's {instruction:text} answers it already.",
                    )))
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
                let panel = panel.push(close(vec![
                    ui::field(t("Prompt"), prompt),
                    ui::note(t(
                        "Without {text} in it, the selected text or the current line is added at the end.",
                    ))
                    .into(),
                ]))
                .push(pair(ui::field(t("Model"), model), save_as(into)));
                match self.model_problem(step) {
                    Some(why) => {
                        let models =
                            ui::button(t("Models")).on_press(msg(|s| s.open(super::Page::Models)));
                        panel.push(ui::error(why)).push(models)
                    }
                    None => panel,
                }
            }
            Step::Command {
                command,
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
                    whole(0, 3600).step(5.0).unit("s"),
                    move |s, v| {
                        s.with_step(at, |step| {
                            if let Step::Command { timeout, .. } = step {
                                *timeout = v as _;
                            }
                        })
                    },
                );
                let waits = !into.trim().is_empty();
                panel.push(close(vec![
                    ui::field(t("Command"), command),
                    ui::note(t(
                        "Runs with /bin/sh, with the text on its input. Variables reach it as arguments, never as code, and secrets as $NAME. notify-send, curl, and the like work.",
                    ))
                    .into(),
                ]))
                .push(close(vec![
                    self.step_into(at, t("Save output as"), into, "", writes_to),
                    ui::note(t("Empty runs it without waiting for its output.")).into(),
                ]))
                .push(ui::when_on(
                    waits,
                    heading("Stop after (0 is no limit)", [limit]),
                ))
                .push(heading("Run as root (asks with polkit)", [root]))
            }
            Step::OnlyIf(condition) => {
                let test = self
                    .select(
                        t(condition.test.label()),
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
                    self.step_into(at, t("Variable"), &condition.value, "result", tested),
                    ui::field(t("Test"), test),
                ));
                if condition.test.compares() {
                    let value = self.step_input(at, "to", &condition.to, "", content);
                    let mut field = vec![ui::field(t("Value"), value)];
                    field.extend(bad_pattern(condition));
                    panel = panel.push(close(field));
                }
                panel.push(ui::note(t(
                    "The automation ends here when it doesn't hold.",
                )))
            }
            Step::Reply { text: value, show } => {
                let area = self.area(
                    &self.step_key(at, "text"),
                    value,
                    text().rows(2, 12).hint("{result}"),
                    move |s, typed| s.set_step(at, content, typed),
                );
                let choices = Output::SHOWN
                    .map(|output| (output, t(output.label()).to_string()))
                    .into();
                let show = self.select(t(show.label()), Some(*show), choices, move |s, output| {
                    s.with_step(at, |step| {
                        if let Step::Reply { show, .. } = step {
                            *show = output;
                        }
                    })
                });
                panel
                    .push(ui::field(t("Answer"), area))
                    .push(self.made_buttons(at))
                    .push(ui::field(t("How it is given"), show))
                    .push(ui::note(t("This ends the automation.")))
            }
            Step::Profile { name } => {
                let picker =
                    self.profile_picker(name, Some(t("The usual one")), true, move |s, picked| {
                        s.with_step(at, |step| {
                            if let Step::Profile { name } = step {
                                *name = picked;
                            }
                        })
                    });
                let panel = panel
                    .push(ui::field(t("Profile"), picker.width(Length::Fill)))
                    .push(ui::note(t(
                        "Off turns Prism Type off there. The usual one is the profile the place has without this automation.",
                    )));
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
                let panel = panel.push(ui::field(t("Input method"), picker.width(Length::Fill)));
                place_note(panel, automation)
            }
            Step::Palette => {
                let panel = panel.push(ui::note(t(
                    "Opens the list of automations with an Input panel trigger next to the cursor, to pick one. It stands alone: other blocks of the same automation don't run.",
                )));
                match block_problem(step, automation.steps.len()) {
                    Some(why) => panel.push(ui::error(t(why))),
                    None => panel,
                }
            }
        };
        let mut panel = panel;
        if !matches!(
            step,
            Step::Date { .. } | Step::Time { .. } | Step::Random { .. }
        ) {
            let mut probe = step.clone();
            let written = content(&mut probe).cloned().unwrap_or_default();
            for (n, (made, options)) in made_in(&written).into_iter().enumerate() {
                let spot = Spot { at, token: Some(n) };
                let inner = &written[options];
                let (name, controls) = match made {
                    Made::Date => ("Date", self.format_controls(spot, true, inner)),
                    Made::Time => ("Time", self.format_controls(spot, false, inner)),
                    Made::Random => ("Random text", self.random_controls(spot, inner)),
                };
                panel = panel.push(ui::group(t(name), controls));
            }
        }
        if step.templates().is_empty() {
            return panel.into();
        }
        let known = automation.variables(at.item).into_iter().map(|name| {
            let written = format!("{{{name}}}");
            ui::variable(written.clone(), Msg::Insert(written))
        });
        panel
            .push(ui::field(
                t("Variables (click to put one in)"),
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
            _ if allow_default => t("Default model").to_string(),
            Some(first) => tf("First model ({})", first),
            None => t("No models yet").to_string(),
        };
        let route = route.trim();
        let known = names.iter().find(|n| n.eq_ignore_ascii_case(route));
        let current = known.cloned().unwrap_or_else(|| route.to_string());
        let mut choices = vec![(String::new(), empty)];
        choices.extend(names.into_iter().map(|n| (n.clone(), n)));
        self.select(tf("{} (missing)", route), Some(current), choices, set)
    }

    fn has_recipe(&self, recipe: &Recipe) -> bool {
        let made = recipe.automations();
        let mut all = self.config.automations.iter();
        all.any(|a| made.iter().any(|made| a.name == made.name) || a.name == recipe.title)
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

    fn recipes(&self) -> ui::Section<'_, Msg> {
        let mut section = ui::section().title(t("Recipes")).description(t(
            "Ready automations made of the same blocks as yours; change them as you like. Tools they run must be installed.",
        ));
        for recipe in RECIPES {
            let added = self.has_recipe(recipe);
            let add = ui::button(t(if added { "Added" } else { "Add" }))
                .on_press_maybe(msg_if(!added, move |s| s.add_recipe(recipe)));
            let mut about = t(recipe.about).to_string();
            if !recipe.secrets.is_empty() {
                about.push('\n');
                about.push_str(&tf("Needs the secrets {}", &recipe.secrets.join(", ")));
            }
            section = section.push(ui::row(t(recipe.title)).description(about).control(add));
        }
        section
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
                .map_err(|e| tf("Cannot save the secrets: {}", &e.to_string()))?;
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
        let mut section = ui::section().description(t(
            "Values such as tokens and webhook addresses, kept apart from the settings in a file only you can read. Commands get them as environment variables ($NAME). Every profile shares them.",
        ));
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
            .size(13);
        let add = ui::button(t("Add"))
            .on_press_maybe(msg_if(self.new_secret_name().is_some(), Self::add_secret));
        section.push(
            ui::block()
                .push(
                    row![field.width(Length::Fill), add]
                        .spacing(8)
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
            text().hint(t("value")).masked(),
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
            .spacing(8)
            .align_y(Alignment::Center);
        let name = ui::mono(name.to_string()).width(Length::Fill);
        let block = ui::block();
        if ui::stacked() {
            block.push(name).push(control).into()
        } else {
            block
                .push(row![name, control].spacing(12).align_y(Alignment::Center))
                .into()
        }
    }

    fn ai_section(&self) -> ui::Section<'_, Msg> {
        let a = &profile!(self).assistant;
        let model = self.model_picker(&a.default_route, false, |s, route| {
            profile!(s).assistant.default_route = route
        });
        let system = self.area(
            "assistant.system_prompt",
            &a.system_prompt,
            text().rows(3, 12),
            |s, text| profile!(s).assistant.system_prompt = text,
        );
        let restore: Option<El<'_>> =
            (a.system_prompt != Assistant::default().system_prompt).then(|| {
                ui::button(t("Restore default"))
                    .on_press(msg(|s| {
                        profile!(s).assistant.system_prompt = Assistant::default().system_prompt;
                    }))
                    .into()
            });
        // Empty lines are kept while typing and dropped on save.
        let terms = self.area(
            "assistant.dictionary",
            &a.dictionary.join("\n"),
            text()
                .hint(t("One per line, such as product names"))
                .rows(3, 12),
            |s, text| {
                profile!(s).assistant.dictionary = text.split('\n').map(str::to_string).collect();
            },
        );
        let explain = self.code(
            "assistant.explain_changes_prompt",
            &a.explain_changes_prompt,
            text().rows(4, 14),
            |s, text| profile!(s).assistant.explain_changes_prompt = text,
        );
        ui::section()
            .push(
                self.row("assistant.default_route", t("Default model"))
                    .description(t("A block can pick its own model"))
                    .wide(model),
            )
            .push(
                ui::block()
                    .push(heading(
                        "Common prompt",
                        self.own_mark("assistant.system_prompt")
                            .into_iter()
                            .chain(restore),
                    ))
                    .push(ui::note(t(
                        "Sent with every block that asks a model, before the block's own prompt.",
                    )))
                    .push(system),
            )
            .push(
                ui::block()
                    .push(heading(
                        "Never change these terms",
                        self.own_mark("assistant.dictionary"),
                    ))
                    .push(terms),
            )
            .push(
                ui::block()
                    .push(heading(
                        "Explain changes",
                        self.own_mark("assistant.explain_changes_prompt"),
                    ))
                    .push(ui::note(t(
                        "{original} is the text before the change, and {text} the text after it.",
                    )))
                    .push(explain),
            )
    }

    fn generation_section(&self) -> ui::Section<'_, Msg> {
        let a = &profile!(self).assistant;
        let mut degrees = whole(0, 1).step(0.05).decimals(2);
        degrees.max = 1.5;
        let temperature = self.number(
            "assistant.temperature",
            // Written as a decimal, 0.2 and not the f32 nearest to it.
            (a.temperature as f64 * 100.0).round() / 100.0,
            degrees,
            |s, v| profile!(s).assistant.temperature = ((v * 100.0).round() / 100.0) as f32,
        );
        let tokens = self.number(
            "assistant.max_output_tokens",
            a.max_output_tokens as f64,
            whole(64, 32768).step(256.0),
            |s, v| profile!(s).assistant.max_output_tokens = v as _,
        );
        let chars = self.number(
            "assistant.max_input_chars",
            a.max_input_chars as f64,
            whole(100, 200_000).step(1000.0),
            |s, v| profile!(s).assistant.max_input_chars = v as _,
        );
        let strict = self.switch(a.structured_output, |s, on| {
            profile!(s).assistant.structured_output = on
        });
        ui::section()
            .title(t("Generation"))
            .push(
                self.row("assistant.structured_output", t("Strict reply format"))
                    .description(t(
                        "Models must answer as JSON, so a confused model can't add chatter. Turn off for models that reject it.",
                    ))
                    .control(strict),
            )
            .push(
                self.row("assistant.temperature", t("Temperature"))
                    .control(temperature),
            )
            .push(
                self.row("assistant.max_output_tokens", t("Max output tokens"))
                    .control(tokens),
            )
            .push(
                self.row("assistant.max_input_chars", t("Max input characters"))
                    .control(chars),
            )
    }

    /// Changes the format or options at a spot: a block's own, or those
    /// of a `{date:…}`, `{time:…}`, or `{random:…}` written in its text.
    fn set_made(&mut self, spot: Spot, change: impl FnOnce(&mut String)) {
        self.with_step(spot.at, |step| {
            let Some(text) = content(step) else {
                return;
            };
            match spot.token {
                None => change(text),
                Some(n) => {
                    if let Some((_, range)) = made_in(text).into_iter().nth(n) {
                        let mut inner = text[range.clone()].to_string();
                        change(&mut inner);
                        text.replace_range(range, &inner);
                    }
                }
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
        match spot.token {
            None => self.step_key(spot.at, part),
            Some(n) => self.step_key(spot.at, &format!("made-{n}-{part}")),
        }
    }

    /// Buttons that write a date, a time, or random text into a block's
    /// text, to set up below it.
    fn made_buttons<'a>(&self, at: Place) -> El<'a> {
        let add = |name: &'static str, written: &'static str| -> El<'a> {
            ui::button(t(name))
                .on_press(msg(move |s| {
                    s.with_step(at, |step| {
                        if let Some(text) = content(step) {
                            text.push_str(written);
                        }
                    })
                }))
                .into()
        };
        ui::field(
            t("Add to the answer"),
            ui::line(vec![
                add("Date", "{date:yyyy-MM-dd}"),
                add("Time", "{time:HH:mm}"),
                add("Random text", "{random:16}"),
            ]),
        )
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
        choices.push((String::new(), t("My own").into()));
        let shown = if known {
            made(format)
        } else {
            t("My own").into()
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
        let mut controls = vec![ui::field(t("Looks like"), pick)];
        if !known {
            let hint = if date { "yyyy-MM-dd" } else { "HH:mm" };
            let own = self
                .input(
                    &self.made_key(spot, "format"),
                    format,
                    text().hint(hint),
                    move |s, typed| {
                        // A brace would end the text it is written in.
                        if spot.token.is_none() || !typed.contains(['{', '}']) {
                            s.set_made(spot, |format| *format = typed)
                        }
                    },
                )
                .font(ui::mono_font())
                .size(13);
            controls.push(ui::field(t("Format"), own));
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
                    move |s, typed| {
                        if spot.token.is_none() || !typed.contains(['{', '}']) {
                            s.set_made(spot, |options| *options = typed)
                        }
                    },
                )
                .font(ui::mono_font())
                .size(13);
            let again = ui::button(t("Pick the options again")).on_press(msg(move |s| {
                s.set_made(spot, |options| {
                    *options = random_options(&snippet::Random::default())
                })
            }));
            return vec![
                ui::field(t("Options"), field),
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
            kind("Capitals", r.upper, |r, on| r.upper = on),
            kind("Small letters", r.lower, |r, on| r.lower = on),
            kind("Digits", r.digits, |r, on| r.digits = on),
            kind("Symbols", r.symbols, |r, on| r.symbols = on),
        ])
        .spacing(20)
        .wrap();
        let most = snippet::Random::MAX_LENGTH;
        // In a block the length may be a variable; written in text, a
        // brace would end the text.
        let variable_ok = spot.token.is_none();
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
                    let variable = variable_ok
                        && typed
                            .strip_prefix('{')
                            .and_then(|rest| rest.strip_suffix('}'))
                            .is_some_and(|name| !name.is_empty() && names_variable(name));
                    if number || variable {
                        s.set_random(spot, |length, _| *length = typed.clone());
                    }
                },
            )
            .font(ui::mono_font())
            .size(13);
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
            format!("{} (0 O o 1 l I)", t("Leave out look-alike characters")),
            r.clear,
            move |on| msg(move |s| s.set_random(spot, |_, r| r.clear = on)),
        );
        let options = random_written(&length, &r);
        let mut controls = vec![
            ui::field(t("Length"), length_field),
            ui::field(t("Characters"), kinds),
            pair(
                ui::when_on(r.digits, ui::field(t("Digits at least"), digits)),
                ui::when_on(r.symbols, ui::field(t("Symbols at least"), symbols)),
            ),
            clear,
        ];
        if variable_ok {
            controls.insert(
                1,
                ui::note(t("A number, or a variable such as {n}.")).into(),
            );
        }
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
        Some(why) => panel.push(ui::error(t(why.label()))),
        None => panel.push(ui::note(t(
            "With a program trigger it applies when you come into the program. With a key trigger it applies from that key on, until another key changes it.",
        ))),
    }
}

/// The screens with what automations share.
fn shared_screens<'a>() -> ui::Section<'a, Msg> {
    let open = |name: &'static str, about: &'static str, view: View| {
        ui::entry(t(name), t(about), msg(move |s| s.show(view))).opens()
    };
    ui::section().title(t("Shared by automations")).push(open(
        "Secrets",
        "Tokens and addresses that commands read",
        View::Secrets,
    ))
}

fn empty_automation<'a>() -> ui::Row<'a, Msg> {
    let add = ui::button(t("Add")).on_press(msg(|s| {
        s.add_automation(Automation {
            name: t("New automation").into(),
            ..Automation::default()
        })
    }));
    ui::row(t("Empty automation"))
        .description(t("Pick what starts it and what it does yourself."))
        .control(add)
}

/// A trigger's or block's name, as the way to it shows it.
fn item_title(item: Item, automation: &Automation) -> String {
    let i = item.index;
    let title = match item.list {
        List::Blocks => automation
            .steps
            .get(i)
            .map(|step| format!("{} {}", i + 1, t(block_label(step.kind())))),
        List::Conditions => Some(t("Condition").into()),
        List::Scope => Some(t("Profiles").into()),
        _ => automation
            .triggers
            .get(i)
            .map(|trigger| trigger_name(&trigger.on).into()),
    };
    title.unwrap_or_default()
}

/// The format or options the controls write: a block's own, or those of
/// the nth `{date:…}`, `{time:…}`, or `{random:…}` in its text.
#[derive(Clone, Copy)]
struct Spot {
    at: Place,
    token: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Made {
    Date,
    Time,
    Random,
}

/// The dates, times, and random text written right in a text, each with
/// where its format or options stand.
fn made_in(text: &str) -> Vec<(Made, std::ops::Range<usize>)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(open) = text[from..].find('{').map(|i| from + i) {
        let Some(close) = text[open..].find('}').map(|i| open + i) else {
            break;
        };
        let inner = &text[open + 1..close];
        let kinds = [
            ("date:", Made::Date),
            ("time:", Made::Time),
            ("random:", Made::Random),
        ];
        match kinds.iter().find(|(name, _)| inner.starts_with(name)) {
            Some((name, made)) if !inner.contains('{') => {
                found.push((*made, open + 1 + name.len()..close));
                from = close + 1;
            }
            _ => from = open + 1,
        }
    }
    found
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

const FORMAT_LETTERS: &str = "yyyy year · M or MM month · d or dd day · H or HH hour · h or hh 12-hour hour · m or mm minutes after an hour, otherwise the month · s or ss seconds · AM/PM · 오전/오후 · ddd or dddd weekday · aaa or aaaa 요일. Text in 'single quotes' stays as written.";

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
    fn made_text_is_found_where_it_is_written() {
        let text = "{date} on {date:yyyy-MM-dd} at {time:HH:mm}: {random:16 lower} {x:y}";
        let found = made_in(text);
        let inner: Vec<_> = found.iter().map(|(m, r)| (*m, &text[r.clone()])).collect();
        assert_eq!(
            inner,
            [
                (Made::Date, "yyyy-MM-dd"),
                (Made::Time, "HH:mm"),
                (Made::Random, "16 lower")
            ]
        );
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
