//! Keeps the OpenRouter key for inline edit and autocomplete, and asks for them.
//!
//! The key stays encrypted in this computer's local secret store (`storage::keychain`). It never
//! syncs, is never logged, and never goes back to the webview. The `openrouter` crate sends the
//! questions and refuses files that may hold secrets.

use std::path::Path;

use openrouter::{stop_request, stoppable, Model, Question, Reply, Spending, API, SECRET_FILE};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::secret_files::leads_to_secret;
use crate::project::person_window;

const KEYCHAIN_SERVICE: &str = "com.mistysys.desktop.editor.openrouter.v1";
const KEYCHAIN_ACCOUNT: &str = "api_key";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterStatus {
    pub has_key: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterCompleteRequest {
    /// Names this request, so the page can stop it.
    #[serde(default)]
    pub request_id: Option<String>,
    /// Where the question's `file_path` is.
    pub workspace_root: String,
    #[serde(flatten)]
    pub question: Question,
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
    let api_key = Zeroizing::new(api_key);
    let trimmed = Zeroizing::new(openrouter::checked_key(&api_key)?.to_owned());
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
) -> Result<Spending, String> {
    person_window(&webview)?;
    openrouter::spending(API, saved_key().await?.as_str()).await
}

#[tauri::command]
pub async fn editor_openrouter_models<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
) -> Result<Vec<Model>, String> {
    person_window(&webview)?;
    openrouter::models(API, saved_key().await?.as_str()).await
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
) -> Result<Reply, String> {
    person_window(&webview)?;
    let id = request
        .request_id
        .as_deref()
        .and_then(|id| request_key(webview.label(), id));
    stoppable(id, async move {
        check_request(&request).await?;
        let key = saved_key().await?;
        openrouter::complete(API, key.as_str(), &request.question).await
    })
    .await
}

/// A link in the project can lead to a secret file under another name.
async fn check_request(request: &OpenRouterCompleteRequest) -> Result<(), String> {
    openrouter::check(&request.question)?;
    let root = request.workspace_root.clone();
    let relative = request.question.file_path.clone();
    tokio::task::spawn_blocking(move || leads_to_secret(Path::new(&root), &relative))
        .await
        .map_err(|error| error.to_string())
        .and_then(|secret| {
            if secret {
                Err(SECRET_FILE.into())
            } else {
                Ok(())
            }
        })
}
