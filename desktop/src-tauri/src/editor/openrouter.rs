//! OpenRouter secret storage and direct-from-device proxy for Editor inline edit & autocomplete.
//!
//! Security invariants:
//! - The API key stays encrypted in this computer's local secret store (`storage::keychain`),
//!   never syncs, is never logged, and is never returned raw to the webview.
//! - Sensitive files (`.env`, private keys, credential stores, etc.) are refused before any
//!   network call is made.
//! - Every completion request specifies OpenRouter's zero-data-retention / no-collection routing
//!   (`"provider": { "data_collection": "deny", "zdr": true }`).

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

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
    pub feature: String,
    pub model: String,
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
pub struct OpenRouterCompleteResponse {
    pub text: String,
    pub model: String,
}

/// Hard-blocks files that commonly hold secrets from ever leaving this computer.
pub fn is_sensitive_code_path(file_path: &str) -> bool {
    let normalized = file_path.replace('\\', "/").to_ascii_lowercase();
    let basename = Path::new(&normalized)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&normalized);

    if basename == ".env" || basename.starts_with(".env.") || basename.ends_with(".env") {
        return true;
    }
    if matches!(
        basename,
        ".npmrc"
            | ".netrc"
            | ".pypirc"
            | ".htpasswd"
            | "id_rsa"
            | "id_dsa"
            | "id_ecdsa"
            | "id_ed25519"
            | "master.key"
            | "dev-master.key"
            | "misty.db"
            | "credentials.json"
            | "secrets.json"
            | "secrets.yaml"
            | "secrets.yml"
            | "secrets.toml"
            | ".secrets"
    ) {
        return true;
    }
    if [
        ".pem", ".key", ".p12", ".pfx", ".jks", ".keystore", ".kdbx", ".secret", ".secrets",
    ]
    .iter()
    .any(|ext| basename.ends_with(ext))
    {
        return true;
    }
    if basename.contains("credential") || basename.contains("private_key") || basename.contains("private-key") {
        return true;
    }
    if normalized.contains("/.ssh/") || normalized.contains("/.aws/") || normalized.contains("/.gnupg/") {
        return true;
    }
    false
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
    let key = load_key()
        .await?
        .filter(|k| !k.trim().is_empty())
        .ok_or_else(|| "Add an OpenRouter API key in Settings → Editor first.".to_string())?;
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
    let client = http_client(Duration::from_secs(15))?;
    let mut req = client.get(format!("{OPENROUTER_API_BASE}/models"));
    if let Ok(Some(key)) = load_key().await {
        if !key.trim().is_empty() {
            req = req.bearer_auth(key.as_str());
        }
    }
    let resp = req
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

#[tauri::command]
pub async fn editor_openrouter_complete<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    request: OpenRouterCompleteRequest,
) -> Result<OpenRouterCompleteResponse, String> {
    person_window(&webview)?;
    if is_sensitive_code_path(&request.file_path) {
        return Err(
            "This file may contain secrets (such as .env or private keys), so Misty never sends it to OpenRouter."
                .into(),
        );
    }
    if request.user_prompt.len() + request.system_prompt.len() > MAX_PROMPT_BYTES {
        return Err("Selection or context is too large to send.".into());
    }
    let model = request.model.trim();
    if model.is_empty() {
        return Err("Choose a model in Settings → Editor first.".into());
    }
    let key = load_key()
        .await?
        .filter(|k| !k.trim().is_empty())
        .ok_or_else(|| "Add an OpenRouter API key in Settings → Editor first.".to_string())?;

    let timeout = if request.feature == "autocomplete" {
        Duration::from_secs(12)
    } else {
        Duration::from_secs(45)
    };
    let client = http_client(timeout)?;
    let payload = serde_json::json!({
        "model": model,
        "messages": [
            { "role": "system", "content": request.system_prompt },
            { "role": "user", "content": request.user_prompt }
        ],
        "max_tokens": request.max_tokens.unwrap_or(if request.feature == "autocomplete" { 160 } else { 2048 }),
        "temperature": request.temperature.unwrap_or(0.1),
        "provider": {
            "data_collection": "deny",
            "zdr": true
        }
    });

    let resp = client
        .post(format!("{OPENROUTER_API_BASE}/chat/completions"))
        .bearer_auth(key.as_str())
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
            .and_then(|v| {
                v.get("error")
                    .and_then(|e| e.get("message"))
                    .and_then(|m| m.as_str())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(format!("OpenRouter couldn't complete that: {detail}"));
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|err| format!("Unexpected completion response from OpenRouter: {err}"))?;
    let text = body
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_owned();
    let used_model = body
        .get("model")
        .and_then(|m| m.as_str())
        .unwrap_or(model)
        .to_owned();

    Ok(OpenRouterCompleteResponse {
        text,
        model: used_model,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_sensitive_files_and_allows_source_files() {
        for blocked in [
            ".env",
            "apps/web/.env.local",
            "config/.env.production",
            "certs/server.pem",
            "keys/signing.key",
            "secrets.yaml",
            "credentials.json",
            "/Users/alice/.ssh/id_ed25519",
            "sub/.npmrc",
        ] {
            assert!(
                is_sensitive_code_path(blocked),
                "expected sensitive path to be blocked: {blocked}"
            );
        }
        for allowed in [
            "src/auth.ts",
            "src/env_config.ts",
            "packages/core/main.rs",
            "README.md",
            "pkg/server/handler.go",
        ] {
            assert!(
                !is_sensitive_code_path(allowed),
                "expected source file to be allowed: {allowed}"
            );
        }
    }
}
