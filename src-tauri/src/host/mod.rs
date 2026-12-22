#![cfg_attr(test, allow(dead_code))]

pub(crate) mod adopt;
pub(crate) mod cloud_vm;
pub(crate) mod commands;
pub(crate) mod forwards;
pub(crate) mod process;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use protocol::endpoint::Connect;
use protocol::hub::{Hub, Notice};
use protocol::{
    ClientKind, ClientMessage, HostClient, HostError, HostEvent, HostSessionRequest, Reply,
    RunNote, SessionPaths, StopRuns,
};
use tauri::Emitter as _;

const START_WAIT: Duration = Duration::from_secs(5);
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

fn hubs() -> &'static Mutex<HashMap<String, Arc<Hub>>> {
    static HUBS: OnceLock<Mutex<HashMap<String, Arc<Hub>>>> = OnceLock::new();
    HUBS.get_or_init(Default::default)
}

fn signing_out() -> &'static tokio::sync::Mutex<()> {
    static SIGNING_OUT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    &SIGNING_OUT
}

fn current_slot() -> &'static Mutex<Option<Arc<Hub>>> {
    static CURRENT: Mutex<Option<Arc<Hub>>> = Mutex::new(None);
    &CURRENT
}

struct Signed {
    api_base: url::Url,
    account: String,
    paths: SessionPaths,
}

fn signed_slot() -> &'static Mutex<Option<Signed>> {
    static SIGNED: Mutex<Option<Signed>> = Mutex::new(None);
    &SIGNED
}

fn signed() -> Option<(url::Url, String)> {
    signed_slot()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map(|signed| (signed.api_base.clone(), signed.account.clone()))
}

pub(super) fn signed_account() -> Option<String> {
    signed().map(|(_, account)| account)
}

fn in_background<F>(work: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    tauri::async_runtime::spawn(work);
}

pub(crate) fn note_run(run_id: &str, note: RunNote) {
    let (Ok(hub), false) = (current(), run_id.is_empty()) else {
        return;
    };
    let run_id = run_id.to_owned();
    in_background(async move {
        let _ = hub.request(ClientMessage::RunNote { run_id, note }).await;
    });
}

pub(crate) fn run_done(run_id: &str) {
    let (Ok(hub), false) = (current(), run_id.is_empty()) else {
        return;
    };
    let run_id = run_id.to_owned();
    in_background(async move {
        let _ = hub.request(ClientMessage::RunForget { run_id }).await;
    });
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Going {
    pub runs: u32,
    pub turns: u32,
    pub terminals: u32,
    pub unsure: bool,
}

pub(crate) fn going() -> Going {
    let Ok(hub) = current() else {
        return Going::default();
    };
    let asked = tauri::async_runtime::block_on(async move {
        tokio::time::timeout(Duration::from_secs(1), hub.request(ClientMessage::Info)).await
    });
    match asked {
        Ok(Ok(Reply::Info(info))) => Going {
            runs: (info.running + info.waiting).saturating_sub(info.turns),
            turns: info.turns,
            terminals: info.terminals,
            unsure: false,
        },
        _ => Going {
            unsure: true,
            ..Going::default()
        },
    }
}

const STABLE_CONNECTION: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
struct HostLifecycle {
    last_pid: Option<u32>,
    consecutive_failures: u32,
    healing: bool,
}

fn lifecycle_slot() -> &'static Mutex<HostLifecycle> {
    static LIFECYCLE: OnceLock<Mutex<HostLifecycle>> = OnceLock::new();
    LIFECYCLE.get_or_init(Default::default)
}

fn intentional_stop() -> &'static std::sync::atomic::AtomicBool {
    static STOPPING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    &STOPPING
}

fn watchdog_started() -> &'static std::sync::atomic::AtomicBool {
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    &STARTED
}

fn backoff_for_failure(failures: u32) -> Duration {
    match failures {
        0 => Duration::ZERO,
        1 => Duration::from_millis(500),
        2 => Duration::from_secs(2),
        3 => Duration::from_secs(5),
        _ => Duration::from_secs(15),
    }
}

