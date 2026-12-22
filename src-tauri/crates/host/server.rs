use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use interprocess::TryClone as _;
use protocol::wire::{check_client_version, read_message, FramingError, VersionCheck, MAX_FRAME};
use protocol::{
    ClientKind, ClientMessage, HostError, HostEvent, HostFrame, HostInfo, Reply, Request,
    SessionPaths, StopRuns, Welcome, PROTOCOL_VERSION,
};
use serde::Serialize;

use crate::api::Api;
use crate::clients::{Client, Clients};
use crate::engines::{self, Engines};
use crate::herdr::ipc::{self, LocalStream};
use crate::herdr::shutdown::{ServerStop, ShutdownReason};
use crate::journal::Journal;
use crate::notify::Notices;
use crate::outbox::{Outbox, OUTBOX_LIMIT};
use crate::peer::{self, Peer, PeerClass, PeerPolicy};
use crate::processes::{self, Processes};
use crate::realtime::Realtime;
use crate::runs::Runs;
use crate::settings::Settings;
use crate::shells::{self, Shells};
use crate::terminals::{self, Terminals};

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const HELLO_DEADLINE: Duration = Duration::from_secs(5);
#[cfg(not(test))]
const ALONE_GRACE: Duration = Duration::from_secs(10);
#[cfg(test)]
const ALONE_GRACE: Duration = Duration::from_millis(300);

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
    let _ = crate::herdr::platform::shutdown_client_stream(stream);
}

pub(crate) fn admits(class: PeerClass, remote_control: bool) -> bool {
    class != PeerClass::Bridge || (remote_control && cfg!(unix))
}

#[derive(Default)]
struct Greeting {
    kind: Option<ClientKind>,
    terminal_catalog: bool,
}

impl Greeting {
    fn welcome(&mut self, peer: PeerClass, kind: ClientKind, app_version: &str) -> String {
        let (version, catalog) = if kind == ClientKind::App && peer == PeerClass::App {
            protocol::desktop_welcome(VERSION, app_version)
        } else {
            (VERSION.to_owned(), false)
        };
        self.kind = Some(kind);
        self.terminal_catalog = catalog;
        version
    }
}

#[test]
fn terminal_catalog_is_only_echoed_to_an_opted_in_desktop_peer() {
    let mut greeting = Greeting::default();
    let previous = protocol::with_desktop_capabilities("1.2.3", true, true);
    let offered =
        protocol::with_desktop_capabilities(&protocol::with_terminal_catalog("1.2.3"), true, true);
    assert_eq!(
        greeting.welcome(PeerClass::App, ClientKind::App, &offered),
        protocol::with_desktop_capabilities(&protocol::with_terminal_catalog(VERSION), true, true)
    );
    assert!(greeting.terminal_catalog);
    assert_eq!(
        greeting.welcome(PeerClass::App, ClientKind::App, &previous),
        protocol::with_desktop_capabilities(VERSION, true, true)
    );
    assert!(!greeting.terminal_catalog);
    for (peer, kind) in [
        (PeerClass::Tool, ClientKind::App),
        (PeerClass::Bridge, ClientKind::App),
        (PeerClass::App, ClientKind::Bridge),
    ] {
        assert_eq!(greeting.welcome(peer, kind, &offered), VERSION);
        assert!(!greeting.terminal_catalog);
    }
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
    shells: Arc<Shells>,
    runs: Arc<Runs>,
    settings: Arc<Settings>,
    realtime: Arc<Realtime>,
    remote: Arc<crate::remote_control::RemoteControl>,
    providers: Arc<crate::provider_probe::ProviderProbeCache>,
    space_runner: Arc<crate::space_runner::SpaceRunner>,
    worktrees: Arc<crate::git::Worktrees>,
    plugins: Arc<crate::plugins::Plugins>,
    mcp: Arc<crate::mcp_proxy::McpProxy>,
    runtime: tokio::runtime::Runtime,
    next_client: AtomicU64,
}

enum Handled {
    Now(Result<Reply, HostError>, bool),
    Later,
}

