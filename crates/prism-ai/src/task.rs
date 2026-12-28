//! Runs automations: their blocks in order, with the variables they pass
//! on. A model block fills its prompt and sends it to the model it names.

use std::time::Instant;

use prism_config::automation::{self, Automation, Step};
use prism_config::{Config, Model, Output, Profile};
use prism_core::snippet;
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::provider::{ChatRequest, Provider};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct TaskRequest {
    /// The profile whose automations and settings apply. `None` uses the global one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The automation's name. Not needed when `prompt` is set.
    #[serde(default)]
    pub preset: String,
    pub text: String,
    /// A one-off prompt template used instead of the preset's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// Explains the changes from `original` to `text` instead of running anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<String>,
    /// The model to use instead of the ones the blocks name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// What was typed for the block that asks, when it ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    /// Variables it starts with: what was typed with its trigger, and
    /// `program`, `field`, and `mode` where it started.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RunResult {
    pub text: String,
    pub provider: String,
    pub model: String,
    pub elapsed_ms: u64,
    /// How the answer is given. `Output::None` when no reply block ran,
    /// so there is nothing to show or type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show: Option<Output>,
}

/// Guesses the language of `text` from its script. Latin text counts as
/// English only when common English words appear.
pub fn detect_language(text: &str) -> Option<&'static str> {
    let (mut hangul, mut kana, mut han, mut cyrillic, mut latin, mut letters) = (0, 0, 0, 0, 0, 0);
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        letters += 1;
        match c {
            '\u{AC00}'..='\u{D7A3}' | '\u{3131}'..='\u{318E}' => hangul += 1,
            '\u{3040}'..='\u{30FF}' => kana += 1,
            '\u{4E00}'..='\u{9FFF}' => han += 1,
            '\u{0400}'..='\u{04FF}' => cyrillic += 1,
            c if c.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(&c) => latin += 1,
            _ => {}
        }
    }
    if letters == 0 {
        return None;
    }
    let share = |n: usize| n * 10 >= letters * 3;
    if share(hangul) {
        return Some("Korean");
    }
    if kana > 0 && share(kana + han) {
        return Some("Japanese");
    }
    if share(han) {
        return Some("Chinese");
    }
    if share(cyrillic) {
        return Some("Russian");
    }
    if share(latin) {
        const COMMON: [&str; 16] = [
            "the", "and", "is", "are", "to", "of", "a", "in", "it", "you", "i", "that", "this",
            "for", "with", "was",
        ];
        let english = text
            .split(|c: char| !c.is_ascii_alphabetic())
            .any(|w| COMMON.contains(&w.to_ascii_lowercase().as_str()));
        return english.then_some("English");
    }
    None
}

/// Fills `{name}` variables (`{{name}}` in older prompts). The text is
/// appended when the template doesn't name it.
pub fn render(template: &str, values: &[(&str, &str)]) -> String {
    let value = |name: &str| values.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
    let mut out = automation::fill(template, &|name| value(name).map(str::to_string));
    if !automation::mentions(template, automation::TEXT)
        && let Some(text) = value(automation::TEXT)
    {
        out = format!("{}\n\n<text>\n{text}\n</text>", out.trim_end());
    }
    out
}

/// The variables of a run, in the order they were set.
struct Vars {
    all: Vec<(String, String)>,
    /// How many of them every run starts with; the rest were given or made.
    built_in: usize,
}

impl Vars {
    fn new(profile: &Profile, req: &TaskRequest) -> Vars {
        let a = &profile.assistant;
        let language = detect_language(&req.text);
        let now = prism_config::local_time();
        let mut vars = Vars {
            all: Vec::new(),
            built_in: 0,
        };
        vars.set(automation::TEXT, &req.text);
        vars.set("your_language", &a.your_language());
        vars.set("target_language", &a.target_language(language));
        vars.set(
            "language",
            language.unwrap_or("the same language as the text"),
        );
        vars.set("original", req.original.as_deref().unwrap_or_default());
        vars.set("date", &snippet::render("{date}", &now));
        vars.set("time", &snippet::render("{time}", &now));
        for name in ["program", "field", "mode"] {
            vars.set(name, "");
        }
        vars.built_in = vars.all.len();
        for (name, value) in &req.values {
            vars.set(name, value);
        }
        if let Some(instruction) = req.instruction.as_deref().map(str::trim)
            && !instruction.is_empty()
        {
            vars.set(automation::INSTRUCTION, instruction);
        }
        vars
    }

