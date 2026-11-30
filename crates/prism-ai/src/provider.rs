//! Streaming chat clients for OpenAI-compatible APIs (OpenAI, Mistral, and
//! the local llama.cpp server), Anthropic, and Gemini.

use std::io::{BufRead, BufReader};
use std::time::Duration;

use serde_json::{Value, json};

use crate::Result;

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub system: String,
    pub user: String,
    pub temperature: f32,
    pub max_tokens: u32,
    /// Ask for `{"result": "..."}` through the provider's structured output.
    pub structured: bool,
}

/// The only shape a structured reply may take.
fn result_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "result": { "type": "string" } },
        "required": ["result"],
        "additionalProperties": false,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    OpenAi,
    Mistral,
    Local,
    Anthropic,
    Gemini,
}

#[derive(Debug, Clone)]
pub struct Provider {
    pub kind: Kind,
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub extra: serde_json::Map<String, Value>,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_body(Some(Duration::from_secs(300)))
        .http_status_as_error(false)
        .user_agent("prism-type")
        .build()
        .into()
}

/// Deep-merges `extra` into `body`.
fn merge(body: &mut Value, extra: &serde_json::Map<String, Value>) {
    let Some(obj) = body.as_object_mut() else {
        return;
    };
    for (k, v) in extra {
        match (obj.get_mut(k), v) {
            (Some(existing @ Value::Object(_)), Value::Object(inner)) => merge(existing, inner),
            _ => {
                obj.insert(k.clone(), v.clone());
            }
        }
    }
}

fn error_message(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.pointer("/message"))
                .or_else(|| v.pointer("/detail"))
                .and_then(|m| m.as_str().map(str::to_string))
        })
        .unwrap_or_else(|| body.chars().take(300).collect());
    format!("HTTP {status}: {detail}")
}

impl Provider {
    fn url(&self, path: &str) -> String {
        format!(
            "{}/{}",
            self.base_url.trim_end_matches('/'),
            path.trim_start_matches('/')
        )
    }

    fn auth<B>(&self, mut r: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
        let key = self.api_key.clone().unwrap_or_default();
        match self.kind {
            Kind::Anthropic => {
                r = r
                    .header("x-api-key", key)
                    .header("anthropic-version", "2023-06-01");
            }
            Kind::Gemini => r = r.header("x-goog-api-key", key),
            _ if !key.is_empty() => r = r.header("Authorization", format!("Bearer {key}")),
            _ => {}
        }
        r
    }

    fn body(&self, req: &ChatRequest) -> (String, Value) {
        let mut body = match self.kind {
            Kind::OpenAi | Kind::Mistral | Kind::Local => {
                let mut b = json!({
                    "model": self.model,
                    "stream": true,
                    "messages": [
                        { "role": "system", "content": req.system },
                        { "role": "user", "content": req.user },
                    ],
                });
                if self.kind == Kind::OpenAi {
                    // Reasoning models only accept the default temperature.
                    b["max_completion_tokens"] = json!(req.max_tokens);
                } else {
                    b["max_tokens"] = json!(req.max_tokens);
                    b["temperature"] = json!(req.temperature);
                }
                if req.structured {
                    // llama.cpp turns the schema into a grammar, so the model can't stray.
                    b["response_format"] = json!({
                        "type": "json_schema",
                        "json_schema": { "name": "result", "strict": true, "schema": result_schema() },
                    });
                }
                (self.url("chat/completions"), b)
            }
            Kind::Anthropic => {
                let mut b = json!({
                    "model": self.model,
                    "max_tokens": req.max_tokens,
                    "stream": true,
                    "system": req.system,
                    "messages": [{ "role": "user", "content": req.user }],
                });
                if req.structured {
                    b["tools"] = json!([{
                        "name": "result",
                        "description": "Return the finished text.",
                        "input_schema": result_schema(),
                    }]);
                    b["tool_choice"] = json!({ "type": "tool", "name": "result" });
                }
                (self.url("messages"), b)
            }
            Kind::Gemini => {
                let mut b = json!({
                    "systemInstruction": { "parts": [{ "text": req.system }] },
                    "contents": [{ "role": "user", "parts": [{ "text": req.user }] }],
                    "generationConfig": {
                        "temperature": req.temperature,
                        "maxOutputTokens": req.max_tokens,
                    },
                });
                if req.structured {
                    b["generationConfig"]["responseMimeType"] = json!("application/json");
                    b["generationConfig"]["responseSchema"] = json!({
                        "type": "OBJECT",
                        "properties": { "result": { "type": "STRING" } },
                        "required": ["result"],
                    });
                }
                let url = format!("models/{}:streamGenerateContent?alt=sse", self.model);
                (self.url(&url), b)
            }
        };
        merge(&mut body.1, &self.extra);
        body
    }

