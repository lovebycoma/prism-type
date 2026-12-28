//! Automations: what starts one (its triggers, each with conditions) and
//! the blocks it runs in order, which pass values on in variables.

use std::collections::BTreeMap;

use prism_core::snippet::Printed;
use serde::{Deserialize, Serialize};

use crate::{
    KeyRule, Output, PROFILE_OFF, Preset, Rule, Snippets, default_timeout, is_default_timeout,
    is_false, lang_from_code,
};

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

/// The variable a block writes to when it names none.
pub const RESULT: &str = "result";
/// The variable an asked instruction goes to by default; older presets'
/// `{{instruction}}`.
pub const INSTRUCTION: &str = "instruction";
/// The text an automation works on: the selection, or the current line.
pub const TEXT: &str = "text";

/// Variables every automation can read without setting them.
pub const BUILT_IN: [&str; 7] = [
    TEXT,
    "program",
    "field",
    "mode",
    "your_language",
    "date",
    "time",
];

fn result() -> String {
    RESULT.into()
}

fn instruction() -> String {
    INSTRUCTION.into()
}

fn reply_text() -> String {
    format!("{{{RESULT}}}")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Automation {
    /// What it is called; runs name it, so no two of a profile share one.
    pub name: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// The profiles it runs in; empty is every profile. A rule
    /// (`Automation::rules`) ignores them, since it picks the profile.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<String>,
    /// Any one of them starts it.
    #[serde(default)]
    pub triggers: Vec<Trigger>,
    /// All must hold, whichever trigger starts it. They know what a
    /// trigger's own `when` does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<Condition>,
    /// The blocks, run in order.
    #[serde(default)]
    pub steps: Vec<Step>,
}

impl Default for Automation {
    fn default() -> Self {
        Automation {
            name: String::new(),
            enabled: true,
            profiles: Vec::new(),
            triggers: Vec::new(),
            conditions: Vec::new(),
            steps: Vec::new(),
        }
    }
}

/// What starts an automation, and when it may.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Trigger {
    #[serde(flatten)]
    pub on: On,
    /// All must hold for the trigger to start anything.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<Condition>,
}

impl From<On> for Trigger {
    fn from(on: On) -> Self {
        Trigger {
            on,
            when: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "on", rename_all = "snake_case")]
pub enum On {
    /// Text typed in a field, such as `;sig` or `;due {days:number}`: its
    /// `{name}` parts are typed values that become variables. The first
    /// character opens it, so it is no letter or digit.
    Snippet {
        text: String,
        /// Runs as soon as the text is typed in full, without Space or
        /// Enter. Only for text of one word without `{name}` parts.
        #[serde(default, skip_serializing_if = "is_false")]
        at_once: bool,
    },
    /// A shortcut, in fcitx5 key syntax. The program never sees it.
    Hotkey { keys: String },
    /// Keys that start it and still reach the program.
    Key { keys: Vec<String> },
    /// Keys pressed together. Each is the character it types without Shift
    /// in Latin mode (`r`, `;`, `space`) or a jamo, so the combo is the same
    /// keys in every input mode. They are held back for the combo delay
    /// (`Assistant::combo_ms`), and typed when no combo comes of them.
    Combo {
        #[serde(default)]
        keys: Vec<String>,
    },
    /// Picked from the list in the input panel.
    Panel,
    /// Focus comes into a program from another one. A pattern like a
    /// rule's; empty is any program.
    Program {
        #[serde(default)]
        program: String,
    },
}

/// The physical keys (US QWERTY, without Shift) of a combo, in no order.
/// `None` when it is none: fewer than two keys, or one that types no
/// character.
pub fn combo_keys(keys: &[String], layouts: &prism_core::Layouts) -> Option<Vec<char>> {
    let mut physical = Vec::with_capacity(keys.len());
    for name in keys {
        let key = combo_key(name, layouts)?;
        if !physical.contains(&key) {
            physical.push(key);
        }
    }
    physical.sort_unstable();
    (physical.len() >= 2).then_some(physical)
}

/// The physical key a combo names.
pub fn combo_key(name: &str, layouts: &prism_core::Layouts) -> Option<char> {
    let name = if name.eq_ignore_ascii_case("space") {
        " "
    } else {
        name.trim()
    };
    let mut chars = name.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return None;
    };
    let typed = match c {
        ' ' => return Some(' '),
        _ => layouts.latin.keys_for(name),
    };
    // One the Latin layout doesn't type is a jamo.
    let typed = if typed.is_ascii() {
        typed
    } else {
        layouts.korean.decompose(name)
    };
    let mut keys = typed.chars();
    let (Some(key), None) = (keys.next(), keys.next()) else {
        return None;
    };
    key.is_ascii_graphic()
        .then(|| prism_core::layout::unshifted(key).unwrap_or(key))
}

impl On {
    /// The kinds, as the file names them.
    pub const KINDS: [&str; 6] = ["snippet", "hotkey", "key", "combo", "panel", "program"];

    pub fn kind(&self) -> &'static str {
        match self {
            On::Snippet { .. } => "snippet",
            On::Hotkey { .. } => "hotkey",
            On::Key { .. } => "key",
            On::Combo { .. } => "combo",
            On::Panel => "panel",
            On::Program { .. } => "program",
        }
    }

    /// A new trigger of a kind.
    pub fn new(kind: &str) -> On {
        match kind {
            "snippet" => On::Snippet {
                text: String::new(),
                at_once: false,
            },
            "hotkey" => On::Hotkey {
                keys: String::new(),
            },
            "key" => On::Key { keys: Vec::new() },
            "combo" => On::Combo { keys: Vec::new() },
            "program" => On::Program {
                program: String::new(),
            },
            _ => On::Panel,
        }
    }
}

/// How a value is tested.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    #[default]
    Is,
    IsNot,
    Contains,
    /// A regular expression over the whole value, ignoring case.
    Matches,
    Empty,
    NotEmpty,
}