    /// Gives the first block that asks what was typed for it, when it
    /// writes to a variable of another name.
    fn answer(&mut self, automation: &Automation, req: &TaskRequest) {
        if let Some((into, _)) = automation.ask()
            && let Some(instruction) = req.instruction.as_deref().map(str::trim)
            && !instruction.is_empty()
        {
            self.set(into, instruction);
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        let found = self.all.iter().find(|(n, _)| n == name.trim());
        found.map(|(_, v)| v.as_str())
    }

    fn set(&mut self, name: &str, value: &str) {
        let name = name.trim();
        match self.all.iter_mut().find(|(n, _)| n == name) {
            Some(entry) => entry.1 = value.to_string(),
            None => self.all.push((name.to_string(), value.to_string())),
        }
    }

    /// The template with the variables in it, and then `{date:...}`,
    /// `{time:...}`, and `{random:...}` written out. A value is never read
    /// again, so braces in a model's reply stay as they are.
    fn fill(&self, template: &str) -> String {
        const OPEN: char = '\u{E000}';
        const CLOSE: char = '\u{E001}';
        let plain: String = template
            .chars()
            .filter(|c| ![OPEN, CLOSE].contains(c))
            .collect();
        let marked = automation::fill(&plain, &|name| {
            let i = self.all.iter().position(|(n, _)| n == name)?;
            Some(format!("{OPEN}{i}{CLOSE}"))
        });
        let now = prism_config::local_time();
        let written = snippet::render_with(&marked, &now, &mut snippet::system_random);
        let mut out = String::with_capacity(written.len());
        let mut rest = written.as_str();
        while let Some(start) = rest.find(OPEN) {
            out.push_str(&rest[..start]);
            let after = &rest[start + OPEN.len_utf8()..];
            let end = after.find(CLOSE).unwrap_or(after.len());
            if let Some((_, value)) = after[..end]
                .parse::<usize>()
                .ok()
                .and_then(|i| self.all.get(i))
            {
                out.push_str(value);
            }
            rest = after.get(end + CLOSE.len_utf8()..).unwrap_or("");
        }
        out.push_str(rest);
        out
    }

    /// Whether the template names a variable that was given or made in
    /// this run and has a value.
    fn given(&self, template: &str) -> bool {
        self.all[self.built_in..]
            .iter()
            .any(|(name, value)| !value.trim().is_empty() && automation::mentions(template, name))
    }
}

/// What a request runs.
enum Work<'a> {
    /// One prompt: an explanation of changes, or a prompt of the request.
    Prompt(String, Output),
    Automation(&'a Automation),
}

fn work<'a>(profile: &'a Profile, req: &TaskRequest) -> Result<Work<'a>> {
    if req.original.is_some() {
        let prompt = profile.assistant.explain_changes_prompt.clone();
        return Ok(Work::Prompt(prompt, Output::Answer));
    }
    if let Some(prompt) = req.prompt.as_deref().filter(|p| !p.trim().is_empty()) {
        return Ok(Work::Prompt(prompt.to_string(), Output::Replace));
    }
    profile
        .automation(&req.preset)
        .map(Work::Automation)
        .ok_or_else(|| format!("no automation named \"{}\"", req.preset))
}

