//! Signing in to Google Drive, OneDrive and Dropbox, under clients the person registers with each
//! vendor and enters in Hub, on a computer or a phone. A sign-in uses PKCE and a state value,
//! opens the vendor's own page in the system's browser, and listens for the answer on this device.
//! Google and Microsoft take any port there; Dropbox matches its redirect exactly, so its sign-in
//! always listens on 127.0.0.1:53682. Whoever asks keeps the tokens; this module only gets them.
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

use crate::sources::web;

const SIGN_IN_WITHIN: Duration = Duration::from_secs(600);
const REQUEST_MOST: usize = 16 * 1024;

pub type Secrets = BTreeMap<String, String>;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClientIds {
    pub gdrive_client_id: String,
    pub onedrive_client_id: String,
    pub dropbox_client_id: String,
}

/// What the page shows. Whether Google's secret is saved, never the secret.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudClients {
    #[serde(flatten)]
    pub ids: ClientIds,
    pub gdrive_secret_saved: bool,
}

/// What the page changes: a field left out stays as it is, and an empty one is taken away.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClientsChange {
    pub gdrive_client_id: Option<String>,
    pub gdrive_client_secret: Option<String>,
    pub onedrive_client_id: Option<String>,
    pub dropbox_client_id: Option<String>,
}

impl ClientIds {
    pub fn change(&mut self, change: &ClientsChange) {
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

struct Vendor {
    authorize: &'static str,
    token: &'static str,
    scope: &'static str,
    extra: &'static [(&'static str, &'static str)],
    client_id: String,
    host: &'static str,
    port: u16,
}

pub fn is_known(service: &str) -> bool {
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
        return Err(
            "Add that storage's client ID in Hub, under Storage, then sign in again.".into(),
        );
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
    google_secret: Option<String>,
    address: &str,
    mut form: Vec<(&str, String)>,
) -> Result<Secrets, String> {
    if let Some(secret) = google_secret {
        form.push(("client_secret", secret));
    }
    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form.iter().map(|(key, value)| (*key, value.as_str())))
        .finish();
    let response = web::client()
        .map_err(|error| error.to_string())?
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
                "The storage refused the client in Hub, under Storage. Check its ID and secret."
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

/// Whether credentials can be used as they are: keys and passwords always, a token until a minute
/// before it runs out.
pub fn is_fresh(secrets: &Secrets) -> bool {
    !secrets.contains_key("service")
        || secrets
            .get("expires_at")
            .and_then(|at| at.parse::<i64>().ok())
            .is_some_and(|at| at > now_s() + 60)
}

/// The same, unless its token is the one the service has just refused.
pub fn is_usable(secrets: &Secrets, refused: Option<&str>) -> bool {
    is_fresh(secrets)
        && refused
            .is_none_or(|refused| secrets.get("access_token").map(String::as_str) != Some(refused))
}

/// Another token for a place whose own has run out. `google_secret` goes only to Google.
pub async fn refresh(
    secrets: &mut Secrets,
    clients: &ClientIds,
    google_secret: Option<String>,
) -> Result<(), String> {
    let service = secrets.get("service").cloned().unwrap_or_default();
    let refresh = secrets
        .get("refresh_token")
        .cloned()
        .ok_or("Sign in to that storage again.")?;
    let vendor = ready_vendor(&service, clients)?;
    let fresh = token_request(
        google_secret.filter(|_| service == "gdrive"),
        vendor.token,
        vec![
            ("grant_type", "refresh_token".to_owned()),
            ("refresh_token", refresh),
            ("client_id", vendor.client_id),
        ],
    )
    .await?;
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

/// A sign-in under way, listening for the vendor's answer.
pub struct SignIn {
    service: String,
    listener: TcpListener,
    asked: Asked,
    heard: Arc<AtomicBool>,
}

struct Asked {
    vendor: Vendor,
    redirect: String,
    state: String,
    verifier: String,
}

impl Asked {
    fn new(vendor: Vendor, port: u16) -> Self {
        Self {
            redirect: format!("http://{}:{port}/callback", vendor.host),
            state: random_text(),
            verifier: random_text(),
            vendor,
        }
    }

    fn page(&self) -> Result<String, String> {
        let mut page = url::Url::parse(self.vendor.authorize).map_err(|error| error.to_string())?;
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
}

impl SignIn {
    pub async fn open(service: &str, clients: &ClientIds) -> Result<Self, String> {
        let vendor = ready_vendor(service, clients)?;
        let busy = |_| {
            "Misty couldn't start the sign-in, since another app is using its port. Try again."
                .to_owned()
        };
        let listener = TcpListener::bind(("127.0.0.1", vendor.port))
            .await
            .map_err(busy)?;
        let port = listener.local_addr().map_err(busy)?.port();
        Ok(Self {
            service: service.to_owned(),
            listener,
            asked: Asked::new(vendor, port),
            heard: Arc::default(),
        })
    }

    /// The vendor's own page, for the system's browser.
    pub fn page(&self) -> Result<String, String> {
        self.asked.page()
    }

    /// Turns true once the vendor has sent its answer, so the page isn't needed any more.
    pub fn heard(&self) -> Arc<AtomicBool> {
        self.heard.clone()
    }

    /// Waits for the person to say yes there, and answers with what signs in from now on.
    pub async fn finish(self, google_secret: Option<String>) -> Result<Secrets, String> {
        let answer = first_answer(&self.listener, &self.asked.state);
        let code = tokio::time::timeout(SIGN_IN_WITHIN, answer)
            .await
            .map_err(|_| "The sign-in took too long. Try again.")??;
        self.heard.store(true, Ordering::Release);
        drop(self.listener);
        let mut secrets = token_request(
            google_secret.filter(|_| self.service == "gdrive"),
            self.asked.vendor.token,
            vec![
                ("grant_type", "authorization_code".to_owned()),
                ("code", code),
                ("redirect_uri", self.asked.redirect),
                ("client_id", self.asked.vendor.client_id),
                ("code_verifier", self.asked.verifier),
            ],
        )
        .await?;
        secrets.insert("service".to_owned(), self.service);
        Ok(secrets)
    }
}

#[cfg(test)]
#[path = "sign_in_tests.rs"]
mod tests;
