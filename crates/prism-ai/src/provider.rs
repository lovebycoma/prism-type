//! Streaming chat client for the local llama.cpp server, which speaks the
//! OpenAI-compatible chat API on localhost.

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
    /// Ask for `{"result": "..."}` through structured output.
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

#[derive(Debug, Clone)]
pub struct Provider {
    pub base_url: String,
    pub model: String,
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
    fn body(&self, req: &ChatRequest) -> (String, Value) {
        let mut b = json!({
            "model": self.model,
            "stream": true,
            "max_tokens": req.max_tokens,
            "temperature": req.temperature,
            "messages": [
                { "role": "system", "content": req.system },
                { "role": "user", "content": req.user },
            ],
        });
        if req.structured {
            // llama.cpp turns the schema into a grammar, so the model can't stray.
            b["response_format"] = json!({
                "type": "json_schema",
                "json_schema": { "name": "result", "strict": true, "schema": result_schema() },
            });
        }
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        (url, b)
    }

    /// Streams a completion. `on_delta` returns `false` to stop early.
    pub fn complete(
        &self,
        req: &ChatRequest,
        on_delta: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String> {
        let (url, body) = self.body(req);
        let response = agent()
            .post(&url)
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
            if let Some(text) = event
                .pointer("/choices/0/delta/content")
                .and_then(Value::as_str)
            {
                out.push_str(text);
                if !on_delta(text) {
                    break;
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_the_local_server_for_structured_output() {
        let p = Provider {
            base_url: "http://127.0.0.1:8080/v1/".into(),
            model: "gemma.gguf".into(),
        };
        let req = ChatRequest {
            system: "s".into(),
            user: "u".into(),
            temperature: 0.2,
            max_tokens: 100,
            structured: true,
        };
        let (url, body) = p.body(&req);
        assert_eq!(url, "http://127.0.0.1:8080/v1/chat/completions");
        assert_eq!(body["response_format"]["type"], "json_schema");
        assert_eq!(body["messages"][1]["content"], "u");
    }
}
