use std::collections::{HashMap, HashSet};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};

use misty_core::protocol::{
    CommandSpec, HostError, HostEvent, ProcessExit, ProcessInfo, Reply, StdinMode, Stream,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, watch};

use crate::host::clients::Clients;
use crate::host::runs::journal::RunJournal;
use crate::host::runs::run_table::{Runs, TOOLS_ENV};

const READ_CHUNK: usize = 64 * 1024;
const CATCH_UP_CHUNK: usize = 256 * 1024;
const KEPT_PER_STREAM: usize = 8 * 1024 * 1024;

pub(crate) struct SpawnRequest {
    pub process: String,
    pub run_id: String,
    pub account: String,
    pub spec: CommandSpec,
    pub stdin: StdinMode,
    pub grants: Vec<(std::path::PathBuf, bool)>,
}

enum StdinOp {
    Write(Vec<u8>, Box<dyn FnOnce(Result<(), HostError>) + Send>),
    Close(Box<dyn FnOnce(Result<(), HostError>) + Send>),
}

#[derive(Default)]
struct Output {
    kept: Vec<u8>,
    start: u64,
    len: u64,
    eof: bool,
}

impl Output {
    fn append(&mut self, bytes: &[u8]) -> u64 {
        let offset = self.len;
        self.kept.extend_from_slice(bytes);
        let over = self.kept.len().saturating_sub(KEPT_PER_STREAM);
        if over > 0 {
            self.kept.drain(..over);
            self.start += over as u64;
        }
        self.len += bytes.len() as u64;
        offset
    }

    fn since(&self, from: u64) -> Option<&[u8]> {
        if from < self.start {
            return None;
        }
        let skip = (from - self.start) as usize;
        Some(self.kept.get(skip..).unwrap_or(&[]))
    }
}

#[derive(Default)]
struct State {
    out: [Output; 2],
    exit: Option<ProcessExit>,
    exit_sent: bool,
    subscribers: HashSet<u64>,
    forgotten: bool,
}

struct Proc {
    key: String,
    run_id: String,
    pid: u32,
    #[cfg_attr(
        not(unix),
        allow(
            dead_code,
            reason = "read only by the live handoff, which is unix only"
        )
    )]
    process_group: bool,
    journal: Option<(Arc<RunJournal>, u32)>,
    #[cfg_attr(
        not(unix),
        allow(
            dead_code,
            reason = "read only by the live handoff, which is unix only"
        )
    )]
    fds: Mutex<[Option<RawPipe>; 3]>,
    tasks: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    state: Mutex<State>,
    stdin: Mutex<Option<mpsc::UnboundedSender<StdinOp>>>,
    local: Mutex<Option<mpsc::UnboundedSender<Vec<u8>>>>,
    exited: watch::Sender<Option<ProcessExit>>,
}

pub(crate) struct LocalProcess {
    pub key: String,
    pub stdout: LocalStdout,
    pub stdin: LocalStdin,
    pub exit: watch::Receiver<Option<ProcessExit>>,
}

pub(crate) struct LocalStdout {
    queue: mpsc::UnboundedReceiver<Vec<u8>>,
    held: Vec<u8>,
    at: usize,
}

impl AsyncRead for LocalStdout {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        let this = &mut *self;
        loop {
            if this.at < this.held.len() {
                let take = buf.remaining().min(this.held.len() - this.at);
                buf.put_slice(&this.held[this.at..this.at + take]);
                this.at += take;
                return std::task::Poll::Ready(Ok(()));
            }
            match this.queue.poll_recv(cx) {
                std::task::Poll::Ready(Some(bytes)) => {
                    this.held = bytes;
                    this.at = 0;
                }
                std::task::Poll::Ready(None) => return std::task::Poll::Ready(Ok(())),
                std::task::Poll::Pending => return std::task::Poll::Pending,
            }
        }
    }
}

pub(crate) struct LocalStdin {
    key: String,
    processes: Arc<Processes>,
}

