//! OpenRouter secret storage and direct-from-device proxy for Editor inline edit & autocomplete.
//!
//! Security invariants:
//! - The API key stays encrypted in this computer's local secret store (`storage::keychain`),
//!   never syncs, is never logged, and is never returned raw to the webview.
//! - Sensitive files (`.env`, private keys, credential stores, etc.) are refused before any
//!   network call is made.
//! - Every completion request specifies OpenRouter's zero-data-retention / no-collection routing
//!   (`"provider": { "data_collection": "deny", "zdr": true }`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use zeroize::Zeroizing;

use super::secret_files::{is_sensitive_code_path, leads_to_secret};
use crate::project::person_window;

const KEYCHAIN_SERVICE: &str = "com.mistysys.desktop.editor.openrouter.v1";
const KEYCHAIN_ACCOUNT: &str = "api_key";
const OPENROUTER_API_BASE: &str = "https://openrouter.ai/api/v1";
const MAX_PROMPT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterStatus {
    pub has_key: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterSpending {
    pub label: String,
    pub usage: f64,
    pub limit: Option<f64>,
    pub limit_remaining: Option<f64>,
    pub is_free_tier: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterModel {
    pub id: String,
    pub name: String,
    pub context_length: Option<u64>,
    pub prompt_price: Option<String>,
    pub completion_price: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterCompleteRequest {
    /// Names this request, so the page can stop it.
    #[serde(default)]
    pub request_id: Option<String>,
    pub feature: String,
    pub model: String,
    /// Relative to `workspace_root`.
    pub file_path: String,
    pub workspace_root: String,
    pub system_prompt: String,
    pub user_prompt: String,
    #[serde(default)]
    pub max_tokens: Option<u32>,
    #[serde(default)]
    pub temperature: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterCompleteResponse {
    pub text: String,
    pub model: String,
    /// Set when the reply stopped at the length limit.
    pub truncated: bool,
}

async fn load_key() -> Result<Option<Zeroizing<String>>, String> {
    tokio::task::spawn_blocking(|| {
        storage::keychain::load(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
            .map(|opt| opt.map(Zeroizing::new))
            .map_err(|err| format!("Couldn't read OpenRouter key from secret store: {err}"))
    })
    .await
    .map_err(|err| err.to_string())?
}

async fn saved_key() -> Result<Zeroizing<String>, String> {
    load_key()
        .await?
        .filter(|key| !key.trim().is_empty())
        .ok_or_else(|| "Add an OpenRouter API key in Settings → Editor first.".to_string())
}

fn http_client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(timeout)
        .user_agent("Misty-Editor/1.0")
        .build()
        .map_err(|err| format!("Couldn't prepare HTTP client: {err}"))
}

#[tauri::command]
pub async fn editor_openrouter_status<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<OpenRouterStatus, String> {
    person_window(&webview)?;
    let key = load_key().await?;
    Ok(OpenRouterStatus {
        has_key: key.as_deref().is_some_and(|k| !k.trim().is_empty()),
    })
}

#[tauri::command]
pub async fn editor_openrouter_set_key<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    api_key: String,
) -> Result<OpenRouterStatus, String> {
    person_window(&webview)?;
    let trimmed = Zeroizing::new(api_key.trim().to_owned());
    if trimmed.is_empty() {
        return Err("Enter an OpenRouter API key.".into());
    }
    if trimmed.len() > 512 || trimmed.contains('\n') || trimmed.contains('\r') {
        return Err("That doesn't look like a valid OpenRouter API key.".into());
    }
    tokio::task::spawn_blocking(move || {
        storage::keychain::store(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT, trimmed.as_str())
            .map_err(|err| format!("Couldn't save OpenRouter key: {err}"))
    })
    .await
    .map_err(|err| err.to_string())??;
    Ok(OpenRouterStatus { has_key: true })
}

#[tauri::command]
pub async fn editor_openrouter_clear_key<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<OpenRouterStatus, String> {
    person_window(&webview)?;
    tokio::task::spawn_blocking(|| {
        storage::keychain::delete(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
            .map_err(|err| format!("Couldn't remove OpenRouter key: {err}"))
    })
    .await
    .map_err(|err| err.to_string())??;
    Ok(OpenRouterStatus { has_key: false })
}

#[tauri::command]
pub async fn editor_openrouter_spending<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<OpenRouterSpending, String> {
    person_window(&webview)?;
    let key = saved_key().await?;
    let client = http_client(Duration::from_secs(15))?;
    let resp = client
        .get(format!("{OPENROUTER_API_BASE}/auth/key"))
        .bearer_auth(key.as_str())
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
    Ok(OpenRouterSpending {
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

#[tauri::command]
pub async fn editor_openrouter_models<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<Vec<OpenRouterModel>, String> {
    person_window(&webview)?;
    let key = saved_key().await?;
    models(OPENROUTER_API_BASE, key.as_str()).await
}

async fn models(base: &str, key: &str) -> Result<Vec<OpenRouterModel>, String> {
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
            models.push(OpenRouterModel {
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
async fn stoppable<T>(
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

fn stop_request(id: String) {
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

/// A window can only stop its own requests.
fn request_key(label: &str, id: &str) -> Option<String> {
    (!id.is_empty() && id.len() <= 64).then(|| format!("{label}\n{id}"))
}

#[tauri::command]
pub fn editor_openrouter_cancel<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    request_id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    if let Some(key) = request_key(webview.label(), &request_id) {
        stop_request(key);
    }
    Ok(())
}

#[tauri::command]
pub async fn editor_openrouter_complete<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    request: OpenRouterCompleteRequest,
) -> Result<OpenRouterCompleteResponse, String> {
    person_window(&webview)?;
    let id = request
        .request_id
        .as_deref()
        .and_then(|id| request_key(webview.label(), id));
    stoppable(id, async move {
        check_request(&request).await?;
        let key = saved_key().await?;
        complete(OPENROUTER_API_BASE, key.as_str(), &request).await
    })
    .await
}

async fn check_request(request: &OpenRouterCompleteRequest) -> Result<(), String> {
    let (root, relative) = (request.workspace_root.clone(), request.file_path.clone());
    let secret = is_sensitive_code_path(&relative)
        || tokio::task::spawn_blocking(move || leads_to_secret(Path::new(&root), &relative))
            .await
            .unwrap_or(true);
    if secret {
        return Err("This file may hold secrets, so Misty never sends it to OpenRouter.".into());
    }
    if request.user_prompt.len() + request.system_prompt.len() > MAX_PROMPT_BYTES {
        return Err("Selection or context is too large to send.".into());
    }
    if request.model.trim().is_empty() {
        return Err("Choose a model in Settings → Editor first.".into());
    }
    Ok(())
}

async fn complete(
    base: &str,
    key: &str,
    request: &OpenRouterCompleteRequest,
) -> Result<OpenRouterCompleteResponse, String> {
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
fn read_reply(
    body: &serde_json::Value,
    model: &str,
    autocomplete: bool,
) -> Result<OpenRouterCompleteResponse, String> {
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
    Ok(OpenRouterCompleteResponse {
        text: text.to_owned(),
        model: body["model"].as_str().unwrap_or(model).to_owned(),
        truncated,
    })
}

#[cfg(test)]
#[path = "openrouter_tests.rs"]
mod tests;