/// The request a prompt becomes for the profile's models.
fn chat(profile: &Profile, template: &str, vars: &Vars) -> ChatRequest {
    let a = &profile.assistant;
    let mut system = a.system_prompt.trim().to_string();
    if a.structured_output {
        system.push_str(r#" Reply only with JSON of the form {"result": "..."}."#);
    }
    let terms: Vec<&str> = a
        .dictionary
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if !terms.is_empty() {
        system.push_str(&format!(" Never change these terms: {}.", terms.join(", ")));
    }
    let mut user = vars.fill(template);
    if !automation::mentions(template, automation::TEXT) {
        let text = vars.get(automation::TEXT).unwrap_or_default();
        user = format!("{}\n\n<text>\n{text}\n</text>", user.trim_end());
    }
    ChatRequest {
        system,
        user,
        temperature: a.temperature,
        max_tokens: a.max_output_tokens,
        structured: a.structured_output,
    }
}

/// Runs a block that only works on variables. `false` for the other kinds.
fn simple_step(automation: &Automation, step: &Step, vars: &mut Vars) -> Result<bool> {
    match step {
        Step::Set { name, value } => {
            let value = vars.fill(value);
            vars.set(name, &value);
        }
        Step::Date { into, .. } | Step::Time { into, .. } | Step::Random { into, .. } => {
            let now = prism_config::local_time();
            // Its options may come from variables: a length typed with the trigger.
            let written = automation::fill(&step.variable().unwrap_or_default(), &|name| {
                vars.get(name).map(str::to_string)
            });
            let value = snippet::render_with(&written, &now, &mut snippet::system_random);
            vars.set(into, &value);
        }
        // The panel asked before the run; here the answer is only checked.
        Step::Ask { into, .. } => {
            if vars.get(into).is_none_or(|v| v.trim().is_empty()) {
                return Err(format!(
                    "\"{}\" needs an instruction: type one, or pass -i",
                    automation.name
                ));
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// The request of the first model block a run reaches, and how its answer
/// is given. Blocks before it that run commands are skipped.
pub fn build_prompt(config: &Config, req: &TaskRequest) -> Result<(ChatRequest, Output)> {
    let profile = &config.profile_named(req.profile.as_deref());
    let mut vars = Vars::new(profile, req);
    let automation = match work(profile, req)? {
        Work::Prompt(template, output) => return Ok((chat(profile, &template, &vars), output)),
        Work::Automation(automation) => automation,
    };
    vars.answer(automation, req);
    for step in &automation.steps {
        if simple_step(automation, step, &mut vars)? {
            continue;
        }
        if let Step::Ai { prompt, .. } = step {
            return Ok((chat(profile, prompt, &vars), automation.output()));
        }
    }
    Err(format!("\"{}\" asks no model", automation.name))
}

/// The `result` field of a structured reply. Falls back to `None` for models
/// that ignored the format.
pub fn structured_result(raw: &str) -> Option<String> {
    let start = raw.find('{')?;
    let end = raw.rfind('}')?;
    let value: serde_json::Value = serde_json::from_str(raw.get(start..=end)?).ok()?;
    value["result"].as_str().map(str::to_string)
}

/// Decodes as much of the `result` string as has streamed in so far.
pub fn partial_result(raw: &str) -> String {
    let Some(key) = raw.find("\"result\"") else {
        return String::new();
    };
    let rest = raw[key + 8..].trim_start();
    let Some(rest) = rest.strip_prefix(':') else {
        return String::new();
    };
    let Some(body) = rest.trim_start().strip_prefix('"') else {
        return String::new();
    };
    let mut out = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => {
                let decoded = match chars.next() {
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('r') => '\r',
                    Some('b') => '\u{8}',
                    Some('f') => '\u{c}',
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        if hex.len() < 4 {
                            break;
                        }
                        let Ok(code) = u32::from_str_radix(&hex, 16) else {
                            break;
                        };
                        if (0xD800..0xDC00).contains(&code) {
                            // A surrogate pair: wait until the low half arrives.
                            let low: String = chars.by_ref().take(6).collect();
                            let low = low
                                .strip_prefix("\\u")
                                .and_then(|h| u32::from_str_radix(h, 16).ok());
                            match low {
                                Some(low) if (0xDC00..0xE000).contains(&low) => char::from_u32(
                                    0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00),
                                )
                                .unwrap_or('\u{fffd}'),
                                _ => break,
                            }
                        } else {
                            char::from_u32(code).unwrap_or('\u{fffd}')
                        }
                    }
                    Some(other) => other,
                    None => break,
                };
                out.push(decoded);
            }
            c => out.push(c),
        }
    }
    out
}

/// Removes wrappers models sometimes add around the answer.
pub fn clean_output(output_kind: Output, input: &str, output: &str) -> String {
    let answer = output_kind == Output::Answer;
    let mut s = output.trim();
    if let Some(end) = s.find("</think>") {
        s = s[end + "</think>".len()..].trim();
    }
    // The original, then the result after an arrow (teh cat ↵ → the cat).
    if !answer && !input.trim().contains('\n') {
        let arrows = ["→", "->", "=>", "➜", "⇒"];
        fn after<'a>(arrows: &[&str], line: &'a str) -> Option<&'a str> {
            arrows
                .iter()
                .find_map(|a| line.trim_start().strip_prefix(a))
        }
        let arrow = |line| after(&arrows, line);
        if arrow(input).is_none()
            && s.lines().count() > 1
            && let Some(rest) = s.lines().next_back().and_then(arrow)
        {
            s = rest.trim();
        }
    }
    for (open, close) in [
        ("<text>", "</text>"),
        ("<revised>", "</revised>"),
        ("<result>", "</result>"),
    ] {
        s = s.strip_prefix(open).unwrap_or(s).trim();
        s = s.strip_suffix(close).unwrap_or(s).trim();
    }
    if s.starts_with("```") && !input.trim_start().starts_with("```") {
        s = s.trim_start_matches('`');
        s = s.split_once('\n').map(|(_, rest)| rest).unwrap_or(s);
        s = s.trim_end().trim_end_matches('`').trim();
    }
    let quoted = |t: &str| {
        t.len() >= 2
            && [('"', '"'), ('“', '”'), ('\'', '\'')]
                .iter()
                .any(|&(a, b)| t.starts_with(a) && t.ends_with(b))
    };
    if !answer && quoted(s) && !quoted(input.trim()) {
        let mut chars = s.chars();
        chars.next();
        chars.next_back();
        s = chars.as_str();
    }
    let mut out = s.to_string();
    if !answer {
        let lead: String = input.chars().take_while(|c| c.is_whitespace()).collect();
        let trail: String = {
            let rev: String = input
                .chars()
                .rev()
                .take_while(|c| c.is_whitespace())
                .collect();
            rev.chars().rev().collect()
        };
        out = format!("{lead}{out}{trail}");
    }
    out
}