#[cfg(unix)]
fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    // SAFETY: kill(pid, 0) sends no signal and only probes process existence.
    let rc = unsafe { libc::kill(pid as i32, 0) };
    if rc == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(unix)]
#[allow(
    clippy::disallowed_methods,
    reason = "checks the host's own lock file under ~/.misty/shared/host, which no grant covers"
)]
fn host_lock_held(paths: &SessionPaths) -> bool {
    let Ok(file) = std::fs::File::options().write(true).open(&paths.lock) else {
        return false;
    };
    matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}

#[cfg(not(unix))]
fn host_lock_held(_paths: &SessionPaths) -> bool {
    false
}

#[cfg(not(unix))]
fn is_pid_alive(_pid: u32) -> bool {
    false
}

fn note_host_connected(pid: u32) {
    let mut state = lifecycle_slot()
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    state.last_pid = Some(pid);
}

fn note_connection_ended(uptime: Duration) {
    if uptime >= STABLE_CONNECTION {
        let mut state = lifecycle_slot()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        state.consecutive_failures = 0;
    }
}

/// Immediately watches a connected `HostClient`'s `closed()` future so any crash
/// or unexpected exit triggers zero-latency self-healing without user intervention.
fn watch_client_lifecycle(client: Arc<HostClient>) {
    let pid = client.welcome().pid;
    let connected_at = std::time::Instant::now();
    note_host_connected(pid);
    in_background(async move {
        client.closed().await;
        if intentional_stop().load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        if signed().is_none() {
            return;
        }
        note_connection_ended(connected_at.elapsed());
        if is_pid_alive(pid) {
            eprintln!(
                "[host-supervisor] lost connection to misty-agents host (pid {pid} still alive); self-healing"
            );
        } else {
            eprintln!(
                "[host-supervisor] misty-agents host (pid {pid}) exited unexpectedly; self-healing"
            );
        }
        self_heal_now().await;
    });
}

/// Transparently repairs and restarts `misty-agents host` on crash, stale socket,
/// updated binary, or wedged launchd job. Deduplicated so concurrent triggers coalesce.
async fn self_heal_now() {
    let (attempt, last_pid) = {
        let mut state = lifecycle_slot()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if state.healing {
            return;
        }
        state.healing = true;
        let attempt = state.consecutive_failures;
        state.consecutive_failures = state.consecutive_failures.saturating_add(1);
        (attempt, state.last_pid)
    };

    let delay = backoff_for_failure(attempt);
    if !delay.is_zero() {
        tokio::time::sleep(delay).await;
    }

    let result = async {
        if intentional_stop().load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(());
        }
        let Some((paths, origin, account)) = ({
            let guard = signed_slot().lock().unwrap_or_else(PoisonError::into_inner);
            guard.as_ref().map(|s| {
                (
                    s.paths.clone(),
                    s.api_base.origin().ascii_serialization(),
                    s.account.clone(),
                )
            })
        }) else {
            return Ok(());
        };

        let lock_held = host_lock_held(&paths);
        let pid_alive = lock_held || last_pid.is_some_and(is_pid_alive);

        // 1. Clean up stale dead Unix socket only when no live host owns host.lock
        #[cfg(unix)]
        if !pid_alive && paths.client_socket.exists() {
            let _ = std::fs::remove_file(&paths.client_socket);
        }

        // 2. Re-install latest binary plist and restart cleanly if host died or previous attempt failed
        if !pid_alive || attempt > 0 {
            if let Ok(program) = crate::app::workers::program() {
                let ready = socket_appears(&paths.client_socket);
                let started = if attempt == 0 {
                    start(&paths, &program).or_else(|_| restart_platform(&paths, &program))
                } else {
                    restart_platform(&paths, &program)
                };
                if let Err(err) = started {
                    return Err(err.to_string());
                }
                let _ = tokio::time::timeout(START_WAIT * 2, ready).await;
            }
        }

        // 3. Reconnect Hub (triggers Notice::Connected -> after_connect() -> re-adoption)
        ensure_running(&origin, &account).await.map(|_| ())
    }
    .await;

    {
        let mut state = lifecycle_slot()
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        state.healing = false;
    }

    if let Err(err) = result {
        eprintln!("[host-supervisor] self-heal attempt {} failed: {err}", attempt + 1);
    }
}