impl Test {
    pub const ALL: [Test; 6] = [
        Test::Is,
        Test::IsNot,
        Test::Contains,
        Test::Matches,
        Test::Empty,
        Test::NotEmpty,
    ];

    /// Whether the test compares with a second value.
    pub fn compares(self) -> bool {
        !matches!(self, Test::Empty | Test::NotEmpty)
    }
}

/// A test of one variable. At a trigger these are known: `program`,
/// `field` (the kinds of the field, such as `terminal`), and `mode` (`en`,
/// `ko`, `ja`); inside an automation, every variable.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Condition {
    /// The variable's name.
    pub value: String,
    #[serde(default)]
    pub test: Test,
    /// What it is compared with; may hold variables itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub to: String,
}

impl Condition {
    /// Whether it holds for a variable's value. A value of several words
    /// (a field's kinds) is any one of them.
    pub fn holds(&self, value: &str, to: &str) -> bool {
        let (value, to) = (value.trim(), to.trim());
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        let is = || same(value, to) || value.split_whitespace().any(|word| same(word, to));
        match self.test {
            Test::Is => is(),
            Test::IsNot => !is(),
            Test::Contains => value.to_lowercase().contains(&to.to_lowercase()),
            Test::Matches => crate::rule_pattern(to)
                .or_else(|_| crate::rule_pattern(&regex_lite::escape(to)))
                .is_ok_and(|pattern| {
                    pattern.is_match(value)
                        || value.split_whitespace().any(|word| pattern.is_match(word))
                }),
            Test::Empty => value.is_empty(),
            Test::NotEmpty => !value.is_empty(),
        }
    }
}

/// Stands for the switch key where the addon gets the name of an automation
/// (`PRISM_SWITCH_KEY` in its header). No name holds a control character.
pub const SWITCH_KEY: &str = "\u{1}";

/// One block of an automation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Step {
    /// Sets a variable to text, which may hold other variables.
    Set { name: String, value: String },
    /// The date, in a spreadsheet-style format such as `yyyy-MM-dd`.
    Date {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        format: String,
        into: String,
    },
    /// The time, such as `HH:mm`.
    Time {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        format: String,
        into: String,
    },
    /// Random text: the options of `{random:...}` (`16 lower digits`).
    Random {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        options: String,
        into: String,
    },
    /// Asks for text in the input panel, unless the variable already has
    /// a value (a snippet's `{instruction:text}`).
    Ask {
        #[serde(default = "instruction")]
        into: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        hint: String,
    },
    /// Sends a prompt to a model. Without `{text}` in it, the text is
    /// appended.
    Ai {
        prompt: String,
        /// The model's name. Empty uses the profile's default.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        model: String,
        #[serde(default = "result")]
        into: String,
    },
    /// Runs a command by `/bin/sh -c`, with the text on stdin. Variables
    /// in it reach it as arguments, never as code.
    Command {
        command: String,
        /// Runs it by the user's login shell instead (`exec::my_shell`).
        #[serde(default, skip_serializing_if = "is_false")]
        my_shell: bool,
        /// Runs it as root through polkit (`pkexec`).
        #[serde(default, skip_serializing_if = "is_false")]
        root: bool,
        /// Seconds it may run; 0 is no limit.
        #[serde(
            default = "default_timeout",
            skip_serializing_if = "is_default_timeout"
        )]
        timeout: u32,
        /// Where its output goes. Empty runs it without waiting for any.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        into: String,
    },
    /// Goes on only if the condition holds.
    OnlyIf(Condition),
    /// Lists the automations the input panel offers, to pick one. It
    /// stands alone: the addon opens the list instead of running blocks.
    Palette,
    /// Does what the switch key (한/영) does, a conversion taken back
    /// included. It stands alone too: the addon does it.
    SwitchKey,
    /// Uses a profile from then on: a name, `off`, or empty for the one the
    /// place has otherwise. The addon does it, in rules only.
    Profile {
        #[serde(default)]
        name: String,
    },
    /// Selects the input method of a language: `en`, `ko`, or `ja`. The
    /// addon does it, in rules only.
    Mode { lang: String },
    /// Gives the answer back: typed at the cursor, or shown first.
    Reply {
        #[serde(default = "reply_text")]
        text: String,
        #[serde(default)]
        show: Output,
    },
    /// Shows a line at the cursor for a moment and types nothing. It ends
    /// the run like a reply.
    Note {
        #[serde(default = "reply_text")]
        text: String,
    },
}

impl Step {
    /// The kinds, as the file names them.
    pub const KINDS: [&str; 14] = [
        "set",
        "date",
        "time",
        "random",
        "ask",
        "ai",
        "command",
        "only_if",
        "reply",
        "note",
        "palette",
        "switch_key",
        "profile",
        "mode",
    ];

