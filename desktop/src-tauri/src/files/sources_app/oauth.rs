//! Signing in to Google Drive, OneDrive and Dropbox on this computer (`misty_core::sources::sign_in`). The client
//! IDs are kept in the app's database; the secret Google gives its desktop clients goes to the
//! keychain-backed store and is never handed back to the page. Tokens go straight to that store too,
//! and are refreshed a minute before they run out.
use misty_core::sources::sign_in::{is_known, ClientIds, ClientsChange, CloudClients, SignIn};

use super::*;

const FAILED: &str = "sources://sign-in-failed";
const CLIENTS_SCOPE: &str = "files:cloud-clients";
const GOOGLE_SECRET: &str = "gdrive-client";

fn client_ids(store: &misty_core::storage::store::Store) -> ClientIds {
    setting(store, CLIENTS_SCOPE).unwrap_or_default()
}

fn google_secret() -> Result<Option<String>, String> {
    credential_store::load(SECRETS, GOOGLE_SECRET)
        .map_err(|_| "Misty couldn't read Google's client secret.".to_owned())
}

fn clients(store: &misty_core::storage::store::Store) -> Result<CloudClients, String> {
    Ok(CloudClients {
        ids: client_ids(store),
        gdrive_secret_saved: google_secret()?.is_some(),
    })
}

#[tauri::command]
pub async fn files_cloud_clients(
    app: AppHandle,
    webview: tauri::Webview,
) -> Result<CloudClients, String> {
    person_window(&webview)?;
    blocking(move || clients(&settings_of(&app))).await
}

#[tauri::command]
pub async fn files_set_cloud_clients(
    app: AppHandle,
    webview: tauri::Webview,
    clients: ClientsChange,
) -> Result<CloudClients, String> {
    person_window(&webview)?;
    blocking(move || {
        let store = settings_of(&app);
        match clients.gdrive_client_secret.as_deref().map(str::trim) {
            None => {}
            Some("") => credential_store::delete(SECRETS, GOOGLE_SECRET)
                .map_err(|_| "Misty couldn't delete Google's client secret.")?,
            Some(secret) => credential_store::store(SECRETS, GOOGLE_SECRET, secret)
                .map_err(|_| "Misty couldn't keep Google's client secret.")?,
        }
        let mut ids = client_ids(&store);
        ids.change(&clients);
        save_setting(&store, CLIENTS_SCOPE, &ids)?;
        self::clients(&store)
    })
    .await
}

fn run_async<T>(future: impl std::future::Future<Output = T>) -> T {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => tokio::task::block_in_place(|| handle.block_on(future)),
        Err(_) => tauri::async_runtime::block_on(future),
    }
}

pub(super) fn refresh(secrets: &mut Secrets) -> Result<(), String> {
    let clients = client_ids(&settings_of(crate::files::app()?));
    let google = google_secret()?;
    run_async(misty_core::sources::sign_in::refresh(
        secrets, &clients, google,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInRequest {
    service: String,
    name: String,
    #[serde(default)]
    root: String,
    #[serde(default)]
    contents: bool,
}

async fn finish(sign_in: SignIn, request: SignInRequest) -> Result<(), String> {
    let secrets = sign_in.finish(google_secret()?).await?;
    add_cloud(CloudRequest {
        id: None,
        service: request.service,
        name: request.name,
        root: request.root,
        options: BTreeMap::new(),
        secrets,
        contents: request.contents,
    })
    .await
    .map(drop)
}

/// The sign-in under way. Starting another gives up on one the person left open in the browser.
static WAITING: tokio::sync::Mutex<Option<tauri::async_runtime::JoinHandle<()>>> =
    tokio::sync::Mutex::const_new(None);

#[derive(Clone, Serialize)]
struct SignInFailed {
    service: String,
    error: String,
}

/// The vendor's sign-in page, for the page to open in the system browser. What follows is told by
/// `sources://changed` once the place is there, or `sources://sign-in-failed`.
#[tauri::command]
pub async fn sources_cloud_sign_in<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    request: SignInRequest,
) -> Result<String, String> {
    person_window(&webview)?;
    if !is_known(&request.service) {
        return Err("Misty doesn't sign in to that storage.".to_owned());
    }
    let clients = client_ids(&settings_of(crate::files::app()?));
    let mut waiting = WAITING.lock().await;
    if let Some(before) = waiting.take() {
        before.abort();
        let _ = before.await;
    }
    let sign_in = SignIn::open(&request.service, &clients).await?;
    let page = sign_in.page()?;
    *waiting = Some(tauri::async_runtime::spawn(async move {
        let service = request.service.clone();
        if let Err(error) = finish(sign_in, request).await {
            emit(FAILED, SignInFailed { service, error });
        }
    }));
    Ok(page)
}

#[cfg(test)]
#[path = "oauth_tests.rs"]
mod tests;
