use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use interprocess::TryClone as _;
use misty_core::clock::now_ms_u64 as now_ms;
use misty_core::protocol::wire::{read_message, FramingError, MAX_FRAME};
use misty_core::protocol::{
    ClientKind, ClientMessage, HostError, HostEvent, HostFrame, HostInfo, Reply, Request,
    SessionPaths, StopRuns, PROTOCOL,
};
use serde::Serialize;

use crate::host::api::Api;
use crate::host::clients::{Client, Clients};
use crate::host::command::Commands;
use crate::host::notify::Notices;
use crate::host::projects::project_bridge::ProjectBridge;
use crate::host::projects::project_folders::{ProjectFolders, Refusal};
use crate::host::remote::peer::{self, Peer, PeerClass, PeerPolicy};
use crate::host::remote::realtime::Realtime;
use crate::host::runs::engines::Engines;
use crate::host::runs::journal::Journal;
use crate::host::runs::outbox::{Outbox, OUTBOX_LIMIT};
use crate::host::runs::processes::Processes;
use crate::host::runs::run_table::Runs;
use crate::host::settings::Settings;
use crate::host::terminal::ipc::{self, LocalStream};
use crate::host::terminal::shutdown::{ServerStop, ShutdownReason};
use crate::host::terminals::Terminals;

#[path = "server_handle.rs"]
mod server_handle;

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const HELLO_DEADLINE: Duration = Duration::from_secs(5);
#[cfg(unix)]
fn shut(stream: &LocalStream) {
    use std::os::fd::{AsFd as _, AsRawFd as _};
    let LocalStream::UdSocket(socket) = stream;
    // SAFETY: the descriptor belongs to `stream`, which keeps it open until this call returns.
    unsafe {
        libc::shutdown(socket.as_fd().as_raw_fd(), libc::SHUT_RDWR);
    }
}

#[cfg(windows)]
fn shut(stream: &LocalStream) {
    let _ = crate::host::terminal::platform::shutdown_client_stream(stream);
}

pub(crate) fn admits(class: PeerClass, remote_control: bool) -> bool {
    class != PeerClass::Bridge || (remote_control && cfg!(unix))
}

#[derive(Debug, Serialize)]
struct HostFile<'a> {
    pid: u32,
    version: &'a str,
    protocol: u32,
    started_at_ms: u64,
    client_socket: &'a Path,
    api_socket: &'a Path,
}

/// What the owner's `misty-agents host` commands may ask of a running host.
pub(crate) fn terminal_may(body: &ClientMessage) -> bool {
    match body {
        ClientMessage::Ping
        | ClientMessage::Info
        | ClientMessage::RemoteControlGet
        | ClientMessage::HostSession(misty_core::protocol::HostSessionRequest::Status)
        | ClientMessage::Stop { .. } => true,
        ClientMessage::Settings(patch) => {
            *patch
                == misty_core::protocol::HostSettingsPatch {
                    remote_control: patch.remote_control,
                    ..Default::default()
                }
        }
        // `misty start|list|resume|follow|hand-over`.
        ClientMessage::Build { area, .. } => area == "command",
        _ => false,
    }
}

pub(crate) struct Host {
    paths: SessionPaths,
    policy: PeerPolicy,
    started_at_ms: u64,
    stop: ServerStop,
    stop_runs: Mutex<Option<StopRuns>>,
    handing_off: std::sync::atomic::AtomicBool,
    clients: Arc<Clients>,
    terminals: Arc<Terminals>,
    processes: Arc<Processes>,
    engines: Arc<Engines>,
    runs: Arc<Runs>,
    settings: Arc<Settings>,
    realtime: Arc<Realtime>,
    remote: Arc<crate::host::remote::remote_control::RemoteControl>,
    project_bridge: Arc<ProjectBridge>,
    providers: Arc<crate::host::runs::provider_probe::ProviderProbeCache>,
    worktrees: Arc<crate::host::projects::git::Worktrees>,
    runtime: tokio::runtime::Runtime,
    next_client: AtomicU64,
}