    pub fn kind(&self) -> &'static str {
        match self {
            Step::Set { .. } => "set",
            Step::Date { .. } => "date",
            Step::Time { .. } => "time",
            Step::Random { .. } => "random",
            Step::Ask { .. } => "ask",
            Step::Ai { .. } => "ai",
            Step::Command { .. } => "command",
            Step::OnlyIf(_) => "only_if",
            Step::Palette => "palette",
            Step::SwitchKey => "switch_key",
            Step::Profile { .. } => "profile",
            Step::Mode { .. } => "mode",
            Step::Reply { .. } => "reply",
            Step::Note { .. } => "note",
        }
    }

    /// A new block of a kind.
    pub fn new(kind: &str) -> Step {
        match kind {
            "set" => Step::Set {
                name: String::new(),
                value: String::new(),
            },
            "date" => Step::Date {
                format: String::new(),
                into: "date".into(),
            },
            "time" => Step::Time {
                format: String::new(),
                into: "time".into(),
            },
            "random" => Step::Random {
                options: String::new(),
                into: "random".into(),
            },
            "ask" => Step::Ask {
                into: instruction(),
                hint: String::new(),
            },
            "ai" => Step::Ai {
                prompt: String::new(),
                model: String::new(),
                into: result(),
            },
            "command" => Step::Command {
                command: String::new(),
                my_shell: false,
                root: false,
                timeout: default_timeout(),
                into: result(),
            },
            "only_if" => Step::OnlyIf(Condition::default()),
            "palette" => Step::Palette,
            "switch_key" => Step::SwitchKey,
            "profile" => Step::Profile {
                name: PROFILE_OFF.into(),
            },
            "mode" => Step::Mode { lang: "en".into() },
            "note" => Step::Note { text: reply_text() },
            _ => Step::Reply {
                text: reply_text(),
                show: Output::Insert,
            },
        }
    }

    /// The variable the block writes, if any.
    pub fn writes(&self) -> Option<&str> {
        let name = match self {
            Step::Set { name, .. } => name,
            Step::Date { into, .. }
            | Step::Time { into, .. }
            | Step::Random { into, .. }
            | Step::Ask { into, .. }
            | Step::Ai { into, .. }
            | Step::Command { into, .. } => into,
            Step::OnlyIf(_)
            | Step::Reply { .. }
            | Step::Note { .. }
            | Step::Palette
            | Step::SwitchKey
            | Step::Profile { .. }
            | Step::Mode { .. } => return None,
        };
        Some(name.trim()).filter(|name| !name.is_empty())
    }

    /// The answer it ends the run with, and how that is given.
    pub fn answer(&self) -> Option<(&str, Output)> {
        match self {
            Step::Reply { text, show } => Some((text, *show)),
            Step::Note { text } => Some((text, Output::Note)),
            _ => None,
        }
    }

    /// Whether it changes the profile or the input method.
    pub fn sets_place(&self) -> bool {
        matches!(self, Step::Profile { .. } | Step::Mode { .. })
    }

    /// The text of the block that may hold variables.
    pub fn templates(&self) -> Vec<&str> {
        match self {
            Step::Set { value, .. } => vec![value],
            Step::Ai { prompt, .. } => vec![prompt],
            Step::Command { command, .. } => vec![command],
            Step::OnlyIf(condition) => vec![&condition.to],
            Step::Reply { text, .. } | Step::Note { text } => vec![text],
            _ => Vec::new(),
        }
    }

    /// The date, time, or random block as the variable snippets write:
    /// `{date:yyyy}`.
    pub fn variable(&self) -> Option<String> {
        let (name, options) = match self {
            Step::Date { format, .. } => ("date", format),
            Step::Time { format, .. } => ("time", format),
            Step::Random { options, .. } => ("random", options),
            _ => return None,
        };
        Some(if options.trim().is_empty() {
            format!("{{{name}}}")
        } else {
            format!("{{{name}:{}}}", options.trim())
        })
    }
}

/// Whether `template` names the variable, as `{name}`, `{name:kind}`, or
/// an older prompt's `{{name}}`.
pub fn mentions(template: &str, name: &str) -> bool {
    template.contains(&format!("{{{name}}}")) || template.contains(&format!("{{{name}:"))
}

