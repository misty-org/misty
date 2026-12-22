use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadHalf, WriteHalf};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use crate::messages::{
    ClientKind, ClientMessage, HostError, HostEvent, HostFrame, Reply, Request, Welcome,
    PROTOCOL_VERSION,
};
use crate::wire::{read_message_async, write_message_async, FramingError, MAX_FRAME};

pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
pub const LONG_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
pub const SLOW_REQUEST_TIMEOUT: Duration = Duration::from_secs(180);
const EVENT_BACKLOG: usize = 1024;
const OUTGOING_BACKLOG: usize = 256;

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Reply, HostError>>>>>;

pub trait HostStream: AsyncRead + AsyncWrite + Send + Unpin + 'static {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin + 'static> HostStream for T {}

#[cfg(unix)]
pub async fn connect_local(path: &Path) -> std::io::Result<tokio::net::UnixStream> {
    use std::os::fd::AsRawFd as _;
    crate::paths::check_socket_folder(path).map_err(std::io::Error::other)?;
    let stream = tokio::net::UnixStream::connect(path).await?;
    crate::paths::check_socket_peer(stream.as_raw_fd()).map_err(std::io::Error::other)?;
    Ok(stream)
}

#[cfg(windows)]
pub fn pipe_name(path: &Path) -> String {
    format!(r"\\.\pipe\{}", path.display())
}

#[cfg(windows)]
pub async fn connect_local(
    path: &Path,
) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    tokio::net::windows::named_pipe::ClientOptions::new().open(pipe_name(path))
}

pub struct HostClient {
    outgoing: mpsc::Sender<Request>,
    pending: Pending,
    events: broadcast::Sender<HostEvent>,
    next: AtomicU64,
    closed: Arc<watch::Sender<bool>>,
    welcome: Welcome,
    supports_tui: bool,
    supports_agent: bool,
    supports_gemini: bool,
    supports_pixels: bool,
    supports_catalog: bool,
}

impl HostClient {
    pub async fn connect(
        socket: &Path,
        app_version: &str,
        kind: ClientKind,
    ) -> Result<Self, HostError> {
        let stream = connect_local(socket)
            .await
            .map_err(|error| HostError::Failed(error.to_string()))?;
        Self::over(stream, app_version, kind).await
    }

    pub async fn over<S: HostStream>(
        stream: S,
        app_version: &str,
        kind: ClientKind,
    ) -> Result<Self, HostError> {
        Self::over_version(stream, app_version, kind, PROTOCOL_VERSION).await
    }

    // Hello and Handoff have the same wire layout across v1..=PROTOCOL_VERSION.
    // Never expose a legacy connection to callers that could send other requests.
    #[cfg(unix)]
    pub async fn handoff_legacy(
        paths: &crate::SessionPaths,
        app_version: &str,
        program: &Path,
    ) -> Result<(), HostError> {
        let mut last_incompatible = None;
        for protocol in (1..PROTOCOL_VERSION).rev() {
            match Self::handoff_protocol(paths, app_version, program, protocol).await {
                Ok(()) => return Ok(()),
                Err(error @ HostError::Incompatible(_)) => {
                    last_incompatible = Some(error);
                }
                Err(other) => return Err(other),
            }
        }
        Err(last_incompatible.unwrap_or_else(|| {
            HostError::Incompatible("No legacy protocol version available for handoff".into())
        }))
    }

    #[cfg(unix)]
    pub async fn handoff_v1(
        paths: &crate::SessionPaths,
        app_version: &str,
        program: &Path,
    ) -> Result<(), HostError> {
        Self::handoff_protocol(paths, app_version, program, 1).await
    }

    #[cfg(unix)]
    async fn handoff_protocol(
        paths: &crate::SessionPaths,
        app_version: &str,
        program: &Path,
        protocol: u32,
    ) -> Result<(), HostError> {
        let stream = connect_local(&paths.client_socket)
            .await
            .map_err(|error| HostError::Failed(error.to_string()))?;
        let client = Self::over_version(stream, app_version, ClientKind::App, protocol).await?;
        if client.welcome.protocol != protocol || client.welcome.session != paths.session {
            return Err(HostError::Failed(
                "Unexpected agents host during upgrade".into(),
            ));
        }
        match client
            .request(ClientMessage::Handoff {
                import_exe: Some(program.to_owned()),
            })
            .await?
        {
            Reply::Done => Ok(()),
            other => Err(HostError::Failed(format!(
                "Unexpected handoff reply: {other:?}"
            ))),
        }
    }

