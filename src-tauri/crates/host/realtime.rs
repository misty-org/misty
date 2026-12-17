use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use base64::Engine as _;
use futures_util::{SinkExt as _, StreamExt as _};
use protocol::{HostError, HostEvent, HostSessionState, ThreadRef};
use serde::{Deserialize, Serialize};
use session::{ProofKey, Request as ProofRequest};
use tokio::sync::{mpsc, watch, Notify};
use tokio_tungstenite::tungstenite::{client::IntoClientRequest as _, Message};

const SERVICE: &str = "com.mistysys.desktop";
const FIRST_RETRY: Duration = Duration::from_millis(500);
const LAST_RETRY: Duration = Duration::from_secs(120);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const PING_EVERY: Duration = Duration::from_secs(20);
const PONG_WAIT: Duration = Duration::from_secs(45);
const MOST_TEXT: usize = 24 * 1024;
const MOST_NONCE: usize = 64;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const HOST_SESSION_PATH: &str = "/me/sessions/host";
const SIGN_OUT_WAIT: Duration = Duration::from_secs(5);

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

impl Vault for Keychain {
    fn load(&self, service: &str, account: &str) -> Result<Option<String>, String> {
        let entry = keyring::Entry::new(service, account).map_err(|error| error.to_string())?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn store(&self, service: &str, account: &str, value: &str) -> Result<(), String> {
        keyring::Entry::new(service, account)
            .and_then(|entry| entry.set_password(value))
            .map_err(|error| error.to_string())
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(service, account).map_err(|error| error.to_string())?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Saved {
    api_base: String,
    account: String,
    refresh: String,
}

#[derive(Clone)]
struct Lease {
    headless: bool,
    thread: ThreadRef,
    run_id: String,
    // Bound by the server's saved turn. A thread can be reused for a later prompt.
    prompt_id: Option<String>,
    owner: Option<u64>,
}

#[derive(Default)]
struct State {
    saved: Option<Saved>,
    access: Option<String>,
    nonce: Option<String>,
    keys: HashMap<String, Arc<ProofKey>>,
}

pub(crate) type Emit = Arc<dyn Fn(HostEvent) + Send + Sync>;
pub(crate) type StopRun = Arc<dyn Fn(&str) + Send + Sync>;
pub(crate) type Apps = Arc<dyn Fn() -> usize + Send + Sync>;
pub(crate) type HostControlHook = Arc<dyn Fn(&serde_json::Value) + Send + Sync>;
pub(crate) type SpaceEventHook = Arc<dyn Fn(&serde_json::Value) + Send + Sync>;
pub(crate) type ConnectedHook = Arc<dyn Fn(Option<String>) + Send + Sync>;

pub(crate) struct Realtime {
    session: String,
    vault: Arc<dyn Vault>,
    http: reqwest::Client,
    emit: Emit,
    apps: Apps,
    state: Mutex<State>,
    leases: Mutex<HashMap<String, Lease>>,
    outgoing: Mutex<Option<mpsc::UnboundedSender<String>>>,
    connection: watch::Sender<Option<String>>,
    wake: Notify,
    hang_up: Notify,
    runtime: Mutex<Option<tokio::runtime::Handle>>,
    stop_run: std::sync::OnceLock<StopRun>,
    host_control: std::sync::OnceLock<HostControlHook>,
    space_event: std::sync::OnceLock<SpaceEventHook>,
    connected: std::sync::OnceLock<ConnectedHook>,
    refreshing: tokio::sync::Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

fn origin_of(url: &url::Url) -> String {
    url.origin().ascii_serialization()
}

fn endpoint(base: &url::Url, path: &str) -> url::Url {
    let mut endpoint = base.clone();
    endpoint.set_path(&format!("{}{path}", base.path().trim_end_matches('/')));
    endpoint.set_query(None);
    endpoint
}

fn endpoint_with_query(base: &url::Url, path_and_query: &str) -> url::Url {
    let (path, query) = match path_and_query.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (path_and_query, None),
    };
    let mut url = endpoint(base, path);
    url.set_query(query);
    url
}

fn segment(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

fn base_of(raw: &str) -> Result<url::Url, HostError> {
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
}

impl Realtime {
    pub(crate) fn new(session: &str, vault: Arc<dyn Vault>, emit: Emit, apps: Apps) -> Arc<Self> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .user_agent(format!(
                "MistyHost/{APP_VERSION} ({})",
                std::env::consts::OS
            ))
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .timeout(REQUEST_TIMEOUT)
            .build()
            .unwrap_or_default();
        let saved = vault
            .load(SERVICE, &session_entry(session))
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<Saved>(&raw).ok());
        Arc::new(Self {
            session: session.to_owned(),
            vault,
            http,
            emit,
            apps,
            state: Mutex::new(State {
                saved,
                ..State::default()
            }),
            leases: Mutex::new(HashMap::new()),
            outgoing: Mutex::new(None),
            connection: watch::channel(None).0,
            wake: Notify::new(),
            hang_up: Notify::new(),
            runtime: Mutex::new(None),
            stop_run: std::sync::OnceLock::new(),
            host_control: std::sync::OnceLock::new(),
            space_event: std::sync::OnceLock::new(),
            connected: std::sync::OnceLock::new(),
            refreshing: tokio::sync::Mutex::new(()),
        })
    }

    pub(crate) fn start(self: &Arc<Self>, runtime: &tokio::runtime::Handle) {
        *lock(&self.runtime) = Some(runtime.clone());
        let realtime = self.clone();
        runtime.spawn(async move { realtime.keep_connected().await });
    }

    pub(crate) fn on_stop(&self, stop: StopRun) {
        let _ = self.stop_run.set(stop);
    }

    pub(crate) fn on_host_control(&self, hook: HostControlHook) {
        let _ = self.host_control.set(hook);
    }

    pub(crate) fn on_space_event(&self, hook: SpaceEventHook) {
        let _ = self.space_event.set(hook);
    }

    pub(crate) fn on_connected(&self, hook: ConnectedHook) {
        let _ = self.connected.set(hook);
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
        if kind.is_some_and(|value| value.starts_with("host.")) {
            if let Some(hook) = self.host_control.get() {
                hook(&frame);
            }
            return;
        }
        if kind == Some("event") {
            if frame["event"]["type"].as_str() == Some("agent_thread.queue_next")
                && ((self.apps)() == 0 || frame["event"]["payload"]["host_only"] == true)
            {
                if let Some(hook) = self.space_event.get() {
                    hook(&frame);
                }
            }
            return;
        }
        if !matches!(
            kind,
            Some("agent_stop") | Some("agent_answer") | Some("agent_steer")
        ) {
            return;
        }
        let thread = frame["thread_id"].as_str().unwrap_or("");
        // Never dispatch an observer's controls, even if the thread also has a
        // local Desktop window or has just changed runners.
        if !self
            .status()
            .account
            .is_some_and(|id| !id.is_empty() && frame["by_user_id"] == id)
            || frame["message_id"].as_str().is_none_or(str::is_empty)
        {
            return;
        }
        let headless = lock(&self.leases)
            .get(thread)
            .is_some_and(|lease| lease.headless);
        if !headless && (self.apps)() > 0 {
            (self.emit)(HostEvent::RealtimeMessage {
                text: text.to_owned(),
            });
            return;
        }
        if headless {
            if let Some(hook) = self.space_event.get() {
                hook(&frame);
            }
            return;
        }
        if kind != Some("agent_stop") {
            return;
        }
        let run = lock(&self.leases)
            .get(thread)
            .filter(|lease| {
                !lease.headless && lease.prompt_id.as_deref() == frame["message_id"].as_str()
            })
            .map(|lease| lease.run_id.clone());
        if let (Some(run), Some(stop)) = (run, self.stop_run.get()) {
            stop(&run);
        }
    }

    pub(crate) fn connection_id(&self) -> Option<String> {
        self.connection.borrow().clone()
    }

    pub(crate) fn watch_connection(&self) -> watch::Receiver<Option<String>> {
        self.connection.subscribe()
    }

    // A server session marker must never select an arbitrary local provider ID.
    // Scope-bound IDs stay in the host account's vault, outside the synced folder.
    pub(crate) fn native_session(&self, key: &str) -> Option<String> {
        self.vault
            .load(SERVICE, &format!("thread-session/{}/{key}", self.session))
            .ok()?
    }

    pub(crate) fn remember_native_session(&self, key: &str, value: &str) -> bool {
        self.vault
            .store(
                SERVICE,
                &format!("thread-session/{}/{key}", self.session),
                value,
            )
            .is_ok()
    }

    pub(crate) fn status(&self) -> HostSessionState {
        let state = lock(&self.state);
        HostSessionState {
            api_base: state.saved.as_ref().map(|saved| saved.api_base.clone()),
            account: state.saved.as_ref().map(|saved| saved.account.clone()),
            signed_in: state.saved.is_some(),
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
        if protocol::paths::session_name(&origin_of(&base), &account) != self.session {
            return Err(HostError::Denied(
                "that account belongs to another of this device's hosts".into(),
            ));
        }
        if access.is_empty() || refresh.is_empty() {
            return Err(HostError::Denied("a session needs its tokens".into()));
        }
        let saved = Saved {
            api_base,
            account,
            refresh,
        };
        let raw =
            serde_json::to_string(&saved).map_err(|error| HostError::Failed(error.to_string()))?;
        self.vault
            .store(SERVICE, &session_entry(&self.session), &raw)
            .map_err(HostError::Failed)?;
        {
            let mut state = lock(&self.state);
            state.saved = Some(saved);
            state.access = Some(access);
        }
        self.hang_up.notify_waiters();
        self.wake.notify_one();
        Ok(())
    }

    pub(crate) async fn sign_out(&self) {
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
                if !matches!(revoked, Ok(Ok(ref response)) if response.status().is_success()) {
                    tracing::warn!(
                        event = "host.session.unrevoked",
                        "the server didn't confirm the end of the host's session; it ends on its own once idle"
                    );
                }
            }
        }
        self.end();
    }

    pub(crate) fn end(&self) {
        let _ = self.vault.delete(SERVICE, &session_entry(&self.session));
        {
            let mut state = lock(&self.state);
            state.saved = None;
            state.access = None;
        }
        self.hang_up.notify_waiters();
    }

    pub(crate) fn hold(
        &self,
        owner: Option<u64>,
        thread: ThreadRef,
        run_id: String,
    ) -> Result<(), HostError> {
        let mut leases = lock(&self.leases);
        if self.connection_id().is_none() {
            return Err(HostError::Gone);
        }
        if let Some(current) = leases.get(&thread.thread) {
            // A duplicate registration from the same caller is harmless. Never
            // replace the writer if a desktop reconnects during a queued claim.
            if current.thread == thread && current.owner == owner && current.run_id == run_id {
                return Ok(());
            }
            return Err(HostError::Denied(
                "This thread already has a running turn.".into(),
            ));
        }
        leases.insert(
            thread.thread.clone(),
            Lease {
                headless: owner.is_some_and(|id| id >= crate::space_runner::VIRTUAL_CLIENT_BASE),
                thread,
                run_id,
                prompt_id: None,
                owner,
            },
        );
        Ok(())
    }

    pub(crate) fn release_desktop(&self, client: u64, thread: &ThreadRef) -> Result<(), HostError> {
        let mut leases = lock(&self.leases);
        if leases.get(&thread.thread).is_some_and(|lease| {
            lease.headless
                || lease.thread != *thread
                || lease.owner.is_some_and(|owner| owner != client)
        }) {
            return Err(HostError::Denied(
                "This turn belongs to another runner.".into(),
            ));
        }
        leases.remove(&thread.thread);
        Ok(())
    }

    pub(crate) fn desktop_departed(self: &Arc<Self>) {
        self.let_go(&|_, owner| {
            owner.is_some_and(|id| id >= crate::space_runner::VIRTUAL_CLIENT_BASE)
        });
    }

    pub(crate) fn runs_headless(&self, meta: &crate::journal::Meta) -> bool {
        lock(&self.leases)
            .values()
            .any(|lease| lease.headless && meta.runs(&lease.run_id))
    }

    pub(crate) fn lease_count(&self) -> u32 {
        lock(&self.leases).len() as u32
    }

    pub(crate) fn owner_gone(&self, owner: u64) {
        for lease in lock(&self.leases).values_mut() {
            if lease.owner == Some(owner) {
                lease.owner = None;
            }
        }
    }

    pub(crate) fn let_go(self: &Arc<Self>, keep: &dyn Fn(&str, Option<u64>) -> bool) {
        let gone: Vec<Lease> = {
            let mut leases = lock(&self.leases);
            let gone: Vec<Lease> = leases
                .values()
                .filter(|lease| !keep(&lease.thread.thread, lease.owner))
                .cloned()
                .collect();
            leases.retain(|_, lease| !gone.iter().any(|it| it.thread == lease.thread));
            gone
        };
        if let Some(stop) = self.stop_run.get() {
            for lease in &gone {
                stop(&lease.run_id);
            }
        }
        self.release_all(gone);
    }

    fn release_all(self: &Arc<Self>, leases: Vec<Lease>) {
        if leases.is_empty() {
            return;
        }
        let (Some(connection), Some(runtime)) = (self.connection_id(), lock(&self.runtime).clone())
        else {
            return;
        };
        for lease in leases {
            let realtime = self.clone();
            let connection = connection.clone();
            runtime.spawn(async move {
                if let Err(error) = realtime.release_on_server(&lease.thread, &connection).await {
                    tracing::warn!(?error, "couldn't release a thread's run");
                }
            });
        }
    }

    pub(crate) fn headless_thread(&self, thread: &str) -> bool {
        lock(&self.leases)
            .get(thread)
            .is_some_and(|lease| lease.headless)
    }

    pub(crate) fn send_from_app(&self, text: String) -> Result<(), HostError> {
        self.send_frame(text, false)
    }

    pub(crate) fn send(&self, text: String) -> Result<(), HostError> {
        self.send_frame(text, true)
    }

    fn send_frame(&self, text: String, internal: bool) -> Result<(), HostError> {
        if text.len() > MOST_TEXT {
            return Err(HostError::Denied("that message is too long".into()));
        }
        let frame: serde_json::Value =
            serde_json::from_str(&text).map_err(|_| HostError::Denied("that isn't JSON".into()))?;
        let thread = frame["thread_id"].as_str().unwrap_or("");
        match frame["type"].as_str() {
            Some("agent_turn_event" | "agent_answer_ack")
                if lock(&self.leases)
                    .get(thread)
                    .is_some_and(|lease| internal || !lease.headless) => {}
            Some("agent_turn_event") => {
                return Err(HostError::Denied(
                    "the host holds no run of that thread".into(),
                ))
            }
            Some("agent_stop") if !thread.is_empty() => {}
            _ => {
                return Err(HostError::Denied(
                    "the host only sends a run's own messages".into(),
                ))
            }
        }
        let sender = lock(&self.outgoing).clone().ok_or(HostError::Gone)?;
        sender.send(text).map_err(|_| HostError::Gone)
    }

    pub(crate) fn run_ended(self: &Arc<Self>, meta: &crate::journal::Meta) {
        let unowned = (self.apps)() == 0;
        let ended: Vec<Lease> = {
            let mut leases = lock(&self.leases);
            let ended: Vec<Lease> = leases
                .values()
                .filter(|lease| {
                    !lease.headless
                        && meta.runs(&lease.run_id)
                        && (unowned || lease.owner.is_none())
                })
                .cloned()
                .collect();
            leases.retain(|_, lease| !ended.iter().any(|it| it.thread == lease.thread));
            ended
        };
        self.release_all(ended);
    }

    pub(crate) fn forget_run(&self, thread: &ThreadRef, run_id: &str) {
        let mut leases = lock(&self.leases);
        if leases
            .get(&thread.thread)
            .is_some_and(|lease| lease.run_id == run_id)
        {
            leases.remove(&thread.thread);
        }
    }

    pub(crate) async fn release_lease(&self, thread: &ThreadRef, connection: &str) {
        if let Err(error) = self.release_on_server(thread, connection).await {
            tracing::warn!(?error, "couldn't release a thread's run");
        }
    }

    async fn release_on_server(&self, thread: &ThreadRef, connection: &str) -> Result<(), Failure> {
        let path = format!(
            "/spaces/{}/conversations/{}/agent-threads/{}/release",
            segment(&thread.space),
            segment(&thread.channel),
            segment(&thread.thread)
        );
        self.call(&path, serde_json::json!({ "connection_id": connection }))
            .await
            .map(|_| ())
    }

    pub(crate) async fn store_turn(
        &self,
        thread: &ThreadRef,
        turn_id: Option<&str>,
        mut body: serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        if let Some(obj) = body.as_object_mut() {
            if !obj.contains_key("connection_id") {
                if let Some(conn) = self.connection_id() {
                    obj.insert("connection_id".into(), serde_json::Value::String(conn));
                }
            }
        }
        let (method, path) = match turn_id.filter(|id| !id.is_empty()) {
            Some(id) => (
                reqwest::Method::PATCH,
                format!(
                    "/spaces/{}/conversations/{}/agent-threads/{}/turns/{}",
                    segment(&thread.space),
                    segment(&thread.channel),
                    segment(&thread.thread),
                    segment(id),
                ),
            ),
            None => (
                reqwest::Method::POST,
                format!(
                    "/spaces/{}/conversations/{}/agent-threads/{}/turns",
                    segment(&thread.space),
                    segment(&thread.channel),
                    segment(&thread.thread),
                ),
            ),
        };
        // A late failure from the previous connection must never be posted
        // over a replacement lease or remove its writer on a stale reply.
        if body["connection_id"].as_str() != self.connection_id().as_deref()
            || body["connection_id"].is_null()
        {
            return Err(Failure::Server(
                "The host is no longer connected to this run.".into(),
            ));
        }
        let held_run = {
            let leases = lock(&self.leases);
            match leases.get(&thread.thread) {
                Some(lease)
                    if lease.thread != *thread || body["body"]["invocationId"] != lease.run_id =>
                {
                    return Err(Failure::Server(
                        "The host is running a different turn.".into(),
                    ));
                }
                Some(lease) => Some(lease.run_id.clone()),
                None => None,
            }
        };
        let reply = self.call_method(method, &path, body).await?;
        if let Some(run_id) = held_run {
            if reply["lease"] == false {
                self.forget_run(thread, &run_id);
            } else if reply["lease"] == true && reply["message"]["thread_id"] == thread.thread {
                if let Some(prompt) = reply["message"]["reply_to"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                {
                    if let Some(lease) =
                        lock(&self.leases).get_mut(&thread.thread).filter(|lease| {
                            !lease.headless && lease.thread == *thread && lease.run_id == run_id
                        })
                    {
                        lease.prompt_id.get_or_insert_with(|| prompt.to_owned());
                    }
                }
            }
        }
        Ok(reply)
    }

    pub(crate) async fn take_queue_entry(
        &self,
        thread: &ThreadRef,
        entry_id: &str,
        connection: &str,
        workflow_timeouts: bool,
    ) -> Result<serde_json::Value, Failure> {
        let path = format!(
            "/spaces/{}/conversations/{}/agent-threads/{}/queue/{}/claim",
            segment(&thread.space),
            segment(&thread.channel),
            segment(&thread.thread),
            segment(entry_id),
        );
        let mut claim = serde_json::json!({ "connection_id": connection, "environment_schema": 1 });
        if workflow_timeouts {
            claim["workflow_timeouts"] = serde_json::Value::Bool(true);
        }
        self.call(&path, claim).await
    }

    fn saved(&self) -> Option<Saved> {
        lock(&self.state).saved.clone()
    }

    fn signed_out(&self) {
        tracing::warn!(
            event = "host.session.ended",
            "the host's session ended; Misty gives it a new one when it opens"
        );
        self.end();
    }

    fn heard(&self, response: &reqwest::Response) -> bool {
        let nonce = response
            .headers()
            .get(session::NONCE_HEADER)
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
            .filter(|nonce| !nonce.is_empty() && nonce.len() <= MOST_NONCE)
            .map(str::to_owned);
        let Some(nonce) = nonce else {
            return false;
        };
        let fresh = {
            let mut state = lock(&self.state);
            let fresh = state.nonce.as_deref() != Some(nonce.as_str());
            state.nonce = Some(nonce);
            fresh
        };
        response.status().as_u16() == 401
            && fresh
            && response
                .headers()
                .get_all(reqwest::header::WWW_AUTHENTICATE)
                .iter()
                .filter_map(|value| value.to_str().ok())
                .any(session::wants_nonce)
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
        for _ in 0..2 {
            let nonce = lock(&self.state).nonce.clone();
            let proof = self
                .sign(method.as_str(), url, access, nonce.as_deref())
                .map_err(Failure::Server)?;
            let mut request = self
                .http
                .request(method.clone(), url.clone())
                .header("x-misty-token-transport", "bearer")
                .header("X-Misty-CSRF", "1")
                .header("X-Misty-App-Version", APP_VERSION)
                .header(session::HEADER, proof);
            if method != reqwest::Method::GET {
                request = request.json(body);
            }
            if let Some(credential) = credential {
                request = request.header(
                    reqwest::header::AUTHORIZATION,
                    format!("{} {credential}", session::SCHEME),
                );
            }
            let response = request
                .send()
                .await
                .map_err(|error| Failure::Server(format!("couldn't reach the server: {error}")))?;
            if self.heard(&response) {
                continue;
            }
            return Ok(response);
        }
        Err(Failure::Server(
            "the server kept asking for a fresh proof".into(),
        ))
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
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
        };
        if header("x-misty-session-ended").is_some() || response.status().as_u16() == 401 {
            self.signed_out();
            return Err(Failure::SignedOut);
        }
        let (Some(access), Some(refresh)) = (
            header("x-misty-access-token"),
            header("x-misty-refresh-token"),
        ) else {
            return Err(Failure::Server(format!(
                "the server didn't refresh the host's session ({})",
                response.status()
            )));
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

    pub(crate) async fn get_optional(
        &self,
        path: &str,
    ) -> Result<Option<serde_json::Value>, Failure> {
        let saved = self.saved().ok_or(Failure::SignedOut)?;
        let base = base_of(&saved.api_base).map_err(|_| Failure::SignedOut)?;
        let url = endpoint_with_query(&base, path);
        let mut refreshed = false;
        let mut stale: Option<String> = None;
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
                .send_json(
                    reqwest::Method::GET,
                    &url,
                    Some(&access),
                    Some(&access),
                    &serde_json::Value::Null,
                )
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
            if status == 404 {
                return Ok(None);
            }
            if !(200..300).contains(&status) {
                return Err(Failure::Server(format!("{path} answered {status}")));
            }
            let bytes = response
                .bytes()
                .await
                .map_err(|error| Failure::Server(error.to_string()))?;
            return Ok(Some(
                serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
            ));
        }
    }

    pub(crate) async fn post_json(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        self.call_method(reqwest::Method::POST, path, body).await
    }

    pub(crate) async fn put_json(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        self.call_method(reqwest::Method::PUT, path, body).await
    }

    pub(crate) async fn get_bytes(&self, path: &str, max_bytes: usize) -> Result<Vec<u8>, Failure> {
        let saved = self.saved().ok_or(Failure::SignedOut)?;
        let base = base_of(&saved.api_base).map_err(|_| Failure::SignedOut)?;
        let url = endpoint_with_query(&base, path);
        let mut refreshed = false;
        let mut stale: Option<String> = None;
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
                .send_json(
                    reqwest::Method::GET,
                    &url,
                    Some(&access),
                    Some(&access),
                    &serde_json::Value::Null,
                )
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
            if !(200..300).contains(&status) {
                return Err(Failure::Server(format!("{path} answered {status}")));
            }
            let bytes = response
                .bytes()
                .await
                .map_err(|error| Failure::Server(error.to_string()))?;
            if bytes.len() > max_bytes {
                return Err(Failure::Server(format!(
                    "{path} exceeded max chunk size ({} > {max_bytes})",
                    bytes.len()
                )));
            }
            return Ok(bytes.to_vec());
        }
    }

    pub(crate) async fn put_bytes(
        &self,
        path_and_query: &str,
        bytes: Vec<u8>,
    ) -> Result<(), Failure> {
        let saved = self.saved().ok_or(Failure::SignedOut)?;
        let base = base_of(&saved.api_base).map_err(|_| Failure::SignedOut)?;
        let url = endpoint_with_query(&base, path_and_query);
        let mut refreshed = false;
        let mut stale: Option<String> = None;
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
                .send_raw_bytes(reqwest::Method::PUT, &url, &access, bytes.clone())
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
            if !(200..300).contains(&status) {
                return Err(Failure::Server(format!(
                    "{path_and_query} answered {status}"
                )));
            }
            return Ok(());
        }
    }