/// Puts values in place of `{name}` and `{{name}}`. Names without a value
/// stay as written: `{date}` and its kind are filled later, and braces of
/// other text (JSON in a prompt) are not variables.
pub fn fill(template: &str, values: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let double = rest[start..].starts_with("{{");
        let open = if double { 2 } else { 1 };
        let after = &rest[start + open..];
        let close = if double { "}}" } else { "}" };
        let found = after.find(close).and_then(|end| {
            let name = after[..end].trim();
            let plain = !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '-');
            plain
                .then(|| values(name))
                .flatten()
                .map(|value| (value, end))
        });
        match found {
            Some((value, end)) => {
                out.push_str(&value);
                rest = &after[end + close.len()..];
            }
            None => {
                out.push('{');
                rest = &rest[start + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// What the engine does with a snippet trigger.
#[derive(Debug, Clone, PartialEq)]
pub enum Typed {
    /// Types this text at once: only the date, the time, random text, and
    /// the values typed with the snippet are in it.
    Text(String),
    /// Runs one command without the panel, and types or shows its output,
    /// or drops it.
    Command {
        command: String,
        my_shell: bool,
        printed: Printed,
        root: bool,
        timeout: u32,
    },
    /// Runs the automation by name, as its shortcut would.
    Run,
}

/// Why an automation with a `Step::Profile` or `Step::Mode` block is no rule,
/// so that those blocks do nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleProblem {
    OtherBlocks,
    NoTrigger,
    OtherTrigger,
    NoKeys,
    NoPlace,
    OtherCondition,
    EmptyCondition,
    TwoPrograms,
    TwoFields,
}

/// What a rule automation gives the engine.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rules {
    pub rules: Vec<Rule>,
    pub key_rules: Vec<KeyRule>,
}

/// The program and field patterns of a rule, from conditions.
fn rule_place(program: &str, when: &[&Condition]) -> Result<(String, String), RuleProblem> {
    let mut place = (program.to_string(), String::new());
    for condition in when {
        let (pattern, twice) = match condition.value.trim() {
            "program" => (&mut place.0, RuleProblem::TwoPrograms),
            "field" => (&mut place.1, RuleProblem::TwoFields),
            _ => return Err(RuleProblem::OtherCondition),
        };
        let to = match condition.test {
            Test::Is => regex_lite::escape(condition.to.trim()),
            Test::Matches => condition.to.clone(),
            _ => return Err(RuleProblem::OtherCondition),
        };
        if to.trim().is_empty() {
            return Err(RuleProblem::EmptyCondition);
        }
        if !pattern.trim().is_empty() {
            return Err(twice);
        }
        *pattern = to;
    }
    Ok(place)
}

impl Automation {
    /// Whether it runs in the profile named `profile`.
    pub fn runs_in(&self, profile: &str) -> bool {
        let same = |name: &String| name.trim().eq_ignore_ascii_case(profile.trim());
        self.profiles.is_empty() || self.profiles.iter().any(same)
    }

    /// Whether it only changes the profile or the input method, so that no
    /// run of it could do anything.
    pub fn only_sets_place(&self) -> bool {
        !self.steps.is_empty() && self.steps.iter().all(Step::sets_place)
    }

    /// Why its profile and input method blocks do nothing. `None` when they
    /// work, and when it has none.
    pub fn rule_problem(&self) -> Option<RuleProblem> {
        self.steps
            .iter()
            .any(Step::sets_place)
            .then(|| self.rules().err())
            .flatten()
    }

    /// The rules it stands for, one for each trigger: a program gives a
    /// `Rule`, a key a `KeyRule`. Of two blocks of a kind the last counts.
    pub fn rules(&self) -> Result<Rules, RuleProblem> {
        if !self.only_sets_place() {
            return Err(RuleProblem::OtherBlocks);
        }
        if self.triggers.is_empty() {
            return Err(RuleProblem::NoTrigger);
        }
        let mut profile = None;
        let mut input_method = String::new();
        for step in &self.steps {
            match step {
                Step::Profile { name } => profile = Some(name.clone()),
                Step::Mode { lang } => input_method = lang.clone(),
                _ => {}
            }
        }
        let keep_profile = profile.is_none();
        let profile = profile.unwrap_or_default();
        let mut out = Rules::default();
        for trigger in &self.triggers {
            let when: Vec<&Condition> = trigger.when.iter().chain(&self.conditions).collect();
            match &trigger.on {
                On::Program { program } => {
                    let (program, field) = rule_place(program, &when)?;
                    if program.trim().is_empty() && field.trim().is_empty() {
                        return Err(RuleProblem::NoPlace);
                    }
                    out.rules.push(Rule {
                        program,
                        field,
                        profile: profile.clone(),
                        input_method: input_method.clone(),
                    });
                }
                On::Key { keys } => {
                    if keys.iter().all(|k| k.trim().is_empty()) {
                        return Err(RuleProblem::NoKeys);
                    }
                    let (program, field) = rule_place("", &when)?;
                    out.key_rules.push(KeyRule {
                        program,
                        field,
                        keys: keys.clone(),
                        profile: profile.clone(),
                        input_method: input_method.clone(),
                        keep_profile,
                    });
                }
                _ => return Err(RuleProblem::OtherTrigger),
            }
        }
        Ok(out)
    }

    /// The copy a profile holds: every trigger with the conditions of the
    /// automation.
    pub(crate) fn for_profile(&self) -> Automation {
        let mut own = self.clone();
        own.profiles.clear();
        let conditions = std::mem::take(&mut own.conditions);
        for trigger in &mut own.triggers {
            trigger.when.extend(conditions.iter().cloned());
        }
        own
    }

    pub fn hotkeys(&self) -> impl Iterator<Item = &Trigger> {
        self.triggers
            .iter()
            .filter(|t| matches!(&t.on, On::Hotkey { .. } | On::Key { .. }))
    }

    /// Its triggers of keys pressed together, and the keys.
    pub fn combos(&self) -> impl Iterator<Item = (&[String], &Trigger)> {
        self.triggers.iter().filter_map(|t| match &t.on {
            On::Combo { keys } => Some((keys.as_slice(), t)),
            _ => None,
        })
    }

    /// Whether its shortcut opens the list of automations instead of
    /// running blocks.
    pub fn opens_palette(&self) -> bool {
        self.steps.contains(&Step::Palette)
    }

    /// Whether the addon does it by itself instead of running blocks: the
    /// list of automations or the switch key.
    pub fn stands_alone(&self) -> bool {
        self.opens_palette() || self.steps.contains(&Step::SwitchKey)
    }

    /// What the addon starts it by: its name, "" for the list of
    /// automations, or `SWITCH_KEY`.
    pub fn start_name(&self) -> &str {
        if self.opens_palette() {
            ""
        } else if self.stands_alone() {
            SWITCH_KEY
        } else {
            &self.name
        }
    }

    /// Whether a typed trigger runs as soon as its text is typed in full.
    pub fn at_once(trigger: &Trigger) -> bool {
        match &trigger.on {
            On::Snippet { text, at_once } => {
                *at_once && !text.contains('{') && !text.trim().contains(char::is_whitespace)
            }
            _ => false,
        }
    }

    /// The trigger that lists it in the input panel.
    pub fn panel(&self) -> Option<&Trigger> {
        self.triggers.iter().find(|t| t.on == On::Panel)
    }

    /// The snippet triggers with their text.
    pub fn snippets(&self) -> impl Iterator<Item = (&str, &Trigger)> {
        self.triggers.iter().filter_map(|t| match &t.on {
            On::Snippet { text, .. } if !text.trim().is_empty() => Some((text.trim(), t)),
            _ => None,
        })
    }

    /// The first block that asks for text: its variable and its hint.
    pub fn ask(&self) -> Option<(&str, &str)> {
        self.steps.iter().find_map(|step| match step {
            Step::Ask { into, hint } => Some((into.trim(), hint.as_str())),
            _ => None,
        })
    }

    /// How its answer is given: the way of the first block that gives one,
    /// which ends the run, or `None` without one.
    pub fn output(&self) -> Output {
        self.steps
            .iter()
            .find_map(Step::answer)
            .map_or(Output::None, |(_, show)| show)
    }

    /// Whether it can only run on some text: a block goes on only with
    /// one, or a model block asks about it.
    pub fn needs_text(&self) -> bool {
        self.steps.iter().enumerate().any(|(at, step)| match step {
            Step::OnlyIf(c) => c.value.trim() == TEXT && c.test == Test::NotEmpty,
            _ => self.asks_about_text(at),
        })
    }

    /// Whether block `at` is a model block whose prompt names nothing
    /// asked, typed, or made before it that could stand in for the text.
    pub(crate) fn asks_about_text(&self, at: usize) -> bool {
        let Some(Step::Ai { prompt, .. }) = self.steps.get(at) else {
            return false;
        };
        let made = self.variables(at);
        !made
            .iter()
            .filter(|name| !BUILT_IN.contains(&name.as_str()))
            .any(|name| mentions(prompt, name))
    }

    /// Whether any block runs a command.
    pub fn runs_command(&self) -> bool {
        self.steps
            .iter()
            .any(|s| matches!(s, Step::Command { command, .. } if !command.trim().is_empty()))
    }

    /// The variables its blocks can read at block `at`: the built-in
    /// ones, what its snippets' placeholders are called, and what the
    /// blocks before write.
    pub fn variables(&self, at: usize) -> Vec<String> {
        let mut names: Vec<String> = BUILT_IN.iter().map(|n| n.to_string()).collect();
        let mut add = |name: &str| {
            if !name.is_empty() && !names.iter().any(|n| n == name) {
                names.push(name.to_string());
            }
        };
        for (text, _) in self.snippets() {
            for name in placeholders(text) {
                add(&name);
            }
        }
        for step in self.steps.iter().take(at) {
            if let Some(name) = step.writes() {
                add(name);
            }
        }
        names
    }

    /// Whether a block reads something only a run knows: the text it
    /// works on, or where it started.
    fn reads_the_place(&self) -> bool {
        // A value typed with the trigger takes a built-in name's place.
        let typed: Vec<String> = self
            .snippets()
            .flat_map(|(text, _)| placeholders(text))
            .collect();
        let known: Vec<&str> = [TEXT, "program", "field", "mode", "your_language"]
            .into_iter()
            .filter(|name| !typed.iter().any(|t| t == name))
            .collect();
        let templates = self.steps.iter().flat_map(Step::templates);
        templates
            .chain(self.steps.iter().filter_map(|step| match step {
                Step::Date { format: o, .. }
                | Step::Time { format: o, .. }
                | Step::Random { options: o, .. } => Some(o.as_str()),
                _ => None,
            }))
            .any(|template| known.iter().any(|name| mentions(template, name)))
    }

    /// What a snippet trigger of this automation does when typed.
    pub fn typed(&self) -> Typed {
        if self.reads_the_place() {
            return Typed::Run;
        }
        if let Some(text) = self.instant() {
            return Typed::Text(text);
        }
        match self.steps.as_slice() {
            [
                Step::Command {
                    command,
                    my_shell,
                    root,
                    timeout,
                    into,
                },
                rest @ ..,
            ] => {
                // Only what the command prints, as it is.
                let whole = |text: &str| {
                    !into.trim().is_empty() && text.trim() == format!("{{{}}}", into.trim())
                };
                let printed = match rest {
                    [] => Some(Printed::Dropped),
                    [answer] => match answer.answer() {
                        Some((text, Output::Insert)) if whole(text) => Some(Printed::Typed),
                        Some((text, Output::Note)) if whole(text) => Some(Printed::Shown),
                        _ => None,
                    },
                    _ => None,
                };
                match printed {
                    Some(printed) => Typed::Command {
                        command: command.clone(),
                        my_shell: *my_shell,
                        printed,
                        root: *root,
                        timeout: *timeout,
                    },
                    None => Typed::Run,
                }
            }
            _ => Typed::Run,
        }
    }

    /// The text it types when its blocks only put text together, with the
    /// variables of the blocks before the reply written out.
    fn instant(&self) -> Option<String> {
        let mut known: BTreeMap<String, String> = BTreeMap::new();
        let mut once: Vec<String> = Vec::new();
        let mut reply = None;
        let put = |text: &str, known: &BTreeMap<String, String>| {
            fill(text, &|name| known.get(name).cloned())
        };
        for step in &self.steps {
            match step {
                Step::Set { name, value } => {
                    let value = put(value, &known);
                    known.insert(name.trim().to_string(), value);
                }
                Step::Date { into, .. } | Step::Time { into, .. } => {
                    let written = put(&step.variable()?, &known);
                    known.insert(into.trim().to_string(), written);
                }
                Step::Random { into, .. } => {
                    once.push(into.trim().to_string());
                    let written = put(&step.variable()?, &known);
                    known.insert(into.trim().to_string(), written);
                }
                Step::Reply {
                    text,
                    show: Output::Insert,
                } if reply.is_none() => {
                    // Random text used twice must be the same text twice.
                    if once.iter().any(|name| {
                        text.matches(&format!("{{{name}}}")).count() > 1 && known.contains_key(name)
                    }) {
                        return None;
                    }
                    reply = Some(put(text, &known));
                }
                _ => return None,
            }
        }
        reply
    }
}

/// The names of the `{name}` and `{name:kind}` parts of a snippet's text.
pub fn placeholders(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else { break };
        let name = after[..end].split(':').next().unwrap_or("").trim();
        if !name.is_empty() && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
        rest = &after[end + 1..];
    }
    names
}

