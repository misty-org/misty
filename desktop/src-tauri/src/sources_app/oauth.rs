//! Signing in to Google Drive, OneDrive and Dropbox, under clients the person registers with each
//! vendor and enters in Settings. The client IDs are kept in the app's database; the secret Google
//! gives its desktop clients goes to the keychain-backed store and is never handed back to the page.
//! A sign-in uses PKCE and a state value, opens the vendor's own page in the system browser, and
//! listens for the answer on this computer. Google and Microsoft take any port there; Dropbox
//! matches its redirect exactly, so its sign-in always listens on 127.0.0.1:53682. Tokens go
//! straight to the keychain-backed store and are refreshed a minute before they run out.
use std::time::Duration;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::Rng;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

use super::*;

const FAILED: &str = "sources://sign-in-failed";
const CLIENTS_SCOPE: &str = "files:cloud-clients";
const GOOGLE_SECRET: &str = "gdrive-client";
const SIGN_IN_WITHIN: Duration = Duration::from_secs(600);
const REQUEST_MOST: usize = 16 * 1024;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
struct ClientIds {
    gdrive_client_id: String,
    onedrive_client_id: String,
    dropbox_client_id: String,
}

/// What the page shows. Whether Google's secret is saved, never the secret.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudClients {
    #[serde(flatten)]
    ids: ClientIds,
    gdrive_secret_saved: bool,
}

/// What the page changes: a field left out stays as it is, and an empty one is taken away.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClientsChange {
    gdrive_client_id: Option<String>,
    gdrive_client_secret: Option<String>,
    onedrive_client_id: Option<String>,
    dropbox_client_id: Option<String>,
}

impl ClientIds {
    fn change(&mut self, change: &ClientsChange) {
        for (kept, next) in [
            (&mut self.gdrive_client_id, &change.gdrive_client_id),
            (&mut self.onedrive_client_id, &change.onedrive_client_id),
            (&mut self.dropbox_client_id, &change.dropbox_client_id),
        ] {
            if let Some(next) = next {
                *kept = next.trim().to_owned();
            }
        }
    }
}

fn client_ids(store: &storage::store::Store) -> ClientIds {
    setting(store, CLIENTS_SCOPE).unwrap_or_default()
}

fn google_secret() -> Result<Option<String>, String> {
    credential_store::load(SECRETS, GOOGLE_SECRET)
        .map_err(|_| "Misty couldn't read Google's client secret.".to_owned())
}

fn clients(store: &storage::store::Store) -> Result<CloudClients, String> {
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

struct Vendor {
    authorize: &'static str,
    token: &'static str,
    scope: &'static str,
    extra: &'static [(&'static str, &'static str)],
    client_id: String,
    host: &'static str,
    port: u16,
}

pub(super) fn is_known(service: &str) -> bool {
    matches!(service, "gdrive" | "onedrive" | "dropbox")
}

fn vendor(service: &str, clients: &ClientIds) -> Option<Vendor> {
    Some(match service {
        "gdrive" => Vendor {
            authorize: "https://accounts.google.com/o/oauth2/v2/auth",
            token: "https://oauth2.googleapis.com/token",
            scope: "https://www.googleapis.com/auth/drive",
            extra: &[("access_type", "offline"), ("prompt", "consent")],
            client_id: clients.gdrive_client_id.clone(),
            host: "127.0.0.1",
            port: 0,
        },
        "onedrive" => Vendor {
            authorize: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
            token: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
            scope: "offline_access Files.ReadWrite.All",
            extra: &[("prompt", "select_account")],
            client_id: clients.onedrive_client_id.clone(),
            // Microsoft lets the port differ from the registered one only for this name.
            host: "localhost",
            port: 0,
        },
        "dropbox" => Vendor {
            authorize: "https://www.dropbox.com/oauth2/authorize",
            token: "https://api.dropboxapi.com/oauth2/token",
            scope: "",
            extra: &[("token_access_type", "offline")],
            client_id: clients.dropbox_client_id.clone(),
            host: "127.0.0.1",
            port: 53682,
        },
        _ => return None,
    })
}

/// The vendor of a service, once the person has entered a client for it.
fn ready_vendor(service: &str, clients: &ClientIds) -> Result<Vendor, String> {
    let vendor = vendor(service, clients).ok_or("Misty doesn't sign in to that storage.")?;
    if vendor.client_id.is_empty() {
        return Err("Add that storage's client ID in Settings, then sign in again.".into());
    }
    Ok(vendor)
}

fn random_text() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn challenge_of(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn now_s() -> i64 {
    chrono::Utc::now().timestamp()
}

async fn token_request(
    service: &str,
    address: &str,
    mut form: Vec<(&str, String)>,
) -> Result<Secrets, String> {
    if service == "gdrive" {
        if let Some(secret) = google_secret()? {
            form.push(("client_secret", secret));
        }
    }
    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form.iter().map(|(key, value)| (*key, value.as_str())))
        .finish();
    let response = sources::web::client()
        .map_err(text)?
        .post(address)
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|_| "The storage's sign-in didn't answer. Try again.".to_owned())?;
    let accepted = response.status().is_success();
    let answer: Value = response.json().await.unwrap_or(Value::Null);
    tokens_of(accepted, &answer)
}