impl tokio::io::AsyncWrite for LocalStdin {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        self.processes
            .stdin(&self.key, buf.to_vec(), Box::new(|_| {}));
        std::task::Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        self.processes.close_stdin(&self.key, Box::new(|_| {}));
        std::task::Poll::Ready(Ok(()))
    }
}

/// Closes it as a pipe of one's own would, so a program that reads to the end finishes by itself.
impl Drop for LocalStdin {
    fn drop(&mut self) {
        self.processes.close_stdin(&self.key, Box::new(|_| {}));
    }
}

#[cfg(unix)]
type RawPipe = std::os::fd::RawFd;
#[cfg(not(unix))]
type RawPipe = ();

#[cfg(unix)]
fn raw_of(pipe: &impl std::os::fd::AsRawFd) -> Option<RawPipe> {
    Some(pipe.as_raw_fd())
}

#[cfg(not(unix))]
fn raw_of<T>(_pipe: &T) -> Option<RawPipe> {
    None
}

#[cfg(unix)]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct ProcessRecord {
    pub key: String,
    pub run_id: String,
    pub pid: u32,
    pub process_group: bool,
    pub stdout_len: u64,
    pub stderr_len: u64,
    pub stdin: bool,
    pub journal_index: Option<u32>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn index(stream: Stream) -> usize {
    match stream {
        Stream::Stdout => 0,
        Stream::Stderr => 1,
    }
}

impl Proc {
    fn info(&self) -> ProcessInfo {
        let state = lock(&self.state);
        ProcessInfo {
            process: self.key.clone(),
            run_id: self.run_id.clone(),
            pid: self.pid,
            stdout_len: state.out[0].len,
            stderr_len: state.out[1].len,
            exit: state.exit,
        }
    }

    fn exited_event(&self, state: &State) -> Option<HostEvent> {
        state.exit.map(|exit| HostEvent::ProcessExited {
            process: self.key.clone(),
            exit,
            stdout_len: state.out[0].len,
            stderr_len: state.out[1].len,
        })
    }

    fn kill(&self) {
        #[cfg(unix)]
        if let Ok(group) = i32::try_from(self.pid) {
            // SAFETY: the process leads its own group; this only signals that group.
            unsafe {
                libc::kill(-group, libc::SIGKILL);
                libc::kill(group, libc::SIGKILL);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &self.pid.to_string(), "/T", "/F"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        }
    }
}

pub(crate) struct Processes {
    clients: Arc<Clients>,
    runs: Arc<Runs>,
    map: Mutex<HashMap<String, Arc<Proc>>>,
}

impl Processes {
    pub(crate) fn new(clients: Arc<Clients>, runs: Arc<Runs>) -> Arc<Self> {
        Arc::new(Self {
            clients,
            runs,
            map: Mutex::new(HashMap::new()),
        })
    }

    fn get(&self, key: &str) -> Result<Arc<Proc>, HostError> {
        lock(&self.map)
            .get(key)
            .cloned()
            .ok_or_else(|| HostError::NotFound(format!("process {key}")))
    }

    pub(crate) fn list(&self) -> Vec<ProcessInfo> {
        lock(&self.map).values().map(|proc| proc.info()).collect()
    }

    pub(crate) fn spawn(
        self: &Arc<Self>,
        client: u64,
        request: SpawnRequest,
    ) -> Result<Reply, HostError> {
        self.start(Some(client), request, None)
            .map(|(_, pid)| Reply::Spawned { pid })
    }

    pub(crate) fn spawn_local(
        self: &Arc<Self>,
        mut request: SpawnRequest,
    ) -> Result<LocalProcess, HostError> {
        request.stdin = StdinMode::Piped;
        let (send, queue) = mpsc::unbounded_channel();
        let key = request.process.clone();
        let (proc, _) = self.start(None, request, Some(send))?;
        Ok(LocalProcess {
            key: key.clone(),
            stdout: LocalStdout {
                queue,
                held: Vec::new(),
                at: 0,
            },
            stdin: LocalStdin {
                key,
                processes: self.clone(),
            },
            exit: proc.exited.subscribe(),
        })
    }