pub(crate) enum Start {
    Serving(Arc<Host>, ipc::PrivateLocalListener, File),
    AlreadyRunning,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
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
    #[cfg(unix)]
    unsafe {
        libc::umask(0o077);
    }
    private_dir(&paths.dir)?;
    for socket in [&paths.client_socket, &paths.api_socket] {
        if let Some(parent) = socket.parent() {
            private_dir(parent)?;
        }
    }
    let lock_file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&paths.lock)?;
    if wait_for_lock {
        lock_file.lock()?;
    } else {
        match lock_file.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => return Ok(Start::AlreadyRunning),
            Err(std::fs::TryLockError::Error(error)) => return Err(error),
        }
    }
    crate::herdr::socket_paths::prepare_socket_path(&paths.client_socket)?;
    let listener = ipc::bind_private_local_listener(&paths.client_socket)?;
    crate::herdr::socket_paths::restrict_socket_permissions(&paths.client_socket)?;
    let started_at_ms = now_ms();
    crate::herdr::persist::io::save_json_to_path(
        &paths.info,
        &HostFile {
            pid: std::process::id(),
            version: VERSION,
            protocol: PROTOCOL_VERSION,
            started_at_ms,
            client_socket: &paths.client_socket,
            api_socket: &paths.api_socket,
        },
    )?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("misty-host-runtime")
        .build()?;
    let clients = Arc::new(Clients::default());
    let shells = Arc::new(Shells::new(policy.own_exe.clone()));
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
    let bin = crate::runs::prepare_bin(&paths.dir, &policy.own_exe);
    let runs = Runs::new(
        journal,
        clients.clone(),
        notices.clone(),
        paths.api_socket.clone(),
        bin,
    );
    let worktrees: Arc<crate::git::Worktrees> = Arc::default();
    let terminals = Terminals::with_persistence_and_notices(
        clients.clone(),
        paths.dir.join("terminals"),
        notices,
    );
    let plugins = Arc::new(crate::plugins::Plugins::new(&paths.dir));
    {
        let mut terminal_events = terminals.subscribe_events();
        let plugin_runner = plugins.clone();
        runtime.handle().spawn(async move {
            loop {
                match terminal_events.recv().await {
                    Ok(crate::terminals::TerminalApiEvent::Opened { id, folder }) => {
                        let runner = plugin_runner.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            runner.dispatch_hook(
                                "terminal.opened",
                                serde_json::json!({ "id": id, "folder": folder }),
                            );
                        })
                        .await;
                    }
                    Ok(crate::terminals::TerminalApiEvent::State {
                        id,
                        agent,
                        state,
                        title,
                        custom_label,
                        cwd,
                        resume_command,
                    }) => {
                        let runner = plugin_runner.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            runner.dispatch_hook(
                                "terminal.state",
                                serde_json::json!({
                                    "id": id,
                                    "agent": agent,
                                    "state": format!("{state:?}").to_ascii_lowercase(),
                                    "title": title,
                                    "custom_label": custom_label,
                                    "cwd": cwd,
                                    "resume_command": resume_command,
                                }),
                            );
                        })
                        .await;
                    }
                    Ok(crate::terminals::TerminalApiEvent::Closed { id, code }) => {
                        let runner = plugin_runner.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            runner.dispatch_hook(
                                "terminal.closed",
                                serde_json::json!({ "id": id, "code": code }),
                            );
                        })
                        .await;
                    }
                    Ok(crate::terminals::TerminalApiEvent::Output { .. }) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }
    Api::with_terminals_and_plugins(
        runs.clone(),
        worktrees.clone(),
        terminals.clone(),
        plugins.clone(),
        runtime.handle().clone(),
    )
    .bind(&paths.api_socket)?;
    #[cfg(not(test))]
    let vault: Arc<dyn crate::realtime::Vault> = {
        if let Err(error) = storage::keychain::configure_root(paths.dir.join("vault")) {
            tracing::warn!(%error, "couldn't configure the host's credential vault directory");
        }
        Arc::new(crate::realtime::Keychain)
    };
    #[cfg(test)]
    let vault: Arc<dyn crate::realtime::Vault> = Arc::new(crate::realtime::MemoryVault::new());
    let realtime = {
        let emit = clients.clone();
        let apps = clients.clone();
        Realtime::new(
            &paths.session,
            vault,
            Arc::new(move |event| emit.broadcast(event)),
            Arc::new(move || apps.apps()),
        )
    };
    runs.on_end(Arc::new(crate::realtime::Ended(realtime.clone())));
    let processes = Processes::new(clients.clone(), runs.clone());
    {
        let processes = processes.clone();
        let runs = runs.clone();
        realtime.on_stop(Arc::new(move |run_id| {
            let engine_run = runs
                .running(run_id)
                .map_or_else(|| run_id.to_owned(), |meta| meta.run_id);
            processes.kill_run(&engine_run);
        }));
    }
    let engines = Engines::new(
        clients.clone(),
        runs.clone(),
        processes.clone(),
        runtime.handle().clone(),
    );
    let remote = crate::remote_control::RemoteControl::new(
        &paths.dir,
        settings.clone(),
        clients.clone(),
        runs.clone(),
        terminals.clone(),
        engines.clone(),
        realtime.clone(),
        runtime.handle().clone(),
    );
    let space_runner = crate::space_runner::SpaceRunner::new(
        realtime.clone(),
        engines.clone(),
        clients.clone(),
        runtime.handle().clone(),
    );
    space_runner.set_enabled(settings.kept().remote_control);
    {
        let remote = remote.clone();
        let space_runner = space_runner.clone();
        realtime.on_connected(Arc::new(move |device_id| {
            remote.close_all_streams();
            remote.set_device_id(device_id.clone());
            space_runner.set_device_id(device_id);
            space_runner.publish_readiness();
            remote.send_hello();
        }));
    }
    {
        let remote = remote.clone();
        realtime.on_host_control(Arc::new(move |frame| {
            remote.handle_frame(frame);
        }));
    }
    {
        let space_runner = space_runner.clone();
        realtime.on_space_event(Arc::new(move |frame| {
            space_runner.handle_frame(frame);
        }));
    }
    realtime.start(runtime.handle());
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
        shells,
        runs,
        settings,
        realtime,
        remote: remote.clone(),
        providers: remote.providers(),
        space_runner,
        worktrees,
        plugins,
        mcp: Arc::default(),
        clients,
        runtime,
        next_client: AtomicU64::new(1),
    });
    Ok(Start::Serving(host, listener, lock_file))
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
                    if let Err(err) =
                        crate::herdr::thread_spawn::spawn_named("misty-host-client", move || {
                            host.serve_client(stream)
                        })
                    {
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
        self.plugins.stop_all();
        if !handoff {
            self.terminals.close_all();
        }
        self.shells.end_all();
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
        let _ = crate::herdr::persist::io::clear_path(&self.paths.info);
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
        let mut hello = Greeting::default();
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
            let was_greeted = hello.kind.is_some();
            let handled = self.handle(id, req, &peer, &mut hello, request.body);
            if !was_greeted && hello.kind.is_some() {
                greeted.store(true, Ordering::SeqCst);
                self.clients.insert(id, client.clone());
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
        self.terminals.client_gone(id);
        self.processes.client_gone(id);
        self.engines.client_gone(id);
        self.mcp.client_gone(id);
        if peer.class == PeerClass::App {
            self.app_gone(id);
        }
        tracing::info!(
            event = "host.client.detach",
            client = id,
            "a client detached"
        );
        if let Ok(client) = Arc::try_unwrap(client) {
            client.outbox.close();
        }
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

    fn handle(
        &self,
        client: u64,
        req: u64,
        peer: &Peer,
        hello: &mut Greeting,
        body: ClientMessage,
    ) -> Handled {
        if let ClientMessage::Hello {
            protocol,
            app_version,
            kind,
        } = &body
        {
            if let VersionCheck::Incompatible(reason) = check_client_version(*protocol) {
                return Handled::Now(Err(HostError::Incompatible(reason)), true);
            }
            let kind = match peer.class {
                PeerClass::Bridge => ClientKind::Bridge,
                PeerClass::App | PeerClass::Tool => *kind,
            };
            if kind == ClientKind::Bridge
                && !admits(PeerClass::Bridge, self.settings.kept().remote_control)
            {
                return Handled::Now(
                    Err(HostError::Denied(
                        "control from other devices is off on this device".into(),
                    )),
                    true,
                );
            }
            return Handled::Now(
                Ok(Reply::Welcome(Welcome {
                    protocol: PROTOCOL_VERSION,
                    host_version: hello.welcome(peer.class, kind, app_version),
                    session: self.paths.session.clone(),
                    pid: std::process::id(),
                    started_at_ms: self.started_at_ms,
                })),
                false,
            );
        }
        if hello.kind.is_none() {
            return Handled::Now(Err(HostError::NoHello), true);
        }
        if self.handing_off.load(Ordering::SeqCst) {
            return Handled::Now(Err(HostError::Gone), true);
        }
        let tool_may = matches!(body, ClientMessage::Ping | ClientMessage::Info);
        if peer.class == PeerClass::Tool && !tool_may {
            return Handled::Now(
                Err(HostError::Denied(format!(
                    "{} is only for Misty itself",
                    body.name()
                ))),
                false,
            );
        }
        if matches!(body, ClientMessage::TerminalAgentOpen(_))
            && (peer.class != PeerClass::App || hello.kind != Some(ClientKind::App))
        {
            return Handled::Now(
                Err(HostError::Denied(
                    "Start an agent from Misty on this computer.".into(),
                )),
                false,
            );
        }
        if !hello.terminal_catalog
            && matches!(&body, ClientMessage::TerminalAgentOpen(launch) if launch.engine.is_catalog())
        {
            return Handled::Now(
                Err(HostError::Incompatible(
                    "This desktop did not negotiate the terminal CLI catalog.".into(),
                )),
                false,
            );
        }
        if peer.class == PeerClass::Bridge && !self.bridge_may(client, &body) {
            return Handled::Now(
                Err(HostError::Denied(format!(
                    "{} isn't open to other devices yet",
                    body.name()
                ))),
                false,
            );
        }
        let done = |result: Result<(), HostError>| result.map(|()| Reply::Done);
        let now = |result| Handled::Now(result, false);
        // Admit pixel metadata only from the desktop and only for a Herdr ID.
        // Reuse the existing private open/resize dispatch and ownership checks.
        if let ClientMessage::TerminalTuiGrid {
            id,
            cols,
            rows,
            pixels,
            ..
        } = &body
        {
            if peer.class != PeerClass::App
                || hello.kind != Some(ClientKind::App)
                || !protocol::valid_tui_id(id)
                || !pixels.valid_for(*cols, *rows)
            {
                return now(Err(HostError::Denied("Invalid local Herdr grid.".into())));
            }
        }
        let (body, tui_pixels) = body.into_cell_grid();
        match &body {
            ClientMessage::ProcessSpawn { process, .. }
            | ClientMessage::ProcessAttach { process, .. }
            | ClientMessage::ProcessStdin { process, .. }
            | ClientMessage::ProcessCloseStdin { process }
            | ClientMessage::ProcessKill { process }
            | ClientMessage::ProcessForget { process }
                if process.starts_with(crate::space_runner::PROCESS_PREFIX) =>
            {
                return now(Err(HostError::Denied(
                    "the background host owns this process".into(),
                )));
            }
            ClientMessage::EngineSend { session, .. }
            | ClientMessage::EngineAnswer { session, .. }
            | ClientMessage::EngineStop { session, .. }
            | ClientMessage::EngineCall { session, .. }
            | ClientMessage::EngineClose { session }
            | ClientMessage::EngineAttach { session, .. }
            | ClientMessage::EngineVerdict { session, .. }
            | ClientMessage::EngineWaker { session, .. }
                if self.engines.owned_by_runner(session) =>
            {
                return now(Err(HostError::Denied(
                    "use the conversation to control this run".into(),
                )));
            }
            ClientMessage::LeaseHold { thread, .. }
            | ClientMessage::LeaseRelease { thread }
            | ClientMessage::TurnStore { thread, .. }
                if self.realtime.headless_thread(&thread.thread) =>
            {
                return now(Err(HostError::Denied(
                    "the background host owns this run".into(),
                )));
            }
            _ => {}
        }
        match body {
            ClientMessage::Ping => now(Ok(Reply::Pong)),
            ClientMessage::Info => now(Ok(Reply::Info(self.info()))),
            ClientMessage::Stop { runs } => now(Ok(self.stop_asked(peer, runs))),
            ClientMessage::EndRuns => {
                self.end_runs();
                now(Ok(Reply::Done))
            }
            ClientMessage::LeasesKept { threads } => {
                self.realtime.let_go(&|thread, owner| {
                    owner.is_some() || threads.iter().any(|kept| kept == thread)
                });
                now(Ok(Reply::Done))
            }
            ClientMessage::TerminalAgentOpen(launch) => now(self
                .terminals
                .open_workspace_agent(client, launch)
                .map(Reply::Terminal)),
            ClientMessage::TerminalTuiOpen {
                id,
                owner,
                window,
                folder,
                engine_folders,
                env,
                cols,
                rows,
            } => now(self
                .terminals
                .open_tui_with_pixels(
                    client,
                    terminals::OpenRequest {
                        id,
                        account: (!owner.account.is_empty()).then(|| owner.account.clone()),
                        window,
                        folder,
                        engine_folders,
                        lent: Vec::new(),
                        env,
                        cols,
                        rows,
                    },
                    owner,
                    tui_pixels,
                )
                .map(Reply::Terminal)),
            ClientMessage::TerminalOpen {
                id,
                account,
                window,
                folder,
                lent,
                engine_folders,
                env,
                cols,
                rows,
            } => now(self
                .terminals
                .open(
                    client,
                    terminals::OpenRequest {
                        id,
                        account: (!account.is_empty()).then_some(account),
                        window,
                        folder,
                        lent,
                        engine_folders,
                        env,
                        cols,
                        rows,
                    },
                )
                .map(Reply::Terminal)),
            ClientMessage::TerminalAttach { id, since_seq } => now(self
                .terminals
                .attach(client, &id, since_seq)
                .map(Reply::Terminal)),
            ClientMessage::TerminalDetach { id } => {
                self.terminals.detach(client, &id);
                now(Ok(Reply::Done))
            }
            ClientMessage::TerminalWrite { id, bytes } => {
                now(done(self.terminals.write(&id, bytes)))
            }
            ClientMessage::TerminalPaste { id, text } => now(done(self.terminals.paste(&id, text))),
            ClientMessage::TerminalResize { id, cols, rows } => now(done(
                self.terminals
                    .resize_with_pixels(&id, cols, rows, tui_pixels),
            )),
            ClientMessage::TerminalClose { id } => {
                self.terminals.close(&id);
                now(Ok(Reply::Done))
            }
            ClientMessage::TerminalList => now(Ok(Reply::Terminals(self.terminals.list()))),
            ClientMessage::TerminalSetLabel { id, label } => {
                now(self.terminals.set_label(&id, label).map(Reply::Terminal))
            }
            ClientMessage::TerminalResume { id } => now(self
                .terminals
                .resume_agent(&id)
                .map(|argv| Reply::Json(serde_json::to_string(&argv).unwrap_or_default()))),
            ClientMessage::TerminalRead { id, lines } => now(self
                .terminals
                .read_text(&id, lines)
                .map(|text| Reply::TerminalText { id, text })),
            ClientMessage::ShellRun {
                job,
                workspace,
                command,
                timeout_ms,
                folder,
            } => {
                let shells = self.shells.clone();
                let clients = self.clients.clone();
                let request = shells::ShellRequest {
                    command,
                    timeout: Some(Duration::from_millis(timeout_ms)),
                    folder: folder.map(|(root, writable)| shells::SharedFolder { root, writable }),
                };
                self.runtime().spawn(async move {
                    let result = shells
                        .run(job, workspace, request)
                        .await
                        .map(|outcome| {
                            Reply::Shell(protocol::ShellResult {
                                exit_code: outcome.exit_code,
                                stdout: outcome.stdout,
                                stderr: outcome.stderr,
                                timed_out: outcome.timed_out,
                                truncated: outcome.truncated,
                                shared_folder: outcome.shared_folder.map(str::to_owned),
                            })
                        })
                        .map_err(HostError::Failed);
                    clients.reply(client, req, result);
                });
                Handled::Later
            }
            ClientMessage::ShellCancel { job } => {
                self.shells.cancel(&job);
                now(Ok(Reply::Done))
            }
            ClientMessage::ShellForget { workspace } => now(done(
                self.shells.forget(&workspace).map_err(HostError::Failed),
            )),
            ClientMessage::ProcessSpawn {
                process,
                run_id,
                account,
                thread,
                spec,
                stdin,
                grants,
            } => {
                let _entered = self.runtime().enter();
                now(self.processes.spawn(
                    client,
                    processes::SpawnRequest {
                        process,
                        run_id,
                        account,
                        thread,
                        spec,
                        stdin,
                        grants,
                    },
                ))
            }
            ClientMessage::ProcessAttach {
                process,
                stdout_from,
                stderr_from,
            } => now(self
                .processes
                .attach(client, &process, stdout_from, stderr_from)),
            ClientMessage::ProcessStdin { process, bytes } => {
                let clients = self.clients.clone();
                self.processes.stdin(
                    &process,
                    bytes,
                    Box::new(move |result| clients.reply(client, req, done(result))),
                );
                Handled::Later
            }
            ClientMessage::ProcessCloseStdin { process } => {
                let clients = self.clients.clone();
                self.processes.close_stdin(
                    &process,
                    Box::new(move |result| clients.reply(client, req, done(result))),
                );
                Handled::Later
            }
            ClientMessage::ProcessKill { process } => now(self.processes.kill(&process)),
            ClientMessage::ProcessForget { process } => now(self.processes.forget(&process)),
            ClientMessage::ProcessList => now(Ok(Reply::Processes(self.processes.list()))),
            ClientMessage::RunList => now(Ok(Reply::Runs(self.runs.list()))),
            ClientMessage::Handoff { import_exe } => now(self.hand_off(import_exe)),
            ClientMessage::HostSession(protocol::HostSessionRequest::End) => {
                let (clients, realtime) = (self.clients.clone(), self.realtime.clone());
                self.runtime().spawn(async move {
                    realtime.sign_out().await;
                    clients.reply(client, req, Ok(Reply::Done));
                });
                Handled::Later
            }
            ClientMessage::HostSession(request) => now(self.host_session(request)),
            ClientMessage::RealtimeConnectionId => {
                now(Ok(Reply::ConnectionId(self.realtime.connection_id())))
            }
            ClientMessage::LeaseHold { thread, run_id } => {
                now(done(self.realtime.hold(Some(client), thread, run_id)))
            }
            ClientMessage::LeaseRelease { thread } => {
                now(done(self.realtime.release_desktop(client, &thread)))
            }
            ClientMessage::RealtimeSend { text } => now(done(self.realtime.send_from_app(text))),
            ClientMessage::TurnStore {
                thread,
                turn_id,
                body_json,
            } => {
                let body: serde_json::Value = match serde_json::from_str(&body_json) {
                    Ok(value) => value,
                    Err(_) => return now(Err(HostError::Denied("turn body isn't JSON".into()))),
                };
                let realtime = self.realtime.clone();
                let clients = self.clients.clone();
                self.runtime().spawn(async move {
                    let result = realtime
                        .store_turn(&thread, turn_id.as_deref(), body)
                        .await
                        .map(|val| Reply::Json(val.to_string()))
                        .map_err(|error| HostError::Failed(format!("{error:?}")));
                    clients.reply(client, req, result);
                });
                Handled::Later
            }
            ClientMessage::RunNote { run_id, note } => now(done(
                self.runs.note(&run_id, note).map_err(HostError::Denied),
            )),
            ClientMessage::RunForget { run_id } => {
                self.runs.forget(&run_id);
                now(Ok(Reply::Done))
            }
            ClientMessage::Notify {
                title,
                body,
                route,
                sound,
            } => {
                self.runs
                    .notices()
                    .asked_by_app(&title, &body, &route, sound);
                now(Ok(Reply::Done))
            }
            ClientMessage::Settings(patch) => {
                let remote_changed = patch.remote_control.is_some();
                let applied = self
                    .settings
                    .apply(patch)
                    .map_err(|error| HostError::Failed(error.to_string()));
                if applied.is_ok() && remote_changed {
                    let enabled = self.settings.kept().remote_control;
                    if !enabled {
                        self.remote.close_all_streams();
                    }
                    self.space_runner.set_enabled(enabled);
                    self.remote.send_hello();
                }
                now(done(applied))
            }
            ClientMessage::Worktree(request) => {
                let worktrees = self.worktrees.clone();
                self.later(client, req, move || worktrees.handle(request));
                Handled::Later
            }
            ClientMessage::McpPort { upstream } => {
                self.mcp.set_upstream(client, upstream);
                let mcp = self.mcp.clone();
                let clients = self.clients.clone();
                self.runtime().spawn(async move {
                    let result = mcp
                        .port(crate::mcp_proxy::USUAL_PORT)
                        .await
                        .map(Reply::McpPort)
                        .map_err(|error| HostError::Failed(error.to_string()));
                    clients.reply(client, req, result);
                });
                Handled::Later
            }
            ClientMessage::GitInfo { path } => {
                self.later(client, req, move || crate::git::info(&path));
                Handled::Later
            }
            ClientMessage::EngineOpen {
                session,
                run_id,
                account,
                thread,
                spec,
                grants,
                wake,
            } => now(self.engines.open(
                client,
                engines::OpenRequest {
                    session,
                    run_id,
                    account,
                    thread,
                    spec,
                    grants,
                    wake,
                },
            )),
            ClientMessage::EngineSend {
                session,
                run_id,
                input,
                client_message_id,
                skills,
            } => self.engine_later(
                client,
                req,
                self.engines
                    .send(&session, run_id, &input, client_message_id, skills),
            ),
            ClientMessage::EngineStop { session, by, force } => {
                self.engine_later(client, req, self.engines.stop(&session, by, force))
            }
            ClientMessage::EngineAnswer {
                session,
                request,
                answer,
                by,
            } => self.engine_later(
                client,
                req,
                self.engines.answer(&session, request, &answer, by),
            ),
            ClientMessage::EngineCall { session, call } => {
                self.engine_later(client, req, self.engines.call(&session, &call))
            }
            ClientMessage::EngineClose { session } => {
                self.engine_later(client, req, Ok(self.engines.close(&session)))
            }
            ClientMessage::EngineAttach { session, since } => {
                now(self.engines.attach(client, &session, since))
            }
            ClientMessage::EngineVerdict {
                session,
                ask,
                verdict,
            } => now(self.engines.verdict(&session, ask, &verdict)),
            ClientMessage::EngineList => now(Ok(Reply::Engines(self.engines.list()))),
            ClientMessage::EngineWaker { session, wake } => {
                now(self.engines.set_waker(&session, wake))
            }
            ClientMessage::McpTokens => now(Ok(Reply::McpTokens(self.runs.journal().mcp_tokens()))),
            ClientMessage::RemoteControlGet => now(Ok(Reply::RemoteControl(
                self.settings.kept().remote_control,
            ))),
            ClientMessage::RemoteControlAudit { limit } => now(Ok(Reply::RemoteControlAudit(
                self.remote.audit(limit as usize),
            ))),
            ClientMessage::RemoteControlTrust { device_id, jkt } => now(done(
                self.remote
                    .trust(device_id, jkt)
                    .map_err(|error| HostError::Failed(error.to_string())),
            )),
            ClientMessage::PluginList => now(Ok(Reply::Plugins(self.plugins.list()))),
            ClientMessage::PluginToggle { name, enabled } => {
                now(self.plugins.toggle(&name, enabled).map(Reply::Plugins))
            }
            ClientMessage::PluginInstall { source, name } => {
                let plugins = self.plugins.clone();
                self.later(client, req, move || {
                    plugins
                        .install(&source, name.as_deref())
                        .map(Reply::Plugins)
                });
                Handled::Later
            }
            ClientMessage::PluginUninstall { name } => {
                now(self.plugins.uninstall(&name).map(Reply::Plugins))
            }
            ClientMessage::PluginInvoke {
                name,
                method,
                params_json,
            } => {
                let plugins = self.plugins.clone();
                self.later(client, req, move || {
                    plugins
                        .invoke(&name, &method, &params_json)
                        .map(Reply::Json)
                });
                Handled::Later
            }
            ClientMessage::ProvidersProbe { refresh } => {
                let providers = self.providers.clone();
                let label = self.paths.session.clone();
                self.later(client, req, move || {
                    Ok(Reply::Providers(providers.probe(&label, refresh)))
                });
                Handled::Later
            }
            ClientMessage::EnvironmentGet => {
                let path = crate::environment::environment_toml_path()
                    .unwrap_or_else(|| self.paths.dir.join("environment.toml"));
                let summary = crate::environment::load_summary_at(
                    &path,
                    &self.paths.session,
                    &self.paths.session,
                );
                now(Ok(Reply::Environment(summary)))
            }
            ClientMessage::EnvironmentApply { toml } => {
                let result = (|| -> Result<Reply, HostError> {
                    let parsed = crate::environment::parse_environment_toml(&toml)
                        .map_err(HostError::Failed)?;
                    let path = crate::environment::environment_toml_path()
                        .unwrap_or_else(|| self.paths.dir.join("environment.toml"));
                    let path_display = path.to_string_lossy().into_owned();
                    let roots = self.remote.authorized_root_strings();
                    let applied = crate::environment::intersect_with_host_policy(
                        &parsed,
                        path_display,
                        &roots,
                        self.remote.host_max_approval_policy(),
                    );
                    if applied.accepted {
                        crate::environment::save_environment_toml(&path, &parsed)
                            .map_err(HostError::Failed)?;
                    }
                    Ok(Reply::EnvironmentApplied(applied))
                })();
                now(result)
            }
            ClientMessage::RemoteTurnStart {
                session,
                run_id,
                provider,
                model,
                location,
                instructions,
                prompt,
                client_message_id,
            } => {
                let params = crate::remote_control::RemoteTurnStartParams {
                    session: session.clone(),
                    run_id: run_id.clone(),
                    request_id: client_message_id.clone(),
                    client_message_id: client_message_id.clone(),
                    provider,
                    model,
                    location,
                    instructions,
                    approval_policy: None,
                    prompt,
                    sender: format!("bridge:{client}"),
                    owner_client: client,
                    host_label: self.paths.session.clone(),
                };
                match self.remote.start_remote_turn(params) {
                    Ok(crate::remote_control::RemoteTurnStartResult::Replayed(entry)) => {
                        let outcome = entry
                            .outcome
                            .as_ref()
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned)
                            .or_else(|| Some("started".to_owned()));
                        now(Ok(Reply::RemoteTurnAck {
                            session: entry.session,
                            run_id: entry.run_id,
                            accepted: true,
                            message: None,
                            request_id: Some(entry.request_id),
                            outcome,
                        }))
                    }
                    Ok(crate::remote_control::RemoteTurnStartResult::Dispatched {
                        session,
                        run_id,
                        request_id,
                        fut,
                    }) => {
                        let clients = self.clients.clone();
                        let remote = self.remote.clone();
                        self.runtime().spawn(async move {
                            let reply = match fut.await {
                                Ok(Reply::Engine(raw)) => {
                                    let (outcome_val, outcome_str) =
                                        crate::remote_control::extract_outcome(&raw);
                                    remote.complete_remote_turn_ledger(&request_id, outcome_val);
                                    Ok(Reply::RemoteTurnAck {
                                        session,
                                        run_id,
                                        accepted: true,
                                        message: None,
                                        request_id: Some(request_id),
                                        outcome: Some(outcome_str),
                                    })
                                }
                                Ok(_) => {
                                    remote.complete_remote_turn_ledger(
                                        &request_id,
                                        serde_json::json!("started"),
                                    );
                                    Ok(Reply::RemoteTurnAck {
                                        session,
                                        run_id,
                                        accepted: true,
                                        message: None,
                                        request_id: Some(request_id),
                                        outcome: Some("started".to_owned()),
                                    })
                                }
                                Err(err) => {
                                    remote.rollback_remote_turn_ledger(&request_id);
                                    Ok(Reply::RemoteTurnAck {
                                        session,
                                        run_id,
                                        accepted: false,
                                        message: Some(err.to_string()),
                                        request_id: Some(request_id),
                                        outcome: None,
                                    })
                                }
                            };
                            clients.reply(client, req, reply);
                        });
                        Handled::Later
                    }
                    Err(("request_conflict", msg)) => {
                        now(Err(HostError::Denied(format!("request_conflict: {msg}"))))
                    }
                    Err(("forbidden" | "denied", msg)) => now(Err(HostError::Denied(msg))),
                    Err((code, msg)) => now(Ok(Reply::RemoteTurnAck {
                        session,
                        run_id,
                        accepted: false,
                        message: Some(msg),
                        request_id: (!client_message_id.is_empty()).then_some(client_message_id),
                        outcome: Some(code.to_owned()),
                    })),
                }
            }
            ClientMessage::RemoteTurnAnswer {
                session,
                request_id,
                answer,
            } => {
                let raw_answer = serde_json::Value::String(answer);
                match self.remote.answer_remote_turn(
                    &session,
                    request_id.clone(),
                    &raw_answer,
                    format!("bridge:{client}"),
                ) {
                    Ok(fut) => {
                        let clients = self.clients.clone();
                        let remote = self.remote.clone();
                        self.runtime().spawn(async move {
                            let res = fut.await;
                            if res.is_err() {
                                remote.clear_answered_ask(&session, &request_id);
                            }
                            clients.reply(client, req, res);
                        });
                        Handled::Later
                    }
                    Err((code, msg)) => now(Err(HostError::Denied(format!("{code}: {msg}")))),
                }
            }
            other => now(Err(HostError::Unsupported(other.name().to_owned()))),
        }
    }

    pub(crate) fn bridge_may(&self, client: u64, body: &ClientMessage) -> bool {
        match body {
            ClientMessage::Ping
            | ClientMessage::Info
            | ClientMessage::ProvidersProbe { .. }
            | ClientMessage::EnvironmentGet
            | ClientMessage::EnvironmentApply { .. }
            | ClientMessage::RemoteTurnStart { .. }
            | ClientMessage::RemoteTurnAnswer { .. } => true,
            ClientMessage::TerminalOpen { id, .. } => {
                id.starts_with("bridge-") && !self.terminals.has_terminal(id)
            }
            ClientMessage::TerminalRead { id, .. } => {
                id.starts_with("bridge-") && self.terminals.subscribed(client, id)
            }
            ClientMessage::TerminalWrite { id, .. }
            | ClientMessage::TerminalResize { id, .. }
            | ClientMessage::TerminalClose { id } => self.terminals.subscribed(client, id),
            _ => false,
        }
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
        self.realtime.let_go(&|_, _| false);
        self.processes.end_all();
        self.terminals.close_all();
    }

    fn app_gone(self: &Arc<Self>, client: u64) {
        self.realtime.owner_gone(client);
        if self.clients.apps() > 0 || self.stop.is_requested() {
            return;
        }
        let host = self.clone();
        self.runtime().spawn(async move {
            tokio::time::sleep(ALONE_GRACE).await;
            if host.clients.apps() == 0
                && !host.stop.is_requested()
                && !host.handing_off.load(Ordering::SeqCst)
            {
                host.stop_thread_turns();
            }
        });
    }

    pub(crate) fn stop_thread_turns(&self) {
        let turns = self.desktop_turns();
        tracing::info!(
            event = "host.turns.stop",
            turns = turns.len(),
            "stopping thread turns owned by the departing desktop"
        );
        self.realtime.desktop_departed();
        for meta in turns {
            self.processes.kill_run(&meta.run_id);
        }
    }

    #[cfg(unix)]
    pub(crate) fn busy(&self) -> Option<&'static str> {
        if self.realtime.lease_count() > 0 {
            Some("a thread's turn is still going")
        } else if self.engines.busy() {
            Some("an agent's turn is still going")
        } else if self.shells.running() > 0 {
            Some("an agent's command is running")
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
        crate::handoff_flow::export(self, import_exe).map(|()| Reply::Done)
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

    fn host_session(&self, request: protocol::HostSessionRequest) -> Result<Reply, HostError> {
        use protocol::HostSessionRequest as Asked;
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

    fn desktop_turns(&self) -> Vec<crate::journal::Meta> {
        self.runs
            .live_in_threads()
            .into_iter()
            .filter(|meta| !self.realtime.runs_headless(meta))
            .collect()
    }

    #[cfg(all(test, unix))]
    pub(crate) fn test_app_count(&self) -> usize {
        self.clients.apps()
    }

    fn info(&self) -> HostInfo {
        let (running, waiting) = self.runs.live_count();
        HostInfo {
            host_version: VERSION.to_owned(),
            protocol: PROTOCOL_VERSION,
            pid: std::process::id(),
            session: self.paths.session.clone(),
            started_at_ms: self.started_at_ms,
            clients: self.clients.len() as u32,
            terminals: self.terminals.count(),
            running,
            waiting,
            turns: self.desktop_turns().len() as u32,
            leases: self.realtime.lease_count(),
            shell_jobs: self.shells.running(),
        }
    }

    pub(crate) fn broadcast(&self, event: HostEvent) {
        self.clients.broadcast(event);
    }
}