/// Secondary background safety net: pings every 15s while signed in in case the
/// host failed before an initial `HostClient` connection was ever established.
fn start_watchdog() {
    if watchdog_started().swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    in_background(async {
        loop {
            tokio::time::sleep(Duration::from_secs(15)).await;
            if intentional_stop().load(std::sync::atomic::Ordering::SeqCst) || signed().is_none() {
                continue;
            }
            let healthy = match current() {
                Ok(hub) => tokio::time::timeout(
                    Duration::from_secs(2),
                    hub.request(ClientMessage::Ping),
                )
                .await
                .is_ok_and(|res| res.is_ok()),
                Err(_) => false,
            };
            if !healthy {
                self_heal_now().await;
            }
        }
    });
}

// Close each desktop connection before the host goes away so its reconnect
// loop cannot restart misty-agents. Keep the account and login preferences.
pub(crate) async fn stop_hosts() {
    intentional_stop().store(true, std::sync::atomic::Ordering::SeqCst);
    let hosts: Vec<_> = hubs()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .values()
        .cloned()
        .collect();
    for hub in hosts {
        let stop = hub.close_after(vec![ClientMessage::Stop {
            runs: StopRuns::End,
        }]);
        match tokio::time::timeout(START_WAIT, stop).await {
            Ok(answers)
                if matches!(
                    answers.first(),
                    Some(Ok(Reply::Stopping {
                        runs: StopRuns::End
                    }))
                ) => {}
            _ => eprintln!("Misty could not confirm that its agents host stopped"),
        }
    }
}

fn handoff_wanted() -> &'static std::sync::atomic::AtomicBool {
    static WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    &WANTED
}

// A long-lived host can predate measured grids, new launchers, or a freshly
// rebuilt binary at the same app version and protocol. Replace it through the
// normal, busy-aware handoff. A newer host is never downgraded.
#[cfg(unix)]
fn needs_handoff(host: &str, app: &str, current_desktop: bool, binary_newer: bool) -> bool {
    older(host, app) || (host == app && (!current_desktop || binary_newer))
}

#[cfg(unix)]
fn program_newer_than_host(started_at_ms: u64) -> bool {
    let Ok(program) = crate::app::workers::program() else {
        return false;
    };
    binary_newer_than(&program, started_at_ms)
}

#[cfg(unix)]
#[allow(
    clippy::disallowed_methods,
    reason = "checks the mtime of Misty's own misty-agents binary to auto-update a stale host"
)]
fn binary_newer_than(program: &Path, started_at_ms: u64) -> bool {
    let Ok(meta) = std::fs::metadata(program) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    let Ok(since_epoch) = modified.duration_since(std::time::UNIX_EPOCH) else {
        return false;
    };
    let mtime_ms = u64::try_from(since_epoch.as_millis()).unwrap_or(u64::MAX);
    // 2s grace margin avoids spurious handoffs from filesystem timestamp jitter.
    mtime_ms > started_at_ms.saturating_add(2_000)
}

#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) fn older(host: &str, app: &str) -> bool {
    fn parts(version: &str) -> (Vec<u64>, bool) {
        let (core, pre) = match version.split_once(['-', '+']) {
            Some((core, rest)) => (
                core,
                version[core.len()..].starts_with('-') && !rest.is_empty(),
            ),
            None => (version, false),
        };
        (
            core.split('.')
                .map(|part| part.parse::<u64>().unwrap_or(0))
                .collect(),
            pre,
        )
    }
    let (host_core, host_pre) = parts(host);
    let (app_core, app_pre) = parts(app);
    let width = host_core.len().max(app_core.len());
    let pad = |mut core: Vec<u64>| {
        core.resize(width, 0);
        core
    };
    match pad(host_core).cmp(&pad(app_core)) {
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Greater => false,
        std::cmp::Ordering::Equal => host_pre && !app_pre,
    }
}