    pub(crate) fn exit_of(&self, key: &str) -> Option<ProcessExit> {
        self.get(key).ok().and_then(|proc| lock(&proc.state).exit)
    }

    fn start(
        self: &Arc<Self>,
        client: Option<u64>,
        request: SpawnRequest,
        local: Option<mpsc::UnboundedSender<Vec<u8>>>,
    ) -> Result<(Arc<Proc>, u32), HostError> {
        if request.process.is_empty() || request.process.len() > 256 {
            return Err(HostError::Denied("that isn't a process".into()));
        }
        if lock(&self.map).contains_key(&request.process) {
            return Err(HostError::Denied(format!(
                "process {} is already running",
                request.process
            )));
        }
        let journal = self.runs.journal().open(&request.run_id, &request.account);
        let extra_env = journal
            .as_ref()
            .map(|_| {
                let path = request
                    .spec
                    .env
                    .iter()
                    .find(|(name, _)| name == "PATH")
                    .and_then(|(_, value)| value.as_deref());
                let tools = request
                    .spec
                    .env
                    .iter()
                    .find(|(name, _)| name == TOOLS_ENV)
                    .and_then(|(_, value)| value.as_deref())
                    .unwrap_or_default();
                let is_bot =
                    request.spec.env.iter().any(|(name, value)| {
                        name == "MISTY_BOT_RUN" && value.as_deref() == Some("1")
                    });
                if is_bot {
                    self.runs.api_env_for_bot(
                        &request.run_id,
                        &request.account,
                        &request.grants,
                        path,
                    )
                } else {
                    self.runs.api_env(
                        &request.run_id,
                        &request.account,
                        &request.grants,
                        path,
                        tools,
                    )
                }
            })
            .unwrap_or_default();
        let mut command = tokio::process::Command::new(&request.spec.program);
        command
            .args(&request.spec.args)
            .env_clear()
            .envs(
                request
                    .spec
                    .env
                    .iter()
                    .filter(|(name, _)| name != TOOLS_ENV)
                    .filter(|(name, _)| !extra_env.iter().any(|(extra, _)| extra == name))
                    .filter_map(|(name, value)| value.as_ref().map(|value| (name, value))),
            )
            .envs(extra_env.iter().map(|(name, value)| (name, value)))
            .stdin(match request.stdin {
                StdinMode::Piped => Stdio::piped(),
                StdinMode::Null => Stdio::null(),
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(cwd) = &request.spec.cwd {
            command.current_dir(cwd);
        }
        #[cfg(unix)]
        if request.spec.process_group {
            command.process_group(0);
        }
        #[cfg(windows)]
        if request.spec.windows_hide_console {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                HostError::NotFound(format!("{} isn't installed: {error}", request.spec.program))
            } else {
                HostError::Failed(format!(
                    "{} could not be started: {error}",
                    request.spec.program
                ))
            }
        })?;
        let pid = child.id().unwrap_or(0);
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let stdin = child.stdin.take();
        let (stdin_ops, stdin_queue) = mpsc::unbounded_channel();
        let journal = journal.map(|journal| {
            let before = journal.meta().state;
            let index = journal.process_started(
                &request.process,
                pid,
                request.spec.process_group,
                &request.spec.program,
            );
            self.runs.changed(before, &journal.meta());
            (journal, index)
        });
        let fds = [
            stdout.as_ref().and_then(raw_of),
            stderr.as_ref().and_then(raw_of),
            stdin.as_ref().and_then(raw_of),
        ];
        let proc = Arc::new(Proc {
            key: request.process.clone(),
            run_id: request.run_id,
            pid,
            process_group: request.spec.process_group,
            journal,
            fds: Mutex::new(fds),
            tasks: Mutex::new(Vec::new()),
            state: Mutex::new(State {
                subscribers: client.into_iter().collect(),
                ..State::default()
            }),
            stdin: Mutex::new(stdin.is_some().then_some(stdin_ops)),
            local: Mutex::new(local),
            exited: watch::Sender::new(None),
        });
        lock(&self.map).insert(proc.key.clone(), proc.clone());
        tracing::info!(
            event = "host.process.spawn",
            process = %proc.key,
            pid,
            program = %request.spec.program,
            "a process started"
        );
        self.run_pipes(
            &proc,
            stdout.map(|pipe| Box::new(pipe) as Pipe),
            stderr.map(|pipe| Box::new(pipe) as Pipe),
            stdin.map(|pipe| Box::new(pipe) as StdinPipe),
            stdin_queue,
        );
        let processes = self.clone();
        let waited = proc.clone();
        let waiting = tokio::spawn(async move {
            let status = child.wait().await;
            let exit = match status {
                Ok(status) => exit_of(status),
                Err(_) => ProcessExit {
                    code: None,
                    signal: None,
                },
            };
            lock(&waited.state).exit = Some(exit);
            processes.settle(&waited);
        });
        lock(&proc.tasks).push(waiting);
        Ok((proc, pid))
    }

