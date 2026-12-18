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

// Close each desktop connection before the host goes away so its reconnect
// loop cannot restart misty-agents. Keep the account and login preferences.
pub(crate) async fn stop_hosts() {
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

// A long-lived host can predate measured grids or new launchers at the same app
// version and protocol. Replace it through the normal, busy-aware handoff.
// A newer host is never downgraded based on a missing capability.
#[cfg(unix)]
fn needs_handoff(host: &str, app: &str, current_desktop: bool) -> bool {
    older(host, app) || (host == app && !current_desktop)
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
    if !needs_handoff(
        &client.welcome().host_version,
        APP_VERSION,
        client.supports_current_desktop(),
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
        Err(error @ HostError::Incompatible(_)) if protocol::PROTOCOL_VERSION == 2 => {
            let program = crate::app::workers::program().map_err(HostError::Failed)?;
            let ready = socket_appears(&paths.client_socket);
            match HostClient::handoff_v1(paths, APP_VERSION, &program).await {
                Ok(()) => {}
                // A newer host rejects both hellos. Keep its original diagnosis.
                Err(HostError::Incompatible(_)) => return Err(error),
                Err(other) => return Err(other),
            }
            let _ = tokio::time::timeout(START_WAIT * 3, ready).await;
            return connect(paths).await;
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
    ) && first_handoff_to(welcome.pid)
    {
        let welcome = welcome.clone();
        if let Some(newer) = hand_off(paths, client).await {
            return Ok(newer);
        }
        eprintln!(
            "Misty {APP_VERSION} couldn't hand its agents host over from Misty {}",
            welcome.host_version
        );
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

#[cfg(windows)]
fn start(paths: &SessionPaths, program: &Path) -> std::io::Result<()> {
    let program = protocol::login_item::versioned_copy(program, APP_VERSION)?;
    protocol::login_item::install(paths, &program)?;
    protocol::login_item::start_program(paths, &program)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn start(_paths: &SessionPaths, _program: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other(
        "the agents host runs on macOS and Windows",
    ))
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
        assert!(needs_handoff(APP_VERSION, APP_VERSION, false));
        assert!(!needs_handoff(APP_VERSION, APP_VERSION, true));
        assert!(needs_handoff("0.9.4", "0.9.5", true));
        assert!(!needs_handoff("0.9.5", "0.9.4", false));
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
}