/// Older prompts' `{{name}}` as `{name}`.
fn single_braces(prompt: &str) -> String {
    let mut out = prompt.to_string();
    for name in [
        "text",
        "instruction",
        "your_language",
        "language",
        "target_language",
        "original",
    ] {
        out = out.replace(&format!("{{{{{name}}}}}"), &format!("{{{name}}}"));
    }
    out
}

impl From<&Preset> for Automation {
    fn from(preset: &Preset) -> Self {
        let mut triggers = Vec::new();
        if !preset.hotkey.trim().is_empty() {
            triggers.push(
                On::Hotkey {
                    keys: preset.hotkey.trim().to_string(),
                }
                .into(),
            );
        }
        triggers.push(On::Panel.into());
        let mut steps = Vec::new();
        if preset.asks_instruction() {
            steps.push(Step::Ask {
                into: instruction(),
                hint: String::new(),
            });
        }
        if preset.runs_command() {
            steps.push(Step::Command {
                command: preset.command.clone(),
                my_shell: false,
                root: preset.root,
                timeout: preset.timeout,
                into: if preset.output == Output::None {
                    String::new()
                } else {
                    result()
                },
            });
        } else {
            steps.push(Step::Ai {
                prompt: single_braces(&preset.prompt),
                model: preset.route.trim().to_string(),
                into: result(),
            });
        }
        if preset.output != Output::None {
            steps.push(Step::Reply {
                text: reply_text(),
                show: preset.output,
            });
        }
        Automation {
            name: preset.name.clone(),
            enabled: true,
            triggers,
            steps,
            ..Automation::default()
        }
    }
}