    fn run_pipes(
        self: &Arc<Self>,
        proc: &Arc<Proc>,
        stdout: Option<Pipe>,
        stderr: Option<Pipe>,
        stdin: Option<StdinPipe>,
        stdin_queue: mpsc::UnboundedReceiver<StdinOp>,
    ) {
        let mut tasks = Vec::new();
        if let Some(stdin) = stdin {
            tasks.push(tokio::spawn(write_stdin(stdin, stdin_queue)));
        }
        for (stream, pipe) in [(Stream::Stdout, stdout), (Stream::Stderr, stderr)] {
            match pipe {
                Some(pipe) => {
                    tasks.push(tokio::spawn(self.clone().pump(proc.clone(), stream, pipe)));
                }
                None => {
                    lock(&proc.state).out[index(stream)].eof = true;
                }
            }
        }
        lock(&proc.tasks).extend(tasks);
    }

    #[cfg(unix)]
    pub(crate) async fn export(&self) -> Vec<(ProcessRecord, Vec<std::os::fd::OwnedFd>)> {
        use std::os::fd::BorrowedFd;
        let live: Vec<Arc<Proc>> = lock(&self.map)
            .values()
            .filter(|proc| lock(&proc.state).exit.is_none() && lock(&proc.local).is_none())
            .cloned()
            .collect();
        let mut out = Vec::new();
        for proc in live {
            let raw = *lock(&proc.fds);
            let dup = |fd: Option<RawPipe>| {
                // SAFETY: the pipe is still owned by this process's tasks while it is duplicated.
                fd.and_then(|fd| {
                    unsafe { BorrowedFd::borrow_raw(fd) }
                        .try_clone_to_owned()
                        .ok()
                })
            };
            let (Some(stdout), Some(stderr)) = (dup(raw[0]), dup(raw[1])) else {
                continue;
            };
            let stdin = dup(raw[2]);
            let tasks: Vec<_> = lock(&proc.tasks).drain(..).collect();
            for task in &tasks {
                task.abort();
            }
            for task in tasks {
                let _ = task.await;
            }
            lock(&proc.stdin).take();
            let state = lock(&proc.state);
            let record = ProcessRecord {
                key: proc.key.clone(),
                run_id: proc.run_id.clone(),
                pid: proc.pid,
                process_group: proc.process_group,
                stdout_len: state.out[0].len,
                stderr_len: state.out[1].len,
                stdin: stdin.is_some(),
                journal_index: proc.journal.as_ref().map(|(_, index)| *index),
            };
            drop(state);
            let mut fds = vec![stdout, stderr];
            fds.extend(stdin);
            out.push((record, fds));
        }
        out
    }