#[allow(clippy::large_enum_variant)]
enum Handled {
    Now(Result<Reply, HostError>, bool),
    Later,
}

pub(crate) enum Start {
    Serving(Arc<Host>, ipc::PrivateLocalListener, Held),
    AlreadyRunning,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn refused((code, message): Refusal) -> HostError {
    HostError::Refused {
        code: code.to_owned(),
        message,
    }
}

fn json_reply(value: &impl serde::Serialize) -> Reply {
    Reply::Json(serde_json::to_string(value).unwrap_or_default())
}

#[cfg(unix)]
fn private_dir(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.uid() != unsafe { libc::geteuid() } {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("{} isn't a folder of this user's", path.display()),
        ));
    }
    if metadata.permissions().mode() & 0o077 != 0 {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn private_dir(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)
}

fn lock_file_of(paths: &SessionPaths) -> std::io::Result<File> {
    #[cfg(unix)]
    unsafe {
        libc::umask(0o077);
    }
    private_dir(&paths.dir)?;
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&paths.lock)
}

/// A session's folder, held until this is dropped. Closing the file isn't enough: a program being
/// started has a copy of it for a moment, which would keep the folder held.
pub(crate) struct Held(File);

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// Holds a session's folder. None when its host is running.
pub(crate) fn try_hold(paths: &SessionPaths) -> std::io::Result<Option<Held>> {
    let file = lock_file_of(paths)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(Held(file))),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

#[cfg(test)]
pub(crate) fn start(paths: SessionPaths, policy: PeerPolicy) -> std::io::Result<Start> {
    start_with(paths, policy, &std::collections::HashSet::new(), false)
}