    fn delta(&self, event: &Value) -> Option<String> {
        match self.kind {
            Kind::OpenAi | Kind::Mistral | Kind::Local => event
                .pointer("/choices/0/delta/content")
                .and_then(Value::as_str)
                .map(str::to_string),
            Kind::Anthropic => (event["type"] == "content_block_delta")
                .then(|| {
                    event
                        .pointer("/delta/text")
                        .or_else(|| event.pointer("/delta/partial_json"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .flatten(),
            Kind::Gemini => {
                let parts = event.pointer("/candidates/0/content/parts")?.as_array()?;
                let text: String = parts
                    .iter()
                    .filter(|p| p["thought"] != true)
                    .filter_map(|p| p["text"].as_str())
                    .collect();
                (!text.is_empty()).then_some(text)
            }
        }
    }

    /// Streams a completion. `on_delta` returns `false` to stop early.
    pub fn complete(
        &self,
        req: &ChatRequest,
        on_delta: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String> {
        if self.kind != Kind::Local && self.api_key.is_none() {
            return Err("missing API key".into());
        }
        let (url, body) = self.body(req);
        let response = self
            .auth(agent().post(&url))
            .send_json(&body)
            .map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let mut reader = BufReader::new(response.into_body().into_reader());
        if status >= 400 {
            let mut text = String::new();
            let _ = std::io::Read::read_to_string(&mut reader, &mut text);
            return Err(error_message(status, &text));
        }
        let mut out = String::new();
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
                break;
            }
            let Some(data) = line.trim().strip_prefix("data:") else {
                continue;
            };
            let data = data.trim();
            if data == "[DONE]" {
                break;
            }
            let Ok(event) = serde_json::from_str::<Value>(data) else {
                continue;
            };
            if let Some(message) = event.pointer("/error/message").and_then(Value::as_str) {
                return Err(message.to_string());
            }
            if let Some(text) = self.delta(&event) {
                out.push_str(&text);
                if !on_delta(&text) {
                    break;
                }
            }
        }
        Ok(out)
    }

    /// Lists model ids the provider offers.
    pub fn list_models(&self) -> Result<Vec<String>> {
        let url = match self.kind {
            Kind::Gemini => self.url("models?pageSize=200"),
            _ => self.url("models"),
        };
        let response = self
            .auth(agent().get(&url))
            .call()
            .map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let text = response
            .into_body()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        if status >= 400 {
            return Err(error_message(status, &text));
        }
        let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut ids: Vec<String> = match self.kind {
            Kind::Gemini => v["models"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| {
                    m["supportedGenerationMethods"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|x| x == "generateContent"))
                })
                .filter_map(|m| m["name"].as_str())
                .map(|n| n.trim_start_matches("models/").to_string())
                .collect(),
            _ => v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| m["capabilities"]["completion_chat"].as_bool() != Some(false))
                .filter_map(|m| m["id"].as_str().map(str::to_string))
                .filter(|id| is_chat_model(id))
                .collect(),
        };
        ids.sort();
        Ok(ids)
    }
}

/// Filters out models that cannot chat, such as embeddings and speech.
fn is_chat_model(id: &str) -> bool {
    const NOT_CHAT: [&str; 13] = [
        "embed",
        "whisper",
        "tts",
        "dall-e",
        "image",
        "moderation",
        "transcribe",
        "audio",
        "realtime",
        "davinci",
        "babbage",
        "sora",
        "ocr",
    ];
    let id = id.to_ascii_lowercase();
    !NOT_CHAT.iter().any(|n| id.contains(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_extra_deeply() {
        let mut body = json!({ "a": 1, "generationConfig": { "temperature": 0.2 } });
        let extra =
            json!({ "generationConfig": { "thinkingConfig": { "thinkingBudget": 0 } }, "b": 2 });
        merge(&mut body, extra.as_object().unwrap());
        assert_eq!(body["generationConfig"]["temperature"], 0.2);
        assert_eq!(
            body["generationConfig"]["thinkingConfig"]["thinkingBudget"],
            0
        );
        assert_eq!(body["b"], 2);
    }
}
