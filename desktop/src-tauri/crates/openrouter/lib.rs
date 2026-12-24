//! Asks a model on OpenRouter about code, straight from the device that has the key.
//!
//! - The key comes with each call. Each app keeps it in its own secret store, and nothing here logs it.
//! - A file whose name says that it may hold secrets is refused before anything is sent.
//! - Every question asks for providers that keep and collect nothing
//!   (`"provider": { "data_collection": "deny", "zdr": true }`).

pub mod secret_files;

use secret_files::is_sensitive_code_path;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;

pub const API: &str = "https://openrouter.ai/api/v1";
pub const SECRET_FILE: &str = "This file may hold secrets, so Misty never sends it to OpenRouter.";
const MAX_PROMPT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spending {
    pub label: String,
    pub usage: f64,
    pub limit: Option<f64>,
    pub limit_remaining: Option<f64>,
    pub is_free_tier: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub name: String,
    pub context_length: Option<u64>,
    pub prompt_price: Option<String>,
    pub completion_price: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub feature: String,
    pub model: String,
    /// Where the file is in its project.
    pub file_path: String,
    pub system_prompt: String,
    pub user_prompt: String,
    #[serde(default)]
    pub max_tokens: Option<u32>,
    #[serde(default)]
    pub temperature: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub text: String,
    pub model: String,
    /// Set when the reply stopped at the length limit.
    pub truncated: bool,
}

/// The key as it is kept, or why it can't be one.
pub fn checked_key(typed: &str) -> Result<&str, String> {
    let key = typed.trim();
    if key.is_empty() {
        return Err("Enter an OpenRouter API key.".into());
    }
    if key.len() > 512 || key.contains(['\n', '\r']) {
        return Err("That doesn't look like a valid OpenRouter API key.".into());
    }
    Ok(key)
}

/// Refuses what may never be sent.
pub fn check(question: &Question) -> Result<(), String> {
    if is_sensitive_code_path(&question.file_path) {
        return Err(SECRET_FILE.into());
    }
    if question.user_prompt.len() + question.system_prompt.len() > MAX_PROMPT_BYTES {
        return Err("Selection or context is too large to send.".into());
    }
    if question.model.trim().is_empty() {
        return Err("Choose a model in Settings → Editor first.".into());
    }
    Ok(())
}

fn http_client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(timeout)
        .user_agent("Misty-Editor/1.0")
        .build()
        .map_err(|err| format!("Couldn't prepare HTTP client: {err}"))
}

/// What was spent with this key.
pub async fn spending(base: &str, key: &str) -> Result<Spending, String> {
    let client = http_client(Duration::from_secs(15))?;
    let resp = client
        .get(format!("{base}/auth/key"))
        .bearer_auth(key)
        .send()
        .await
        .map_err(|err| format!("Couldn't reach OpenRouter: {err}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        return Err(format!("OpenRouter rejected this API key ({status})."));
    }
    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|err| format!("Unexpected response from OpenRouter: {err}"))?;
    let data = body.get("data").unwrap_or(&body);
    Ok(Spending {
        label: data
            .get("label")
            .and_then(|v| v.as_str())
            .unwrap_or("API key")
            .to_owned(),
        usage: data.get("usage").and_then(|v| v.as_f64()).unwrap_or(0.0),
        limit: data.get("limit").and_then(|v| v.as_f64()),
        limit_remaining: data.get("limit_remaining").and_then(|v| v.as_f64()),
        is_free_tier: data
            .get("is_free_tier")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    })
}

pub async fn models(base: &str, key: &str) -> Result<Vec<Model>, String> {
    let resp = http_client(Duration::from_secs(15))?
        .get(format!("{base}/models"))
        .bearer_auth(key)
        .send()
        .await
        .map_err(|err| format!("Couldn't load OpenRouter models: {err}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Couldn't load OpenRouter models ({}).",
            resp.status()
        ));
    }
    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|err| format!("Unexpected models response: {err}"))?;
    let mut models = Vec::new();
    if let Some(items) = body.get("data").and_then(|v| v.as_array()) {
        for item in items.iter().take(400) {
            let Some(id) = item.get("id").and_then(|v| v.as_str()) else {
                continue;
            };
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(id)
                .to_owned();
            let context_length = item.get("context_length").and_then(|v| v.as_u64());
            let pricing = item.get("pricing");
            models.push(Model {
                id: id.to_owned(),
                name,
                context_length,
                prompt_price: pricing
                    .and_then(|p| p.get("prompt"))
                    .and_then(|v| v.as_str())
                    .map(str::to_owned),
                completion_price: pricing
                    .and_then(|p| p.get("completion"))
                    .and_then(|v| v.as_str())
                    .map(str::to_owned),
            });
        }
    }
    Ok(models)
}