/// The model a request's first model block goes to.
pub fn model_for(config: &Config, req: &TaskRequest) -> Result<Model> {
    let profile = &config.profile_named(req.profile.as_deref());
    let named = profile.automation(&req.preset).and_then(|a| {
        a.steps.iter().find_map(|step| match step {
            Step::Ai { model, .. } => Some(model.as_str()),
            _ => None,
        })
    });
    config.resolve_model(&route(profile, req, named.unwrap_or_default()))
}

fn route(profile: &Profile, req: &TaskRequest, model: &str) -> String {
    req.route
        .clone()
        .filter(|r| !r.trim().is_empty())
        .unwrap_or_else(|| profile.route_for(model))
}

/// Builds the client for a local model. `local_url` starts or reuses the
/// local server for a model file and returns its base URL.
pub fn provider_for(
    model: &Model,
    local_url: &mut dyn FnMut(&str) -> Result<String>,
) -> Result<Provider> {
    if model.model.trim().is_empty() {
        return Err(format!(
            "{}: no model file chosen. Pick one in Settings → Models.",
            model.name
        ));
    }
    Ok(Provider {
        base_url: local_url(model.model.trim())?,
        model: model.model.trim().to_string(),
    })
}

/// Runs a command block with the text on stdin. Variables in it reach
/// the shell as arguments (`prism_core::snippet::command_script`).
fn run_command(step: &Step, vars: &Vars) -> Result<String> {
    let Step::Command {
        command,
        my_shell,
        root,
        timeout,
        into,
    } = step
    else {
        return Ok(String::new());
    };
    let plain = |e: String| e.trim_start_matches("Prism: ").to_string();
    let shell = match my_shell {
        true => prism_config::exec::my_shell().map_err(plain)?,
        false => snippet::Shell::default(),
    };
    let (script, args) = snippet::command_script(
        command,
        &shell,
        &vars.all,
        &prism_config::local_time(),
        &mut snippet::system_random,
    );
    let run = snippet::Run {
        script,
        shell,
        args,
        root: *root,
        ..Default::default()
    };
    let job = prism_config::exec::Job {
        argv: run.argv(),
        stdin: vars.get(automation::TEXT),
        capture: !into.trim().is_empty(),
        root: *root,
        timeout: *timeout,
    };
    prism_config::exec::run(&job).map_err(plain)
}

/// What a model answered, with the names of its provider and model.
struct Answer {
    text: String,
    provider: String,
    model: String,
}

/// Sends one prompt to a model, streaming deltas to `on_delta`.
#[allow(clippy::too_many_arguments)]
fn ask_model(
    config: &Config,
    profile: &Profile,
    route: &str,
    template: &str,
    vars: &Vars,
    output: Output,
    local_url: &mut dyn FnMut(&str) -> Result<String>,
    on_delta: &mut dyn FnMut(&str) -> bool,
) -> Result<Answer> {
    let text = vars.get(automation::TEXT).unwrap_or_default();
    // What was asked or typed may stand in for the text (write a short reply).
    if text.trim().is_empty() && !vars.given(template) {
        return Err("no text".into());
    }
    let limit = profile.assistant.max_input_chars;
    if text.chars().count() > limit {
        return Err(format!("text is longer than {limit} characters"));
    }
    let model = config.resolve_model(route)?;
    let prompt = chat(profile, template, vars);
    let provider = provider_for(&model, local_url)?;
    let raw = if prompt.structured {
        // Stream the decoded result, not the JSON around it.
        let mut shown = 0;
        let mut raw = String::new();
        provider.complete(&prompt, &mut |delta| {
            raw.push_str(delta);
            let decoded = partial_result(&raw);
            let fresh: String = decoded.chars().skip(shown).collect();
            shown += fresh.chars().count();
            fresh.is_empty() || on_delta(&fresh)
        })?
    } else {
        provider.complete(&prompt, on_delta)?
    };
    let reply = if prompt.structured {
        structured_result(&raw).unwrap_or(raw)
    } else {
        raw
    };
    Ok(Answer {
        text: clean_output(output, text, &reply),
        provider: model.name,
        model: provider.model,
    })
}