    async fn over_version<S: HostStream>(
        stream: S,
        app_version: &str,
        kind: ClientKind,
        protocol: u32,
    ) -> Result<Self, HostError> {
        let (reader, writer) = tokio::io::split(stream);
        let pending: Pending = Arc::default();
        let (events, _) = broadcast::channel(EVENT_BACKLOG);
        let closed = Arc::new(watch::Sender::new(false));
        let (outgoing, queue) = mpsc::channel(OUTGOING_BACKLOG);
        let (stop, stopped) = watch::channel(false);
        tokio::spawn(write_loop(
            writer,
            queue,
            pending.clone(),
            closed.clone(),
            stop,
        ));
        tokio::spawn(read_loop(
            reader,
            pending.clone(),
            events.clone(),
            closed.clone(),
            stopped,
        ));
        let mut client = Self {
            outgoing,
            pending,
            events,
            next: AtomicU64::new(1),
            closed,
            supports_tui: false,
            supports_agent: false,
            supports_gemini: false,
            supports_pixels: false,
            supports_catalog: false,
            welcome: Welcome {
                protocol: 0,
                host_version: String::new(),
                session: String::new(),
                pid: 0,
                started_at_ms: 0,
            },
        };
        let negotiate_tui = protocol == PROTOCOL_VERSION && kind == ClientKind::App;
        let reply = client
            .request(ClientMessage::Hello {
                protocol,
                app_version: if negotiate_tui {
                    crate::with_desktop_capabilities(
                        &crate::with_terminal_catalog(app_version),
                        true,
                        true,
                    )
                } else {
                    app_version.to_owned()
                },
                kind,
            })
            .await?;
        match reply {
            Reply::Welcome(mut welcome) => {
                if negotiate_tui && welcome.protocol == PROTOCOL_VERSION {
                    if let Some(version) = crate::without_tui_capability(&welcome.host_version) {
                        welcome.host_version =
                            if let Some(base) = crate::without_agent_capability(version) {
                                let (version, gemini, pixels) = crate::desktop_capabilities(base);
                                client.supports_agent = true;
                                client.supports_gemini = gemini;
                                client.supports_pixels = pixels;
                                let catalog = crate::without_terminal_catalog(version);
                                client.supports_catalog = catalog.is_some();
                                catalog.unwrap_or(version).to_owned()
                            } else {
                                version.to_owned()
                            };
                        client.supports_tui = true;
                    }
                }
                client.welcome = welcome;
                Ok(client)
            }
            other => Err(HostError::Failed(format!(
                "the host answered hello with {other:?}"
            ))),
        }
    }

    pub fn welcome(&self) -> &Welcome {
        &self.welcome
    }

    /// Desktop capabilities negotiated on this connection. Protocol v2
    /// predates both the private terminal launch and the approved agent PTY.
    pub fn supports_desktop_terminals(&self) -> bool {
        self.supports_tui && self.supports_agent
    }

    /// Catalog variants require their own opt-in. They do not change whether
    /// this host can launch the original agents, Gemini, or a private terminal.
    pub fn supports_terminal_catalog(&self) -> bool {
        self.supports_desktop_terminals() && self.supports_catalog
    }

    /// Used only for deciding whether an idle, same-version host can be
    /// upgraded. Older hosts still serve the subset they advertised.
    pub fn supports_current_desktop(&self) -> bool {
        self.supports_terminal_catalog() && self.supports_pixels && self.supports_gemini
    }

    pub fn events(&self) -> broadcast::Receiver<HostEvent> {
        self.events.subscribe()
    }

    pub fn is_closed(&self) -> bool {
        *self.closed.borrow()
    }

    pub async fn closed(&self) {
        let mut gone = self.closed.subscribe();
        let _ = gone.wait_for(|closed| *closed).await;
    }

