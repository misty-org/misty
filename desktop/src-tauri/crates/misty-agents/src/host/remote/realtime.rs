use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use base64::Engine as _;
use futures_util::{SinkExt as _, StreamExt as _};
use misty_core::auth::{ProofKey, Request as ProofRequest};
use misty_core::protocol::{HostError, HostSessionState};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch, Notify};
use tokio_tungstenite::tungstenite::{client::IntoClientRequest as _, Message};

use crate::host::sign_in::owner_session::OwnerSession;

pub(crate) const SERVICE: &str = "com.mistysys.desktop";
const FIRST_RETRY: Duration = Duration::from_millis(500);
const LAST_RETRY: Duration = Duration::from_secs(120);
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// The longest a request waits for a server that is asked too much.
pub(crate) const MOST_WAIT: Duration = Duration::from_secs(25);
const PING_EVERY: Duration = Duration::from_secs(20);
const PONG_WAIT: Duration = Duration::from_secs(45);
const MOST_NONCE: usize = 64;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const HOST_SESSION_PATH: &str = "/me/sessions/host";
const SIGN_OUT_WAIT: Duration = Duration::from_secs(5);
/// The server drops a session nobody refreshed for 30 days.
const OWNER_REFRESH_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// A lost answer may have replaced the token. The server takes the old one for only 2 more minutes,
/// then ends the sign-in, so the first tries follow each other closely.
const FIRST_OWNER_RETRY: Duration = Duration::from_secs(15);
const LAST_OWNER_RETRY: Duration = Duration::from_secs(5 * 60);

fn session_entry(session: &str) -> String {
    format!("agents-host/{session}")
}

pub(crate) trait Vault: Send + Sync {
    fn load(&self, service: &str, account: &str) -> Result<Option<String>, String>;
    fn store(&self, service: &str, account: &str, value: &str) -> Result<(), String>;
    fn delete(&self, service: &str, account: &str) -> Result<(), String>;
}

#[cfg_attr(test, allow(dead_code))]
pub(crate) struct Keychain;

/// The credential vault in a session's own folder. A program uses one.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn open_vault(
    paths: &misty_core::protocol::SessionPaths,
) -> Result<Arc<dyn Vault>, String> {
    static OPENED: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);
    let root = paths.dir.join("vault");
    let mut opened = lock(&OPENED);
    if opened.as_ref() != Some(&root) {
        misty_core::storage::keychain::configure_root(root.clone())
            .map_err(|error| error.to_string())?;
        *opened = Some(root);
    }
    Ok(Arc::new(Keychain))
}

impl Vault for Keychain {
    fn load(&self, service: &str, account: &str) -> Result<Option<String>, String> {
        misty_core::storage::keychain::load(service, account).map_err(|error| error.to_string())
    }