fn tokens_of(accepted: bool, answer: &Value) -> Result<Secrets, String> {
    let access = answer["access_token"].as_str().filter(|_| accepted);
    let Some(access) = access else {
        return Err(match answer["error"].as_str() {
            Some("invalid_grant") => "That sign-in ended. Sign in again.",
            Some("invalid_client" | "unauthorized_client") => {
                "The storage refused the client in Settings. Check its ID and secret."
            }
            _ => "The storage didn't accept the sign-in.",
        }
        .into());
    };
    let expires = answer["expires_in"].as_i64().unwrap_or(3600);
    let mut tokens = Secrets::from([
        ("access_token".to_owned(), access.to_owned()),
        ("expires_at".to_owned(), (now_s() + expires).to_string()),
    ]);
    if let Some(refresh) = answer["refresh_token"].as_str() {
        tokens.insert("refresh_token".to_owned(), refresh.to_owned());
    }
    Ok(tokens)
}

fn run_async<T>(future: impl std::future::Future<Output = T>) -> T {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => tokio::task::block_in_place(|| handle.block_on(future)),
        Err(_) => tauri::async_runtime::block_on(future),
    }
}

/// Whether credentials can be used as they are: keys and passwords always, a token until a minute
/// before it runs out.
pub(super) fn is_fresh(secrets: &Secrets) -> bool {
    !secrets.contains_key("service")
        || secrets
            .get("expires_at")
            .and_then(|at| at.parse::<i64>().ok())
            .is_some_and(|at| at > now_s() + 60)
}

/// The same, unless its token is the one the service has just refused.
pub(super) fn is_usable(secrets: &Secrets, refused: Option<&str>) -> bool {
    is_fresh(secrets)
        && refused
            .is_none_or(|refused| secrets.get("access_token").map(String::as_str) != Some(refused))
}

pub(super) fn refresh(secrets: &mut Secrets) -> Result<(), String> {
    let service = secrets.get("service").cloned().unwrap_or_default();
    let refresh = secrets
        .get("refresh_token")
        .cloned()
        .ok_or("Sign in to that storage again.")?;
    let store = settings_of(crate::files::app()?);
    let vendor = ready_vendor(&service, &client_ids(&store))?;
    let fresh = run_async(token_request(
        &service,
        vendor.token,
        vec![
            ("grant_type", "refresh_token".to_owned()),
            ("refresh_token", refresh),
            ("client_id", vendor.client_id),
        ],
    ))?;
    secrets.extend(fresh);
    Ok(())
}

/// The code in the browser's request, or why there is none. Nothing for a request that isn't the
/// vendor's answer to this sign-in, which goes on waiting: any page can send one here.
fn callback_code(request: &str, state: &str) -> Option<Result<String, String>> {
    let mut words = request.lines().next()?.split_whitespace();
    if words.next()? != "GET" {
        return None;
    }
    let url = url::Url::parse(&format!("http://127.0.0.1{}", words.next()?)).ok()?;
    let field = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    if url.path() != "/callback" || field("state").as_deref() != Some(state) {
        return None;
    }
    Some(field("code").ok_or_else(|| "The sign-in was cancelled.".to_owned()))
}

