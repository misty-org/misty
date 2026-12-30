use std::future::Future;
use std::io;
use std::pin::Pin;
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::task::{Context, Poll, Waker};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{mpsc, watch};

use crate::protocol::hub::Hub;
use crate::protocol::messages::{
    ClientMessage, CommandSpec, HostError, ProcessExit, StdinMode, Stream,
};

const MOST_PER_WRITE: usize = 1024 * 1024;
const STDIN_TRIES: usize = 3;

pub struct SpawnRequest {
    pub run_id: String,
    pub account: String,
    pub spec: CommandSpec,
    pub stdin: StdinMode,
    pub kill_on_drop: bool,
    pub grants: Vec<(std::path::PathBuf, bool)>,
}

impl SpawnRequest {
    pub(crate) fn stdin_piped(&self) -> bool {
        self.stdin == StdinMode::Piped
    }

    pub(crate) fn message(&self, process: String) -> ClientMessage {
        ClientMessage::ProcessSpawn {
            process,
            run_id: self.run_id.clone(),
            account: self.account.clone(),
            spec: self.spec.clone(),
            stdin: self.stdin,
            grants: self.grants.clone(),
        }
    }
}

pub(crate) fn in_background<F>(work: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        runtime.spawn(work);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type Chunk = io::Result<Vec<u8>>;

/// The reading ends of a process's stdout and stderr. They exist before the
/// host is asked to spawn, so output that beats its answer waits here.
pub(crate) struct Chunks {
    stdout: mpsc::UnboundedReceiver<Chunk>,
    stderr: mpsc::UnboundedReceiver<Chunk>,
}

struct Flow {
    expected: u64,
    sink: Option<mpsc::UnboundedSender<Chunk>>,
    end: Option<u64>,
    recovering: bool,
}

impl Flow {
    fn new() -> (Self, mpsc::UnboundedReceiver<Chunk>) {
        let (sink, chunks) = mpsc::unbounded_channel();
        let flow = Self {
            expected: 0,
            sink: Some(sink),
            end: None,
            recovering: false,
        };
        (flow, chunks)
    }

    fn drained(&self) -> bool {
        self.end.is_some_and(|end| self.expected >= end)
    }
}

pub(crate) struct Proc {
    key: String,
    stdin_piped: bool,
    flows: [Mutex<Flow>; 2],
    reported: Mutex<Option<ProcessExit>>,
    exit: watch::Sender<Option<ProcessExit>>,
    handles: AtomicUsize,
}

fn index(stream: Stream) -> usize {
    match stream {
        Stream::Stdout => 0,
        Stream::Stderr => 1,
    }
}

impl Proc {
    pub(crate) fn new(key: String, stdin_piped: bool) -> (Self, Chunks) {
        let (out, stdout) = Flow::new();
        let (err, stderr) = Flow::new();
        let proc = Self {
            key,
            stdin_piped,
            flows: [Mutex::new(out), Mutex::new(err)],
            reported: Mutex::new(None),
            exit: watch::Sender::new(None),
            handles: AtomicUsize::new(0),
        };
        (proc, Chunks { stdout, stderr })
    }

    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    pub(crate) fn expected(&self) -> (u64, u64) {
        (lock(&self.flows[0]).expected, lock(&self.flows[1]).expected)
    }

    pub(crate) fn output(
        self: &Arc<Self>,
        hub: &Arc<Hub>,
        stream: Stream,
        offset: u64,
        bytes: &[u8],
    ) {
        let mut flow = lock(&self.flows[index(stream)]);
        let end_at = offset + bytes.len() as u64;
        if end_at <= flow.expected {
            return;
        }
        if offset > flow.expected {
            if !flow.recovering {
                flow.recovering = true;
                drop(flow);
                hub.recover(self.clone());
            }
            return;
        }
        let fresh = &bytes[(flow.expected - offset) as usize..];
        flow.expected = end_at;
        if let Some(sink) = &flow.sink {
            let _ = sink.send(Ok(fresh.to_vec()));
        }
        if flow.drained() {
            flow.sink = None;
        }
        drop(flow);
        self.settle();
    }

    pub(crate) fn exited(
        self: &Arc<Self>,
        hub: &Arc<Hub>,
        exit: ProcessExit,
        stdout_len: u64,
        stderr_len: u64,
    ) {
        *lock(&self.reported) = Some(exit);
        let mut behind = false;
        for (flow, len) in self.flows.iter().zip([stdout_len, stderr_len]) {
            let mut flow = lock(flow);
            flow.end = Some(len);
            if flow.drained() {
                flow.sink = None;
            } else if !flow.recovering {
                flow.recovering = true;
                behind = true;
            }
        }
        if behind {
            hub.recover(self.clone());
        }
        self.settle();
    }

    pub(crate) fn begin_recovery(&self) -> bool {
        if self.exit.borrow().is_some() {
            return false;
        }
        let mut started = false;
        for flow in &self.flows {
            let mut flow = lock(flow);
            if !flow.recovering {
                flow.recovering = true;
                started = true;
            }
        }
        started
    }

    pub(crate) fn recovered(&self) {
        for flow in &self.flows {
            lock(flow).recovering = false;
        }
    }

    pub(crate) fn lost(&self, why: &str) {
        for flow in &self.flows {
            let mut flow = lock(flow);
            if let Some(sink) = flow.sink.take() {
                let _ = sink.send(Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    format!("the agents host lost this process's output: {why}"),
                )));
            }
            flow.recovering = false;
            flow.end = Some(flow.expected);
        }
        lock(&self.reported).get_or_insert(ProcessExit {
            code: None,
            signal: None,
        });
        self.settle();
    }

    fn settle(&self) {
        let Some(exit) = *lock(&self.reported) else {
            return;
        };
        if self.flows.iter().all(|flow| lock(flow).drained()) {
            self.exit.send_if_modified(|seen| {
                if seen.is_none() {
                    *seen = Some(exit);
                    true
                } else {
                    false
                }
            });
        }
    }

    fn handle(self: &Arc<Self>, hub: &Arc<Hub>) -> Handle {
        self.handles.fetch_add(1, Ordering::AcqRel);
        Handle {
            proc: self.clone(),
            hub: Arc::downgrade(hub),
        }
    }
}

