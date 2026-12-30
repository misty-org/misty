use std::sync::{Arc, Mutex};

use base64::engine::general_purpose::STANDARD_NO_PAD;
use base64::Engine as _;
use misty_core::auth::ProofKey;
use misty_core::protocol::HostError;
use serde::{Deserialize, Serialize};

use crate::host::remote::realtime::{
    self, endpoint, lock, refreshed, send_once, send_proved, Call, Failure, Nonce, Vault,
    HOST_SESSION_PATH, REQUEST_TIMEOUT, SERVICE,
};

const MOST_ANSWER: usize = 256 * 1024;

/// A server, the key that proves requests to it, and the last nonce it sent.
pub(crate) struct Caller {
    pub base: url::Url,
    pub key: ProofKey,
    pub nonce: Nonce,
    pub http: reqwest::Client,
}

impl Caller {
    pub(crate) fn new(base: url::Url, key: ProofKey) -> Result<Self, String> {
        let http = realtime::http_client()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|error| error.to_string())?;
        Ok(Self {
            base,
            key,
            nonce: Nonce::default(),
            http,
        })
    }

    pub(crate) async fn send(
        &self,
        method: reqwest::Method,
        path: &str,
        access: Option<&str>,
        body: &serde_json::Value,
    ) -> Result<reqwest::Response, Failure> {
        let url = endpoint(&self.base, path);
        send_proved(
            &self.http,
            &self.key,
            &self.nonce,
            Call {
                method,
                url: &url,
                credential: access,
                access,
                body,
            },
        )
        .await
    }

    pub(super) async fn send_refresh(
        &self,
        path: &str,
        refresh: &str,
    ) -> Result<reqwest::Response, Failure> {
        let url = endpoint(&self.base, path);
        send_proved(
            &self.http,
            &self.key,
            &self.nonce,
            Call {
                method: reqwest::Method::POST,
                url: &url,
                credential: Some(refresh),
                access: None,
                body: &serde_json::json!({}),
            },
        )
        .await
    }

    /// True once the server confirms that the session is over.
    pub(crate) async fn sign_out(&self, refresh: &str) -> bool {
        matches!(
            self.send_refresh("/logout", refresh).await,
            Ok(response) if response.status().is_success()
        )
    }
}

pub(crate) async fn read_json(
    mut response: reqwest::Response,
) -> Result<serde_json::Value, Failure> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(realtime::unreachable)? {
        if bytes.len() + chunk.len() > MOST_ANSWER {
            return Err(Failure::Server("the server's answer is too long".into()));
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| Failure::Server("the server's answer isn't one Misty can read".into()))
}

#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    api_base: String,
    account: String,
    key: String,
    refresh: String,
}

/// This computer's own sign-in, made in a terminal. The host's session lives under it.
pub(crate) struct OwnerSession {
    entry: String,
    vault: Arc<dyn Vault>,
    caller: Caller,
    kept: Mutex<Kept>,
    access: Mutex<Option<String>>,
    refreshing: tokio::sync::Mutex<()>,
}

fn entry_of(session: &str) -> String {
    format!("agents-host-sign-in/{session}")
}