    fn store(&self, service: &str, account: &str, value: &str) -> Result<(), String> {
        misty_core::storage::keychain::store(service, account, value)
            .map_err(|error| error.to_string())
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), String> {
        misty_core::storage::keychain::delete(service, account).map_err(|error| error.to_string())
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Saved {
    api_base: String,
    account: String,
    refresh: String,
}

#[derive(Default)]
struct State {
    saved: Option<Saved>,
    access: Option<String>,
    owner: Option<Arc<OwnerSession>>,
    keys: HashMap<String, Arc<ProofKey>>,
}

pub(crate) type HostControlHook = Arc<dyn Fn(&serde_json::Value) + Send + Sync>;
pub(crate) type ConnectedHook = Arc<dyn Fn(Option<String>) + Send + Sync>;
pub(crate) type OwnerEndedHook = Arc<dyn Fn() + Send + Sync>;

pub(crate) struct Realtime {
    session: String,
    vault: Arc<dyn Vault>,
    http: reqwest::Client,
    state: Mutex<State>,
    nonce: Nonce,
    outgoing: Mutex<Option<mpsc::UnboundedSender<String>>>,
    connection: watch::Sender<Option<String>>,
    wake: Notify,
    hang_up: Notify,
    runtime: Mutex<Option<tokio::runtime::Handle>>,
    host_control: std::sync::OnceLock<HostControlHook>,
    connected: std::sync::OnceLock<ConnectedHook>,
    owner_ended: std::sync::OnceLock<OwnerEndedHook>,
    refreshing: tokio::sync::Mutex<()>,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

pub(crate) fn origin_of(url: &url::Url) -> String {
    url.origin().ascii_serialization()
}

pub(crate) fn endpoint(base: &url::Url, path: &str) -> url::Url {
    // Set as a path, a question mark would become a part of the address.
    let (path, query) = match path.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (path, None),
    };
    let mut endpoint = base.clone();
    endpoint.set_path(&format!("{}{path}", base.path().trim_end_matches('/')));
    endpoint.set_query(query);
    endpoint
}

pub(crate) fn base_of(raw: &str) -> Result<url::Url, HostError> {
    let url = url::Url::parse(raw)
        .map_err(|_| HostError::Denied("that isn't a server address".into()))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(HostError::Denied("that isn't a server address".into()));
    }
    Ok(url)
}

#[derive(Debug)]
pub(crate) enum Failure {
    SignedOut,
    Server(String),
    /// The server was reached and said no.
    Refused(Refusal),
}

/// How long the server says to wait before asking again.
pub(crate) fn retry_after(headers: &reqwest::header::HeaderMap) -> Option<Duration> {
    let seconds = headers.get(reqwest::header::RETRY_AFTER)?.to_str().ok()?;
    seconds.trim().parse().ok().map(Duration::from_secs)
}

/// A pause that grows, so many runs don't all come back at the same moment.
pub(crate) fn pause(again: u32) -> Duration {
    let mut jitter = [0_u8];
    let _ = getrandom::fill(&mut jitter);
    Duration::from_millis(
        250 * u64::from(4_u32.pow(again.saturating_sub(1))) + u64::from(jitter[0]),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub path: String,
    pub status: u16,
    /// The server's own word for why, such as `run_stopped`. Empty when it gave none.
    pub code: String,
}

impl Failure {
    /// What the server answered, when it was reached and said no.
    pub(crate) fn status(&self) -> Option<u16> {
        match self {
            Self::SignedOut => None,
            Self::Server(why) => why.rsplit_once(" answered ")?.1.parse().ok(),
            Self::Refused(refusal) => Some(refusal.status),
        }
    }

    /// The server's own word for why it said no. Empty when it wasn't reached.
    pub(crate) fn code(&self) -> &str {
        match self {
            Self::Refused(refusal) => &refusal.code,
            _ => "",
        }
    }

    /// Whether the same request can't work later either. A busy or failing server isn't that.
    pub(crate) fn is_final(&self) -> bool {
        self.status().is_some_and(|status| {
            (400..500).contains(&status) && !matches!(status, 401 | 408 | 425 | 429)
        })
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SignedOut => f.write_str("this computer is signed out"),
            Self::Server(why) => f.write_str(why),
            Self::Refused(refusal) => {
                write!(f, "{} answered {}", refusal.path, refusal.status)
            }
        }
    }
}

pub(crate) type Nonce = Mutex<Option<String>>;
pub(crate) type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

pub(crate) fn http_client() -> reqwest::ClientBuilder {
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .user_agent(format!(
            "MistyHost/{APP_VERSION} ({})",
            std::env::consts::OS
        ))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(15))
}

