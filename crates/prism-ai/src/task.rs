//! Presets: a prompt template filled with the text, then sent to the
//! provider the preset is routed to.

use std::time::Instant;

use prism_config::{Config, Model, ModelKind, Output, Preset};
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::provider::{ChatRequest, Provider};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct TaskRequest {
    /// The profile whose presets and settings apply. `None` uses the global one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Preset name. Not needed when `prompt` is set.
    #[serde(default)]
    pub preset: String,
    pub text: String,
    /// A one-off prompt template used instead of the preset's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// Explains the changes from `original` to `text` instead of running the preset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<String>,
    /// Overrides the preset's `provider[:model]` route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// What `{{instruction}}` stands for, typed when the preset ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    /// Values for other placeholders of the same names, typed for a
    /// snippet that runs the preset.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RunResult {
    pub text: String,
    pub provider: String,
    pub model: String,
    pub elapsed_ms: u64,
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

/// Fills `{{name}}` placeholders. The text is appended when the template has no `{{text}}`.
pub fn render(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (name, value) in values {
        out = out.replace(&format!("{{{{{name}}}}}"), value);
    }
    if !template.contains("{{text}}")
        && let Some((_, text)) = values.iter().find(|(n, _)| *n == "text")
    {
        out = format!("{}\n\n<text>\n{text}\n</text>", out.trim_end());
    }
    out
}

/// Builds the request for a preset and tells how to show the result.
pub fn build_prompt(config: &Config, req: &TaskRequest) -> Result<(ChatRequest, Output)> {
    let profile = config.profile_named(req.profile.as_deref());
    let a = &profile.assistant;
    let language = detect_language(&req.text);
    let yours = a.your_language();
    let target = a.target_language(language);
    let language = language
        .unwrap_or("the same language as the text")
        .to_string();
    let original = req.original.clone().unwrap_or_default();
    let instruction = req.instruction.as_deref().unwrap_or_default().trim();
    let mut values = vec![
        ("instruction", instruction),
        ("text", req.text.as_str()),
        ("language", language.as_str()),
        ("your_language", yours.as_str()),
        ("target_language", target.as_str()),
        ("original", original.as_str()),
    ];
    values.extend(req.values.iter().map(|(n, v)| (n.as_str(), v.as_str())));
    let (template, output) = if req.original.is_some() {
        (a.explain_changes_prompt.clone(), Output::Answer)
    } else if let Some(prompt) = req.prompt.as_deref().filter(|p| !p.trim().is_empty()) {
        (prompt.to_string(), Output::Replace)
    } else {
        let preset = profile
            .preset(&req.preset)
            .ok_or_else(|| format!("no preset named \"{}\"", req.preset))?;
        if preset.asks_instruction() && instruction.is_empty() {
            return Err(format!(
                "the preset \"{}\" needs an instruction: type one, or pass -i",
                preset.name
            ));
        }
        (preset.prompt.clone(), preset.output)
    };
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
    Ok((
        ChatRequest {
            system,
            user: render(&template, &values),
            temperature: a.temperature,
            max_tokens: a.max_output_tokens,
            structured: a.structured_output,
        },
        output,
    ))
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

/// Asks a command-line tool to mark its result.
const RESULT_TAGS: &str = " Write your whole reply between <result> and </result>, with nothing \
    before or after: never the original text, an arrow, or a comment.";

/// What a tool wrote between `<result>` and `</result>`, the last such pair.
/// `None` for a tool that ignored the tags.
pub fn tagged_result(raw: &str) -> Option<String> {
    let start = raw.rfind("<result>")? + "<result>".len();
    let body = &raw[start..];
    let body = body.find("</result>").map_or(body, |end| &body[..end]);
    Some(body.trim().to_string())
}

/// As much of the tagged result as has come in so far, without the start
/// of a closing tag.
pub fn tagged_partial(raw: &str) -> String {
    let Some(start) = raw.rfind("<result>") else {
        return String::new();
    };
    let body = raw[start + "<result>".len()..].trim_start();
    if let Some(end) = body.find("</result>") {
        return body[..end].trim_end().to_string();
    }
    let close = "</result>";
    let cut = (1..close.len())
        .rev()
        .find(|&n| body.ends_with(&close[..n]))
        .unwrap_or(0);
    body[..body.len() - cut].to_string()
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

/// The model a request goes to.
pub fn model_for(config: &Config, req: &TaskRequest) -> Result<Model> {
    let route = req
        .route
        .clone()
        .filter(|r| !r.trim().is_empty())
        .unwrap_or_else(|| {
            let profile = config.profile_named(req.profile.as_deref());
            profile.route_for(profile.preset(&req.preset))
        });
    config.resolve_model(&route)
}

/// Builds the client for a local model. `local_url` starts or reuses the
/// local server for a model file and returns its base URL.
pub fn provider_for(
    model: &Model,
    local_url: &mut dyn FnMut(&str) -> Result<String>,
) -> Result<Provider> {
    if model.kind != ModelKind::Local {
        return Err(format!("{}: not a local model", model.name));
    }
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

/// The preset of a request when it runs a command.
fn command_preset(config: &Config, req: &TaskRequest) -> Option<Preset> {
    if req.prompt.is_some() || req.original.is_some() {
        return None;
    }
    config
        .profile_named(req.profile.as_deref())
        .preset(&req.preset)
        .filter(|p| p.runs_command())
        .cloned()
}

/// Runs a preset's command with the text on stdin. Its placeholders reach
/// the shell as arguments (`prism_core::snippet::command_script`).
fn run_command(preset: &Preset, req: &TaskRequest) -> Result<RunResult> {
    let instruction = req.instruction.as_deref().unwrap_or_default().trim();
    if preset.asks_instruction() && instruction.is_empty() {
        return Err(format!(
            "the preset \"{}\" needs an instruction: type one, or pass -i",
            preset.name
        ));
    }
    let started = Instant::now();
    let mut values = vec![
        ("text".to_string(), req.text.clone()),
        ("instruction".to_string(), instruction.to_string()),
    ];
    values.extend(req.values.iter().cloned());
    let (script, args) = prism_core::snippet::command_script(
        &preset.command,
        &values,
        &prism_config::local_time(),
        &mut prism_core::snippet::system_random,
    );
    let run = prism_core::snippet::Run {
        script,
        args,
        root: preset.root,
        ..Default::default()
    };
    let job = prism_config::exec::Job {
        argv: run.argv(),
        stdin: Some(&req.text),
        capture: preset.output != Output::None,
        root: preset.root,
        timeout: preset.timeout,
    };
    let text =
        prism_config::exec::run(&job).map_err(|e| e.trim_start_matches("Prism: ").to_string())?;
    Ok(RunResult {
        text,
        provider: "command".into(),
        model: String::new(),
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

/// Runs a task end to end, streaming deltas to `on_delta`.
pub fn run(
    config: &Config,
    req: &TaskRequest,
    local_url: &mut dyn FnMut(&str) -> Result<String>,
    on_delta: &mut dyn FnMut(&str) -> bool,
) -> Result<RunResult> {
    if let Some(preset) = command_preset(config, req) {
        return run_command(&preset, req);
    }
    // An instruction alone may ask for new text (write a short reply).
    let instructed = req
        .instruction
        .as_deref()
        .is_some_and(|i| !i.trim().is_empty());
    if req.text.trim().is_empty() && !instructed {
        return Err("no text".into());
    }
    let limit = config
        .profile_named(req.profile.as_deref())
        .assistant
        .max_input_chars;
    if req.text.chars().count() > limit {
        return Err(format!("text is longer than {limit} characters"));
    }
    let started = Instant::now();
    let model = model_for(config, req)?;
    if model.kind == ModelKind::Command {
        // A command-line tool can't be held to a JSON shape.
        let mut plain = config.clone();
        for p in &mut plain.profiles {
            p.assistant.structured_output = false;
        }
        let (mut prompt, output) = build_prompt(&plain, req)?;
        // Tags mark the result instead, so that what a tool writes around
        // it (the original, an arrow, a note) is left out.
        prompt.system.push_str(RESULT_TAGS);
        let mut raw = String::new();
        let mut shown = 0;
        let text = crate::command::complete(&model.command, &prompt, &mut |delta| {
            raw.push_str(delta);
            let visible = tagged_partial(&raw);
            let fresh: String = visible.chars().skip(shown).collect();
            shown += fresh.chars().count();
            fresh.is_empty() || on_delta(&fresh)
        })?;
        let text = tagged_result(&text).unwrap_or(text);
        return Ok(RunResult {
            text: clean_output(output, &req.text, &text),
            model: model.summary(),
            provider: model.name,
            elapsed_ms: started.elapsed().as_millis() as u64,
        });
    }
    let (prompt, output) = build_prompt(config, req)?;
    let provider = provider_for(&model, local_url)?;
    let name = model.name;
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
    let text = if prompt.structured {
        structured_result(&raw).unwrap_or(raw)
    } else {
        raw
    };
    Ok(RunResult {
        text: clean_output(output, &req.text, &text),
        provider: name,
        model: provider.model,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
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
    fn reads_tagged_results() {
        assert_eq!(
            tagged_result("teh cat\n→ <result>the cat</result>\n").as_deref(),
            Some("the cat")
        );
        assert_eq!(
            tagged_result("<result>\nthe cat").as_deref(),
            Some("the cat")
        );
        assert_eq!(tagged_result("the cat"), None);
        assert_eq!(tagged_partial("Sure. <resu"), "");
        assert_eq!(tagged_partial("<result>the c"), "the c");
        assert_eq!(tagged_partial("<result>the cat</res"), "the cat");
        assert_eq!(tagged_partial("<result>the cat</result> done"), "the cat");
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
        let mut config = Config::default();
        config.profiles[0].presets = vec![Preset {
            name: "Shout".into(),
            command: "tr a-z A-Z; printf ' %s' {instruction} {who}".into(),
            output: Output::Replace,
            ..Preset::default()
        }];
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
        config.profiles[0].presets = prism_config::default_presets();
        config.profiles[0].presets[0]
            .prompt
            .push_str(" Tone: {{tone}}.");
        let (chat, _) = build_prompt(&config, &req).unwrap();
        assert!(chat.user.contains("Tone: dry."), "{}", chat.user);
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
    fn runs_a_command_line_tool() {
        let mut config = Config::default();
        let mut tool = Model::new(ModelKind::Command, "Printer");
        tool.command = "printf %s fixed".into();
        config.models.push(tool);
        let req = TaskRequest {
            preset: "grammar".into(),
            text: "teh".into(),
            ..Default::default()
        };
        let result = run(&config, &req, &mut |_| Err("no local".into()), &mut |_| {
            true
        })
        .unwrap();
        assert_eq!(result.text, "fixed");
        assert_eq!(
            (result.provider.as_str(), result.model.as_str()),
            ("Printer", "printf")
        );
    }

    #[test]
    fn local_models_need_a_file() {
        let mut config = Config::default();
        config.models.push(Model::new(ModelKind::Local, "Gemma"));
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
