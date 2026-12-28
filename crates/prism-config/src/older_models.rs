//! Models as older files hold them. CLI tools (`vibe -p {prompt}`) were
//! models once; a command block runs them now, so a model block that used
//! one becomes the blocks that do the same.

use serde::Deserialize;

use crate::automation::{Automation, BUILT_IN, Condition, Step, TEXT, Test, fill, mentions};
use crate::{Assistant, DEFAULT_SYSTEM_PROMPT, split_route};

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    #[default]
    Local,
    /// A CLI tool.
    Command,
    /// A cloud API, or a tool without a command: blocks that name one use
    /// the default model.
    #[serde(other)]
    Removed,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct OlderModel {
    pub name: String,
    pub kind: Kind,
    pub model: String,
    /// A tool's command line, which ran without a shell. Its `{prompt}`,
    /// `{system}`, and `{user}` were replaced; without one, the prompt went
    /// to its standard input.
    pub command: String,
}

/// Seconds a tool could take.
const TIMEOUT: u32 = 300;

const RESULT_ONLY: &str = "Reply with only the result, nothing else.";

/// The CLI tool a block's model names, if it is one.
fn tool<'a>(models: &'a [OlderModel], route: &str) -> Option<&'a OlderModel> {
    let route = route.trim();
    let named = |m: &&OlderModel| m.name.trim().eq_ignore_ascii_case(route);
    let found = if route.is_empty() {
        models.first()
    } else {
        models.iter().find(named).or_else(|| {
            let any = split_route(route).0 == "command";
            models.iter().find(|m| any && m.kind == Kind::Command)
        })
    };
    found.filter(|m| m.kind == Kind::Command)
}

pub(crate) fn is_tool(models: &[OlderModel], route: &str) -> bool {
    !route.trim().is_empty() && tool(models, route).is_some()
}

/// Puts the blocks that run a CLI tool in place of the model blocks that
/// used one as their model.
pub(crate) fn tools_to_commands(a: &mut Automation, assistant: &Assistant, models: &[OlderModel]) {
    let mut at = 0;
    while at < a.steps.len() {
        let blocks = match &a.steps[at] {
            Step::Ai {
                prompt,
                model,
                into,
            } => {
                let route = Some(model.trim()).filter(|m| !m.is_empty());
                let route = route.unwrap_or(&assistant.default_route);
                tool(models, route)
                    .map(|tool| command_blocks(a, at, assistant, &tool.command, prompt, into))
            }
            _ => None,
        };
        let count = blocks.as_ref().map_or(1, Vec::len);
        if let Some(blocks) = blocks {
            a.steps.splice(at..=at, blocks);
        }
        at += count;
    }
}

fn command_blocks(
    a: &Automation,
    at: usize,
    assistant: &Assistant,
    template: &str,
    prompt: &str,
    into: &str,
) -> Vec<Step> {
    let mut blocks = Vec::new();
    // A model block didn't run without a text to work on.
    let guard = Step::OnlyIf(Condition {
        value: TEXT.into(),
        test: Test::NotEmpty,
        to: String::new(),
    });
    if a.asks_about_text(at) && !a.steps[..at].contains(&guard) {
        blocks.push(guard);
    }
    let terms: Vec<&str> = (assistant.dictionary.iter())
        .map(|term| term.trim())
        .filter(|term| !term.is_empty())
        .collect();
    let mut system = assistant.system_prompt.trim().to_string();
    let own_system = mentions(template, "system");
    if !own_system && system == DEFAULT_SYSTEM_PROMPT {
        system.clear();
    }
    if !terms.is_empty() {
        system.push_str(&format!(" Never change these terms: {}.", terms.join(", ")));
    }
    let system = system.trim();
    let mut value = prompt.trim_end().to_string();
    if !mentions(prompt, TEXT) {
        value.push_str("\n\n<text>\n{text}\n</text>");
    }
    value.push_str(&format!("\n\n{RESULT_ONLY}"));
    let system_name = unused(a, "system");
    if own_system {
        blocks.push(Step::Set {
            name: system_name.clone(),
            value: system.to_string(),
        });
    } else if !system.is_empty() {
        value = format!("{system}\n\n{value}");
    }
    let name = unused(a, "prompt");
    blocks.push(Step::Set {
        name: name.clone(),
        value,
    });
    blocks.push(Step::Command {
        command: command_line(template, &name, &system_name),
        my_shell: false,
        root: false,
        timeout: TIMEOUT,
        into: into.to_string(),
    });
    blocks
}

/// `base`, or `base2`, `base3`, …: a variable no block writes or reads and
/// nothing typed is called.
fn unused(a: &Automation, base: &str) -> String {
    let made = a.variables(a.steps.len());
    let templates: Vec<&str> = a.steps.iter().flat_map(Step::templates).collect();
    let free = |name: &String| {
        !BUILT_IN.contains(&name.as_str())
            && !made.contains(name)
            && !templates.iter().any(|t| mentions(t, name))
    };
    let more = (2..).map(|n| format!("{base}{n}"));
    std::iter::once(base.to_string())
        .chain(more)
        .find(free)
        .unwrap_or_default()
}

/// The shell command that runs a tool as its template did: each argument
/// quoted where the shell would read something into it.
fn command_line(template: &str, prompt: &str, system: &str) -> String {
    let named = |text: &str| {
        fill(text, &|name| match name {
            "prompt" | "user" => Some(format!("{{{prompt}}}")),
            "system" => Some(format!("{{{system}}}")),
            _ => None,
        })
    };
    let word = |arg: String| {
        let filled = named(&arg);
        let rest = fill(&arg, &|name| {
            ["prompt", "user", "system"]
                .contains(&name)
                .then(String::new)
        });
        let plain = |c: char| c.is_alphanumeric() || "-_./:=@%+,".contains(c);
        if !filled.is_empty() && rest.chars().all(plain) {
            filled
        } else {
            format!("'{}'", filled.replace('\'', r"'\''"))
        }
    };
    let command: Vec<String> = arguments(template).into_iter().map(word).collect();
    let command = command.join(" ");
    let placeholders = ["{prompt}", "{user}", "{system}"];
    let takes_prompt = placeholders.iter().any(|name| template.contains(name));
    if takes_prompt {
        // A command block has the text on its input, which some tools add
        // to the prompt.
        format!("{command} < /dev/null")
    } else {
        format!("printf '%s' {{{prompt}}} | {command}")
    }
}

/// Splits a template at spaces; quotes keep spaces inside one argument.
fn arguments(template: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current: Option<String> = None;
    let mut quote = None;
    for c in template.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '\'' | '"') => {
                quote = Some(c);
                current.get_or_insert_default();
            }
            (None, c) if c.is_whitespace() => args.extend(current.take()),
            (_, c) => current.get_or_insert_default().push(c),
        }
    }
    args.extend(current);
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tools_command_line_keeps_its_arguments() {
        let line = |template: &str| command_line(template, "prompt", "system");
        assert_eq!(line("vibe -p {prompt}"), "vibe -p {prompt} < /dev/null");
        assert_eq!(
            line("codex  exec --x='a b' \"it's\" ''"),
            r"printf '%s' {prompt} | codex exec '--x=a b' 'it'\''s' ''"
        );
        assert_eq!(
            line("t --s={system} '$HOME {user}' ~/x"),
            "t --s={system} '$HOME {prompt}' '~/x' < /dev/null"
        );
        assert_eq!(
            command_line("t {user}", "prompt2", "system"),
            "t {prompt2} < /dev/null"
        );
    }
}