/// The word the server gives a refusal, read from a short answer only.
fn refusal_code(body: &[u8]) -> String {
    const MOST: usize = 64 * 1024;
    if body.len() > MOST {
        return String::new();
    }
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|said| said["code"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

pub(crate) fn unreachable(error: reqwest::Error) -> Failure {
    Failure::Server(format!(
        "couldn't reach the server: {}",
        error.without_url()
    ))
}

/// Keeps the nonce the server sent, and says whether it wants the request again with it. Another
/// request may have kept the same one already, so what counts is the nonce this one used.
fn heard(nonce: &Nonce, used: Option<&str>, response: &reqwest::Response) -> bool {
    let sent = response
        .headers()
        .get(misty_core::auth::NONCE_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|nonce| !nonce.is_empty() && nonce.len() <= MOST_NONCE)
        .map(str::to_owned);
    let Some(sent) = sent else {
        return false;
    };
    let fresh = used != Some(sent.as_str());
    *lock(nonce) = Some(sent);
    response.status().as_u16() == 401
        && fresh
        && response
            .headers()
            .get_all(reqwest::header::WWW_AUTHENTICATE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .any(misty_core::auth::wants_nonce)
}

pub(crate) struct Call<'a> {
    pub method: reqwest::Method,
    pub url: &'a url::Url,
    pub credential: Option<&'a str>,
    pub access: Option<&'a str>,
    pub body: &'a serde_json::Value,
}

/// Sends a request proved by a session's key. The flag says the server wants it again with the
/// nonce it just sent.
pub(crate) async fn send_once(
    http: &reqwest::Client,
    key: &ProofKey,
    nonce: &Nonce,
    call: &Call<'_>,
) -> Result<(reqwest::Response, bool), Failure> {
    send_once_with_device(http, key, nonce, call, None).await
}

pub(crate) async fn send_once_with_device(
    http: &reqwest::Client,
    key: &ProofKey,
    nonce: &Nonce,
    call: &Call<'_>,
    device_id: Option<&str>,
) -> Result<(reqwest::Response, bool), Failure> {
    let used = lock(nonce).clone();
    let proof = key
        .proof(&ProofRequest {
            method: call.method.as_str(),
            url: call.url.as_str(),
            access_token: call.access,
            nonce: used.as_deref(),
            issued_at: now(),
        })
        .map_err(|error| Failure::Server(error.to_string()))?;
    let mut request = http
        .request(call.method.clone(), call.url.clone())
        .header("x-misty-token-transport", "bearer")
        .header("X-Misty-CSRF", "1")
        .header("X-Misty-App-Version", APP_VERSION)
        .header("X-Misty-Platform", std::env::consts::OS)
        .header(misty_core::auth::HEADER, proof);
    if let Some(device_id) = device_id.map(str::trim).filter(|id| !id.is_empty()) {
        request = request.header("X-Misty-Device-Id", device_id);
    }
    if call.method != reqwest::Method::GET {
        request = request.json(call.body);
    }
    if let Some(credential) = call.credential {
        request = request.header(
            reqwest::header::AUTHORIZATION,
            format!("{} {credential}", misty_core::auth::SCHEME),
        );
    }
    let response = request.send().await.map_err(unreachable)?;
    let again = heard(nonce, used.as_deref(), &response);
    Ok((response, again))
}

pub(crate) async fn send_proved(
    http: &reqwest::Client,
    key: &ProofKey,
    nonce: &Nonce,
    call: Call<'_>,
) -> Result<reqwest::Response, Failure> {
    send_proved_with_device(http, key, nonce, call, None).await
}

pub(crate) async fn send_proved_with_device(
    http: &reqwest::Client,
    key: &ProofKey,
    nonce: &Nonce,
    call: Call<'_>,
    device_id: Option<&str>,
) -> Result<reqwest::Response, Failure> {
    for _ in 0..2 {
        let (response, again) = send_once_with_device(http, key, nonce, &call, device_id).await?;
        if !again {
            return Ok(response);
        }
    }
    Err(Failure::Server(
        "the server kept asking for a fresh proof".into(),
    ))
}

/// The new access and refresh tokens, or `SignedOut` when the server has ended the session.
pub(crate) fn refreshed(response: &reqwest::Response) -> Result<(String, String), Failure> {
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    if header("x-misty-session-ended").is_some() || response.status().as_u16() == 401 {
        return Err(Failure::SignedOut);
    }
    match (
        header("x-misty-access-token"),
        header("x-misty-refresh-token"),
    ) {
        (Some(access), Some(refresh)) => Ok((access, refresh)),
        _ => Err(Failure::Server(format!(
            "the server didn't refresh the session ({})",
            response.status()
        ))),
    }
}

pub(crate) async fn open_socket(
    base: &url::Url,
    ticket: &str,
    host: bool,
    key: &ProofKey,
    nonce: &Nonce,
) -> Result<Socket, Failure> {
    let mut target = endpoint(base, "/realtime");
    let used = lock(nonce).clone();
    let proof = key
        .proof(&ProofRequest {
            method: "GET",
            url: target.as_str(),
            access_token: None,
            nonce: used.as_deref(),
            issued_at: now(),
        })
        .map_err(|error| Failure::Server(error.to_string()))?;
    let secure = target.scheme() == "https";
    let _ = target.set_scheme(if secure { "wss" } else { "ws" });
    target
        .query_pairs_mut()
        .append_pair("ticket", ticket)
        .append_pair("live", "1");
    if host {
        target.query_pairs_mut().append_pair("client", "host");
    }
    let mut request = target
        .as_str()
        .into_client_request()
        .map_err(|error| Failure::Server(error.to_string()))?;
    if let Ok(value) = proof.parse() {
        request
            .headers_mut()
            .insert(misty_core::auth::HEADER, value);
    }
    let connector = if secure {
        let config =
            <rustls::ClientConfig as rustls_platform_verifier::ConfigVerifierExt>::with_platform_verifier()
                .map_err(|error| Failure::Server(error.to_string()))?;
        Some(tokio_tungstenite::Connector::Rustls(Arc::new(config)))
    } else {
        None
    };
    tokio_tungstenite::connect_async_tls_with_config(request, None, false, connector)
        .await
        .map(|(socket, _)| socket)
        .map_err(|error| Failure::Server(format!("the realtime connection failed: {error}")))
}

impl Realtime {
    pub(crate) fn new(session: &str, vault: Arc<dyn Vault>) -> Arc<Self> {
        let http = http_client()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .unwrap_or_default();
        let saved = vault
            .load(SERVICE, &session_entry(session))
            .unwrap_or_else(|error| {
                eprintln!("misty-agents host: couldn't read its saved session: {error}");
                None
            })
            .and_then(|raw| serde_json::from_str::<Saved>(&raw).ok());
        let owner = OwnerSession::load(&vault, session).ok().flatten();
        Arc::new(Self {
            session: session.to_owned(),
            vault,
            http,
            state: Mutex::new(State {
                saved,
                owner,
                ..State::default()
            }),
            nonce: Nonce::default(),
            outgoing: Mutex::new(None),
            connection: watch::channel(None).0,
            wake: Notify::new(),
            hang_up: Notify::new(),
            runtime: Mutex::new(None),
            host_control: std::sync::OnceLock::new(),
            connected: std::sync::OnceLock::new(),
            owner_ended: std::sync::OnceLock::new(),
            refreshing: tokio::sync::Mutex::new(()),
        })
    }

    pub(crate) fn start(self: &Arc<Self>, runtime: &tokio::runtime::Handle) {
        *lock(&self.runtime) = Some(runtime.clone());
        let realtime = self.clone();
        runtime.spawn(async move { realtime.keep_connected().await });
        let realtime = self.clone();
        runtime.spawn(async move { realtime.keep_owner().await });
    }

    pub(crate) fn on_host_control(&self, hook: HostControlHook) {
        let _ = self.host_control.set(hook);
    }

    pub(crate) fn on_connected(&self, hook: ConnectedHook) {
        let _ = self.connected.set(hook);
    }

    /// Called once the server ended this computer's own sign-in.
    pub(crate) fn on_owner_ended(&self, hook: OwnerEndedHook) {
        let _ = self.owner_ended.set(hook);
    }

    pub(crate) fn send_raw(&self, text: String) {
        if let Some(sender) = lock(&self.outgoing).clone() {
            let _ = sender.send(text);
        }
    }

    #[cfg(test)]
    pub(crate) fn set_test_outgoing(&self, sender: mpsc::UnboundedSender<String>) {
        *lock(&self.outgoing) = Some(sender);
    }

    fn heard_from_server(&self, text: &str) {
        let Ok(frame) = serde_json::from_str::<serde_json::Value>(text) else {
            return;
        };
        let kind = frame["type"].as_str();
        let event_type = frame["event"]["type"].as_str();
        let for_host = kind.is_some_and(|value| value.starts_with("host."))
            || (kind == Some("event")
                && matches!(
                    event_type,
                    Some(
                        "shared_workspace"
                            | "runs"
                            | "permissions"
                            | "bot_question"
                            | "agent_messages"
                            | "security.device_confirmed"
                            | "security.device_revoked"
                            | "security.recovery_completed"
                    )
                ));
        if for_host {
            if let Some(hook) = self.host_control.get() {
                hook(&frame);
            }
        }
    }

    pub(crate) fn status(&self) -> HostSessionState {
        let state = lock(&self.state);
        let known = match (&state.saved, &state.owner) {
            (Some(saved), _) => Some((saved.api_base.clone(), saved.account.clone())),
            (None, Some(owner)) => Some((owner.api_base(), owner.account())),
            (None, None) => None,
        };
        HostSessionState {
            signed_in: known.is_some(),
            api_base: known.as_ref().map(|(api_base, _)| api_base.clone()),
            account: known.map(|(_, account)| account),
            connected: self.connection.borrow().is_some(),
        }
    }

    fn key_for(&self, origin: &str) -> Result<Arc<ProofKey>, String> {
        let mut state = lock(&self.state);
        if let Some(key) = state.keys.get(origin) {
            return Ok(key.clone());
        }
        let scope = format!("session-proof/{origin}\nhost");
        let engine = base64::engine::general_purpose::STANDARD_NO_PAD;
        let kept = self
            .vault
            .load(SERVICE, &scope)?
            .and_then(|saved| engine.decode(saved.as_bytes()).ok())
            .and_then(|secret| ProofKey::from_secret(&secret).ok());
        let key = match kept {
            Some(key) => key,
            None => {
                let key = ProofKey::generate().map_err(|error| error.to_string())?;
                self.vault
                    .store(SERVICE, &scope, &engine.encode(key.secret().as_slice()))?;
                key
            }
        };
        let key = Arc::new(key);
        state.keys.insert(origin.to_owned(), key.clone());
        Ok(key)
    }

    fn sign(
        &self,
        method: &str,
        url: &url::Url,
        access: Option<&str>,
        nonce: Option<&str>,
    ) -> Result<String, String> {
        self.key_for(&origin_of(url))?
            .proof(&ProofRequest {
                method,
                url: url.as_str(),
                access_token: access,
                nonce,
                issued_at: now(),
            })
            .map_err(|error| error.to_string())
    }

    pub(crate) fn proof(
        &self,
        method: &str,
        url: &str,
        nonce: Option<&str>,
    ) -> Result<String, HostError> {
        let url = base_of(url)?;
        if method != "POST" || url.query().is_some() || !url.path().ends_with(HOST_SESSION_PATH) {
            return Err(HostError::Denied(
                "the host only proves the start of its own session".into(),
            ));
        }
        let nonce = nonce.filter(|nonce| nonce.len() <= MOST_NONCE);
        self.sign(method, &url, None, nonce)
            .map_err(HostError::Failed)
    }

    pub(crate) fn keep(
        &self,
        api_base: String,
        account: String,
        access: String,
        refresh: String,
    ) -> Result<(), HostError> {
        let base = base_of(&api_base)?;
        if misty_core::protocol::paths::session_name(&origin_of(&base), &account) != self.session {
            return Err(HostError::Denied(
                "that account belongs to another of this device's hosts".into(),
            ));
        }
        if access.is_empty() || refresh.is_empty() {
            return Err(HostError::Denied("a session needs its tokens".into()));
        }
        self.save(
            Saved {
                api_base,
                account,
                refresh,
            },
            access,
        )?;
        self.hang_up.notify_waiters();
        self.wake.notify_one();
        Ok(())
    }

    fn save(&self, saved: Saved, access: String) -> Result<(), HostError> {
        let raw =
            serde_json::to_string(&saved).map_err(|error| HostError::Failed(error.to_string()))?;
        self.vault
            .store(SERVICE, &session_entry(&self.session), &raw)
            .map_err(HostError::Failed)?;
        let mut state = lock(&self.state);
        state.saved = Some(saved);
        state.access = Some(access);
        Ok(())
    }

    /// Ends the host's session, and the one it lives under when this computer signed in without
    /// the app. False when the server didn't confirm it.
    pub(crate) async fn sign_out(&self) -> bool {
        let mut confirmed = true;
        if let Some(saved) = self.saved() {
            if let Ok(base) = base_of(&saved.api_base) {
                let revoked = tokio::time::timeout(
                    SIGN_OUT_WAIT,
                    self.post(
                        &endpoint(&base, "/logout"),
                        Some(&saved.refresh),
                        None,
                        &serde_json::json!({}),
                    ),
                )
                .await;
                confirmed =
                    matches!(revoked, Ok(Ok(ref response)) if response.status().is_success());
            }
        }
        if let Some(owner) = self.owner() {
            confirmed = tokio::time::timeout(SIGN_OUT_WAIT, owner.sign_out())
                .await
                .unwrap_or(false);
        }
        if !confirmed {
            tracing::warn!(
                event = "host.session.unrevoked",
                "the server didn't confirm the end of the host's session; it ends on its own once idle"
            );
        }
        self.end();
        confirmed
    }

    pub(crate) fn end(&self) {
        if lock(&self.state).owner.take().is_some() {
            let _ = OwnerSession::forget(self.vault.as_ref(), &self.session);
        }
        self.drop_session();
    }

    fn drop_session(&self) {
        let _ = self.vault.delete(SERVICE, &session_entry(&self.session));
        {
            let mut state = lock(&self.state);
            state.saved = None;
            state.access = None;
        }
        self.hang_up.notify_waiters();
    }

    fn owner(&self) -> Option<Arc<OwnerSession>> {
        lock(&self.state).owner.clone()
    }

    /// Keeps the session above the host's alive; the host's session ends when that one does.
    async fn keep_owner(&self) {
        let mut retry = FIRST_OWNER_RETRY;
        while let Some(owner) = self.owner() {
            let wait = match owner.refresh().await {
                Ok(_) => {
                    retry = FIRST_OWNER_RETRY;
                    OWNER_REFRESH_EVERY
                }
                Err(Failure::SignedOut) => return self.owner_ended(),
                Err(error) => {
                    tracing::warn!(%error, "couldn't refresh this computer's sign-in");
                    let wait = retry;
                    retry = (retry * 2).min(LAST_OWNER_RETRY);
                    wait
                }
            };
            tokio::time::sleep(wait).await;
        }
    }

    fn owner_ended(&self) {
        use std::io::Write as _;
        let ended = self.owner().is_some();
        self.end();
        if !ended {
            return;
        }
        tracing::warn!(event = "host.owner.ended", "this computer was signed out");
        // The terminal that started the host may be gone.
        let _ = writeln!(
            std::io::stderr(),
            "This computer was signed out of Misty. Run `misty-agents host sign-out`, then sign in again."
        );
        if let Some(hook) = self.owner_ended.get() {
            hook();
        }
    }

    /// Asks for a new host session under this computer's own sign-in. False when it has none.
    async fn renew(&self) -> Result<bool, Failure> {
        let Some(owner) = self.owner() else {
            return Ok(false);
        };
        let api_base = owner.api_base();
        let started = owner
            .start_host_session(|url, nonce| self.proof("POST", url, nonce))
            .await;
        let (access, refresh) = match started {
            Err(Failure::SignedOut) => {
                self.owner_ended();
                return Err(Failure::SignedOut);
            }
            started => started?,
        };
        self.save(
            Saved {
                api_base,
                account: owner.account(),
                refresh,
            },
            access,
        )
        .map(|()| true)
        .map_err(|error| Failure::Server(error.to_string()))
    }

    fn saved(&self) -> Option<Saved> {
        lock(&self.state).saved.clone()
    }

    fn signed_out(&self) {
        tracing::warn!(
            event = "host.session.ended",
            "the host's session ended; Misty gives it a new one when it opens"
        );
        self.drop_session();
    }

    async fn post(
        &self,
        url: &url::Url,
        credential: Option<&str>,
        access: Option<&str>,
        body: &serde_json::Value,
    ) -> Result<reqwest::Response, Failure> {
        self.send_json(reqwest::Method::POST, url, credential, access, body)
            .await
    }

    async fn send_json(
        &self,
        method: reqwest::Method,
        url: &url::Url,
        credential: Option<&str>,
        access: Option<&str>,
        body: &serde_json::Value,
    ) -> Result<reqwest::Response, Failure> {
        let key = self.key_for(&origin_of(url)).map_err(Failure::Server)?;
        send_proved(
            &self.http,
            &key,
            &self.nonce,
            Call {
                method,
                url,
                credential,
                access,
                body,
            },
        )
        .await
    }

    async fn fresh_access(&self, stale: Option<&str>) -> Result<String, Failure> {
        let _one = self.refreshing.lock().await;
        let held = lock(&self.state).access.clone();
        if let Some(access) = held.filter(|access| Some(access.as_str()) != stale) {
            return Ok(access);
        }
        self.refresh().await
    }

    async fn refresh(&self) -> Result<String, Failure> {
        let saved = self.saved().ok_or(Failure::SignedOut)?;
        let base = base_of(&saved.api_base).map_err(|_| Failure::SignedOut)?;
        let response = self
            .post(
                &endpoint(&base, "/auth/refresh"),
                Some(&saved.refresh),
                None,
                &serde_json::json!({}),
            )
            .await?;
        let (access, refresh) = match refreshed(&response) {
            Err(Failure::SignedOut) => {
                self.signed_out();
                return Err(Failure::SignedOut);
            }
            tokens => tokens?,
        };
        let saved = Saved { refresh, ..saved };
        {
            let mut state = lock(&self.state);
            state.saved = Some(saved.clone());
            state.access = Some(access.clone());
        }
        match serde_json::to_string(&saved) {
            Ok(raw) => {
                if let Err(error) = self
                    .vault
                    .store(SERVICE, &session_entry(&self.session), &raw)
                {
                    tracing::warn!(%error, "couldn't keep the host's new session in the keychain");
                }
            }
            Err(error) => tracing::warn!(%error, "couldn't write the host's session"),
        }
        Ok(access)
    }

    pub(crate) async fn get(&self, path: &str) -> Result<serde_json::Value, Failure> {
        self.call_method(reqwest::Method::GET, path, serde_json::Value::Null)
            .await
    }

    pub(crate) async fn call(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        self.call_method(reqwest::Method::POST, path, body).await
    }

    pub(crate) async fn put(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        self.call_method(reqwest::Method::PUT, path, body).await
    }

    pub(crate) async fn delete(&self, path: &str) -> Result<serde_json::Value, Failure> {
        self.call_method(reqwest::Method::DELETE, path, serde_json::Value::Null)
            .await
    }

    pub(crate) async fn patch(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        self.call_method(reqwest::Method::PATCH, path, body).await
    }

    async fn call_method(
        &self,
        method: reqwest::Method,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        let bytes = self.answer_bytes(method, path, body).await?;
        Ok(serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
    }

    pub(crate) async fn download(&self, path: &str) -> Result<bytes::Bytes, Failure> {
        self.answer_bytes(reqwest::Method::GET, path, serde_json::Value::Null)
            .await
    }

    async fn answer_bytes(
        &self,
        method: reqwest::Method,
        path: &str,
        body: serde_json::Value,
    ) -> Result<bytes::Bytes, Failure> {
        let saved = self.saved().ok_or(Failure::SignedOut)?;
        let base = base_of(&saved.api_base).map_err(|_| Failure::SignedOut)?;
        let url = endpoint(&base, path);
        let mut refreshed = false;
        let mut stale: Option<String> = None;
        let mut waited = Duration::ZERO;
        loop {
            let held = lock(&self.state).access.clone();
            let access = match held {
                Some(access) if stale.is_none() => access,
                _ => {
                    refreshed = true;
                    self.fresh_access(stale.as_deref()).await?
                }
            };
            let response = self
                .send_json(method.clone(), &url, Some(&access), Some(&access), &body)
                .await?;
            let status = response.status().as_u16();
            if status == 401 && !refreshed {
                stale = Some(access);
                continue;
            }
            if status == 401 {
                self.signed_out();
                return Err(Failure::SignedOut);
            }
            if status == 429 {
                // It wasn't even looked at, so waiting and asking again is always right.
                let wait = retry_after(response.headers()).unwrap_or(FIRST_RETRY) + pause(1);
                if waited + wait <= MOST_WAIT {
                    waited += wait;
                    tokio::time::sleep(wait).await;
                    continue;
                }
            }
            if !(200..300).contains(&status) {
                let said = response.bytes().await.unwrap_or_default();
                return Err(Failure::Refused(Refusal {
                    path: path.to_owned(),
                    status,
                    code: refusal_code(&said),
                }));
            }
            return response
                .bytes()
                .await
                .map_err(|error| Failure::Server(error.to_string()));
        }
    }

    async fn keep_connected(self: Arc<Self>) {
        let mut delay = FIRST_RETRY;
        loop {
            let ready = match self.saved() {
                Some(_) => Ok(true),
                None => self.renew().await,
            };
            let connected = match ready {
                Ok(true) => self.connect_once().await,
                Ok(false) => {
                    self.wake.notified().await;
                    continue;
                }
                Err(error) => Err(error),
            };
            match connected {
                Ok(true) => delay = FIRST_RETRY,
                Ok(false) | Err(Failure::SignedOut) => {}
                Err(error) => {
                    tracing::warn!(%error, "the host couldn't reach the Space server");
                }
            }
            self.dropped();
            if self.saved().is_none() && self.owner().is_none() {
                continue;
            }
            tokio::select! {
                () = tokio::time::sleep(delay) => {}
                () = self.wake.notified() => {}
            }
            delay = (delay * 2).min(LAST_RETRY);
        }
    }

    fn dropped(&self) {
        let had = self.connection.send_replace(None).is_some();
        lock(&self.outgoing).take();
        if had {
            tracing::info!(
                event = "host.realtime.down",
                "the host disconnected from the Space server"
            );
        }
    }

    async fn connect_once(&self) -> Result<bool, Failure> {
        let ticket = self
            .call("/realtime/tickets", serde_json::json!({}))
            .await?["ticket"]
            .as_str()
            .filter(|ticket| !ticket.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| Failure::Server("the server sent no ticket".into()))?;
        let base = base_of(&self.saved().ok_or(Failure::SignedOut)?.api_base)
            .map_err(|_| Failure::SignedOut)?;
        let key = self.key_for(&origin_of(&base)).map_err(Failure::Server)?;
        let mut socket = open_socket(&base, &ticket, true, &key, &self.nonce).await?;
        let (connection_id, device_id) = loop {
            match tokio::time::timeout(REQUEST_TIMEOUT, socket.next()).await {
                Ok(Some(Ok(Message::Text(text)))) => {
                    let first: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
                    match first["connection_id"].as_str().filter(|id| !id.is_empty()) {
                        Some(id) => {
                            let device = first["device_id"]
                                .as_str()
                                .filter(|value| !value.is_empty())
                                .map(str::to_owned);
                            break (id.to_owned(), device);
                        }
                        None => continue,
                    }
                }
                Ok(Some(Ok(_))) => continue,
                _ => {
                    return Err(Failure::Server(
                        "the realtime connection said nothing".into(),
                    ))
                }
            }
        };
        let (sender, mut outgoing) = mpsc::unbounded_channel::<String>();
        *lock(&self.outgoing) = Some(sender);
        self.connection.send_replace(Some(connection_id.clone()));
        if let Some(hook) = self.connected.get() {
            hook(device_id);
        }
        tracing::info!(
            event = "host.realtime.up",
            "the host is connected to the Space server"
        );
        let hang_up = self.hang_up.notified();
        tokio::pin!(hang_up);
        let mut ping_every = tokio::time::interval(PING_EVERY);
        ping_every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ping_every.tick().await;
        let mut last_heard = tokio::time::Instant::now();
        loop {
            tokio::select! {
                received = socket.next() => match received {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return Ok(true),
                    Some(Ok(Message::Text(text))) => {
                        last_heard = tokio::time::Instant::now();
                        self.heard_from_server(&text);
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        last_heard = tokio::time::Instant::now();
                        if tokio::time::timeout(REQUEST_TIMEOUT, socket.send(Message::Pong(payload)))
                            .await
                            .map_or(true, |res| res.is_err())
                        {
                            return Ok(true);
                        }
                    }
                    Some(Ok(_)) => {
                        last_heard = tokio::time::Instant::now();
                    }
                },
                _ = ping_every.tick() => {
                    if last_heard.elapsed() >= PONG_WAIT {
                        tracing::warn!(
                            event = "host.realtime.timeout",
                            "the Space server stopped answering pings; reconnecting"
                        );
                        let _ = socket.close(None).await;
                        return Ok(true);
                    }
                    if tokio::time::timeout(REQUEST_TIMEOUT, socket.send(Message::Ping(Vec::new().into())))
                        .await
                        .map_or(true, |res| res.is_err())
                    {
                        return Ok(true);
                    }
                }
                text = outgoing.recv() => match text {
                    Some(text) => {
                        if tokio::time::timeout(REQUEST_TIMEOUT, socket.send(Message::Text(text.into())))
                            .await
                            .map_or(true, |res| res.is_err())
                        {
                            return Ok(true);
                        }
                    }
                    None => return Ok(true),
                },
                () = &mut hang_up => {
                    let _ = socket.close(None).await;
                    return Ok(true);
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) struct MemoryVault(
    Mutex<HashMap<(String, String), String>>,
    std::sync::atomic::AtomicBool,
);

#[cfg(test)]
impl MemoryVault {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(HashMap::new()), Default::default())
    }

    /// From now on nothing can be written, as in a keychain that is locked.
    pub(crate) fn lock_up(&self) {
        self.1.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub(crate) fn is_empty(&self) -> bool {
        lock(&self.0).is_empty()
    }
}

#[cfg(test)]
impl Vault for MemoryVault {
    fn load(&self, service: &str, account: &str) -> Result<Option<String>, String> {
        Ok(lock(&self.0)
            .get(&(service.into(), account.into()))
            .cloned())
    }
    fn store(&self, service: &str, account: &str, value: &str) -> Result<(), String> {
        if self.1.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("The keychain is locked.".into());
        }
        lock(&self.0).insert((service.into(), account.into()), value.into());
        Ok(())
    }
    fn delete(&self, service: &str, account: &str) -> Result<(), String> {
        lock(&self.0).remove(&(service.into(), account.into()));
        Ok(())
    }
}

#[cfg(test)]
#[path = "realtime_tests.rs"]
mod tests;