fn wrong_proof(response: &reqwest::Response) -> bool {
    response
        .headers()
        .get_all(reqwest::header::WWW_AUTHENTICATE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .any(|value| value.contains("error=\"invalid_dpop_proof\""))
}

impl OwnerSession {
    pub(crate) fn store(
        vault: &dyn Vault,
        session: &str,
        caller: &Caller,
        account: &str,
        refresh: &str,
    ) -> Result<(), String> {
        let kept = Kept {
            api_base: caller.base.to_string(),
            account: account.to_owned(),
            key: STANDARD_NO_PAD.encode(caller.key.secret().as_slice()),
            refresh: refresh.to_owned(),
        };
        let raw = serde_json::to_string(&kept).map_err(|error| error.to_string())?;
        vault.store(SERVICE, &entry_of(session), &raw)
    }

    pub(crate) fn load(vault: &Arc<dyn Vault>, session: &str) -> Result<Option<Arc<Self>>, String> {
        let entry = entry_of(session);
        let Some(raw) = vault.load(SERVICE, &entry)? else {
            return Ok(None);
        };
        let unreadable = || "this computer's sign-in can't be read".to_owned();
        let kept: Kept = serde_json::from_str(&raw).map_err(|_| unreadable())?;
        let secret = STANDARD_NO_PAD
            .decode(&kept.key)
            .map_err(|_| unreadable())?;
        let key = ProofKey::from_secret(&secret).map_err(|_| unreadable())?;
        let base = realtime::base_of(&kept.api_base).map_err(|error| error.to_string())?;
        Ok(Some(Arc::new(Self {
            entry,
            vault: vault.clone(),
            caller: Caller::new(base, key)?,
            kept: Mutex::new(kept),
            access: Mutex::default(),
            refreshing: tokio::sync::Mutex::default(),
        })))
    }

    pub(crate) fn forget(vault: &dyn Vault, session: &str) -> Result<(), String> {
        vault.delete(SERVICE, &entry_of(session))
    }

    pub(crate) fn api_base(&self) -> String {
        lock(&self.kept).api_base.clone()
    }

    pub(crate) fn account(&self) -> String {
        lock(&self.kept).account.clone()
    }

    pub(crate) async fn refresh(&self) -> Result<String, Failure> {
        let used = lock(&self.access).clone();
        let _one = self.refreshing.lock().await;
        if let Some(access) = lock(&self.access).clone() {
            if Some(&access) != used.as_ref() {
                return Ok(access);
            }
        }
        let refresh = lock(&self.kept).refresh.clone();
        let response = self.caller.send_refresh("/auth/refresh", &refresh).await?;
        if wrong_proof(&response) {
            return Err(Failure::Server(
                "the server refused this computer's proof; check its clock".into(),
            ));
        }
        let (access, refresh) = refreshed(&response)?;
        let kept = Kept {
            refresh,
            ..lock(&self.kept).clone()
        };
        let raw =
            serde_json::to_string(&kept).map_err(|error| Failure::Server(error.to_string()))?;
        if let Err(error) = self.vault.store(SERVICE, &self.entry, &raw) {
            tracing::warn!(%error, "couldn't keep this computer's refreshed sign-in");
        }
        *lock(&self.kept) = kept;
        *lock(&self.access) = Some(access.clone());
        Ok(access)
    }

    /// Asks the server for a session for the host, which proves its own key in `prove`.
    pub(crate) async fn start_host_session(
        &self,
        prove: impl Fn(&str, Option<&str>) -> Result<String, HostError>,
    ) -> Result<(String, String), Failure> {
        let url = endpoint(&self.caller.base, HOST_SESSION_PATH);
        let mut refreshed = false;
        for _ in 0..4 {
            let access = lock(&self.access).clone();
            let access = match access {
                Some(access) => access,
                None => {
                    refreshed = true;
                    self.refresh().await?
                }
            };
            let nonce = lock(&self.caller.nonce).clone();
            let proof = prove(url.as_str(), nonce.as_deref())
                .map_err(|error| Failure::Server(error.to_string()))?;
            let (response, again) = send_once(
                &self.caller.http,
                &self.caller.key,
                &self.caller.nonce,
                &Call {
                    method: reqwest::Method::POST,
                    url: &url,
                    credential: Some(&access),
                    access: Some(&access),
                    body: &serde_json::json!({ "proof": proof }),
                },
            )
            .await?;
            if again {
                continue;
            }
            let status = response.status();
            if status.as_u16() == 401 && !refreshed {
                refreshed = true;
                self.refresh().await?;
                continue;
            }
            if !status.is_success() {
                return Err(Failure::Server(format!(
                    "the server didn't start the host's session ({status})"
                )));
            }
            let answer = read_json(response).await?;
            let token = |name: &str| {
                answer[name]
                    .as_str()
                    .filter(|token| !token.is_empty())
                    .map(str::to_owned)
            };
            return match (token("access_token"), token("refresh_token")) {
                (Some(access), Some(refresh)) => Ok((access, refresh)),
                _ => Err(Failure::Server("the server sent no session".into())),
            };
        }
        Err(Failure::Server(
            "the server kept asking for a fresh proof".into(),
        ))
    }

    /// Reads something of the account with the owner's own session.
    pub(super) async fn get(&self, path: &str) -> Result<serde_json::Value, Failure> {
        let access = self.refresh().await?;
        let response = self
            .caller
            .send(
                reqwest::Method::GET,
                path,
                Some(&access),
                &serde_json::Value::Null,
            )
            .await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Failure::Server(format!(
                "the server didn't answer ({status})"
            )));
        }
        read_json(response).await
    }

    /// Sends an authenticated DPoP-proved POST request using the owner's own session,
    /// optionally attaching `X-Misty-Device-Id` for device-bound endpoints such as `/auth/device/pair`.
    pub(crate) async fn post_with_device(
        &self,
        path: &str,
        device_id: Option<&str>,
        body: &serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        let url = endpoint(&self.caller.base, path);
        let mut did_refresh = false;
        for _ in 0..2 {
            let access = match lock(&self.access).clone() {
                Some(access) => access,
                None => {
                    did_refresh = true;
                    self.refresh().await?
                }
            };
            let response = realtime::send_proved_with_device(
                &self.caller.http,
                &self.caller.key,
                &self.caller.nonce,
                Call {
                    method: reqwest::Method::POST,
                    url: &url,
                    credential: Some(&access),
                    access: Some(&access),
                    body,
                },
                device_id,
            )
            .await?;
            let status = response.status();
            if status.as_u16() == 401 && !did_refresh {
                did_refresh = true;
                self.refresh().await?;
                continue;
            }
            if !status.is_success() {
                return Err(Failure::Server(format!(
                    "the server didn't answer ({status})"
                )));
            }
            return read_json(response).await;
        }
        Err(Failure::Server(
            "the server rejected the session after refresh".into(),
        ))
    }

    pub(crate) async fn sign_out(&self) -> bool {
        let _one = self.refreshing.lock().await;
        let refresh = lock(&self.kept).refresh.clone();
        self.caller.sign_out(&refresh).await
    }
}
