//! Presets: a prompt template filled with the text, then sent to the
//! provider the preset is routed to.

use std::time::Instant;

use prism_config::{Config, Output, split_route};
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::provider::{ChatRequest, Kind, Provider};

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
    let values = [
        ("text", req.text.as_str()),
        ("language", language.as_str()),
        ("your_language", yours.as_str()),
        ("target_language", target.as_str()),
        ("original", original.as_str()),
    ];
    let (template, output) = if req.original.is_some() {
        (a.explain_changes_prompt.clone(), Output::Answer)
    } else if let Some(prompt) = req.prompt.as_deref().filter(|p| !p.trim().is_empty()) {
        (prompt.to_string(), Output::Replace)
    } else {
        let preset = profile
            .preset(&req.preset)
            .ok_or_else(|| format!("no preset named \"{}\"", req.preset))?;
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

/// Removes wrappers models sometimes add around the answer.
pub fn clean_output(output_kind: Output, input: &str, output: &str) -> String {
    let answer = output_kind == Output::Answer;
    let mut s = output.trim();
    if let Some(end) = s.find("</think>") {
        s = s[end + "</think>".len()..].trim();
    }
    for (open, close) in [("<text>", "</text>"), ("<revised>", "</revised>")] {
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

/// Builds a client for a cloud provider. The model may be empty, which is
/// enough to list models.
pub fn cloud_provider(config: &Config, name: &str) -> Result<Provider> {
    let cloud = config
        .providers
        .cloud(name)
        .ok_or_else(|| format!("unknown provider: {name}"))?;
    let kind = match name {
        "openai" => Kind::OpenAi,
        "anthropic" => Kind::Anthropic,
        _ => Kind::Gemini,
    };
    let api_key = cloud.key().ok_or_else(|| {
        format!(
            "{name}: set an API key in Settings → AI or in ${}",
            cloud.api_key_env
        )
    })?;
    Ok(Provider {
        kind,
        base_url: cloud.base_url.clone(),
        api_key: Some(api_key),
        model: cloud.model.clone(),
        extra: cloud.extra.clone(),
    })
}

/// The provider name a request goes to.
fn route_name(config: &Config, req: &TaskRequest) -> String {
    let route = req
        .route
        .clone()
        .filter(|r| !r.trim().is_empty())
        .unwrap_or_else(|| {
            let profile = config.profile_named(req.profile.as_deref());
            profile.route_for(profile.preset(&req.preset))
        });
    split_route(&route).0
}

/// Resolves a request's route. `local_url` starts or reuses the local server
/// for a model id and returns its base URL.
pub fn provider_for(
    config: &Config,
    req: &TaskRequest,
    local_url: &mut dyn FnMut(&str) -> Result<String>,
) -> Result<(String, Provider)> {
    let route = req
        .route
        .clone()
        .filter(|r| !r.trim().is_empty())
        .unwrap_or_else(|| {
            let profile = config.profile_named(req.profile.as_deref());
            profile.route_for(profile.preset(&req.preset))
        });
    let (name, model) = split_route(&route);
    if name == "local" {
        let model = model.unwrap_or_else(|| config.providers.local.model.clone());
        let base_url = local_url(&model)?;
        return Ok((
            name,
            Provider {
                kind: Kind::Local,
                base_url,
                api_key: None,
                model,
                extra: Default::default(),
            },
        ));
    }
    let mut provider = cloud_provider(config, &name)?;
    if let Some(model) = model {
        provider.model = model;
    }
    if provider.model.trim().is_empty() {
        return Err(format!(
            "{name}: no model chosen. Pick one in Settings → AI."
        ));
    }
    Ok((name, provider))
}

/// Runs a task end to end, streaming deltas to `on_delta`.
pub fn run(
    config: &Config,
    req: &TaskRequest,
    local_url: &mut dyn FnMut(&str) -> Result<String>,
    on_delta: &mut dyn FnMut(&str) -> bool,
) -> Result<RunResult> {
    if req.text.trim().is_empty() {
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
    if route_name(config, req) == "command" {
        // A command-line tool can't be held to a JSON shape.
        let mut plain = config.clone();
        for p in &mut plain.profiles {
            p.assistant.structured_output = false;
        }
        let (prompt, output) = build_prompt(&plain, req)?;
        let template = &config.providers.command.template;
        let text = crate::command::complete(template, &prompt, on_delta)?;
        let program = crate::command::split(template)?.remove(0);
        return Ok(RunResult {
            text: clean_output(output, &req.text, &text),
            provider: "command".into(),
            model: program,
            elapsed_ms: started.elapsed().as_millis() as u64,
        });
    }
    let (prompt, output) = build_prompt(config, req)?;
    let (name, provider) = provider_for(config, req, local_url)?;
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
        config.providers.command.template = "printf %s fixed".into();
        let req = TaskRequest {
            preset: "grammar".into(),
            text: "teh".into(),
            route: Some("command".into()),
            ..Default::default()
        };
        let result = run(&config, &req, &mut |_| Err("no local".into()), &mut |_| {
            true
        })
        .unwrap();
        assert_eq!(result.text, "fixed");
        assert_eq!(
            (result.provider.as_str(), result.model.as_str()),
            ("command", "printf")
        );
    }

    #[test]
    fn cloud_models_have_no_default() {
        let mut config = Config::default();
        config.providers.openai.api_key = "sk-test".into();
        let req = TaskRequest {
            preset: "grammar".into(),
            text: "x".into(),
            route: Some("openai".into()),
            ..Default::default()
        };
        let mut no_local = |_: &str| -> Result<String> { Err("no".into()) };
        let err = provider_for(&config, &req, &mut no_local).unwrap_err();
        assert!(err.contains("no model chosen"), "{err}");
    }
}
