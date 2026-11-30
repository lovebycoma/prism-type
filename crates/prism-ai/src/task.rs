//! Prompts for each writing task and the routing to a provider.

use std::time::Instant;

use prism_config::Config;
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::provider::{ChatRequest, Kind, Provider};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct TaskRequest {
    /// `grammar`, `fluency`, `rewrite`, `translate`, `explain`, or `custom`.
    pub task: String,
    pub text: String,
    /// Rewrite preset or custom prompt name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// A one-off instruction that overrides the preset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    /// Translation target language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// For `explain`: the text before it was revised into `text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original: Option<String>,
    /// Overrides the configured `provider[:model]` route.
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

const OUTPUT_RULE: &str =
    "Reply with the result only: no tags, quotes, preamble, notes, or explanations.";

/// Rough language guess: Korean if a fair share of letters are Hangul.
pub fn guess_language(text: &str) -> &'static str {
    let mut hangul = 0usize;
    let mut letters = 0usize;
    for c in text.chars() {
        if c.is_alphabetic() {
            letters += 1;
            if ('\u{AC00}'..='\u{D7A3}').contains(&c) || ('\u{3131}'..='\u{318E}').contains(&c) {
                hangul += 1;
            }
        }
    }
    if letters > 0 && hangul * 10 >= letters * 3 {
        "Korean"
    } else {
        "English"
    }
}

fn language_name(code: &str) -> String {
    match code.to_ascii_lowercase().as_str() {
        "ko" | "kr" | "korean" | "한국어" => "Korean".into(),
        "en" | "english" | "영어" => "English".into(),
        "ja" | "japanese" => "Japanese".into(),
        "zh" | "chinese" => "Simplified Chinese".into(),
        _ => code.to_string(),
    }
}

fn wrap(text: &str) -> String {
    format!("<text>\n{text}\n</text>")
}

/// Builds the system and user prompts for a request.
pub fn build_prompt(config: &Config, req: &TaskRequest) -> Result<ChatRequest> {
    let text_language = guess_language(&req.text);
    let explain_language = match config.ai.explanation_language.as_str() {
        "" | "auto" => text_language.to_string(),
        other => language_name(other),
    };
    let preset = |list: &[prism_config::Preset]| -> Option<String> {
        let name = req.preset.as_deref()?;
        list.iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .map(|p| p.instruction.clone())
    };
    let instruction = req.instruction.clone().filter(|s| !s.trim().is_empty());

    let (mut system, user) = match req.task.as_str() {
        "grammar" => (
            format!(
                "You are a meticulous proofreader. Correct spelling, grammar, punctuation, and \
                 spacing errors in the text inside <text> tags. For Korean, also fix spacing \
                 (띄어쓰기), particles, and spelling (맞춤법). Keep the original language, meaning, \
                 tone, wording, formatting, and line breaks. Change only what is wrong. If nothing \
                 is wrong, return the text unchanged. {OUTPUT_RULE}"
            ),
            wrap(&req.text),
        ),
        "fluency" => (
            format!(
                "You are a skilled editor. Make the text inside <text> tags read naturally, as a \
                 fluent native speaker would write it. Fix errors, awkward phrasing, and unnatural \
                 word choices. Keep the meaning, tone, language, and formatting. Do not add new \
                 content. {OUTPUT_RULE}"
            ),
            wrap(&req.text),
        ),
        "rewrite" => {
            let how = instruction
                .or_else(|| preset(&config.rewrite_presets))
                .unwrap_or_else(|| "Rewrite to be clearer.".into());
            (
                format!(
                    "Rewrite the text inside <text> tags. {how} Keep the meaning and the original \
                     language unless the instruction says otherwise. {OUTPUT_RULE}"
                ),
                wrap(&req.text),
            )
        }
        "translate" => {
            let target = match req.target.as_deref().unwrap_or(&config.ai.translate_target) {
                "" | "auto" if text_language == "Korean" => "English".to_string(),
                "" | "auto" => "Korean".to_string(),
                other => language_name(other),
            };
            (
                format!(
                    "Translate the text inside <text> tags into {target}. Preserve meaning, tone, \
                     formatting, and line breaks. Keep code, names, and URLs unchanged. Write \
                     naturally, not word for word. {OUTPUT_RULE}"
                ),
                wrap(&req.text),
            )
        }
        "explain" => match req.original.as_deref().filter(|o| *o != req.text) {
            Some(original) => (
                format!(
                    "Compare the original and the revised text. For each meaningful change, write \
                     one short bullet in {explain_language} that shows the change and explains why \
                     the revision is better. Group trivial punctuation fixes into one bullet. Reply \
                     with the bullets only."
                ),
                format!(
                    "<original>\n{original}\n</original>\n<revised>\n{}\n</revised>",
                    req.text
                ),
            ),
            None => (
                format!(
                    "Explain the text inside <text> tags in {explain_language}: what it means, its \
                     nuance and tone, and any notable grammar, idioms, or expressions. Be concise \
                     and use short bullets."
                ),
                wrap(&req.text),
            ),
        },
        "custom" => {
            let how = instruction
                .or_else(|| preset(&config.custom_prompts))
                .ok_or("custom task needs an instruction or a prompt name")?;
            (
                format!("{how} The text is inside <text> tags. {OUTPUT_RULE}"),
                wrap(&req.text),
            )
        }
        other => return Err(format!("unknown task: {other}")),
    };
    let terms: Vec<&str> = config
        .ai
        .dictionary
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if !terms.is_empty() && req.task != "translate" {
        system.push_str(&format!(" Never change these terms: {}.", terms.join(", ")));
    }
    Ok(ChatRequest {
        system,
        user,
        temperature: config.ai.temperature,
        max_tokens: config.ai.max_output_tokens,
    })
}