/// Which programs and fields a rule is for, in an automation's name.
fn place_name(program: &str, field: &str) -> String {
    match (program.trim(), field.trim()) {
        ("", "") => "anywhere".into(),
        (program, "") => program.into(),
        ("", field) => format!("{field} fields"),
        (program, field) => format!("{program}, {field} fields"),
    }
}

/// What a rule does, in an automation's name.
fn effect_name(profile: Option<&str>, input_method: &str) -> String {
    let profile = profile.map(|name| match name.trim() {
        "" => "usual profile".to_string(),
        name => name.to_string(),
    });
    let mode = lang_from_code(input_method).map(|lang| {
        let name = match lang {
            prism_core::Lang::Latin => "English",
            prism_core::Lang::Hangul => "Korean",
            prism_core::Lang::Kana => "Japanese",
        };
        name.to_string()
    });
    let both: Vec<String> = profile.into_iter().chain(mode).collect();
    both.join(", ")
}

fn rule_automation(
    name: String,
    on: On,
    patterns: [(&str, &str); 2],
    profile: Option<&str>,
    input_method: &str,
) -> Automation {
    let conditions = patterns
        .into_iter()
        .filter(|(_, pattern)| !pattern.trim().is_empty())
        .map(|(value, pattern)| Condition {
            value: value.into(),
            test: Test::Matches,
            to: pattern.into(),
        });
    let mut steps: Vec<Step> = Vec::new();
    steps.extend(profile.map(|name| Step::Profile { name: name.into() }));
    if !input_method.trim().is_empty() {
        steps.push(Step::Mode {
            lang: input_method.into(),
        });
    }
    Automation {
        name,
        triggers: vec![on.into()],
        conditions: conditions.collect(),
        steps,
        ..Automation::default()
    }
}

/// The automation that is this rule.
impl From<&Rule> for Automation {
    fn from(rule: &Rule) -> Self {
        // A rule that sets nothing is still being written.
        let blank = rule.profile.trim().is_empty() && !rule.input_method.trim().is_empty();
        let profile = (!blank).then_some(rule.profile.as_str());
        rule_automation(
            format!(
                "{}: {}",
                place_name(&rule.program, &rule.field),
                effect_name(profile, &rule.input_method)
            ),
            On::Program {
                program: rule.program.clone(),
            },
            [("program", ""), ("field", &rule.field)],
            profile,
            &rule.input_method,
        )
    }
}

/// The automation that is this key rule.
impl From<&KeyRule> for Automation {
    fn from(rule: &KeyRule) -> Self {
        let profile = (!rule.keep_profile).then_some(rule.profile.as_str());
        let vim = KeyRule::vim();
        let name = if *rule == vim[0] {
            "Vim commands".to_string()
        } else if *rule == vim[1] {
            "Vim insert mode".to_string()
        } else {
            let mut keys = rule.keys.iter().take(3).cloned().collect::<Vec<_>>();
            if rule.keys.len() > keys.len() {
                keys.push("…".into());
            }
            format!(
                "{}, {}: {}",
                keys.join(" "),
                place_name(&rule.program, &rule.field),
                effect_name(profile, &rule.input_method)
            )
        };
        rule_automation(
            name,
            On::Key {
                keys: rule.keys.clone(),
            },
            [("program", &rule.program), ("field", &rule.field)],
            profile,
            &rule.input_method,
        )
    }
}

/// The automation that lists the others, as the palette shortcut did.
pub fn palette_automation(keys: &str) -> Automation {
    Automation {
        name: "Palette".into(),
        enabled: true,
        triggers: vec![
            On::Hotkey {
                keys: keys.trim().to_string(),
            }
            .into(),
        ],
        steps: vec![Step::Palette],
        ..Automation::default()
    }
}

