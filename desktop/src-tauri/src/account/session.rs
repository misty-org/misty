use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use zeroize::{Zeroize, Zeroizing};

mod commands;
pub(crate) mod host_session;
pub(crate) mod proof;
mod refresh;
pub use commands::*;
pub(crate) use refresh::RefreshAnswer;

pub(crate) const TOKEN_TRANSPORT: (&str, &str) = ("x-misty-token-transport", "bearer");
const ACCESS_TOKEN_HEADER: HeaderName = HeaderName::from_static("x-misty-access-token");
const REFRESH_TOKEN_HEADER: HeaderName = HeaderName::from_static("x-misty-refresh-token");
const SESSION_ENDED_HEADER: HeaderName = HeaderName::from_static("x-misty-session-ended");

static CLIENTS: OnceLock<Mutex<HashMap<String, Arc<AccountClient>>>> = OnceLock::new();

pub(crate) enum Captured {
    Nothing,
    Signed,
    Ended,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Token {
    Access,
    Refresh,
    Neither,
}

struct Tokens {
    account_id: String,
    origin: String,
    access: Option<Zeroizing<String>>,
    refresh: Zeroizing<String>,
}

pub(crate) struct AccountClient {
    pub http: reqwest::Client,
    refresh_lock: tokio::sync::Mutex<()>,
    tokens: Mutex<Option<Tokens>>,
    account_id: Mutex<Option<String>>,
    nonce: Mutex<Option<String>>,
    ticket: Mutex<Option<(Zeroizing<String>, u64)>>,
}

#[derive(Serialize, Deserialize)]
struct SavedSession {
    account_id: String,
    origin: String,
    access: Option<String>,
    refresh: String,
}

impl Drop for SavedSession {
    fn drop(&mut self) {
        self.refresh.zeroize();
        self.access.zeroize();
    }
}

pub(crate) fn server(raw: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(raw).map_err(|_| "Invalid API URL")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Invalid API URL".into());
    }
    Ok(url)
}
fn key(url: &url::Url, account_id: &str) -> String {
    format!("{}\n{}", url.origin().ascii_serialization(), account_id)
}
fn clients() -> &'static Mutex<HashMap<String, Arc<AccountClient>>> {
    CLIENTS.get_or_init(Default::default)
}

fn credential_io<T>(operation: impl FnOnce() -> std::io::Result<T>) -> Result<T, String> {
    let run = || operation().map_err(|error| error.to_string());
    if tokio::runtime::Handle::try_current()
        .is_ok_and(|handle| handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread)
    {
        tokio::task::block_in_place(run)
    } else {
        run()
    }
}

pub(crate) fn authorization(bearer: &str) -> Result<HeaderValue, String> {
    let mut value = HeaderValue::from_str(bearer).map_err(|_| "Invalid session token")?;
    value.set_sensitive(true);
    Ok(value)
}

pub(super) fn renderer_headers(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .filter(|(name, _)| {
            *name != reqwest::header::SET_COOKIE
                && !name
                    .as_str()
                    .eq_ignore_ascii_case(misty_core::auth::NONCE_HEADER)
                && *name != ACCESS_TOKEN_HEADER
                && *name != REFRESH_TOKEN_HEADER
                && *name != SESSION_ENDED_HEADER
        })
        .filter_map(|(name, value)| {
            value
                .to_str()
                .ok()
                .map(|value| (name.to_string(), value.to_string()))
        })
        .collect()
}