    async fn send_raw_bytes(
        &self,
        method: reqwest::Method,
        url: &url::Url,
        access: &str,
        bytes: Vec<u8>,
    ) -> Result<reqwest::Response, Failure> {
        for _ in 0..2 {
            let nonce = lock(&self.state).nonce.clone();
            let proof = self
                .sign(method.as_str(), url, Some(access), nonce.as_deref())
                .map_err(Failure::Server)?;
            let response = self
                .http
                .request(method.clone(), url.clone())
                .header("x-misty-token-transport", "bearer")
                .header("X-Misty-CSRF", "1")
                .header("X-Misty-App-Version", APP_VERSION)
                .header(session::HEADER, proof)
                .header(
                    reqwest::header::AUTHORIZATION,
                    format!("{} {access}", session::SCHEME),
                )
                .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
                .body(bytes.clone())
                .send()
                .await
                .map_err(|error| Failure::Server(format!("couldn't reach the server: {error}")))?;
            if self.heard(&response) {
                continue;
            }
            return Ok(response);
        }
        Err(Failure::Server(
            "the server kept asking for a fresh proof".into(),
        ))
    }

    async fn call(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        self.call_method(reqwest::Method::POST, path, body).await
    }

    async fn call_method(
        &self,
        method: reqwest::Method,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        let saved = self.saved().ok_or(Failure::SignedOut)?;
        let base = base_of(&saved.api_base).map_err(|_| Failure::SignedOut)?;
        let url = endpoint(&base, path);
        let mut refreshed = false;
        let mut stale: Option<String> = None;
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
            if !(200..300).contains(&status) {
                return Err(Failure::Server(format!("{path} answered {status}")));
            }
            let bytes = response
                .bytes()
                .await
                .map_err(|error| Failure::Server(error.to_string()))?;
            return Ok(serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null));
        }
    }

    async fn keep_connected(self: Arc<Self>) {
        let mut delay = FIRST_RETRY;
        loop {
            if self.saved().is_none() {
                self.wake.notified().await;
                continue;
            }
            match self.connect_once().await {
                Ok(true) => delay = FIRST_RETRY,
                Ok(false) => {}
                Err(Failure::SignedOut) => continue,
                Err(Failure::Server(error)) => {
                    tracing::warn!(%error, "the host couldn't reach the Space server");
                }
            }
            self.dropped();
            if self.saved().is_none() {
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
        let lost: Vec<Lease> = lock(&self.leases).drain().map(|(_, lease)| lease).collect();
        if had {
            tracing::info!(
                event = "host.realtime.down",
                "the host disconnected from the Space server"
            );
            (self.emit)(HostEvent::RealtimeChanged {
                connection_id: None,
            });
        }
        for lease in lost {
            if lease.headless {
                if let Some(stop) = self.stop_run.get() {
                    stop(&lease.run_id);
                }
            }
            (self.emit)(HostEvent::LeaseLost {
                thread: lease.thread,
            });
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
        let mut target = endpoint(&base, "/realtime");
        let nonce = lock(&self.state).nonce.clone();
        let proof = self
            .sign("GET", &target, None, nonce.as_deref())
            .map_err(Failure::Server)?;
        let secure = target.scheme() == "https";
        let _ = target.set_scheme(if secure { "wss" } else { "ws" });
        target
            .query_pairs_mut()
            .append_pair("ticket", &ticket)
            .append_pair("live", "1")
            .append_pair("client", "host");
        let mut request = target
            .as_str()
            .into_client_request()
            .map_err(|error| Failure::Server(error.to_string()))?;
        if let Ok(value) = proof.parse() {
            request.headers_mut().insert(session::HEADER, value);
        }
        let connector = if secure {
            let config = <rustls::ClientConfig as rustls_platform_verifier::ConfigVerifierExt>::with_platform_verifier()
                .map_err(|error| Failure::Server(error.to_string()))?;
            Some(tokio_tungstenite::Connector::Rustls(Arc::new(config)))
        } else {
            None
        };
        let (mut socket, _) =
            tokio_tungstenite::connect_async_tls_with_config(request, None, false, connector)
                .await
                .map_err(|error| {
                    Failure::Server(format!("the realtime connection failed: {error}"))
                })?;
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
        (self.emit)(HostEvent::RealtimeChanged {
            connection_id: Some(connection_id),
        });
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

pub(crate) struct Ended(pub Arc<Realtime>);

impl crate::runs::RunEnded for Ended {
    fn run_ended(&self, meta: &crate::journal::Meta) {
        self.0.run_ended(meta);
    }
}

#[cfg(test)]
pub(crate) struct MemoryVault(Mutex<HashMap<(String, String), String>>);

#[cfg(test)]
impl MemoryVault {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(HashMap::new()))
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