fn emit(event: &str, payload: serde_json::Value) {
    if let Some(app) = crate::engines::runs::app() {
        let _ = app.emit(event, payload);
    }
}

pub(crate) fn current() -> Result<Arc<Hub>, String> {
    current_slot()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .ok_or_else(|| "Sign in to Misty to use its agents host.".to_owned())
}

pub(crate) fn failed(error: HostError) -> String {
    match error {
        HostError::Gone | HostError::Timeout => {
            format!("Misty's agents host isn't answering: {error}")
        }
        other => other.to_string(),
    }
}

fn notice(notice: Notice<'_>) {
    if let Notice::Event(event) = &notice {
        if crate::engines::hosted::route(event) {
            return;
        }
    }
    crate::project::terminal::host_notice(&notice);
    match &notice {
        Notice::Connected { again } => {
            emit("misty://host-connected", serde_json::json!({}));
            if *again {
                crate::engines::hosted::reattach_all();
            }
            in_background(after_connect());
        }
        Notice::Lagged => crate::engines::hosted::reattach_all(),
        Notice::Event(HostEvent::RealtimeChanged { connection_id }) => emit(
            "misty://host-realtime",
            serde_json::json!({ "connectionId": connection_id }),
        ),
        Notice::Event(HostEvent::RealtimeMessage { text }) => {
            if let Ok(frame) = serde_json::from_str::<serde_json::Value>(text) {
                emit("misty://host-realtime-message", frame);
            }
        }
        Notice::Event(HostEvent::AgentPrompt {
            run_id,
            thread,
            text,
            ..
        }) => {
            let (run_id, space, channel, text) = (
                run_id.clone(),
                thread.space.clone(),
                thread.channel.clone(),
                text.clone(),
            );
            in_background(async move {
                if let Err(error) =
                    crate::engines::agent_mailbox::prompt_note(&run_id, &space, &channel, &text)
                        .await
                {
                    eprintln!("An agent's note to another agent wasn't sent: {error}");
                }
            });
        }
        Notice::Event(HostEvent::RunsChanged { .. }) => try_hand_off_later(),
        Notice::Event(HostEvent::LeaseLost { thread }) => emit(
            "misty://host-lease-lost",
            serde_json::json!({ "spaceId": thread.space, "channelId": thread.channel, "threadId": thread.thread }),
        ),
        _ => {}
    }
}

async fn announce_mcp(hub: &Arc<Hub>) {
    let Some(app) = crate::engines::runs::app() else {
        return;
    };
    let Some(own) = crate::engines::mcp::own_port(&app).await else {
        return;
    };
    match hub
        .request(ClientMessage::McpPort {
            upstream: Some(own),
        })
        .await
    {
        Ok(Reply::McpPort(proxy)) => crate::engines::mcp::use_proxy(Some(proxy)),
        _ => crate::engines::mcp::use_proxy(None),
    }
}

async fn after_connect() {
    let (Ok(hub), Some((api_base, account))) = (current(), signed()) else {
        return;
    };
    if let Ok(client) = hub.client().await {
        watch_client_lifecycle(client);
    }
    if let Err(error) = provide_session(&hub, &api_base, &account).await {
        eprintln!("Misty's agents host has no session of its own yet: {error}");
    }
    let _ = hub
        .request(ClientMessage::LeasesKept {
            threads: commands::held_threads(),
        })
        .await;
    adopt::adopt_tokens(&hub).await;
    announce_mcp(&hub).await;
    adopt::after_connect(&hub, &account).await;
    adopt::adopt_engines(&hub, &account).await;
    adopt::adopt_terminals(&hub, &account).await;
}

pub(crate) fn try_hand_off_later() {
    if handoff_wanted().load(std::sync::atomic::Ordering::SeqCst) {
        in_background(hand_off_later());
    }
}