    #[cfg(unix)]
    pub(crate) fn adopt(
        self: &Arc<Self>,
        record: ProcessRecord,
        mut fds: Vec<std::os::fd::OwnedFd>,
    ) {
        use tokio::net::unix::pipe;
        let stdin = record.stdin.then(|| fds.pop()).flatten();
        let (Some(stderr), Some(stdout)) = (fds.pop(), fds.pop()) else {
            return;
        };
        let journal = self
            .runs
            .journal()
            .get(&record.run_id)
            .zip(record.journal_index);
        let mut state = State::default();
        for (at, len) in [(0, record.stdout_len), (1, record.stderr_len)] {
            state.out[at].start = len;
            state.out[at].len = len;
        }
        let (stdin_ops, stdin_queue) = mpsc::unbounded_channel();
        let proc = Arc::new(Proc {
            key: record.key.clone(),
            run_id: record.run_id.clone(),
            pid: record.pid,
            process_group: record.process_group,
            journal,
            fds: Mutex::new([None; 3]),
            tasks: Mutex::new(Vec::new()),
            state: Mutex::new(state),
            stdin: Mutex::new(stdin.is_some().then_some(stdin_ops)),
            local: Mutex::new(None),
            exited: watch::Sender::new(None),
        });
        let raw = |fd: &std::os::fd::OwnedFd| raw_of(fd);
        *lock(&proc.fds) = [raw(&stdout), raw(&stderr), stdin.as_ref().and_then(raw)];
        let reader = |fd| {
            pipe::Receiver::from_owned_fd(fd)
                .map(|pipe| Box::new(pipe) as Pipe)
                .ok()
        };
        let stdout = reader(stdout);
        let stderr = reader(stderr);
        let stdin = stdin
            .and_then(|fd| pipe::Sender::from_owned_fd(fd).ok())
            .map(|pipe| Box::new(pipe) as StdinPipe);
        lock(&self.map).insert(proc.key.clone(), proc.clone());
        self.run_pipes(&proc, stdout, stderr, stdin, stdin_queue);
        let processes = self.clone();
        let watched = proc.clone();
        let _ = crate::host::terminal::thread_spawn::spawn_named(
            "misty-host-process-watch",
            move || {
                wait_for_exit(watched.pid);
                lock(&watched.state).exit = Some(ProcessExit {
                    code: None,
                    signal: None,
                });
                processes.settle(&watched);
            },
        );
        tracing::info!(event = "host.process.adopt", process = %record.key, pid = record.pid, "took over a process");
    }

    async fn pump(self: Arc<Self>, proc: Arc<Proc>, stream: Stream, mut pipe: Pipe) {
        let mut chunk = vec![0_u8; READ_CHUNK];
        loop {
            let read = match pipe.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(read) => read,
            };
            let bytes = &chunk[..read];
            if let Some((journal, index)) = &proc.journal {
                journal.write(*index, stream, bytes);
            }
            if stream == Stream::Stdout {
                if let Some(local) = lock(&proc.local).as_ref() {
                    let _ = local.send(bytes.to_vec());
                }
            }
            let state = &mut *lock(&proc.state);
            let offset = state.out[index(stream)].append(bytes);
            for client in state.subscribers.iter().copied() {
                self.clients.send(
                    client,
                    HostEvent::ProcessOutput {
                        process: proc.key.clone(),
                        stream,
                        offset,
                        bytes: bytes.to_vec(),
                    },
                );
            }
        }
        if stream == Stream::Stdout {
            lock(&proc.local).take();
        }
        lock(&proc.state).out[index(stream)].eof = true;
        self.settle(&proc);
    }