/// Removes wrappers models sometimes add around the answer.
pub fn clean_output(task: &str, input: &str, output: &str) -> String {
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
    if task != "explain" && quoted(s) && !quoted(input.trim()) {
        let mut chars = s.chars();
        chars.next();
        chars.next_back();
        s = chars.as_str();
    }
    let mut out = s.to_string();
    if task != "explain" {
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

/// Resolves the provider for a task. `local_url` starts or reuses the local
/// server for a model id and returns its base URL.
pub fn provider_for(
    config: &Config,
    req: &TaskRequest,
    local_url: &mut dyn FnMut(&str) -> Result<String>,
) -> Result<(String, Provider)> {
    let route = match &req.route {
        Some(r) => {
            let mut tasks = config.tasks.clone();
            *tasks.get_mut(&req.task) = r.clone();
            tasks.route(&req.task)
        }
        None => config.tasks.route(&req.task),
    };
    let (name, model) = route;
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
    let cloud = config
        .providers
        .cloud(&name)
        .ok_or_else(|| format!("unknown provider: {name}"))?;
    let kind = match name.as_str() {
        "openai" => Kind::OpenAi,
        "mistral" => Kind::Mistral,
        "anthropic" => Kind::Anthropic,
        _ => Kind::Gemini,
    };
    let api_key = cloud.key().ok_or_else(|| {
        format!(
            "{name}: set an API key in settings or in ${}",
            cloud.api_key_env
        )
    })?;
    Ok((
        name,
        Provider {
            kind,
            base_url: cloud.base_url.clone(),
            api_key: Some(api_key),
            model: model.unwrap_or_else(|| cloud.model.clone()),
            extra: cloud.extra.clone(),
        },
    ))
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
    if req.text.chars().count() > config.ai.max_input_chars {
        return Err(format!(
            "text is longer than {} characters",
            config.ai.max_input_chars
        ));
    }
    let started = Instant::now();
    let prompt = build_prompt(config, req)?;
    let (name, provider) = provider_for(config, req, local_url)?;
    let raw = provider.complete(&prompt, on_delta)?;
    Ok(RunResult {
        text: clean_output(&req.task, &req.text, &raw),
        provider: name,
        model: provider.model,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guesses_language() {
        assert_eq!(guess_language("안녕하세요 world"), "Korean");
        assert_eq!(guess_language("Hello there"), "English");
    }

    #[test]
    fn cleans_model_output() {
        assert_eq!(
            clean_output("grammar", "teh cat", "<text>\nthe cat\n</text>"),
            "the cat"
        );
        assert_eq!(
            clean_output("grammar", "teh cat\n", "\"the cat\""),
            "the cat\n"
        );
        assert_eq!(clean_output("grammar", "x", "<think>hmm</think>y"), "y");
    }

    #[test]
    fn auto_translate_target() {
        let config = Config::default();
        let req = TaskRequest {
            task: "translate".into(),
            text: "안녕하세요".into(),
            ..Default::default()
        };
        assert!(
            build_prompt(&config, &req)
                .unwrap()
                .system
                .contains("into English")
        );
    }
}
