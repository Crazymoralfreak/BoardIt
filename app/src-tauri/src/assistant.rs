//! The built-in AI assistant. It talks to any OpenAI-compatible server (Ollama,
//! LM Studio, a hosted API) and uses the same tools as `BoardIt mcp`, with the same
//! permissions and the same confirmation in the window for risky actions.

use std::time::Duration;

use boardit_core::settings::Settings;
use boardit_mcp::tools::{self, Content, Ctx};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const KEY_SERVICE: &str = "BoardIt";
const KEY_USER: &str = "assistant-api-key";
const CLIENT: &str = "BoardIt assistant";
/// Tool rounds per question; a model that keeps calling tools is stopped here.
const MAX_ROUNDS: usize = 8;

const SYSTEM: &str = "You are the assistant inside BoardIt, a desktop app for single-board \
computers (Raspberry Pi of every model, NVIDIA Jetson, Orange Pi, Radxa and other Linux boards), \
ESP microcontrollers and any Linux machine reached over SSH. \
Answer briefly and concretely, in the language the user writes in. You can use tools to look at \
the user's boards (list_boards first; each board says what it is, do not assume a Raspberry Pi). \
Explain errors from the terminal, suggest commands, and write Python code with gpiozero (Raspberry \
Pi) or MicroPython (ESP) for wiring the user describes. Safety: GPIO pins are 3.3 V and \
give at most 16 mA each; never wire 5 V signals, motors, relay coils or speakers straight to a \
pin - use a transistor or driver board and a flyback diode for coils. Running commands, writing \
files and driving GPIO need the user's permission and a confirmation in the window.";

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEY_SERVICE, KEY_USER).map_err(|e| e.to_string())
}

pub fn has_key() -> bool {
    entry()
        .and_then(|e| e.get_password().map_err(|e| e.to_string()))
        .is_ok_and(|k| !k.is_empty())
}

/// Save the API key in the system store; an empty key deletes it.
pub fn set_key(key: &str) -> Result<(), String> {
    let e = entry()?;
    if key.trim().is_empty() {
        match e.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(err.to_string()),
        }
    } else {
        e.set_password(key.trim()).map_err(|e| e.to_string())
    }
}

fn key() -> Option<String> {
    entry().ok()?.get_password().ok().filter(|k| !k.is_empty())
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(300))
        .build()
        .expect("http client")
}

fn request(c: &reqwest::Client, method: reqwest::Method, url: String) -> reqwest::RequestBuilder {
    let r = c.request(method, url);
    match key() {
        Some(k) => r.bearer_auth(k),
        None => r,
    }
}

/// Model names the server offers (`GET /models`).
pub async fn models(base_url: &str) -> Result<Vec<String>, String> {
    let url = format!("{}/models", base_url.trim_end_matches('/'));
    let resp = request(&client(), reqwest::Method::GET, url)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|e| format!("cannot reach {base_url}: {e}"))?;
    let status = resp.status();
    let v: Value = resp.json().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "{status}: {}",
            v["error"]["message"].as_str().unwrap_or("")
        ));
    }
    let mut names: Vec<String> = v["data"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| m["id"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    Ok(names)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Msg {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolUse {
    pub name: String,
    pub args: Value,
    pub ok: bool,
    pub result: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Reply {
    pub text: String,
    pub tools: Vec<ToolUse>,
}

fn tool_specs() -> Vec<Value> {
    tools::definitions()
        .into_iter()
        .map(|t| {
            json!({"type": "function", "function": {
                "name": t.name, "description": t.description, "parameters": t.params
            }})
        })
        .collect()
}

fn as_text(r: &tools::ToolResult) -> (bool, String) {
    match r {
        Ok(parts) => (
            true,
            parts
                .iter()
                .map(|c| match c {
                    Content::Text(t) => t.clone(),
                    Content::Image { .. } => {
                        "[a screenshot was taken; the user sees it in BoardIt]".into()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        Err(e) => (false, e.clone()),
    }
}

/// One question: the history plus optional context (terminal output, current board).
pub async fn chat(ctx: &Ctx, history: Vec<Msg>, context: Option<String>) -> Result<Reply, String> {
    let s = Settings::load(&ctx.data_dir).assistant;
    if s.model.is_empty() {
        return Err("Choose a model in the assistant settings first.".into());
    }
    let mut messages = vec![json!({"role": "system", "content": SYSTEM})];
    if let Some(c) = context.filter(|c| !c.trim().is_empty()) {
        messages.push(json!({"role": "system", "content": format!("Context from BoardIt:\n{c}")}));
    }
    for m in history
        .iter()
        .filter(|m| m.role == "user" || m.role == "assistant")
    {
        messages.push(json!({"role": m.role, "content": m.content}));
    }
    let http = client();
    let url = format!("{}/chat/completions", s.base_url);
    let specs = tool_specs();
    let mut with_tools = true;
    let mut used = Vec::new();
    for _ in 0..MAX_ROUNDS {
        let mut body = json!({"model": s.model, "messages": messages, "stream": false});
        if with_tools {
            body["tools"] = json!(specs);
        }
        let resp = request(&http, reqwest::Method::POST, url.clone())
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("cannot reach {}: {e}", s.base_url))?;
        let status = resp.status();
        let v: Value = resp.json().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            let msg = v["error"]["message"]
                .as_str()
                .or(v["error"].as_str())
                .unwrap_or("");
            // Some models (e.g. deepseek-r1 in Ollama) cannot call tools: ask again without.
            if with_tools && msg.contains("does not support tools") {
                with_tools = false;
                continue;
            }
            return Err(format!("{status}: {msg}"));
        }
        let msg = &v["choices"][0]["message"];
        let calls = msg["tool_calls"].as_array().cloned().unwrap_or_default();
        if calls.is_empty() {
            return Ok(Reply {
                text: strip_think(msg["content"].as_str().unwrap_or("")),
                tools: used,
            });
        }
        messages.push(msg.clone());
        for c in calls {
            let name = c["function"]["name"].as_str().unwrap_or("").to_owned();
            let raw = &c["function"]["arguments"];
            let args: Value = match raw {
                Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
                Value::Object(_) => raw.clone(),
                _ => json!({}),
            };
            let (result, _) = ctx.call(&name, &args, CLIENT).await;
            let (ok, text) = as_text(&result);
            let short: String = text.chars().take(16_000).collect();
            messages.push(json!({"role": "tool", "tool_call_id": c["id"], "content": short}));
            used.push(ToolUse {
                name,
                args,
                ok,
                result: text.chars().take(2000).collect(),
            });
        }
    }
    Err("The model kept calling tools without an answer; try a simpler question.".into())
}

/// Reasoning models put their thinking in `<think>…</think>`: show only the answer.
fn strip_think(s: &str) -> String {
    let mut out = s.to_owned();
    while let (Some(a), Some(b)) = (out.find("<think>"), out.find("</think>")) {
        if b < a {
            break;
        }
        out.replace_range(a..b + "</think>".len(), "");
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn thinking_is_removed() {
        assert_eq!(
            super::strip_think("<think>hmm\nok</think>\n\nAnswer"),
            "Answer"
        );
        assert_eq!(super::strip_think("Plain"), "Plain");
    }
}
