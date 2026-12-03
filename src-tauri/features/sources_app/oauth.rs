//! Signing in to Google Drive, OneDrive and Dropbox, under clients the person registers with each
//! vendor and enters in Settings (kept in the app's database): PKCE with a loopback redirect, so no
//! client secret is needed where the vendor allows public clients. Google's desktop clients also
//! carry a client secret, which Google publishes as not secret. Google and
//! Microsoft take any loopback port; Dropbox matches its redirect exactly, so its sign-in always
//! listens on 127.0.0.1:53682. Tokens go straight to the keychain and are refreshed a minute before
//! they run out.
use std::collections::BTreeMap;

use base64::Engine;
use rand::Rng;
use rusqlite::{params, OptionalExtension};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sources::SourceId;
use tauri::Manager;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const CLIENTS_SCOPE: &str = "files:cloud-clients";

#[derive(Clone, Default, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CloudClients {
    gdrive_client_id: String,
    gdrive_client_secret: String,
    onedrive_client_id: String,
    dropbox_client_id: String,
}

fn store_of<R: tauri::Runtime>(manager: &impl Manager<R>) -> database::store::Store {
    manager
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store()
}

fn cloud_clients<R: tauri::Runtime>(manager: &impl Manager<R>) -> CloudClients {
    store_of(manager)
        .connect()
        .ok()
        .and_then(|connection| {
            connection
                .query_row(
                    "SELECT document FROM settings_state WHERE scope = ?1",
                    [CLIENTS_SCOPE],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .ok()
                .flatten()
        })
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_cloud_clients<R: tauri::Runtime>(
    manager: &impl Manager<R>,
    clients: &CloudClients,
) -> Result<(), String> {
    let connection = store_of(manager)
        .connect()
        .map_err(|_| "Misty couldn't read its settings.".to_owned())?;
    connection
        .execute(
            "INSERT INTO settings_state (scope, revision, document) VALUES (?1, 1, ?2)
             ON CONFLICT(scope) DO UPDATE SET revision = revision + 1, document = excluded.document",
            params![CLIENTS_SCOPE, serde_json::to_string(clients).map_err(|e| e.to_string())?],
        )
        .map(|_| ())
        .map_err(|_| "Misty couldn't save its settings.".to_owned())
}

#[tauri::command]
pub fn files_cloud_clients(
    app: tauri::AppHandle,
    webview: tauri::Webview,
) -> Result<CloudClients, String> {
    crate::project::person_window(&webview)?;
    Ok(cloud_clients(&app))
}

#[tauri::command]
pub fn files_set_cloud_clients(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    clients: CloudClients,
) -> Result<CloudClients, String> {
    crate::project::person_window(&webview)?;
    let trimmed = CloudClients {
        gdrive_client_id: clients.gdrive_client_id.trim().to_owned(),
        gdrive_client_secret: clients.gdrive_client_secret.trim().to_owned(),
        onedrive_client_id: clients.onedrive_client_id.trim().to_owned(),
        dropbox_client_id: clients.dropbox_client_id.trim().to_owned(),
    };
    save_cloud_clients(&app, &trimmed)?;
    Ok(trimmed)
}

struct Vendor {
    authorize: &'static str,
    token: &'static str,
    scope: &'static str,
    extra: &'static [(&'static str, &'static str)],
    client_id: String,
    client_secret: Option<String>,
    port: u16,
}

fn is_known(service: &str) -> bool {
    matches!(service, "gdrive" | "onedrive" | "dropbox")
}

fn vendor(service: &str, clients: &CloudClients) -> Option<Vendor> {
    Some(match service {
        "gdrive" => Vendor {
            authorize: "https://accounts.google.com/o/oauth2/v2/auth",
            token: "https://oauth2.googleapis.com/token",
            scope: "https://www.googleapis.com/auth/drive",
            extra: &[("access_type", "offline"), ("prompt", "consent")],
            client_id: clients.gdrive_client_id.clone(),
            client_secret: Some(clients.gdrive_client_secret.clone())
                .filter(|secret| !secret.is_empty()),
            port: 0,
        },
        "onedrive" => Vendor {
            authorize: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
            token: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
            scope: "offline_access Files.ReadWrite.All",
            extra: &[],
            client_id: clients.onedrive_client_id.clone(),
            client_secret: None,
            port: 0,
        },
        "dropbox" => Vendor {
            authorize: "https://www.dropbox.com/oauth2/authorize",
            token: "https://api.dropboxapi.com/oauth2/token",
            scope: "",
            extra: &[("token_access_type", "offline")],
            client_id: clients.dropbox_client_id.clone(),
            client_secret: None,
            port: 53682,
        },
        _ => return None,
    })
}

fn random_text() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn challenge_of(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn now_s() -> i64 {
    chrono::Utc::now().timestamp()
}

async fn token_request(
    vendor: &Vendor,
    form: Vec<(&str, String)>,
) -> Result<BTreeMap<String, String>, String> {
    let http = crate::engine_config::support::http_client().map_err(|error| error.to_string())?;
    let mut form = form;
    if let Some(secret) = &vendor.client_secret {
        form.push(("client_secret", secret.clone()));
    }
    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form.iter().map(|(key, value)| (*key, value.as_str())))
        .finish();
    let response = http
        .post(vendor.token)
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|_| "The storage's sign-in didn't answer. Try again.".to_owned())?;
    let ok = response.status().is_success();
    let value: Value = response.json().await.unwrap_or(Value::Null);
    let access = value["access_token"]
        .as_str()
        .filter(|_| ok)
        .ok_or_else(|| {
            value["error_description"]
                .as_str()
                .or_else(|| value["error"].as_str())
                .unwrap_or("The sign-in didn't finish.")
                .to_owned()
        })?;
    let mut tokens = BTreeMap::new();
    tokens.insert("access_token".to_owned(), access.to_owned());
    if let Some(refresh) = value["refresh_token"].as_str() {
        tokens.insert("refresh_token".to_owned(), refresh.to_owned());
    }
    let expires = value["expires_in"].as_i64().unwrap_or(3600);
    tokens.insert("expires_at".to_owned(), (now_s() + expires).to_string());
    Ok(tokens)
}

fn run_async<T>(future: impl std::future::Future<Output = T>) -> T {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => tokio::task::block_in_place(|| handle.block_on(future)),
        Err(_) => tauri::async_runtime::block_on(future),
    }
}