pub(crate) fn start_with(
    paths: SessionPaths,
    policy: PeerPolicy,
    carried: &std::collections::HashSet<String>,
    wait_for_lock: bool,
) -> std::io::Result<Start> {
    let lock_file = if wait_for_lock {
        let file = lock_file_of(&paths)?;
        file.lock()?;
        Held(file)
    } else {
        match try_hold(&paths)? {
            Some(file) => file,
            None => return Ok(Start::AlreadyRunning),
        }
    };
    for socket in [&paths.client_socket, &paths.api_socket] {
        if let Some(parent) = socket.parent() {
            private_dir(parent)?;
        }
    }
    crate::host::terminal::socket_paths::prepare_socket_path(&paths.client_socket)?;
    let listener = ipc::bind_private_local_listener(&paths.client_socket)?;
    crate::host::terminal::socket_paths::restrict_socket_permissions(&paths.client_socket)?;
    let started_at_ms = now_ms();
    crate::host::terminal::persist::io::save_json_to_path(
        &paths.info,
        &HostFile {
            pid: std::process::id(),
            version: VERSION,
            protocol: PROTOCOL,
            started_at_ms,
            client_socket: &paths.client_socket,
            api_socket: &paths.api_socket,
        },
    )?;
    // What agents of an earlier run of this program were given, tokens included, goes with them.
    #[cfg(not(test))]
    crate::engine::private_files::sweep();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("misty-host-runtime")
        .build()?;
    let clients = Arc::new(Clients::default());
    let journal = Arc::new(Journal::new(paths.dir.join("runs")));
    match journal.load_keeping(carried) {
        Ok(loaded) => tracing::info!(
            event = "host.journal.load",
            interrupted = loaded.interrupted.len(),
            swept = loaded.swept,
            "read the run journal"
        ),
        Err(error) => tracing::warn!(%error, "couldn't read the run journal"),
    }
    let settings = Arc::new(Settings::load(paths.dir.join("settings.json")));
    let notices = Arc::new(Notices::native(settings.clone()));
    let bin = crate::host::runs::run_table::prepare_bin(&paths.dir, &policy.own_exe);
    let runs = Runs::new(
        journal,
        clients.clone(),
        notices.clone(),
        paths.api_socket.clone(),
        bin,
    );
    let worktrees: Arc<crate::host::projects::git::Worktrees> = Arc::default();
    let terminals = Terminals::with_persistence_and_notices(
        clients.clone(),
        paths.dir.join("terminals"),
        notices,
    );
    let api = Api::with_terminals(
        runs.clone(),
        worktrees.clone(),
        terminals.clone(),
        runtime.handle().clone(),
    );
    api.bind(&paths.api_socket)?;
    #[cfg(not(test))]
    let vault = crate::host::remote::realtime::open_vault(&paths).unwrap_or_else(|error| {
        tracing::warn!(%error, "couldn't configure the host's credential vault directory");
        Arc::new(crate::host::remote::realtime::Keychain)
    });
    #[cfg(test)]
    let vault: Arc<dyn crate::host::remote::realtime::Vault> =
        Arc::new(crate::host::remote::realtime::MemoryVault::new());
    let realtime = Realtime::new(&paths.session, vault.clone());
    let processes = Processes::new(clients.clone(), runs.clone());
    let engines = Engines::new(
        clients.clone(),
        runs.clone(),
        processes.clone(),
        runtime.handle().clone(),
    );
    let project_folders = {
        let (engines, realtime) = (engines.clone(), realtime.clone());
        ProjectFolders::new(
            &paths.dir,
            crate::host::environment::environment_toml_path(),
            Box::new(move || match realtime.status().account {
                Some(account) if !account.is_empty() => engines.personal_folders(&account),
                _ => engines
                    .list()
                    .into_iter()
                    .filter_map(|run| run.folder)
                    .collect(),
            }),
        )
    };
    let project_bridge = ProjectBridge::new(project_folders);
    project_bridge.reach_servers(crate::host::remote::ssh_projects::SshProjects::new(
        paths.clone(),
        "ssh".into(),
        runtime.handle().clone(),
        clients.clone(),
    ));
    let mcp: Arc<crate::host::mcp::mcp_proxy::McpProxy> = Arc::default();
    let remote = crate::host::remote::remote_control::RemoteControl::new(
        &paths.dir,
        settings.clone(),
        clients.clone(),
        runs.clone(),
        terminals.clone(),
        engines.clone(),
        project_bridge.clone(),
        realtime.clone(),
        mcp,
        vault,
        runtime.handle().clone(),
    );
    api.attach_commands(Commands::new(&remote.mcp_server, runtime.handle().clone()));
    {
        let remote = remote.clone();
        realtime.on_connected(Arc::new(move |device_id| {
            remote.close_relay_streams();
            remote.set_device_id(device_id);
            remote.on_reconnected();
            remote.send_hello();
            remote.forget_told_abilities();
            remote.tell_abilities();
            remote.send_bot_turns();
            let r = remote.clone();
            remote.runtime.spawn(async move {
                r.sync_account_trust_now().await;
                r.read_queue();
                r.sweep_wakes(false);
                r.look_at_memory();
                r.look_at_shared_workspaces();
                r.look_for_agent_messages();
            });
        }));
    }
    {
        let remote = remote.clone();
        realtime.on_host_control(Arc::new(move |frame| {
            remote.handle_frame(frame);
        }));
    }
    remote.start_abilities_refresh_loop();
    let host = Arc::new(Host {
        paths,
        policy,
        started_at_ms,
        stop: ServerStop::default(),
        stop_runs: Mutex::new(None),
        handing_off: std::sync::atomic::AtomicBool::new(false),
        terminals,
        processes,
        engines,
        runs,
        settings,
        realtime,
        remote: remote.clone(),
        project_bridge,
        providers: remote.providers(),
        worktrees,
        clients,
        runtime,
        next_client: AtomicU64::new(1),
    });
    end_with_the_sign_in(&host);
    host.realtime.start(host.runtime.handle());
    Ok(Start::Serving(host, listener, lock_file))
}