/// The automations that do what an older file's presets and snippets did.
/// A snippet's name gets the prefix it was typed after.
pub fn from_older(presets: &[Preset], snippets: &Snippets, palette: &str) -> Vec<Automation> {
    let mut all: Vec<Automation> = presets.iter().map(Automation::from).collect();
    let prefix: String = snippets.prefix.chars().take(1).collect();
    let typed = |name: &str| -> Trigger {
        On::Snippet {
            text: format!("{prefix}{}", name.trim()),
            at_once: false,
        }
        .into()
    };
    let unused = |all: &[Automation], name: &str| {
        let mut candidate = name.trim().to_string();
        let mut n = 2;
        while all
            .iter()
            .any(|a| a.name.trim().eq_ignore_ascii_case(&candidate))
        {
            candidate = format!("{} {n}", name.trim());
            n += 1;
        }
        candidate
    };
    if !palette.trim().is_empty() {
        let mut lists = palette_automation(palette);
        lists.name = unused(&all, &lists.name);
        all.insert(0, lists);
    }
    for (name, text) in &snippets.items {
        let automation = Automation {
            name: unused(&all, name),
            enabled: true,
            triggers: vec![typed(name)],
            steps: vec![Step::Reply {
                text: text.clone(),
                show: Output::Insert,
            }],
            ..Automation::default()
        };
        all.push(automation);
    }
    for (name, command) in &snippets.commands {
        // A snippet that started a preset is one more way to start it.
        if !command.preset.trim().is_empty() {
            if let Some(target) = all
                .iter_mut()
                .find(|a| a.name.trim().eq_ignore_ascii_case(command.preset.trim()))
            {
                target.triggers.push(typed(name));
            }
            continue;
        }
        if command.command.trim().is_empty() {
            continue;
        }
        let mut steps = vec![Step::Command {
            command: command.command.clone(),
            my_shell: false,
            root: command.root,
            timeout: command.timeout,
            into: if command.run_only {
                String::new()
            } else {
                result()
            },
        }];
        if !command.run_only {
            steps.push(Step::Reply {
                text: reply_text(),
                show: Output::Insert,
            });
        }
        let automation = Automation {
            name: unused(&all, name),
            enabled: true,
            triggers: vec![typed(name)],
            steps,
            ..Automation::default()
        };
        all.push(automation);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(text: &str) -> Step {
        Step::Reply {
            text: text.into(),
            show: Output::Insert,
        }
    }

    #[test]
    fn automations_round_trip_through_toml() {
        let automation = Automation {
            name: "Due".into(),
            enabled: true,
            triggers: vec![
                Trigger {
                    on: On::Snippet {
                        text: ";due {days:number}".into(),
                        at_once: false,
                    },
                    when: vec![Condition {
                        value: "program".into(),
                        test: Test::Matches,
                        to: "firefox|zen".into(),
                    }],
                },
                On::Hotkey {
                    keys: "Control+Alt+d".into(),
                }
                .into(),
                On::Panel.into(),
            ],
            steps: vec![
                Step::Date {
                    format: "yyyy-MM-dd".into(),
                    into: "today".into(),
                },
                Step::Command {
                    command: "date -d '+{days} days' +%F".into(),
                    my_shell: false,
                    root: false,
                    timeout: 30,
                    into: "due".into(),
                },
                Step::OnlyIf(Condition {
                    value: "due".into(),
                    test: Test::NotEmpty,
                    to: String::new(),
                }),
                Step::Ai {
                    prompt: "Write a reminder for {due}.".into(),
                    model: String::new(),
                    into: "result".into(),
                },
                Step::Reply {
                    text: "{result} ({today})".into(),
                    show: Output::Replace,
                },
            ],
            ..Automation::default()
        };
        #[derive(Serialize, Deserialize)]
        struct File {
            automations: Vec<Automation>,
        }
        let text = toml::to_string_pretty(&File {
            automations: vec![automation.clone()],
        })
        .unwrap();
        assert!(text.contains("on = \"snippet\""), "{text}");
        assert!(text.contains("do = \"only_if\""), "{text}");
        let back: File = toml::from_str(&text).unwrap();
        assert_eq!(back.automations, vec![automation]);
    }

    #[test]
    fn text_only_blocks_are_typed_at_once() {
        let automation = Automation {
            steps: vec![
                Step::Date {
                    format: "yyyy".into(),
                    into: "year".into(),
                },
                Step::Set {
                    name: "line".into(),
                    value: "© {year} {who}".into(),
                },
                reply("{line}."),
            ],
            ..Automation::default()
        };
        assert_eq!(
            automation.typed(),
            Typed::Text("© {date:yyyy} {who}.".into())
        );
        let twice = Automation {
            steps: vec![
                Step::Random {
                    options: "8".into(),
                    into: "id".into(),
                },
                reply("{id} {id}"),
            ],
            ..Automation::default()
        };
        assert_eq!(twice.typed(), Typed::Run);
    }

    #[test]
    fn one_command_runs_without_the_panel() {
        let command = Step::Command {
            command: "echo {x}".into(),
            my_shell: false,
            root: false,
            timeout: 30,
            into: "result".into(),
        };
        let typed = Automation {
            steps: vec![command.clone(), reply("{result}")],
            ..Automation::default()
        };
        assert!(matches!(
            typed.typed(),
            Typed::Command {
                printed: Printed::Typed,
                ..
            }
        ));
        let note = |text: &str| Step::Note { text: text.into() };
        let shown = Automation {
            steps: vec![command.clone(), note("{result}")],
            ..Automation::default()
        };
        assert!(matches!(
            shown.typed(),
            Typed::Command {
                printed: Printed::Shown,
                ..
            }
        ));
        assert_eq!(shown.output(), Output::Note);
        let mut mine = shown.clone();
        if let Step::Command { my_shell, .. } = &mut mine.steps[0] {
            *my_shell = true;
        }
        assert!(matches!(
            mine.typed(),
            Typed::Command { my_shell: true, .. }
        ));
        let file = toml::to_string(&mine).unwrap();
        assert!(file.contains("my_shell = true"));
        assert_eq!(toml::from_str::<Automation>(&file).unwrap(), mine);
        assert!(!toml::to_string(&shown).unwrap().contains("my_shell"));
        // A note is never typed, whatever its text is made of.
        let plain = Automation {
            steps: vec![note("done")],
            ..Automation::default()
        };
        assert_eq!(plain.typed(), Typed::Run);
        let more = Automation {
            steps: vec![command, reply("<{result}>")],
            ..Automation::default()
        };
        assert_eq!(more.typed(), Typed::Run);
    }

    #[test]
    fn older_presets_and_snippets_become_automations() {
        let presets = vec![
            Preset {
                name: "Instruction".into(),
                prompt: "Do {{instruction}}\n<text>\n{{text}}\n</text>".into(),
                output: Output::Diff,
                hotkey: "Control+Alt+i".into(),
                ..Preset::default()
            },
            Preset {
                name: "Ping".into(),
                command: "curl example.org".into(),
                output: Output::None,
                ..Preset::default()
            },
        ];
        let mut snippets = Snippets::default();
        snippets.items.insert("sig".into(), "Best, {date}".into());
        snippets.commands.insert(
            "ai {instruction:text} !".into(),
            crate::SnippetCommand {
                preset: "instruction".into(),
                ..Default::default()
            },
        );
        snippets.commands.insert(
            "up".into(),
            crate::SnippetCommand {
                command: "uptime".into(),
                ..Default::default()
            },
        );
        let all = from_older(&presets, &snippets, "");
        assert_eq!(all.len(), 4);
        let instruction = &all[0];
        assert_eq!(instruction.ask(), Some(("instruction", "")));
        assert_eq!(instruction.output(), Output::Diff);
        assert_eq!(instruction.triggers.len(), 3);
        assert_eq!(
            instruction.snippets().next().map(|(text, _)| text),
            Some(";ai {instruction:text} !")
        );
        assert!(matches!(
            &instruction.steps[1],
            Step::Ai { prompt, .. } if prompt.contains("{instruction}") && !prompt.contains("{{")
        ));
        assert_eq!(all[1].output(), Output::None);
        assert_eq!(all[2].typed(), Typed::Text("Best, {date}".into()));
        assert!(matches!(
            all[3].typed(),
            Typed::Command {
                printed: Printed::Typed,
                ..
            }
        ));
    }

    #[test]
    fn conditions_test_values() {
        let condition = |test, to: &str| Condition {
            value: "field".into(),
            test,
            to: to.into(),
        };
        assert!(condition(Test::Is, "Terminal").holds("terminal multiline", "Terminal"));
        assert!(!condition(Test::IsNot, "terminal").holds("terminal", "terminal"));
        assert!(condition(Test::Matches, "fire.*|zen").holds("Firefox", "fire.*|zen"));
        assert!(!condition(Test::Matches, "fire").holds("firefox", "fire"));
        assert!(condition(Test::Contains, "fox").holds("Firefox", "fox"));
        assert!(condition(Test::Empty, "").holds(" ", ""));
    }

    #[test]
    fn fills_known_variables_only() {
        let values = |name: &str| (name == "who").then(|| "Kim".to_string());
        assert_eq!(
            fill("{who} {{who}} {date:yyyy} {\"a\": 1} {x", &values),
            "Kim Kim {date:yyyy} {\"a\": 1} {x"
        );
    }

    #[test]
    fn a_typed_trigger_that_reads_the_place_runs_by_name() {
        let reply = |text: &str| Automation {
            name: "x".into(),
            steps: vec![Step::Reply {
                text: text.into(),
                show: Output::Insert,
            }],
            ..Automation::default()
        };
        assert_eq!(reply("at {date}").typed(), Typed::Text("at {date}".into()));
        assert_eq!(reply("in {program}").typed(), Typed::Run);
        let mut own = reply("<{text}>");
        own.triggers = vec![
            On::Snippet {
                text: ";say {text:text} .".into(),
                at_once: false,
            }
            .into(),
        ];
        assert_eq!(own.typed(), Typed::Text("<{text}>".into()));
        let mut sized = reply("{pw}");
        let random = Step::Random {
            options: "{length} clear".into(),
            into: "pw".into(),
        };
        sized.steps.insert(0, random);
        let text = "{random:{length} clear}".to_string();
        assert_eq!(sized.typed(), Typed::Text(text));
    }

    #[test]
    fn rules_are_automations_that_only_set_the_place() {
        let condition = |value: &str, test, to: &str| Condition {
            value: value.into(),
            test,
            to: to.into(),
        };
        let off = Step::new("profile");
        let mut a = Automation {
            triggers: vec![
                On::Program {
                    program: "steam_.*".into(),
                }
                .into(),
                On::Key {
                    keys: vec!["Escape".into()],
                }
                .into(),
            ],
            conditions: vec![condition("field", Test::Is, "terminal")],
            steps: vec![off.clone(), Step::Mode { lang: "en".into() }],
            // Which profile is on is what a rule decides.
            profiles: vec!["Default".into()],
            ..Automation::default()
        };
        let made = a.rules().unwrap();
        assert_eq!(
            made.rules,
            [Rule {
                program: "steam_.*".into(),
                field: "terminal".into(),
                profile: PROFILE_OFF.into(),
                input_method: "en".into(),
            }]
        );
        assert_eq!(made.key_rules[0].keys, ["Escape"]);
        assert_eq!(made.key_rules[0].field, "terminal");
        assert!(!made.key_rules[0].keep_profile);
        assert_eq!(a.rule_problem(), None);

        // `is` compares literally.
        let program = condition("program", Test::Is, "a.b");
        a.triggers.remove(0);
        a.triggers[0].when.push(program.clone());
        assert_eq!(a.rules().unwrap().key_rules[0].program, "a\\.b");

        let problem = |change: &dyn Fn(&mut Automation)| {
            let mut a = a.clone();
            change(&mut a);
            a.rule_problem()
        };
        assert_eq!(
            problem(&|a| a.steps.push(reply("x"))),
            Some(RuleProblem::OtherBlocks)
        );
        assert_eq!(problem(&|a| a.steps = vec![reply("x")]), None);
        assert_eq!(
            problem(&|a| a.triggers.clear()),
            Some(RuleProblem::NoTrigger)
        );
        assert_eq!(
            problem(&|a| a.triggers.push(On::Panel.into())),
            Some(RuleProblem::OtherTrigger)
        );
        assert_eq!(
            problem(&|a| a.triggers[0].on = On::new("key")),
            Some(RuleProblem::NoKeys)
        );
        assert_eq!(
            problem(&|a| a.conditions.push(program.clone())),
            Some(RuleProblem::TwoPrograms)
        );
        assert_eq!(
            problem(&|a| a.conditions.push(condition("field", Test::Is, "url"))),
            Some(RuleProblem::TwoFields)
        );
        assert_eq!(
            problem(&|a| a.conditions[0].to = " ".into()),
            Some(RuleProblem::EmptyCondition)
        );
        assert_eq!(
            problem(&|a| a.conditions[0].test = Test::IsNot),
            Some(RuleProblem::OtherCondition)
        );
        assert_eq!(
            problem(&|a| a.conditions[0].value = "mode".into()),
            Some(RuleProblem::OtherCondition)
        );
        assert_eq!(
            problem(&|a| {
                a.triggers = vec![On::new("program").into()];
                a.conditions.clear();
            }),
            Some(RuleProblem::NoPlace)
        );
    }
}