pub(crate) fn keep_fresh(
    id: &SourceId,
    secrets: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let expires: i64 = secrets
        .get("expires_at")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    if expires > now_s() + 60 {
        return Ok(());
    }
    let service = secrets.get("service").cloned().unwrap_or_default();
    if !is_known(&service) {
        return Err("That storage's sign-in isn't known.".into());
    }
    let refresh = secrets
        .get("refresh_token")
        .cloned()
        .ok_or("Sign in to that storage again.")?;
    let app = super::APP
        .get()
        .ok_or("Misty isn't ready to sign in yet.")?;
    let vendor =
        vendor(&service, &cloud_clients(app)).ok_or("That storage's sign-in isn't known.")?;
    let client_id = vendor.client_id.clone();
    if client_id.is_empty() {
        return Err("Add that storage's client ID in Settings, then sign in again.".into());
    }
    let fresh = run_async(token_request(
        &vendor,
        vec![
            ("grant_type", "refresh_token".to_owned()),
            ("refresh_token", refresh),
            ("client_id", client_id),
        ],
    ))?;
    secrets.extend(fresh);
    super::save_secrets(id, secrets)
}

fn callback_code(request: &str, state: &str) -> Option<Result<String, String>> {
    let target = request.lines().next()?.split_whitespace().nth(1)?;
    let url = url::Url::parse(&format!("http://127.0.0.1{target}")).ok()?;
    if url.path() != "/callback" {
        return None;
    }
    let field = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    if field("state").as_deref() != Some(state) {
        return Some(Err("The sign-in came back for another request.".into()));
    }
    Some(match field("code") {
        Some(code) => Ok(code),
        None => Err("The sign-in was cancelled.".into()),
    })
}