impl AccountClient {
    pub(super) fn new() -> Result<Arc<Self>, String> {
        let http = reqwest::Client::builder()
            .user_agent(format!(
                "MistyDesktop/{} ({})",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS
            ))
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(90))
            .build()
            .map_err(|_| "Could not initialize account HTTP client")?;
        Ok(Arc::new(Self {
            http,
            refresh_lock: Default::default(),
            tokens: Mutex::new(None),
            account_id: Mutex::new(None),
            nonce: Mutex::new(None),
            ticket: Mutex::new(None),
        }))
    }
    pub(crate) fn require_account(&self, url: &url::Url, expected: &str) -> Result<(), String> {
        let saved = self
            .snapshot(url)?
            .ok_or("Sign in before connecting browser sync")?;
        if saved.account_id != expected {
            return Err("The native account does not match this workspace".into());
        }
        Ok(())
    }
    pub(crate) fn access_header(&self) -> Option<String> {
        self.access()
            .map(|access| format!("{} {}", misty_core::auth::SCHEME, access.as_str()))
    }
    fn access(&self) -> Option<Zeroizing<String>> {
        let tokens = self.tokens.lock().ok()?;
        tokens.as_ref()?.access.clone()
    }
    fn refresh_token(&self, url: &url::Url) -> Option<Zeroizing<String>> {
        let tokens = self.tokens.lock().ok()?;
        tokens
            .as_ref()
            .filter(|tokens| tokens.origin == url.origin().ascii_serialization())
            .map(|tokens| tokens.refresh.clone())
    }
    pub(crate) fn has_refresh(&self, url: &url::Url) -> bool {
        self.refresh_token(url).is_some()
    }
    pub(crate) fn authorize(
        &self,
        builder: reqwest::RequestBuilder,
        method: &reqwest::Method,
        url: &url::Url,
        token: Token,
    ) -> Result<reqwest::RequestBuilder, String> {
        let (credential, access) = match token {
            Token::Access => {
                let access = self.access();
                (access.clone(), access)
            }
            Token::Refresh => (self.refresh_token(url), None),
            Token::Neither => (None, None),
        };
        let nonce = self.nonce.lock().ok().and_then(|nonce| nonce.clone());
        let mut builder = builder.header(
            misty_core::auth::HEADER,
            proof::proof(
                url,
                method,
                access.as_deref().map(String::as_str),
                nonce.as_deref(),
            )?,
        );
        if let Some(credential) = credential {
            builder = builder.header(
                AUTHORIZATION,
                authorization(&format!(
                    "{} {}",
                    misty_core::auth::SCHEME,
                    credential.as_str()
                ))?,
            );
        }
        Ok(builder)
    }
    pub(crate) fn heard(&self, status: u16, headers: &HeaderMap) -> bool {
        let Some(nonce) = proof::nonce_in(headers) else {
            return false;
        };
        let fresh = match self.nonce.lock() {
            Ok(mut held) => {
                let changed = held.as_deref() != Some(nonce.as_str());
                *held = Some(nonce);
                changed
            }
            Err(_) => false,
        };
        proof::wants_nonce(status, headers) && fresh
    }
    pub(crate) fn kept_ticket(&self, lasting: Duration) -> Option<String> {
        let held = self.ticket.lock().ok()?;
        let (ticket, expiry) = held.as_ref()?;
        (*expiry > now().saturating_add(lasting.as_secs())).then(|| ticket.to_string())
    }
    pub(crate) fn keep_ticket(&self, ticket: &str, lasting: u64) {
        if let Ok(mut held) = self.ticket.lock() {
            *held = Some((
                Zeroizing::new(ticket.to_owned()),
                now().saturating_add(lasting),
            ));
        }
    }
    #[cfg(test)]
    pub(super) fn refresh_header(&self, url: &url::Url) -> Option<String> {
        self.refresh_token(url)
            .map(|refresh| format!("{} {}", misty_core::auth::SCHEME, refresh.as_str()))
    }
    fn snapshot(&self, url: &url::Url) -> Result<Option<SavedSession>, String> {
        let tokens = self
            .tokens
            .lock()
            .map_err(|_| "Account session unavailable")?;
        Ok(tokens
            .as_ref()
            .filter(|tokens| tokens.origin == url.origin().ascii_serialization())
            .map(|tokens| SavedSession {
                account_id: tokens.account_id.clone(),
                origin: tokens.origin.clone(),
                access: tokens.access.as_ref().map(|access| access.to_string()),
                refresh: tokens.refresh.to_string(),
            }))
    }
    fn set_tokens(&self, url: &url::Url, access: &str, refresh: &str) -> Result<String, String> {
        let (subject, _) = identity(refresh, "refresh")?;
        if identity(access, "access")?.0 != subject {
            return Err("Account session mismatch".into());
        }
        *self
            .tokens
            .lock()
            .map_err(|_| "Account session unavailable")? = Some(Tokens {
            account_id: subject.clone(),
            origin: url.origin().ascii_serialization(),
            access: Some(Zeroizing::new(access.to_owned())),
            refresh: Zeroizing::new(refresh.to_owned()),
        });
        Ok(subject)
    }
    pub(super) fn clear(&self) -> Result<(), String> {
        *self
            .tokens
            .lock()
            .map_err(|_| "Account session unavailable")? = None;
        if let Ok(mut ticket) = self.ticket.lock() {
            *ticket = None;
        }
        Ok(())
    }
    pub(crate) fn capture(&self, url: &url::Url, headers: &HeaderMap) -> Result<Captured, String> {
        if headers.contains_key(SESSION_ENDED_HEADER) {
            self.clear()?;
            self.persist(url)?;
            return Ok(Captured::Ended);
        }
        let token = |name| {
            headers
                .get(name)
                .and_then(|value: &HeaderValue| value.to_str().ok())
        };
        let (Some(access), Some(refresh)) =
            (token(&ACCESS_TOKEN_HEADER), token(&REFRESH_TOKEN_HEADER))
        else {
            return Ok(Captured::Nothing);
        };
        self.set_tokens(url, access, refresh)?;
        self.persist(url)?;
        Ok(Captured::Signed)
    }
    pub(crate) fn persist(&self, url: &url::Url) -> Result<Option<String>, String> {
        if let Some(saved) = self.snapshot(url)? {
            let encoded = Zeroizing::new(
                serde_json::to_string(&saved).map_err(|_| "Could not encode account session")?,
            );
            credential_io(|| {
                misty_core::storage::keychain::account::store(
                    &key(url, &saved.account_id),
                    &encoded,
                )
            })?;
            *self
                .account_id
                .lock()
                .map_err(|_| "Account session unavailable")? = Some(saved.account_id.clone());
            return Ok(Some(saved.account_id.clone()));
        }
        let mut account_id = self
            .account_id
            .lock()
            .map_err(|_| "Account session unavailable")?;
        if let Some(saved_account) = account_id.as_deref() {
            credential_io(|| {
                misty_core::storage::keychain::account::delete(&key(url, saved_account))
            })?;
            *account_id = None;
        }
        Ok(None)
    }
    fn restore(url: &url::Url, account_id: &str, value: &str) -> Result<Option<Arc<Self>>, String> {
        let saved: SavedSession =
            serde_json::from_str(value).map_err(|_| "Invalid saved session")?;
        if saved.account_id != account_id || saved.origin != url.origin().ascii_serialization() {
            return Err("Saved session does not match this server and account".into());
        }
        let (subject, expiry) = identity(&saved.refresh, "refresh")?;
        if subject != account_id {
            return Err("Saved session account mismatch".into());
        }
        if expiry <= now() {
            return Ok(None);
        }
        let mut access = None;
        if let Some(saved_access) = &saved.access {
            let (subject, expiry) = identity(saved_access, "access")?;
            if subject != account_id {
                return Err("Saved access token account mismatch".into());
            }
            if expiry > now() {
                access = Some(Zeroizing::new(saved_access.clone()));
            }
        }
        let client = Self::new()?;
        *client
            .tokens
            .lock()
            .map_err(|_| "Account session unavailable")? = Some(Tokens {
            account_id: account_id.to_owned(),
            origin: saved.origin.clone(),
            access,
            refresh: Zeroizing::new(saved.refresh.clone()),
        });
        *client
            .account_id
            .lock()
            .map_err(|_| "Account session unavailable")? = Some(account_id.to_owned());
        Ok(Some(client))
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn identity(token: &str, kind: &str) -> Result<(String, u64), String> {
    if token.len() > 4096 || token.split('.').count() != 3 {
        return Err("Invalid session token".into());
    }
    let payload = URL_SAFE_NO_PAD
        .decode(token.split('.').nth(1).unwrap_or_default())
        .map_err(|_| "Invalid session token")?;
    let claims: serde_json::Value =
        serde_json::from_slice(&payload).map_err(|_| "Invalid session token")?;
    if claims["token_use"].as_str() != Some(kind) {
        return Err("Invalid session token purpose".into());
    }
    let subject = claims["sub"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or("Missing session account")?;
    let expiry = claims["exp"].as_u64().ok_or("Missing session expiry")?;
    Ok((subject.to_owned(), expiry))
}

pub(crate) fn current(url: &url::Url) -> Result<Arc<AccountClient>, String> {
    let mut map = clients()
        .lock()
        .map_err(|_| "Account session unavailable")?;
    let origin = url.origin().ascii_serialization();
    if let Some(client) = map.get(&origin) {
        return Ok(client.clone());
    }
    let client = AccountClient::new()?;
    map.insert(origin, client.clone());
    Ok(client)
}
fn install(url: &url::Url, client: Arc<AccountClient>) -> Result<(), String> {
    clients()
        .lock()
        .map_err(|_| "Account session unavailable")?
        .insert(url.origin().ascii_serialization(), client);
    Ok(())
}
pub(super) fn activate(url: &url::Url, client: Arc<AccountClient>) -> Result<(), String> {
    let account = client.snapshot(url)?.map(|saved| saved.account_id.clone());
    install(url, client)?;
    set_account(url, account.as_deref());
    Ok(())
}
pub(super) fn set_account(url: &url::Url, account: Option<&str>) {
    crate::server_api::account_changed(url, account);
    #[cfg(not(test))]
    crate::host::account_changed(url, account);
    crate::browser::app_windows::set_scope(&crate::browser::profiles::account_scope(url, account));
}
fn has_active_account(url: &url::Url, account: Option<&str>) -> bool {
    account.filter(|id| !id.is_empty()).is_some_and(|account| {
        current(url).is_ok_and(|client| {
            client.snapshot(url).is_ok_and(|saved| {
                saved.is_some_and(|saved| {
                    saved.account_id == account
                        && identity(&saved.refresh, "refresh")
                            .is_ok_and(|(_, expiry)| expiry > now())
                })
            })
        })
    })
}

fn restore_preserves_scope(url: &url::Url, account: Option<&str>, scope: &str) -> bool {
    has_active_account(url, account)
        && scope == crate::browser::profiles::account_scope(url, account)
}

#[cfg(test)]
pub(crate) fn sign_in_for_tests(url: &url::Url, account: &str) {
    let token = |kind: &str| {
        let claims = serde_json::json!({ "sub": account, "token_use": kind, "exp": now() + 3600 });
        format!(
            "header.{}.signature",
            URL_SAFE_NO_PAD.encode(claims.to_string())
        )
    };
    let client = AccountClient::new().expect("an account client");
    client
        .set_tokens(url, &token("access"), &token("refresh"))
        .expect("test tokens");
    install(url, client).expect("the client is held");
}

#[cfg(test)]
mod tests;