enum Request {
    Running(oneshot::Sender<()>),
    /// Stopped before it was seen here.
    Stopped,
}

static REQUESTS: LazyLock<Mutex<HashMap<String, Request>>> = LazyLock::new(Default::default);
const MOST_REQUESTS: usize = 512;
const STOPPED: &str = "Stopped.";

fn requests() -> std::sync::MutexGuard<'static, HashMap<String, Request>> {
    REQUESTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Runs `work` until it ends or `stop_request` is called with the same id. Stopping drops the work,
/// which closes its connection.
pub async fn stoppable<T>(
    id: Option<String>,
    work: impl std::future::Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let Some(id) = id else { return work.await };
    let stopped = {
        let mut requests = requests();
        if matches!(requests.remove(&id), Some(Request::Stopped)) {
            return Err(STOPPED.into());
        }
        let (stop, stopped) = oneshot::channel();
        requests.insert(id.clone(), Request::Running(stop));
        stopped
    };
    let result = tokio::select! {
        result = work => result,
        _ = stopped => Err(STOPPED.into()),
    };
    requests().remove(&id);
    result
}

pub fn stop_request(id: String) {
    let mut requests = requests();
    match requests.remove(&id) {
        Some(Request::Running(stop)) => {
            let _ = stop.send(());
        }
        _ => {
            if requests.len() >= MOST_REQUESTS {
                requests.retain(|_, request| matches!(request, Request::Running(_)));
            }
            requests.insert(id, Request::Stopped);
        }
    }
}

/// Asks a model. The question is checked first, whoever asks.
pub async fn complete(base: &str, key: &str, request: &Question) -> Result<Reply, String> {
    check(request)?;
    let model = request.model.trim();
    let autocomplete = request.feature == "autocomplete";
    let client = http_client(Duration::from_secs(if autocomplete { 12 } else { 90 }))?;
    let payload = serde_json::json!({
        "model": model,
        "messages": [
            { "role": "system", "content": request.system_prompt },
            { "role": "user", "content": request.user_prompt }
        ],
        "max_tokens": request.max_tokens.unwrap_or(if autocomplete { 160 } else { 8192 }),
        "temperature": request.temperature.unwrap_or(0.1),
        "provider": {
            "data_collection": "deny",
            "zdr": true
        }
    });

    let resp = client
        .post(format!("{base}/chat/completions"))
        .bearer_auth(key)
        .header("HTTP-Referer", "https://mistysys.com")
        .header("X-Title", "Misty Editor")
        .json(&payload)
        .send()
        .await
        .map_err(|err| format!("Couldn't reach OpenRouter: {err}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let detail = resp
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|body| body["error"]["message"].as_str().map(str::to_owned))
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(format!("OpenRouter couldn't complete that: {detail}"));
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|err| format!("Unexpected completion response from OpenRouter: {err}"))?;
    read_reply(&body, model, autocomplete)
}

/// Reads a reply. An inline edit replaces code, so a reply that is empty or was cut short is an
/// error rather than something to put in the file.
fn read_reply(body: &serde_json::Value, model: &str, autocomplete: bool) -> Result<Reply, String> {
    let choice = &body["choices"][0];
    let failed = [&choice["error"], &body["error"]]
        .into_iter()
        .find(|error| !error.is_null());
    if let Some(error) = failed {
        let detail = error["message"].as_str().unwrap_or("The model failed.");
        return Err(format!("OpenRouter couldn't complete that: {detail}"));
    }
    let text = choice["message"]["content"].as_str().unwrap_or_default();
    let truncated = match choice["finish_reason"].as_str() {
        None | Some("stop") => false,
        Some("length") => true,
        Some("content_filter") => return Err("The model refused this request.".into()),
        Some(_) => return Err("The model stopped before it finished. Try again.".into()),
    };
    if !autocomplete {
        if truncated {
            return Err(
                "The reply was cut short, so nothing was changed. Select less code.".into(),
            );
        }
        if text.trim().is_empty() {
            return Err("The model sent back nothing, so nothing was changed.".into());
        }
    }
    Ok(Reply {
        text: text.to_owned(),
        model: body["model"].as_str().unwrap_or(model).to_owned(),
        truncated,
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