/// Once the server signs this computer out, nothing here may run for that account, schedules included.
fn end_with_the_sign_in(host: &Arc<Host>) {
    let realtime = host.realtime.clone();
    let host = Arc::downgrade(host);
    realtime.on_owner_ended(Arc::new(move || {
        let host = host.clone();
        // The host holds its runtime, which can't be dropped on one of its own threads.
        let _ =
            crate::host::terminal::thread_spawn::spawn_named("misty-host-signed-out", move || {
                if let Some(host) = host.upgrade() {
                    lock(&host.stop_runs).get_or_insert(StopRuns::End);
                    host.request_stop(ShutdownReason::SignedOut);
                }
            });
    }));
}

impl Host {
    pub(crate) fn request_stop(&self, reason: ShutdownReason) {
        self.stop.request(reason);
        let _ = ipc::connect_local_stream(&self.paths.client_socket);
    }

    pub(crate) fn stop_runs(&self) -> Option<StopRuns> {
        *lock(&self.stop_runs)
    }

    pub(crate) fn runtime(&self) -> &tokio::runtime::Handle {
        self.runtime.handle()
    }

    pub(crate) fn serve(self: &Arc<Self>, listener: ipc::PrivateLocalListener) {
        tracing::info!(
            event = "host.listen",
            socket = %self.paths.client_socket.display(),
            "Misty's host is listening"
        );
        for stream in ipc::incoming(&listener) {
            if self.stop.is_requested() {
                break;
            }
            match stream {
                Ok(stream) => {
                    let host = self.clone();
                    if let Err(err) = crate::host::terminal::thread_spawn::spawn_named(
                        "misty-host-client",
                        move || host.serve_client(stream),
                    ) {
                        tracing::warn!(%err, "couldn't start a client thread");
                    }
                }
                Err(err) => {
                    tracing::warn!(%err, "accepting a client failed");
                }
            }
        }
        self.finish();
    }

    fn finish(&self) {
        let reason = self
            .stop
            .take_reason()
            .unwrap_or(ShutdownReason::Unknown)
            .to_string();
        tracing::info!(
            event = "host.stop",
            %reason,
            runs = ?self.stop_runs(),
            "Misty's host is stopping"
        );
        let handoff = self.handing_off.load(Ordering::SeqCst);
        if !handoff {
            self.terminals.close_all();
        }
        if !handoff && self.stop_runs() != Some(StopRuns::Keep) {
            self.processes.end_all();
        }
        self.broadcast(HostEvent::HostStopping {
            reason: reason.clone(),
            handoff,
        });
        let clients: Vec<Arc<Client>> = self.clients.drain();
        for client in &clients {
            client.outbox.flush(std::time::Duration::from_secs(2));
        }
        for socket in [&self.paths.client_socket, &self.paths.api_socket] {
            if let Ok(identity) = ipc::socket_file_identity(socket) {
                let _ = ipc::remove_socket_file_if_owned(socket, &identity);
            }
        }
        let _ = crate::host::terminal::persist::io::clear_path(&self.paths.info);
    }