    fn settle(&self, proc: &Arc<Proc>) {
        let mut state = lock(&proc.state);
        if state.exit_sent || state.exit.is_none() || !state.out.iter().all(|out| out.eof) {
            return;
        }
        state.exit_sent = true;
        proc.exited.send_replace(state.exit);
        if let Some(event) = proc.exited_event(&state) {
            for client in state.subscribers.iter().copied() {
                self.clients.send_always(client, event.clone());
            }
        }
        let gone = state.forgotten || self.clients.apps() == 0;
        let exit = state.exit;
        drop(state);
        if let (Some((journal, index)), Some(exit)) = (&proc.journal, exit) {
            let before = journal.meta().state;
            let meta = journal.process_exited(*index, exit);
            self.runs.changed(before, &meta);
        }
        lock(&proc.stdin).take();
        tracing::info!(event = "host.process.exit", process = %proc.key, "a process ended");
        if gone {
            lock(&self.map).remove(&proc.key);
        }
    }

    pub(crate) fn attach(
        &self,
        client: u64,
        key: &str,
        stdout_from: u64,
        stderr_from: u64,
    ) -> Result<Reply, HostError> {
        let proc = self.get(key)?;
        let mut state = lock(&proc.state);
        for (stream, from) in [(Stream::Stdout, stdout_from), (Stream::Stderr, stderr_from)] {
            let out = &state.out[index(stream)];
            let from_disk;
            let rest: &[u8] = match out.since(from) {
                Some(rest) => rest,
                None => {
                    let read = proc.journal.as_ref().and_then(|(journal, at)| {
                        journal.read(*at, stream, from).map(|bytes| {
                            bytes[..bytes.len().min((out.start - from) as usize)].to_vec()
                        })
                    });
                    let Some(older) = read else {
                        return Err(HostError::NotFound(format!(
                            "output before byte {} of {key} is gone",
                            out.start
                        )));
                    };
                    from_disk = [older, out.kept.clone()].concat();
                    &from_disk
                }
            };
            for (n, piece) in rest.chunks(CATCH_UP_CHUNK).enumerate() {
                self.clients.send_always(
                    client,
                    HostEvent::ProcessOutput {
                        process: key.to_owned(),
                        stream,
                        offset: from + (n * CATCH_UP_CHUNK) as u64,
                        bytes: piece.to_vec(),
                    },
                );
            }
        }
        state.subscribers.insert(client);
        if state.exit_sent {
            if let Some(event) = proc.exited_event(&state) {
                self.clients.send_always(client, event);
            }
        }
        Ok(Reply::Done)
    }

    pub(crate) fn stdin(
        &self,
        key: &str,
        bytes: Vec<u8>,
        done: Box<dyn FnOnce(Result<(), HostError>) + Send>,
    ) {
        if let Some((journal, _)) = self.get(key).ok().and_then(|proc| proc.journal.clone()) {
            journal.note_stdin(&bytes);
        }
        self.to_stdin(key, StdinOp::Write(bytes, done));
    }

    pub(crate) fn close_stdin(
        &self,
        key: &str,
        done: Box<dyn FnOnce(Result<(), HostError>) + Send>,
    ) {
        self.to_stdin(key, StdinOp::Close(done));
    }

    fn to_stdin(&self, key: &str, op: StdinOp) {
        let sender = self
            .get(key)
            .ok()
            .and_then(|proc| lock(&proc.stdin).clone());
        let Some(sender) = sender else {
            let gone = || HostError::NotFound(format!("the input of {key}"));
            match op {
                StdinOp::Write(_, done) | StdinOp::Close(done) => done(Err(gone())),
            }
            return;
        };
        if let Err(mpsc::error::SendError(op)) = sender.send(op) {
            match op {
                StdinOp::Write(_, done) | StdinOp::Close(done) => {
                    done(Err(HostError::NotFound(format!("the input of {key}"))))
                }
            }
        }
    }

    pub(crate) fn kill(&self, key: &str) -> Result<Reply, HostError> {
        let proc = self.get(key)?;
        if lock(&proc.state).exit.is_none() {
            proc.kill();
        }
        Ok(Reply::Done)
    }