/// Runs a task end to end, streaming deltas to `on_delta`: an automation's
/// blocks in order, up to its first reply.
pub fn run(
    config: &Config,
    req: &TaskRequest,
    local_url: &mut dyn FnMut(&str) -> Result<String>,
    on_delta: &mut dyn FnMut(&str) -> bool,
) -> Result<RunResult> {
    let started = Instant::now();
    let profile = &config.profile_named(req.profile.as_deref());
    let mut vars = Vars::new(profile, req);
    let mut used = (String::new(), String::new());
    let done = |text: String, show: Output, used: (String, String)| RunResult {
        text,
        provider: used.0,
        model: used.1,
        elapsed_ms: started.elapsed().as_millis() as u64,
        show: Some(show),
    };
    let automation = match work(profile, req)? {
        Work::Prompt(template, output) => {
            let route = route(profile, req, "");
            let answer = ask_model(
                config, profile, &route, &template, &vars, output, local_url, on_delta,
            )?;
            return Ok(done(answer.text, output, (answer.provider, answer.model)));
        }
        // The addon does it; there is nothing to run or to give.
        Work::Automation(a) if a.stands_alone() => {
            return Ok(done(String::new(), Output::None, used));
        }
        Work::Automation(automation) => automation,
    };
    vars.answer(automation, req);
    let output = automation.output();
    for (i, step) in automation.steps.iter().enumerate() {
        if simple_step(automation, step, &mut vars)? {
            continue;
        }
        match step {
            Step::Ai {
                prompt,
                model,
                into,
            } => {
                // Only an answer that is given back as it comes is shown
                // while it is written.
                let shown = matches!(
                    automation.steps.get(i + 1),
                    Some(Step::Reply { text, .. }) if text.trim() == format!("{{{}}}", into.trim())
                );
                let mut quiet = |_: &str| true;
                let route = route(profile, req, model);
                let answer = ask_model(
                    config,
                    profile,
                    &route,
                    prompt,
                    &vars,
                    output,
                    local_url,
                    if shown { &mut *on_delta } else { &mut quiet },
                )?;
                vars.set(into, &answer.text);
                used = (answer.provider, answer.model);
            }
            Step::Command { into, .. } => {
                let out = run_command(step, &vars)?;
                if !into.trim().is_empty() {
                    vars.set(into, &out);
                }
                if used.0.is_empty() {
                    used.0 = "command".into();
                }
            }
            Step::OnlyIf(condition) => {
                let value = vars.get(&condition.value).unwrap_or_default();
                if !condition.holds(value, &vars.fill(&condition.to)) {
                    return Ok(done(String::new(), Output::None, used));
                }
            }
            Step::Reply { .. } | Step::Note { .. } => {
                if let Some((text, show)) = step.answer() {
                    return Ok(done(vars.fill(text), show, used));
                }
            }
            _ => {}
        }
    }
    Ok(done(String::new(), Output::None, used))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_languages() {
        assert_eq!(detect_language("안녕하세요 world"), Some("Korean"));
        assert_eq!(detect_language("今日はいい天気ですね"), Some("Japanese"));
        assert_eq!(detect_language("Hello, how are you?"), Some("English"));
        assert_eq!(detect_language("Hola amigo, ¿qué tal?"), None);
    }

    #[test]
    fn cleans_model_output() {
        let r = Output::Replace;
        assert_eq!(
            clean_output(r, "teh cat", "<text>\nthe cat\n</text>"),
            "the cat"
        );
        assert_eq!(clean_output(r, "teh cat\n", "\"the cat\""), "the cat\n");
        assert_eq!(clean_output(r, "x", "<think>hmm</think>y"), "y");
        // The original and an arrow before the result.
        assert_eq!(
            clean_output(
                r,
                "맞춤 법을 교정해준 다던 가",
                "맞춤법을 교정해준다던 가\n→ 맞춤법을 교정해 준다던가"
            ),
            "맞춤법을 교정해 준다던가"
        );
        assert_eq!(clean_output(r, "a -> b", "a -> c"), "a -> c");
    }

    #[test]
    fn reads_structured_results() {
        assert_eq!(
            structured_result(r#"{"result": "I have an apple."}"#).as_deref(),
            Some("I have an apple.")
        );
        assert_eq!(structured_result("plain text"), None);
        assert_eq!(partial_result(r#"{"result": "Hel"#), "Hel");
        assert_eq!(partial_result(r#"{"result":"a\nb\u00e9"#), "a\nbé");
        assert_eq!(partial_result(r#"{"result":"x\"#), "x");
        assert_eq!(partial_result(r#"{"result":"\ud83d\ude00!"}"#), "😀!");
        assert_eq!(partial_result(r#"{"res"#), "");
    }

    #[test]
    fn renders_templates() {
        assert_eq!(render("Fix: {{text}}", &[("text", "abc")]), "Fix: abc");
        assert_eq!(
            render("Summarize.", &[("text", "abc")]),
            "Summarize.\n\n<text>\nabc\n</text>"
        );
    }

    #[test]
    fn a_preset_with_an_instruction_needs_one() {
        let config = Config::default();
        let mut req = TaskRequest {
            preset: "instruction".into(),
            text: "teh text".into(),
            ..Default::default()
        };
        assert!(build_prompt(&config, &req).is_err());
        req.instruction = Some("  fix the spelling ".into());
        let (chat, output) = build_prompt(&config, &req).unwrap();
        assert!(
            chat.user.contains("instruction: fix the spelling\n"),
            "{}",
            chat.user
        );
        assert!(chat.user.contains("teh text"));
        assert_eq!(output, Output::Diff);
    }

    #[test]
    fn command_presets_run_without_a_model() {
        let mut config = Config::parse(
            "[[profiles]]\nname = \"Default\"\n[[profiles.presets]]\nname = \"Shout\"\n\
             command = \"tr a-z A-Z; printf ' %s' {instruction} {who}\"\noutput = \"replace\"\n",
        )
        .unwrap();
        let mut req = TaskRequest {
            preset: "shout".into(),
            text: "hi there\n".into(),
            ..Default::default()
        };
        // {instruction} in the command asks for one.
        assert!(run(&config, &req, &mut |_| unreachable!(), &mut |_| true).is_err());
        req.instruction = Some("now".into());
        req.values = vec![("who".into(), "$(id)".into())];
        let done = run(&config, &req, &mut |_| unreachable!(), &mut |_| true).unwrap();
        assert_eq!(done.text, "HI THERE\n now $(id)");
        // Values fill prompts the same way.
        req.values = vec![("tone".into(), "dry".into())];
        req.preset = "instruction".into();
        req.text.clear();
        config.profiles[0].automations = prism_config::default_automations();
        let mut automations = config.profiles[0].automations.iter_mut();
        let asks = automations.find(|a| a.name == "Instruction").unwrap();
        for step in &mut asks.steps {
            if let Step::Ai { prompt, .. } = step {
                prompt.push_str(" Tone: {{tone}}.");
            }
        }
        let (chat, _) = build_prompt(&config, &req).unwrap();
        assert!(chat.user.contains("Tone: dry."), "{}", chat.user);
    }

    fn automation(blocks: &str) -> Config {
        Config::parse(&format!(
            "[[profiles]]\nname = \"Default\"\n[[profiles.automations]]\nname = \"Test\"\n{blocks}"
        ))
        .unwrap()
    }

    fn run_test(config: &Config, text: &str, values: &[(&str, &str)]) -> RunResult {
        let req = TaskRequest {
            preset: "test".into(),
            text: text.into(),
            values: values
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect(),
            ..Default::default()
        };
        run(config, &req, &mut |_| unreachable!(), &mut |_| true).unwrap()
    }

    #[test]
    fn blocks_pass_variables_on() {
        let config = automation(
            r#"
[[profiles.automations.steps]]
do = "set"
name = "greeting"
value = "Hello, {who}"
[[profiles.automations.steps]]
do = "command"
command = "printf '%s!' {greeting}; cat"
into = "out"
[[profiles.automations.steps]]
do = "date"
format = "yyyy"
into = "year"
[[profiles.automations.steps]]
do = "random"
options = "4 digits"
into = "code"
[[profiles.automations.steps]]
do = "random"
options = "{n} digits"
into = "short"
[[profiles.automations.steps]]
do = "reply"
text = "{out} {year} {code} {code} {unknown} {short}"
show = "insert"
"#,
        );
        let done = run_test(&config, " tail", &[("who", "$(id) {year}"), ("n", "6")]);
        assert_eq!(done.show, Some(Output::Insert));
        let words: Vec<&str> = done.text.split(' ').collect();
        // A value is text: never shell code, and never read as variables.
        assert_eq!(words[..3], ["Hello,", "$(id)", "{year}!"]);
        assert_eq!(words[3], "tail");
        assert!(
            words[4].len() == 4 && words[4].starts_with("20"),
            "{done:?}"
        );
        // A variable keeps its value however often it is read.
        assert!(words[5].len() == 4 && words[5] == words[6], "{done:?}");
        assert_eq!(words[7], "{unknown}");
        assert!(
            words[8].len() == 6 && words[8].parse::<u32>().is_ok(),
            "{done:?}"
        );
    }

    #[test]
    fn a_condition_that_fails_ends_the_run() {
        let config = automation(
            r#"
[[profiles.automations.steps]]
do = "only_if"
value = "program"
test = "is"
to = "foot"
[[profiles.automations.steps]]
do = "reply"
text = "in {program}"
show = "insert"
"#,
        );
        let done = run_test(&config, "", &[("program", "kitty")]);
        assert_eq!((done.text.as_str(), done.show), ("", Some(Output::None)));
        let done = run_test(&config, "", &[("program", "Foot")]);
        assert_eq!(done.text, "in Foot");
    }

    #[test]
    fn a_command_can_run_in_the_login_shell() {
        // Written so that every shell reads it the same.
        let step = |my_shell| Step::Command {
            command: "printf '%s' {x}".into(),
            my_shell,
            root: false,
            timeout: 30,
            into: "result".into(),
        };
        let vars = Vars {
            all: vec![("x".into(), "-h $(id) 'a'".into())],
            built_in: 0,
        };
        for mine in [false, true] {
            let ran = run_command(&step(mine), &vars);
            match prism_config::exec::my_shell() {
                Err(why) if mine => assert!(why.contains(&ran.unwrap_err())),
                _ => assert_eq!(ran.unwrap(), "-h $(id) 'a'"),
            }
        }
    }

    #[test]
    fn a_note_ends_the_run() {
        let mut config = Config::default();
        let note = |text: &str| Step::Note { text: text.into() };
        config.profiles[0].automations = vec![prism_config::Automation {
            name: "test".into(),
            steps: vec![note("in {program}"), note("never")],
            ..Default::default()
        }];
        let done = run_test(&config, "", &[("program", "Foot")]);
        assert_eq!(
            (done.text.as_str(), done.show),
            ("in Foot", Some(Output::Note))
        );
    }

    #[test]
    fn the_palette_gives_nothing_when_run() {
        let mut config = Config::default();
        config.profiles[0].automations = vec![prism_config::automation::palette_automation("F9")];
        let req = TaskRequest {
            preset: "Palette".into(),
            text: "keep".into(),
            ..Default::default()
        };
        let go =
            |config: &Config| run(config, &req, &mut |_| unreachable!(), &mut |_| true).unwrap();
        let done = go(&config);
        assert_eq!((done.text.as_str(), done.show), ("", Some(Output::None)));
        // It stands alone, whatever blocks a file puts next to it.
        let reply = Step::Reply {
            text: "never".into(),
            show: Output::Insert,
        };
        config.profiles[0].automations[0].steps.insert(0, reply);
        assert_eq!(go(&config).show, Some(Output::None));
    }

    /// A stand-in for the local server that answers one request; its URL.
    fn server(answer: &str) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let delta = serde_json::json!({ "choices": [{ "delta": { "content": answer } }] });
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buf = [0; 4096];
            // Up to the end of the JSON body, whose length is in the header.
            loop {
                let n = stream.read(&mut buf).unwrap();
                request.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&request).to_lowercase();
                let length = text
                    .split_once("content-length:")
                    .and_then(|(_, rest)| rest.lines().next()?.trim().parse::<usize>().ok());
                let body = text.find("\r\n\r\n").map(|at| at + 4);
                if n == 0 || matches!((length, body), (Some(l), Some(b)) if request.len() >= b + l)
                {
                    break;
                }
            }
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n\
                 data: {delta}\n\ndata: [DONE]\n\n"
            );
        });
        url
    }

    #[test]
    fn a_model_block_needs_text_or_something_given() {
        let mut config = automation(
            r#"
[[profiles.automations.steps]]
do = "ai"
prompt = "Write about {topic}."
into = "draft"
[[profiles.automations.steps]]
do = "reply"
text = "Draft: {draft}"
show = "answer"
"#,
        );
        config.models.push(Model::new("small.gguf"));
        let mut req = TaskRequest {
            preset: "test".into(),
            ..Default::default()
        };
        let go = |req: &TaskRequest| {
            let mut deltas = 0;
            let done = run(
                &config,
                req,
                &mut |_| Ok(server(r#"{"result": "written"}"#)),
                &mut |_| {
                    deltas += 1;
                    true
                },
            );
            (done, deltas)
        };
        assert_eq!(go(&req).0.unwrap_err(), "no text");
        req.values = vec![("topic".into(), "tea".into())];
        let (done, deltas) = go(&req);
        let done = done.unwrap();
        assert_eq!(done.text, "Draft: written");
        assert_eq!(done.show, Some(Output::Answer));
        // The answer is not given back as it comes, so nothing streams.
        assert_eq!(deltas, 0);
    }

    #[test]
    fn what_was_typed_answers_the_block_that_asks() {
        let mut config = Config::default();
        config.profiles[0].automations = vec![Automation {
            name: "test".into(),
            steps: vec![
                Step::Ask {
                    into: "topic".into(),
                    hint: String::new(),
                },
                Step::Reply {
                    text: "About {topic}".into(),
                    show: Output::Insert,
                },
            ],
            ..Default::default()
        }];
        let mut req = TaskRequest {
            preset: "test".into(),
            ..Default::default()
        };
        let go = |req: &TaskRequest| run(&config, req, &mut |_| unreachable!(), &mut |_| true);
        assert!(go(&req).is_err());
        req.instruction = Some("tea".into());
        assert_eq!(go(&req).unwrap().text, "About tea");
    }

    #[test]
    fn translates_into_your_language() {
        let mut config = Config::default();
        config.profiles[0].assistant.language = "ko".into();
        let req = TaskRequest {
            preset: "to korean".into(),
            text: "Hello, how are you?".into(),
            ..Default::default()
        };
        let (chat, output) = build_prompt(&config, &req).unwrap();
        assert!(chat.user.contains("into Korean"), "{}", chat.user);
        assert!(chat.user.contains("Hello, how are you?"));
        assert_eq!(output, Output::Replace);
        // Presets written for {{target_language}} still work.
        let req = TaskRequest {
            prompt: Some("Translate into {{target_language}}: {{text}}".into()),
            text: "Hello, how are you?".into(),
            ..Default::default()
        };
        let (chat, _) = build_prompt(&config, &req).unwrap();
        assert!(chat.user.contains("into Korean"), "{}", chat.user);
    }

    #[test]
    fn an_older_files_cli_tool_runs_as_a_command() {
        let prompt = "Say \"it's\" `twice`,\nthen $HOME \\ {who}:\n<text>\n{text}\n</text>";
        for tool in ["printf %s {prompt}", "cat"] {
            let config = Config::parse(&format!(
                "[[models]]\nname = \"Tool\"\nkind = \"command\"\ncommand = \"{tool}\"\n\
                 [[profiles]]\nname = \"Default\"\n[[profiles.automations]]\nname = \"Test\"\n\
                 [[profiles.automations.steps]]\ndo = \"ai\"\nprompt = {}\n\
                 [[profiles.automations.steps]]\ndo = \"reply\"\n",
                serde_json::to_string(prompt).unwrap()
            ))
            .unwrap();
            let text = "a 'b' \"c\" $(id) {date}\n%s";
            let done = run_test(&config, text, &[("who", "$(id)")]);
            let want = prompt.replace("{who}", "$(id)").replace("{text}", text);
            assert_eq!(
                done.text,
                format!("{want}\n\nReply with only the result, nothing else.")
            );
            assert_eq!(done.show, Some(Output::Replace));
        }
    }

    #[test]
    fn without_a_model_the_error_says_what_to_do() {
        let config = Config::default();
        for req in [
            TaskRequest {
                preset: "grammar".into(),
                ..Default::default()
            },
            TaskRequest {
                original: Some("teh".into()),
                ..Default::default()
            },
        ] {
            let req = TaskRequest {
                text: "the".into(),
                ..req
            };
            let err = run(&config, &req, &mut |_| unreachable!(), &mut |_| true).unwrap_err();
            assert!(err.contains("add a local model"), "{err}");
        }
    }

    #[test]
    fn local_models_need_a_file() {
        let mut config = Config::default();
        config.models.push(Model {
            name: "Gemma".into(),
            model: String::new(),
        });
        let req = TaskRequest {
            preset: "grammar".into(),
            text: "x".into(),
            route: Some("Gemma".into()),
            ..Default::default()
        };
        let mut no_local = |_: &str| -> Result<String> { Err("no".into()) };
        let model = model_for(&config, &req).unwrap();
        let err = provider_for(&model, &mut no_local).unwrap_err();
        assert!(err.contains("no model file chosen"), "{err}");
    }
}