struct Handle {
    proc: Arc<Proc>,
    hub: Weak<Hub>,
}

impl Drop for Handle {
    fn drop(&mut self) {
        if self.proc.handles.fetch_sub(1, Ordering::AcqRel) == 1 {
            if let Some(hub) = self.hub.upgrade() {
                hub.forget(&self.proc.key);
            }
        }
    }
}

#[cfg(unix)]
pub fn exit_status(exit: ProcessExit) -> ExitStatus {
    use std::os::unix::process::ExitStatusExt;
    match (exit.code, exit.signal) {
        (Some(code), _) => ExitStatus::from_raw((code & 0xff) << 8),
        (None, Some(signal)) => ExitStatus::from_raw(signal & 0x7f),
        (None, None) => ExitStatus::from_raw(libc::SIGKILL),
    }
}

#[cfg(windows)]
pub fn exit_status(exit: ProcessExit) -> ExitStatus {
    use std::os::windows::process::ExitStatusExt;
    ExitStatus::from_raw(exit.code.unwrap_or(1) as u32)
}

pub struct HostChild {
    pid: u32,
    proc: Arc<Proc>,
    hub: Weak<Hub>,
    kill_on_drop: bool,
    pub stdin: Option<HostStdin>,
    pub stdout: Option<HostOutput>,
    pub stderr: Option<HostOutput>,
    _handle: Handle,
}

impl HostChild {
    pub(crate) fn new(
        hub: &Arc<Hub>,
        proc: Arc<Proc>,
        chunks: Chunks,
        pid: u32,
        kill_on_drop: bool,
    ) -> Self {
        let stdin = proc.stdin_piped.then(|| HostStdin::new(hub, &proc));
        let stdout = Some(HostOutput::new(hub, &proc, chunks.stdout));
        let stderr = Some(HostOutput::new(hub, &proc, chunks.stderr));
        Self {
            pid,
            _handle: proc.handle(hub),
            proc,
            hub: Arc::downgrade(hub),
            kill_on_drop,
            stdin,
            stdout,
            stderr,
        }
    }

    pub fn key(&self) -> &str {
        self.proc.key()
    }

    pub fn id(&self) -> Option<u32> {
        self.proc.exit.borrow().is_none().then_some(self.pid)
    }

    pub fn start_kill(&mut self) -> io::Result<()> {
        if self.proc.exit.borrow().is_some() {
            return Ok(());
        }
        let Some(hub) = self.hub.upgrade() else {
            return Err(io::Error::other("the agents host is gone"));
        };
        let process = self.proc.key.clone();
        in_background(async move {
            let _ = hub.request(ClientMessage::ProcessKill { process }).await;
        });
        Ok(())
    }

    pub async fn kill(&mut self) -> io::Result<()> {
        if self.proc.exit.borrow().is_none() {
            let hub = self
                .hub
                .upgrade()
                .ok_or_else(|| io::Error::other("the agents host is gone"))?;
            hub.request(ClientMessage::ProcessKill {
                process: self.proc.key.clone(),
            })
            .await
            .map_err(io::Error::other)?;
        }
        self.wait().await.map(|_| ())
    }

    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        let mut exit = self.proc.exit.subscribe();
        let seen = exit
            .wait_for(Option::is_some)
            .await
            .map_err(|_| io::Error::other("the agents host is gone"))?;
        Ok(exit_status(seen.unwrap_or(ProcessExit {
            code: None,
            signal: None,
        })))
    }

    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        Ok(self.proc.exit.borrow().map(exit_status))
    }
}