#[cfg(unix)]
async fn hand_off_later() {
    let Ok(hub) = current() else {
        return;
    };
    let Ok(client) = hub.client().await else {
        return;
    };
    let welcome = client.welcome();
    if !needs_handoff(
        &welcome.host_version,
        APP_VERSION,
        client.supports_current_desktop(),
        program_newer_than_host(welcome.started_at_ms),
    ) {
        handoff_wanted().store(false, std::sync::atomic::Ordering::SeqCst);
        return;
    }
    let Ok(Reply::Info(info)) = client.request(ClientMessage::Info).await else {
        return;
    };
    if info.leases + info.shell_jobs > 0 {
        return;
    }
    let Ok(program) = crate::app::workers::program() else {
        return;
    };
    if client
        .request(ClientMessage::Handoff {
            import_exe: Some(program),
        })
        .await
        .is_ok()
    {
        handoff_wanted().store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(not(unix))]
async fn hand_off_later() {}

async fn provide_session(hub: &Arc<Hub>, api_base: &url::Url, account: &str) -> Result<(), String> {
    let base = api_base.as_str().trim_end_matches('/').to_owned();
    if let Ok(Reply::Session(state)) = hub
        .request(ClientMessage::HostSession(HostSessionRequest::Status))
        .await
    {
        let same_base = state
            .api_base
            .as_deref()
            .is_some_and(|kept| kept.trim_end_matches('/') == base);
        if state.signed_in && same_base && state.account.as_deref() == Some(account) {
            return Ok(());
        }
    }
    let target = crate::account::session::host_session::host_session_url(&base)?.to_string();
    let tokens = crate::account::session::host_session::start_host_session(&base, |nonce| {
        let hub = hub.clone();
        let target = target.clone();
        async move {
            match hub
                .request(ClientMessage::HostSession(HostSessionRequest::Proof {
                    method: "POST".into(),
                    url: target,
                    nonce,
                }))
                .await
            {
                Ok(Reply::Proof(proof)) => Ok(proof),
                Ok(other) => Err(format!("the host answered a proof with {other:?}")),
                Err(error) => Err(failed(error)),
            }
        }
    })
    .await?;
    hub.request(ClientMessage::HostSession(HostSessionRequest::Keep {
        api_base: base,
        account: account.to_owned(),
        access: tokens.access,
        refresh: tokens.refresh,
    }))
    .await
    .map(|_| ())
    .map_err(failed)
}

pub(crate) fn channel() -> String {
    match ::files::paths::profile() {
        ::files::paths::Profile::Release { .. } => protocol::paths::channel(true, ""),
        ::files::paths::Profile::Dev(kind) => protocol::paths::channel(false, kind),
    }
}

pub(crate) fn session_paths(origin: &str, account_id: &str) -> Result<SessionPaths, String> {
    let session = protocol::paths::session_name(origin, account_id);
    SessionPaths::locate(&channel(), &session)
}

pub(crate) fn current_paths() -> Result<SessionPaths, String> {
    if let Some(paths) = signed_slot()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map(|signed| signed.paths.clone())
    {
        return Ok(paths);
    }
    SessionPaths::locate(&channel(), "default")
}

pub(crate) fn account_changed(url: &url::Url, account: Option<&str>) {
    let Some(account) = account.filter(|id| !id.is_empty()) else {
        let left = current_slot()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let was = signed_slot()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let (Some(hub), Some(was)) = (left, was) {
            in_background(async move { signed_out(hub, was.paths).await });
        }
        return;
    };
    let origin = url.origin().ascii_serialization();
    let account = account.to_owned();
    if let Ok(paths) = session_paths(&origin, &account) {
        *signed_slot().lock().unwrap_or_else(PoisonError::into_inner) = Some(Signed {
            api_base: url.clone(),
            account: account.clone(),
            paths,
        });
    }
    tauri::async_runtime::spawn(async move {
        if let Err(error) = ensure_running(&origin, &account).await {
            eprintln!("Misty's agents host isn't running: {error}");
        }
    });
}

async fn signed_out(hub: Arc<Hub>, paths: SessionPaths) {
    let _one = signing_out().lock().await;
    hubs()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .retain(|_, kept| !Arc::ptr_eq(kept, &hub));
    let answers = hub
        .close_after(vec![
            ClientMessage::HostSession(HostSessionRequest::End),
            ClientMessage::Stop {
                runs: StopRuns::End,
            },
        ])
        .await;
    if let Some(Err(error)) = answers.into_iter().next() {
        eprintln!(
            "Misty's agents host couldn't end its session: {}",
            failed(error)
        );
    }
    crate::project::terminal::host_gone();
    if let Err(error) = protocol::login_item::uninstall(&paths) {
        eprintln!("Misty couldn't remove its agents host from login: {error}");
    }
}

pub(crate) async fn ensure_running(
    origin: &str,
    account_id: &str,
) -> Result<Arc<HostClient>, String> {
    intentional_stop().store(false, std::sync::atomic::Ordering::SeqCst);
    start_watchdog();
    let paths = session_paths(origin, account_id)?;
    drop(signing_out().lock().await);
    let hub = {
        let mut hubs = hubs().lock().unwrap_or_else(PoisonError::into_inner);
        hubs.entry(paths.session.clone())
            .or_insert_with(|| Hub::new(connector(paths.clone()), Arc::new(notice)))
            .clone()
    };
    *current_slot()
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(hub.clone());
    hub.client().await.map_err(|error| error.to_string())
}

fn connector(paths: SessionPaths) -> Connect {
    Arc::new(move || {
        let paths = paths.clone();
        Box::pin(async move { connect_or_start(&paths).await })
    })
}

async fn connect_or_start(paths: &SessionPaths) -> Result<HostClient, HostError> {
    match connect(paths).await {
        Ok(client) => return Ok(client),
        // A running launch agent ignores kickstart. Ask the old host to
        // transfer its work even when the app version hasn't changed.
        #[cfg(unix)]
        Err(error @ HostError::Incompatible(_)) if protocol::PROTOCOL_VERSION > 1 => {
            let program = crate::app::workers::program().map_err(HostError::Failed)?;
            let ready = socket_appears(&paths.client_socket);
            match HostClient::handoff_legacy(paths, APP_VERSION, &program).await {
                Ok(()) => {
                    let _ = tokio::time::timeout(START_WAIT * 3, ready).await;
                    return connect(paths).await;
                }
                // A newer host rejects all older hellos. Keep its original diagnosis.
                Err(HostError::Incompatible(_)) => return Err(error),
                // If the stale host died during handoff, fall through to start a fresh one.
                Err(HostError::Gone) => {}
                Err(other) => return Err(other),
            }
        }
        Err(error @ HostError::Incompatible(_)) => return Err(error),
        Err(error @ HostError::Denied(_)) => return Err(error),
        Err(_) => {}
    }
    let program = crate::app::workers::program().map_err(HostError::Failed)?;
    let ready = socket_appears(&paths.client_socket);
    start(paths, &program).map_err(|error| HostError::Failed(error.to_string()))?;
    let _ = tokio::time::timeout(START_WAIT, ready).await;
    connect(paths).await
}

#[cfg(unix)]
fn first_handoff_to(pid: u32) -> bool {
    static TRIED: Mutex<Option<u32>> = Mutex::new(None);
    let mut tried = TRIED.lock().unwrap_or_else(PoisonError::into_inner);
    let first = *tried != Some(pid);
    *tried = Some(pid);
    first
}

#[cfg(unix)]
async fn hand_off(paths: &SessionPaths, client: HostClient) -> Option<HostClient> {
    let old = client.welcome().pid;
    if let Ok(Reply::Info(info)) = client.request(ClientMessage::Info).await {
        if info.leases + info.shell_jobs > 0 {
            handoff_wanted().store(true, std::sync::atomic::Ordering::SeqCst);
            return Some(client);
        }
    }
    let program = crate::app::workers::program().ok()?;
    let ready = socket_appears(&paths.client_socket);
    if let Err(error) = client
        .request(ClientMessage::Handoff {
            import_exe: Some(program),
        })
        .await
    {
        if matches!(error, HostError::Denied(_)) {
            handoff_wanted().store(true, std::sync::atomic::Ordering::SeqCst);
            return Some(client);
        }
        return None;
    }
    let _ = tokio::time::timeout(START_WAIT, client.closed()).await;
    let _ = tokio::time::timeout(START_WAIT * 3, ready).await;
    let deadline = tokio::time::Instant::now() + START_WAIT;
    loop {
        if let Ok(newer) = connect_session(paths).await {
            if newer.welcome().pid != old {
                return Some(newer);
            }
        }
        if tokio::time::Instant::now() >= deadline {
            return None;
        }
        let _ = tokio::time::timeout(
            deadline.saturating_duration_since(tokio::time::Instant::now()),
            socket_appears(&paths.client_socket),
        )
        .await;
    }
}

async fn connect_session(paths: &SessionPaths) -> Result<HostClient, HostError> {
    let client = HostClient::connect(&paths.client_socket, APP_VERSION, ClientKind::App).await?;
    if client.welcome().session != paths.session {
        return Err(HostError::Denied("Unexpected Misty host session".into()));
    }
    Ok(client)
}

async fn connect(paths: &SessionPaths) -> Result<HostClient, HostError> {
    let client = connect_session(paths).await?;
    let welcome = client.welcome();
    #[cfg(unix)]
    if needs_handoff(
        &welcome.host_version,
        APP_VERSION,
        client.supports_current_desktop(),
        program_newer_than_host(welcome.started_at_ms),
    ) && first_handoff_to(welcome.pid)
    {
        let welcome = welcome.clone();
        if let Some(newer) = hand_off(paths, client).await {
            return Ok(newer);
        }
        eprintln!(
            "Misty {APP_VERSION} couldn't hand its agents host over from Misty {}; attempting fresh start",
            welcome.host_version
        );
        if let Ok(recovered) = connect_session(paths).await {
            return Ok(recovered);
        }
        // Never unlink the socket while a live host still owns host.lock; a new
        // launchd host would see WouldBlock and exit 0, leaving the live host unreachable.
        if host_lock_held(paths) {
            return Err(HostError::Failed(
                "Misty's agents host couldn't hand off and is still running.".into(),
            ));
        }
        let _ = std::fs::remove_file(&paths.client_socket);
        let program = crate::app::workers::program().map_err(HostError::Failed)?;
        let ready = socket_appears(&paths.client_socket);
        restart_platform(paths, &program).map_err(|error| HostError::Failed(error.to_string()))?;
        let _ = tokio::time::timeout(START_WAIT * 2, ready).await;
        return connect_session(paths).await;
    }
    if welcome.host_version != APP_VERSION {
        eprintln!(
            "Misty {APP_VERSION} is using its agents host from Misty {} until that host can be replaced",
            welcome.host_version
        );
    }
    Ok(client)
}

#[cfg(target_os = "macos")]
fn start(paths: &SessionPaths, program: &Path) -> std::io::Result<()> {
    protocol::login_item::install(paths, program)?;
    protocol::login_item::start(paths)
}

#[cfg(target_os = "macos")]
fn restart_platform(paths: &SessionPaths, program: &Path) -> std::io::Result<()> {
    protocol::login_item::restart(paths, program)
}

#[cfg(windows)]
fn start(paths: &SessionPaths, program: &Path) -> std::io::Result<()> {
    let program = protocol::login_item::versioned_copy(program, APP_VERSION)?;
    protocol::login_item::install(paths, &program)?;
    protocol::login_item::start_program(paths, &program)
}

#[cfg(windows)]
fn restart_platform(paths: &SessionPaths, program: &Path) -> std::io::Result<()> {
    start(paths, program)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn start(_paths: &SessionPaths, _program: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other(
        "the agents host runs on macOS and Windows",
    ))
}

#[cfg(not(any(target_os = "macos", windows)))]
fn restart_platform(paths: &SessionPaths, program: &Path) -> std::io::Result<()> {
    start(paths, program)
}

#[allow(
    clippy::disallowed_methods,
    reason = "watches the host's own socket folder under ~/.misty/shared/host, which no grant covers"
)]
fn socket_appears(socket: &Path) -> impl std::future::Future<Output = ()> + Send + 'static {
    use notify::{RecursiveMode, Watcher};
    let (appeared, wait) = tokio::sync::oneshot::channel::<()>();
    let socket: PathBuf = socket.to_path_buf();
    let folder = socket.parent().map(Path::to_path_buf);
    let appeared = Mutex::new(Some(appeared));
    let target = socket.clone();
    let watcher = folder.and_then(|folder| {
        let _ = std::fs::create_dir_all(&folder);
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                if event.is_ok_and(|event| {
                    event.kind.is_create()
                        && event
                            .paths
                            .iter()
                            .any(|path| path.file_name() == target.file_name())
                }) {
                    if let Some(appeared) = appeared
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take()
                    {
                        let _ = appeared.send(());
                    }
                }
            })
            .ok()?;
        watcher.watch(&folder, RecursiveMode::NonRecursive).ok()?;
        Some(watcher)
    });
    async move {
        let _watcher = watcher;
        let _ = wait.await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_same_build_number_can_still_need_a_terminal_host_upgrade() {
        assert!(needs_handoff(APP_VERSION, APP_VERSION, false, false));
        assert!(needs_handoff(APP_VERSION, APP_VERSION, true, true));
        assert!(!needs_handoff(APP_VERSION, APP_VERSION, true, false));
        assert!(needs_handoff("0.9.4", "0.9.5", true, false));
        assert!(!needs_handoff("0.9.5", "0.9.4", false, true));
    }

    #[test]
    fn only_an_older_host_is_handed_over() {
        assert!(older("0.9.4", "0.9.5"));
        assert!(older("0.9.9", "0.10.0"));
        assert!(older("1.0.0-beta.1", "1.0.0"));
        assert!(!older("0.9.5", "0.9.5"));
        assert!(!older("0.10.0", "0.9.9"));
        assert!(!older("1.0.0", "1.0.0-beta.1"));
        assert!(!older("1.0.1", "1.0.0"));
    }

    #[test]
    fn a_dev_build_keeps_its_hosts_apart_from_releases() {
        assert!(channel().starts_with("dev-"));
        let paths = session_paths("https://misty.example", "acct-1").unwrap();
        assert_eq!(paths.channel, channel());
        assert_eq!(
            paths.session,
            protocol::paths::session_name("https://misty.example", "acct-1")
        );
        assert!(paths.dir.ends_with(
            Path::new("shared/host")
                .join(channel())
                .join(&paths.session)
        ));
    }

    #[test]
    fn self_heal_backoff_starts_immediate_and_caps_cleanly() {
        assert_eq!(backoff_for_failure(0), Duration::ZERO);
        assert_eq!(backoff_for_failure(1), Duration::from_millis(500));
        assert_eq!(backoff_for_failure(2), Duration::from_secs(2));
        assert_eq!(backoff_for_failure(3), Duration::from_secs(5));
        assert_eq!(backoff_for_failure(10), Duration::from_secs(15));
    }

    #[cfg(unix)]
    #[test]
    fn detects_live_current_pid_and_dead_zero_pid() {
        assert!(is_pid_alive(std::process::id()));
        assert!(!is_pid_alive(0));
    }

    #[cfg(unix)]
    #[test]
    fn host_lock_held_reports_true_while_locked_and_false_otherwise() {
        let dir = std::env::temp_dir().join(format!("misty-host-lock-test-{}", std::process::id()));
        let paths = SessionPaths::new(&dir, "dev-test", "sess-test").unwrap();
        std::fs::create_dir_all(&paths.dir).unwrap();
        assert!(!host_lock_held(&paths));
        let file = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&paths.lock)
            .unwrap();
        assert!(!host_lock_held(&paths));
        file.try_lock().unwrap();
        assert!(host_lock_held(&paths));
        drop(file);
        assert!(!host_lock_held(&paths));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
