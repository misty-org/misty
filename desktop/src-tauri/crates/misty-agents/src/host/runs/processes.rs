//! The agent programs the host runs: their pipes, their end, and what of them is written down.

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};

use misty_core::protocol::{HostError, ProcessExit};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, watch};

use crate::engine::transport::CommandSpec;
use crate::host::runs::journal::RunJournal;
use crate::host::runs::run_table::{Runs, TOOLS_ENV};

const READ_CHUNK: usize = 64 * 1024;
const BOT_RUN_ENV: &str = "MISTY_BOT_RUN";

pub(crate) struct SpawnRequest {
    pub process: String,
    pub run_id: String,
    pub account: String,
    pub spec: CommandSpec,
}

enum StdinOp {
    Write(Vec<u8>),
    Close,
}

#[derive(Default)]
struct State {
    /// Set when the program ended. What it wrote before that may still be on its way.
    exit: Option<ProcessExit>,
    open_pipes: u8,
    settled: bool,
}

struct Proc {
    key: String,
    pid: u32,
    journal: Option<(Arc<RunJournal>, u32)>,
    state: Mutex<State>,
    /// Told once it ended and all it wrote was read.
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

pub(crate) struct LocalStdin(mpsc::UnboundedSender<StdinOp>);

impl tokio::io::AsyncWrite for LocalStdin {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        let _ = self.0.send(StdinOp::Write(buf.to_vec()));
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
        let _ = self.0.send(StdinOp::Close);
        std::task::Poll::Ready(Ok(()))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Proc {
    fn kill(&self) {
        #[cfg(unix)]
        if let Ok(group @ 1..) = i32::try_from(self.pid) {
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

/// The agent programs that run now. One that ended isn't here any more.
pub(crate) struct Processes {
    runs: Arc<Runs>,
    map: Mutex<HashMap<String, Arc<Proc>>>,
}

impl Processes {
    pub(crate) fn new(runs: Arc<Runs>) -> Arc<Self> {
        Arc::new(Self {
            runs,
            map: Mutex::new(HashMap::new()),
        })
    }

    pub(crate) fn exit_of(&self, key: &str) -> Option<ProcessExit> {
        let proc = lock(&self.map).get(key).cloned()?;
        let exit = lock(&proc.state).exit;
        exit
    }

    pub(crate) fn spawn(
        self: &Arc<Self>,
        request: SpawnRequest,
    ) -> Result<LocalProcess, HostError> {
        if request.process.is_empty() || request.process.len() > 256 {
            return Err(HostError::Denied("that isn't a process".into()));
        }
        if lock(&self.map).contains_key(&request.process) {
            return Err(HostError::Denied(format!(
                "process {} is already running",
                request.process
            )));
        }
        let spec = &request.spec;
        let journal = self.runs.journal().open(&request.run_id, &request.account);
        let extra_env = match &journal {
            Some(_) => self.misty_env(&request)?,
            None => Vec::new(),
        };
        let mut command = tokio::process::Command::new(&spec.program);
        command
            .args(&spec.args)
            .env_clear()
            .envs(
                spec.env
                    .iter()
                    .filter(|(name, _)| name != TOOLS_ENV)
                    .filter(|(name, _)| !extra_env.iter().any(|(extra, _)| name == extra.as_str()))
                    .map(|(name, value)| (name, value)),
            )
            .envs(extra_env.iter().map(|(name, value)| (name, value)))
            .current_dir(&spec.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        command.process_group(0);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let program = spec.program.to_string_lossy();
        let mut child = command.spawn().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                HostError::NotFound(format!("{program} isn't installed: {error}"))
            } else {
                HostError::Failed(format!("{program} could not be started: {error}"))
            }
        })?;
        let pid = child.id().unwrap_or(0);
        let (stdout, stderr, stdin) =
            (child.stdout.take(), child.stderr.take(), child.stdin.take());
        let journal = journal.map(|journal| {
            let before = journal.meta().state;
            let index = journal.process_started(&request.process, pid, true, &program);
            self.runs.changed(before, &journal.meta());
            (journal, index)
        });
        let proc = Arc::new(Proc {
            key: request.process.clone(),
            pid,
            journal,
            state: Mutex::new(State {
                open_pipes: u8::from(stdout.is_some()) + u8::from(stderr.is_some()),
                ..State::default()
            }),
            exited: watch::Sender::new(None),
        });
        lock(&self.map).insert(proc.key.clone(), proc.clone());
        tracing::info!(
            event = "host.process.spawn",
            process = %proc.key,
            pid,
            %program,
            "a process started"
        );
        let (said, queue) = mpsc::unbounded_channel();
        let (input, inputs) = mpsc::unbounded_channel();
        if let Some(stdin) = stdin {
            tokio::spawn(write_stdin(stdin, inputs, proc.exited.subscribe()));
        }
        if let Some(stdout) = stdout {
            tokio::spawn(self.clone().pump(proc.clone(), stdout, Some(said)));
        }
        if let Some(stderr) = stderr {
            tokio::spawn(self.clone().pump(proc.clone(), stderr, None));
        }
        let (processes, waited) = (self.clone(), proc.clone());
        tokio::spawn(async move {
            let exit = child.wait().await.map_or(
                ProcessExit {
                    code: None,
                    signal: None,
                },
                exit_of,
            );
            lock(&waited.state).exit = Some(exit);
            processes.settle(&waited);
        });
        Ok(LocalProcess {
            key: proc.key.clone(),
            stdout: LocalStdout {
                queue,
                held: Vec::new(),
                at: 0,
            },
            stdin: LocalStdin(input),
            exit: proc.exited.subscribe(),
        })
    }

    /// What lets the program's `misty` command reach Misty.
    fn misty_env(&self, request: &SpawnRequest) -> Result<Vec<(String, String)>, HostError> {
        let value = |wanted: &str| {
            request
                .spec
                .env
                .iter()
                .find(|(name, _)| name == wanted)
                .map(|(_, value)| value.to_string_lossy())
        };
        let (run, account, path) = (&request.run_id, &request.account, value("PATH"));
        if value(BOT_RUN_ENV).as_deref() == Some("1") {
            return self.runs.api_env_for_bot(run, account, path.as_deref());
        }
        let tools = value(TOOLS_ENV).unwrap_or_default();
        self.runs.api_env(run, account, path.as_deref(), &tools)
    }

    /// Reads a pipe to its end, so the program never waits for room in it. What it says as an error has no reader.
    async fn pump(
        self: Arc<Self>,
        proc: Arc<Proc>,
        mut pipe: impl AsyncRead + Send + Unpin,
        said: Option<mpsc::UnboundedSender<Vec<u8>>>,
    ) {
        let mut chunk = vec![0_u8; READ_CHUNK];
        while let Ok(read @ 1..) = pipe.read(&mut chunk).await {
            if let Some(said) = &said {
                let _ = said.send(chunk[..read].to_vec());
            }
        }
        drop(said);
        lock(&proc.state).open_pipes -= 1;
        self.settle(&proc);
    }

    fn settle(&self, proc: &Arc<Proc>) {
        let exit = {
            let mut state = lock(&proc.state);
            let Some(exit) = state
                .exit
                .filter(|_| !state.settled && state.open_pipes == 0)
            else {
                return;
            };
            state.settled = true;
            exit
        };
        proc.exited.send_replace(Some(exit));
        if let Some((journal, index)) = &proc.journal {
            let before = journal.meta().state;
            let meta = journal.process_exited(*index, exit);
            self.runs.changed(before, &meta);
        }
        lock(&self.map).remove(&proc.key);
        tracing::info!(event = "host.process.exit", process = %proc.key, "a process ended");
    }

    pub(crate) fn kill(&self, key: &str) {
        let proc = lock(&self.map).get(key).cloned();
        if let Some(proc) = proc.filter(|proc| lock(&proc.state).exit.is_none()) {
            proc.kill();
        }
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

/// Writes in the order it was given, until it is closed or the program is gone.
async fn write_stdin(
    mut stdin: tokio::process::ChildStdin,
    mut queue: mpsc::UnboundedReceiver<StdinOp>,
    mut exited: watch::Receiver<Option<ProcessExit>>,
) {
    loop {
        let op = tokio::select! {
            op = queue.recv() => op,
            _ = exited.wait_for(Option::is_some) => return,
        };
        match op {
            Some(StdinOp::Write(bytes)) => {
                if stdin.write_all(&bytes).await.is_ok() {
                    let _ = stdin.flush().await;
                }
            }
            // A pipe that is let go closes too, so a program that reads to the end finishes by itself.
            Some(StdinOp::Close) | None => {
                let _ = stdin.shutdown().await;
                return;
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