impl Drop for HostChild {
    fn drop(&mut self) {
        if self.kill_on_drop && self.proc.exit.borrow().is_none() {
            let _ = self.start_kill();
        }
    }
}

pub struct HostOutput {
    chunks: mpsc::UnboundedReceiver<Chunk>,
    held: Vec<u8>,
    read: usize,
    _handle: Handle,
}

impl HostOutput {
    fn new(hub: &Arc<Hub>, proc: &Arc<Proc>, chunks: mpsc::UnboundedReceiver<Chunk>) -> Self {
        Self {
            chunks,
            held: Vec::new(),
            read: 0,
            _handle: proc.handle(hub),
        }
    }
}

impl AsyncRead for HostOutput {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        loop {
            if self.read < self.held.len() {
                let n = buf.remaining().min(self.held.len() - self.read);
                let start = self.read;
                buf.put_slice(&self.held[start..start + n]);
                self.read += n;
                return Poll::Ready(Ok(()));
            }
            match self.chunks.poll_recv(cx) {
                Poll::Ready(Some(Ok(bytes))) => {
                    self.held = bytes;
                    self.read = 0;
                }
                Poll::Ready(Some(Err(error))) => return Poll::Ready(Err(error)),
                Poll::Ready(None) => return Poll::Ready(Ok(())),
                Poll::Pending => return Poll::Pending,
            }
        }
    }
}

enum StdinOp {
    Write(Vec<u8>),
    Close,
}

#[derive(Default)]
struct StdinState {
    sent: AtomicU64,
    acked: AtomicU64,
    failed: AtomicBool,
    waker: Mutex<Option<Waker>>,
}

impl StdinState {
    fn settled(&self) -> Option<io::Result<()>> {
        if self.acked.load(Ordering::Acquire) < self.sent.load(Ordering::Acquire) {
            return None;
        }
        Some(if self.failed.load(Ordering::Acquire) {
            Err(io::ErrorKind::BrokenPipe.into())
        } else {
            Ok(())
        })
    }
}

pub struct HostStdin {
    ops: Option<mpsc::UnboundedSender<StdinOp>>,
    state: Arc<StdinState>,
    closed: bool,
    _handle: Handle,
}

impl HostStdin {
    fn new(hub: &Arc<Hub>, proc: &Arc<Proc>) -> Self {
        let (ops, mut queue) = mpsc::unbounded_channel::<StdinOp>();
        let state = Arc::new(StdinState::default());
        let writer_state = state.clone();
        let hub_for_writer = Arc::downgrade(hub);
        let process = proc.key.clone();
        in_background(async move {
            while let Some(op) = queue.recv().await {
                let body = match op {
                    StdinOp::Write(bytes) => ClientMessage::ProcessStdin {
                        process: process.clone(),
                        bytes,
                    },
                    StdinOp::Close => ClientMessage::ProcessCloseStdin {
                        process: process.clone(),
                    },
                };
                let mut written = false;
                for _ in 0..STDIN_TRIES {
                    let Some(hub) = hub_for_writer.upgrade() else {
                        break;
                    };
                    match hub.request(body.clone()).await {
                        Ok(_) => {
                            written = true;
                            break;
                        }
                        Err(HostError::Gone) => continue,
                        Err(_) => break,
                    }
                }
                if !written {
                    writer_state.failed.store(true, Ordering::Release);
                }
                writer_state.acked.fetch_add(1, Ordering::AcqRel);
                if let Some(waker) = lock(&writer_state.waker).take() {
                    waker.wake();
                }
            }
        });
        Self {
            ops: Some(ops),
            state,
            closed: false,
            _handle: proc.handle(hub),
        }
    }

    fn send(&mut self, op: StdinOp) -> io::Result<()> {
        let sent = self.ops.as_ref().is_some_and(|ops| ops.send(op).is_ok());
        if !sent {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.state.sent.fetch_add(1, Ordering::AcqRel);
        Ok(())
    }

    fn poll_settled(&self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if let Some(done) = self.state.settled() {
            return Poll::Ready(done);
        }
        *lock(&self.state.waker) = Some(cx.waker().clone());
        match self.state.settled() {
            Some(done) => Poll::Ready(done),
            None => Poll::Pending,
        }
    }
}

impl AsyncWrite for HostStdin {
    fn poll_write(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        if self.closed || self.state.failed.load(Ordering::Acquire) {
            return Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()));
        }
        let take = buf.len().min(MOST_PER_WRITE);
        Poll::Ready(
            self.send(StdinOp::Write(buf[..take].to_vec()))
                .map(|()| take),
        )
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.poll_settled(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if !self.closed {
            self.closed = true;
            self.send(StdinOp::Close)?;
        }
        self.poll_settled(cx)
    }
}

impl Drop for HostStdin {
    fn drop(&mut self) {
        if !self.closed {
            self.closed = true;
            let _ = self.send(StdinOp::Close);
        }
        self.ops.take();
    }
}