const DONE: &str = "<!doctype html><meta charset=utf-8><title>Misty</title><p>You're signed in. You can close this tab and go back to Misty.</p>";

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignInRequest {
    service: String,
    name: String,
    #[serde(default)]
    root: String,
    #[serde(default)]
    contents: bool,
}

#[tauri::command]
pub async fn sources_cloud_sign_in<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    request: SignInRequest,
) -> Result<String, String> {
    crate::project::person_window(&webview)?;
    if !is_known(&request.service) {
        return Err("Misty doesn't sign in to that storage.".to_owned());
    }
    let clients = cloud_clients(&webview);
    let vendor =
        vendor(&request.service, &clients).ok_or("Misty doesn't sign in to that storage.")?;
    let client_id = vendor.client_id.clone();
    if client_id.is_empty() {
        return Err("Add that storage's client ID in Settings, then try again.".to_owned());
    }
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", vendor.port))
        .await
        .map_err(|_| "Misty couldn't start the sign-in. Try again.".to_owned())?;
    let port = listener
        .local_addr()
        .map_err(|_| "Misty couldn't start the sign-in. Try again.".to_owned())?
        .port();
    let redirect = format!("http://127.0.0.1:{port}/callback");
    let state = random_text();
    let verifier = random_text();
    let mut authorize = url::Url::parse(vendor.authorize).map_err(|error| error.to_string())?;
    {
        let mut query = authorize.query_pairs_mut();
        query
            .append_pair("response_type", "code")
            .append_pair("client_id", &client_id)
            .append_pair("redirect_uri", &redirect)
            .append_pair("code_challenge", &challenge_of(&verifier))
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", &state);
        if !vendor.scope.is_empty() {
            query.append_pair("scope", vendor.scope);
        }
        for (key, value) in vendor.extra {
            query.append_pair(key, value);
        }
    }
    let service = request.service.clone();
    tauri::async_runtime::spawn(async move {
        let code = tokio::time::timeout(std::time::Duration::from_secs(600), async {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    continue;
                };
                let mut buffer = vec![0u8; 8192];
                let read = socket.read(&mut buffer).await.unwrap_or(0);
                let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
                let Some(outcome) = callback_code(&text, &state) else {
                    let _ = socket.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").await;
                    continue;
                };
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{DONE}",
                    DONE.len()
                );
                let _ = socket.write_all(answer.as_bytes()).await;
                return outcome;
            }
        })
        .await;
        let Ok(Ok(code)) = code else {
            return;
        };
        let Some(vendor) = vendor_of(&service, &clients) else {
            return;
        };
        let tokens = token_request(
            &vendor,
            vec![
                ("grant_type", "authorization_code".to_owned()),
                ("code", code),
                ("redirect_uri", redirect),
                ("client_id", client_id),
                ("code_verifier", verifier),
            ],
        )
        .await;
        let Ok(mut secrets) = tokens else { return };
        secrets.insert("service".to_owned(), service.clone());
        let added = super::add_cloud(super::CloudRequest::from_sign_in(
            service,
            request.name,
            request.root,
            secrets,
            request.contents,
        ))
        .await;
        if let Err(error) = added {
            eprintln!("Misty couldn't add the storage: {error}");
        }
    });
    Ok(authorize.into())
}

fn vendor_of(service: &str, clients: &CloudClients) -> Option<Vendor> {
    vendor(service, clients)
}

#[cfg(test)]
#[path = "oauth_tests.rs"]
mod tests;