const ANSWERED: &str = "<!doctype html><meta charset=utf-8><title>Misty</title><p>You can close this tab and go back to Misty.</p>";

async fn first_answer(listener: &TcpListener, state: &str) -> Result<String, String> {
    loop {
        let Ok((mut socket, _)) = listener.accept().await else {
            continue;
        };
        let mut request = Vec::new();
        let asked = async {
            let mut buffer = [0u8; 2048];
            while request.len() < REQUEST_MOST && !request.ends_with(b"\r\n\r\n") {
                match socket.read(&mut buffer).await {
                    Ok(read) if read > 0 => request.extend_from_slice(&buffer[..read]),
                    _ => break,
                }
            }
        };
        // A browser opens connections it never uses, and one mustn't hold up the answer.
        let _ = tokio::time::timeout(Duration::from_secs(5), asked).await;
        let outcome = callback_code(&String::from_utf8_lossy(&request), state);
        let (status, page) = match outcome {
            Some(_) => ("200 OK", ANSWERED),
            None => ("404 Not Found", ""),
        };
        let answer = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}",
            page.len()
        );
        let _ = socket.write_all(answer.as_bytes()).await;
        if let Some(outcome) = outcome {
            return outcome;
        }
    }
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

struct SignIn {
    vendor: Vendor,
    redirect: String,
    state: String,
    verifier: String,
}

impl SignIn {
    fn new(vendor: Vendor, port: u16) -> Self {
        Self {
            redirect: format!("http://{}:{port}/callback", vendor.host),
            state: random_text(),
            verifier: random_text(),
            vendor,
        }
    }

    fn page(&self) -> Result<String, String> {
        let mut page = url::Url::parse(self.vendor.authorize).map_err(text)?;
        {
            let mut query = page.query_pairs_mut();
            query
                .append_pair("response_type", "code")
                .append_pair("client_id", &self.vendor.client_id)
                .append_pair("redirect_uri", &self.redirect)
                .append_pair("code_challenge", &challenge_of(&self.verifier))
                .append_pair("code_challenge_method", "S256")
                .append_pair("state", &self.state);
            if !self.vendor.scope.is_empty() {
                query.append_pair("scope", self.vendor.scope);
            }
            query.extend_pairs(self.vendor.extra);
        }
        Ok(page.into())
    }

    async fn finish(self, listener: TcpListener, request: SignInRequest) -> Result<(), String> {
        let code = tokio::time::timeout(SIGN_IN_WITHIN, first_answer(&listener, &self.state))
            .await
            .map_err(|_| "The sign-in took too long. Try again.")??;
        drop(listener);
        let mut secrets = token_request(
            &request.service,
            self.vendor.token,
            vec![
                ("grant_type", "authorization_code".to_owned()),
                ("code", code),
                ("redirect_uri", self.redirect),
                ("client_id", self.vendor.client_id),
                ("code_verifier", self.verifier),
            ],
        )
        .await?;
        secrets.insert("service".to_owned(), request.service.clone());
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
    let vendor = ready_vendor(&request.service, &clients)?;
    let mut waiting = WAITING.lock().await;
    if let Some(before) = waiting.take() {
        before.abort();
        let _ = before.await;
    }
    let busy = |_| {
        "Misty couldn't start the sign-in, since another app is using its port. Try again."
            .to_owned()
    };
    let listener = TcpListener::bind(("127.0.0.1", vendor.port))
        .await
        .map_err(busy)?;
    let sign_in = SignIn::new(vendor, listener.local_addr().map_err(busy)?.port());
    let page = sign_in.page()?;
    *waiting = Some(tauri::async_runtime::spawn(async move {
        let service = request.service.clone();
        if let Err(error) = sign_in.finish(listener, request).await {
            emit(FAILED, SignInFailed { service, error });
        }
    }));
    Ok(page)
}

#[cfg(test)]
#[path = "oauth_tests.rs"]
mod tests;
