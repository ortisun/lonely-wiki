//! The model receives data, never wiki credentials or tools. All endpoints and keys
//! come from the installation. No request from the browser can change them.

use axum::http::Method;
use serde_json::{Value, json};

use crate::errors::{Error, Result};
use crate::fetch::{self, Keep, Redirect, Request};
use crate::state::AppState;

/// One model selected by the operator. Its credentials never appear in API responses.
#[derive(Clone, PartialEq, Eq)]
pub struct Provider {
    pub(super) id: &'static str,
    pub(super) model: String,
    url: String,
    key: Option<String>,
}

/// Read only the explicit model choices and credentials for this installation.
pub fn providers(set: impl Fn(&str) -> Option<String>) -> Vec<Provider> {
    let mut enabled = Vec::new();
    if let Some(model) = set("WIKI_AI_OLLAMA_MODEL") {
        let url = set("WIKI_AI_OLLAMA_URL").unwrap_or_else(|| "http://127.0.0.1:11434".into());
        enabled.push(Provider { id: "ollama", model, url: format!("{}/api/chat", url.trim_end_matches('/')), key: None });
    }
    for (id, url) in [
        ("openai", "https://api.openai.com/v1/chat/completions"),
        ("claude", "https://api.anthropic.com/v1/messages"),
        ("gemini", "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"),
    ] {
        let prefix = format!("WIKI_AI_{}", id.to_uppercase());
        if let (Some(key), Some(model)) = (set(&format!("{prefix}_KEY")), set(&format!("{prefix}_MODEL"))) {
            enabled.push(Provider { id, model, url: url.into(), key: Some(key) });
        }
    }
    enabled
}

fn format(task: &str, docs: &[Value]) -> Value {
    let mut schema = json!({"type":"object","required":["answer","edits","moves"],"properties":{
        "answer":{"type":"string"},
        "edits":{"type":"array","maxItems":8,"items":{"type":"object","required":["path","content"],
            "properties":{"path":{"type":"string"},"content":{"type":"string"}},
            "additionalProperties":false}},
        "moves":{"type":"array","maxItems":8,"items":{"type":"object","required":["path","new_path"],
            "properties":{"path":{"type":"string"},"new_path":{"type":"string"}},"additionalProperties":false}}
    },"additionalProperties":false});
    let paths: Vec<_> = docs.iter().map(super::path_of).collect();
    if !paths.is_empty() {
        schema["properties"]["moves"]["items"]["properties"]["path"]["enum"] = json!(paths);
    }
    if task == "organize" {
        schema["properties"]["edits"]["maxItems"] = json!(0);
        schema["properties"]["moves"]["items"] = json!({
            "type":"object","required":["folder","paths"],"additionalProperties":false,
            "properties":{"folder":{"type":"string"},"paths":{"type":"array","items":{"type":"string","enum":paths},"maxItems":8}}
        });
    } else if task != "auto" {
        schema["properties"]["moves"]["maxItems"] = json!(0);
        schema["properties"]["edits"]["maxItems"] = json!(1);
        if task == "edit" {
            schema["properties"]["edits"]["items"]["properties"]["path"]["enum"] = json!(paths);
        }
        if task == "diagram" {
            schema["properties"]["edits"]["items"]["properties"]["path"]["pattern"] = json!(r"^[a-zA-Z0-9_/-]+[.]mmd$");
        }
    }
    schema
}

impl Provider {
    fn request(&self, system: &str, prompt: &str, task: &str, docs: &[Value]) -> Request {
        let mut request = Request::new(Method::POST, &self.url)
            .header("content-type", "application/json")
            .keep(Keep::AtMost(512 * 1024))
            .redirect(Redirect::Refuse)
            .wait(150_000);
        let mut body = json!({"model":self.model,"messages":[{"role":"system","content":system},{"role":"user","content":prompt}]});
        match self.id {
            "ollama" => {
                body["format"] = format(task, docs);
                body["stream"] = json!(false);
                body["think"] = json!(false);
                body["options"] = json!({"temperature":0.2,"num_ctx":16384,"num_predict":4096});
                if task == "organize" {
                    body["options"]["temperature"] = json!(0);
                }
            }
            "claude" => {
                request = request.header("x-api-key", self.key.as_deref().unwrap_or_default()).header("anthropic-version", "2023-06-01");
                body["system"] = json!(system);
                body["messages"] = json!([{"role":"user","content":prompt}]);
                body["max_tokens"] = json!(4096);
            }
            _ => {
                request = request.header("authorization", format!("Bearer {}", self.key.as_deref().unwrap_or_default()));
                body["response_format"] = json!({"type":"json_object"});
                body["max_completion_tokens"] = json!(4096);
            }
        }
        request.body(body.to_string())
    }

    pub(super) async fn complete(&self, state: &AppState, system: &str, prompt: &str, task: &str, docs: &[Value]) -> Result<Value> {
        let unavailable = || Error::wiki(502, "The assistant could not reach the configured model.");
        let answer = fetch::of(state)(self.request(system, prompt, task, docs)).await.map_err(|_| unavailable())?;
        if !answer.ok() {
            return Err(Error::wiki(502, format!("The model refused the request (HTTP {}).", answer.status)));
        }
        let data = answer.json().ok_or_else(invalid)?;
        let value = match self.id {
            "ollama" => &data["message"]["content"],
            "claude" => &data["content"][0]["text"],
            _ => &data["choices"][0]["message"]["content"],
        };
        let text = value.as_str().ok_or_else(invalid)?.trim();
        let text = text.strip_prefix("```json").or_else(|| text.strip_prefix("```")).and_then(|s| s.strip_suffix("```")).unwrap_or(text);
        serde_json::from_str(text).map_err(|_| invalid())
    }
}

pub(super) fn invalid() -> Error {
    Error::wiki(422, "The model returned an incomplete or invalid draft. Ask for a smaller change.")
}