    fn serve_client(self: Arc<Self>, stream: LocalStream) {
        let peer = match peer::check(&stream, &self.policy) {
            Ok(peer) => peer,
            Err(reason) => {
                tracing::warn!(event = "host.peer.refused", %reason, "refused a connection");
                return;
            }
        };
        if !admits(peer.class, true) {
            tracing::warn!(
                event = "host.peer.refused",
                pid = peer.pid,
                "refused a bridge, which this system doesn't offer"
            );
            return;
        }
        let writer = match stream.try_clone() {
            Ok(writer) => writer,
            Err(err) => {
                tracing::warn!(%err, "couldn't split a client connection");
                return;
            }
        };
        let outbox = match Outbox::start(writer, OUTBOX_LIMIT) {
            Ok(outbox) => outbox,
            Err(err) => {
                tracing::warn!(%err, "couldn't start a client writer");
                return;
            }
        };
        let id = self.next_client.fetch_add(1, Ordering::Relaxed);
        let client = Arc::new(Client {
            outbox,
            class: peer.class,
        });
        let greeted = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.close_unless_greeted(&stream, greeted.clone());
        tracing::info!(
            event = "host.client.attach",
            client = id,
            class = ?peer.class,
            pid = peer.pid,
            exe = %peer.exe.display(),
            "a client attached"
        );
        let mut reader = stream;
        let mut hello: Option<ClientKind> = None;
        loop {
            let request: Request = match read_message(&mut reader, MAX_FRAME) {
                Ok(request) => request,
                Err(FramingError::UnexpectedEof) => break,
                Err(err) => {
                    tracing::debug!(%err, client = id, "a client's connection ended");
                    break;
                }
            };
            let req = request.req;
            let was_greeted = hello.is_some();
            let handled = self.handle(id, req, &peer, &mut hello, request.body);
            if !was_greeted && hello.is_some() {
                greeted.store(true, Ordering::SeqCst);
                self.clients.insert(id, client.clone());
                if hello == Some(ClientKind::App) {
                    self.remote.sweep_wakes(false);
                    self.remote.tell_abilities();
                }
            }
            match handled {
                Handled::Now(result, close) => {
                    client.outbox.reply(&HostFrame::Reply { req, result });
                    if self.handing_off.load(Ordering::SeqCst) && !self.stop.is_requested() {
                        self.request_stop(ShutdownReason::Handoff);
                    }
                    if close {
                        break;
                    }
                }
                Handled::Later => {}
            }
        }
        greeted.store(true, Ordering::SeqCst);
        self.clients.remove(id);
        if self.clients.apps() == 0 {
            self.remote.apps_gone();
            self.remote.tell_abilities();
        }
        self.terminals.client_gone(id);
        self.processes.client_gone(id);
        self.engines.client_gone(id);
        self.remote.bridge_gone(id);
        tracing::info!(
            event = "host.client.detach",
            client = id,
            "a client detached"
        );
        if let Ok(client) = Arc::try_unwrap(client) {
            client.outbox.close();
        }
    }

    #[cfg(test)]
    pub(crate) fn clients_seen(&self) -> u64 {
        self.next_client.load(Ordering::Relaxed) - 1
    }

    fn close_unless_greeted(
        &self,
        stream: &LocalStream,
        greeted: Arc<std::sync::atomic::AtomicBool>,
    ) {
        let Ok(closer) = stream.try_clone() else {
            return;
        };
        self.runtime().spawn(async move {
            tokio::time::sleep(HELLO_DEADLINE).await;
            if !greeted.load(Ordering::SeqCst) {
                shut(&closer);
                tracing::info!(
                    event = "host.client.silent",
                    "closed a connection that never said hello"
                );
            }
            drop(closer);
        });
    }

    fn engine_later(
        &self,
        client: u64,
        req: u64,
        work: Result<futures_util::future::BoxFuture<'static, Result<Reply, HostError>>, HostError>,
    ) -> Handled {
        match work {
            Err(error) => Handled::Now(Err(error), false),
            Ok(work) => {
                let clients = self.clients.clone();
                self.runtime().spawn(async move {
                    clients.reply(client, req, work.await);
                });
                Handled::Later
            }
        }
    }

    fn project<F>(&self, client: u64, req: u64, work: F) -> Handled
    where
        F: FnOnce() -> Result<Reply, Refusal> + Send + 'static,
    {
        self.later(client, req, move || work().map_err(refused));
        Handled::Later
    }

    fn later<F>(&self, client: u64, req: u64, work: F)
    where
        F: FnOnce() -> Result<Reply, HostError> + Send + 'static,
    {
        let clients = self.clients.clone();
        self.runtime().spawn(async move {
            let result = tokio::task::spawn_blocking(work)
                .await
                .unwrap_or_else(|error| Err(HostError::Failed(error.to_string())));
            clients.reply(client, req, result);
        });
    }