    pub(crate) fn forget(&self, key: &str) -> Result<Reply, HostError> {
        let Ok(proc) = self.get(key) else {
            return Ok(Reply::Done);
        };
        let mut state = lock(&proc.state);
        state.forgotten = true;
        if state.exit_sent {
            drop(state);
            lock(&self.map).remove(key);
        }
        Ok(Reply::Done)
    }

    pub(crate) fn client_gone(&self, client: u64) {
        let no_apps = self.clients.apps() == 0;
        let mut map = lock(&self.map);
        map.retain(|_, proc| {
            let mut state = lock(&proc.state);
            state.subscribers.remove(&client);
            !(state.exit_sent && (no_apps || state.forgotten))
        });
    }

    pub(crate) fn end_all(&self) {
        let all: Vec<Arc<Proc>> = lock(&self.map).values().cloned().collect();
        for proc in all {
            if lock(&proc.state).exit.is_none() {
                proc.kill();
            }
        }
    }
}

type Pipe = Box<dyn AsyncRead + Send + Unpin>;
type StdinPipe = Box<dyn tokio::io::AsyncWrite + Send + Unpin>;

#[cfg(target_os = "macos")]
fn wait_for_exit(pid: u32) {
    // SAFETY: kqueue returns a new descriptor owned and closed here; kevent reads and writes live structs.
    unsafe {
        let queue = libc::kqueue();
        if queue < 0 {
            return;
        }
        let mut change: libc::kevent = std::mem::zeroed();
        change.ident = pid as usize;
        change.filter = libc::EVFILT_PROC;
        change.flags = libc::EV_ADD | libc::EV_ONESHOT;
        change.fflags = libc::NOTE_EXIT;
        let mut event: libc::kevent = std::mem::zeroed();
        loop {
            let got = libc::kevent(queue, &change, 1, &mut event, 1, std::ptr::null());
            if got >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
            {
                break;
            }
        }
        libc::close(queue);
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn wait_for_exit(pid: u32) {
    while crate::host::terminal::platform::process_exists(pid) {
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

async fn write_stdin(mut stdin: StdinPipe, mut queue: mpsc::UnboundedReceiver<StdinOp>) {
    while let Some(op) = queue.recv().await {
        match op {
            StdinOp::Write(bytes, done) => {
                let written = async {
                    stdin.write_all(&bytes).await?;
                    stdin.flush().await
                }
                .await;
                done(written.map_err(|error| HostError::Failed(error.to_string())));
            }
            StdinOp::Close(done) => {
                let _ = stdin.shutdown().await;
                done(Ok(()));
                break;
            }
        }
    }
    drop(stdin);
    while let Some(op) = queue.recv().await {
        match op {
            StdinOp::Write(_, done) | StdinOp::Close(done) => {
                done(Err(HostError::Failed("the input is closed".into())))
            }
        }
    }
}

#[cfg(unix)]
fn exit_of(status: std::process::ExitStatus) -> ProcessExit {
    use std::os::unix::process::ExitStatusExt;
    ProcessExit {
        code: status.code(),
        signal: status.signal(),
    }
}

#[cfg(not(unix))]
fn exit_of(status: std::process::ExitStatus) -> ProcessExit {
    ProcessExit {
        code: status.code(),
        signal: None,
    }
}

/// Keeps a console program from opening a window of its own on Windows.
pub(crate) fn hide_console(command: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_output_drops_its_oldest_bytes_but_keeps_offsets() {
        let mut out = Output::default();
        assert_eq!(out.append(b"abc"), 0);
        assert_eq!(out.append(b"de"), 3);
        assert_eq!(out.since(1), Some(&b"bcde"[..]));
        assert_eq!(out.since(5), Some(&b""[..]));
        let big = vec![b'x'; KEPT_PER_STREAM];
        out.append(&big);
        assert_eq!(out.start, 5);
        assert_eq!(out.since(4), None);
        assert_eq!(out.since(5).map(<[u8]>::len), Some(KEPT_PER_STREAM));
    }
}