    pub async fn request(&self, body: ClientMessage) -> Result<Reply, HostError> {
        let timeout = if body.is_slow() {
            SLOW_REQUEST_TIMEOUT
        } else if body.is_long() {
            LONG_REQUEST_TIMEOUT
        } else {
            REQUEST_TIMEOUT
        };
        self.request_within(body, timeout).await
    }

    pub async fn request_within(
        &self,
        body: ClientMessage,
        timeout: Duration,
    ) -> Result<Reply, HostError> {
        if self.is_closed() {
            return Err(HostError::Gone);
        }
        let body = if self.supports_pixels {
            body
        } else {
            body.into_cell_grid().0
        };
        if !self.supports_terminal_catalog()
            && matches!(&body, ClientMessage::TerminalAgentOpen(launch) if launch.engine.is_catalog())
        {
            return Err(HostError::Incompatible(
                "Update the running Misty host to start this terminal CLI.".into(),
            ));
        }
        if !self.supports_gemini
            && matches!(&body, ClientMessage::TerminalAgentOpen(launch) if launch.engine == crate::TerminalAgent::Gemini)
        {
            return Err(HostError::Incompatible(
                "Update the running Misty host to start Gemini CLI in this workspace.".into(),
            ));
        }
        if !self.supports_agent && matches!(body, ClientMessage::TerminalAgentOpen(_)) {
            return Err(HostError::Incompatible(
                "Update the running Misty host to start an agent in this workspace. The project terminal is still available.".into(),
            ));
        }
        if !self.supports_tui && matches!(body, ClientMessage::TerminalTuiOpen { .. }) {
            return Err(HostError::Incompatible(
                "The running Misty host needs an update to start a private terminal or shell. You can still open a folder in Shells.".into(),
            ));
        }
        let req = self.next.fetch_add(1, Ordering::Relaxed);
        let (answer, answered) = oneshot::channel();
        lock(&self.pending).insert(req, answer);
        if self.outgoing.send(Request { req, body }).await.is_err() {
            lock(&self.pending).remove(&req);
            return Err(HostError::Gone);
        }
        match tokio::time::timeout(timeout, answered).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(HostError::Gone),
            Err(_) => {
                lock(&self.pending).remove(&req);
                Err(HostError::Timeout)
            }
        }
    }
}

impl Drop for HostClient {
    fn drop(&mut self) {
        self.closed.send_replace(true);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn fail_pending(pending: &Pending, closed: &watch::Sender<bool>) {
    closed.send_replace(true);
    for (_, answer) in lock(pending).drain() {
        let _ = answer.send(Err(HostError::Gone));
    }
}

async fn write_loop<S: HostStream>(
    mut writer: WriteHalf<S>,
    mut queue: mpsc::Receiver<Request>,
    pending: Pending,
    closed: Arc<watch::Sender<bool>>,
    stop: watch::Sender<bool>,
) {
    while let Some(request) = queue.recv().await {
        if write_message_async(&mut writer, &request).await.is_err() {
            break;
        }
    }
    fail_pending(&pending, &closed);
    let _ = stop.send(true);
}

async fn read_loop<S: HostStream>(
    mut reader: ReadHalf<S>,
    pending: Pending,
    events: broadcast::Sender<HostEvent>,
    closed: Arc<watch::Sender<bool>>,
    mut stopped: watch::Receiver<bool>,
) {
    loop {
        let frame = tokio::select! {
            frame = read_message_async::<_, HostFrame>(&mut reader, MAX_FRAME) => frame,
            _ = stopped.changed() => break,
        };
        match frame {
            Ok(HostFrame::Reply { req, result }) => {
                if let Some(answer) = lock(&pending).remove(&req) {
                    let _ = answer.send(result);
                }
            }
            Ok(HostFrame::Event(event)) => {
                let _ = events.send(event);
            }
            Err(err) => {
                if !matches!(err, FramingError::UnexpectedEof) {
                    eprintln!("[host-client] read error: {err}");
                }
                break;
            }
        }
    }
    fail_pending(&pending, &closed);
}