    fn stop_asked(&self, peer: &Peer, runs: StopRuns) -> Reply {
        lock(&self.stop_runs).get_or_insert(runs);
        let caller = peer
            .pid
            .map(|pid| format!("pid {pid} ({})", peer.exe.display()));
        self.request_stop(ShutdownReason::ApiStop { caller });
        Reply::Stopping { runs }
    }

    fn end_runs(&self) {
        tracing::info!(event = "host.runs.end", "ending every run and terminal");
        self.processes.end_all();
        self.terminals.close_all();
        self.project_bridge.stop_all();
    }

    #[cfg(unix)]
    pub(crate) fn busy(&self) -> Option<&'static str> {
        if self.engines.busy() {
            Some("an agent's turn is still going")
        } else {
            None
        }
    }

    #[cfg(unix)]
    fn hand_off(&self, import_exe: Option<std::path::PathBuf>) -> Result<Reply, HostError> {
        if let Some(why) = self.busy() {
            return Err(HostError::Denied(format!(
                "{why}; the host hands over once they're done"
            )));
        }
        if self.engines.count() > 0 {
            self.runtime().block_on(self.engines.close_idle());
        }
        crate::host::handoff_flow::export(self, import_exe).map(|()| Reply::Done)
    }

    #[cfg(not(unix))]
    fn hand_off(&self, _import_exe: Option<std::path::PathBuf>) -> Result<Reply, HostError> {
        Err(HostError::Unsupported("handoff".into()))
    }

    #[cfg(unix)]
    pub(crate) fn paths(&self) -> &SessionPaths {
        &self.paths
    }

    #[cfg(unix)]
    pub(crate) fn policy(&self) -> &PeerPolicy {
        &self.policy
    }

    #[cfg(unix)]
    pub(crate) fn terminals(&self) -> &Arc<Terminals> {
        &self.terminals
    }

    #[cfg(unix)]
    pub(crate) fn processes(&self) -> &Arc<Processes> {
        &self.processes
    }

    #[cfg(test)]
    pub(crate) fn engines(&self) -> &Arc<Engines> {
        &self.engines
    }

    #[cfg(any(unix, test))]
    pub(crate) fn runs(&self) -> &Arc<Runs> {
        &self.runs
    }

    #[cfg(unix)]
    pub(crate) fn mark_handed_off(&self) {
        self.handing_off.store(true, Ordering::SeqCst);
    }

    fn host_session(
        &self,
        request: misty_core::protocol::HostSessionRequest,
    ) -> Result<Reply, HostError> {
        use misty_core::protocol::HostSessionRequest as Asked;
        match request {
            Asked::Status => Ok(Reply::Session(self.realtime.status())),
            Asked::Proof { method, url, nonce } => self
                .realtime
                .proof(&method, &url, nonce.as_deref())
                .map(Reply::Proof),
            Asked::Keep {
                api_base,
                account,
                access,
                refresh,
            } => self
                .realtime
                .keep(api_base, account, access, refresh)
                .map(|()| Reply::Done),
            Asked::End => {
                self.realtime.end();
                Ok(Reply::Done)
            }
        }
    }

    #[cfg(all(test, unix))]
    pub(crate) fn test_app_count(&self) -> usize {
        self.clients.apps()
    }

    fn info(&self) -> HostInfo {
        let (running, waiting) = self.runs.live_count();
        HostInfo {
            host_version: VERSION.to_owned(),
            protocol: PROTOCOL,
            pid: std::process::id(),
            session: self.paths.session.clone(),
            started_at_ms: self.started_at_ms,
            clients: self.clients.len() as u32,
            terminals: self.terminals.count(),
            running,
            waiting,
            shell_jobs: 0,
        }
    }

    pub(crate) fn broadcast(&self, event: HostEvent) {
        self.clients.broadcast(event);
    }
}
