//! An agent's running process: starting it, what goes in and comes out, stopping it, and finding out that it ended.

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader, Lines};
use tokio::sync::{oneshot, MutexGuard, Notify};
use tokio::task::JoinHandle;

use super::gate::SharedGate;
use super::line_writer::LineWriter;
use super::lock;
use super::redact::redact_secrets;
use super::transport::{CommandSpec, ProcessControl, Spawner, Stdout};

/// Sees every line of JSON an agent writes.
pub type Observer = Arc<dyn Fn(&Value) + Send + Sync>;

/// How long an agent gets to answer a stop.
const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(10);

/// What the app gives every session, whichever agent it is for.
#[derive(Clone)]
pub struct Setup {
    pub spawner: Arc<dyn Spawner>,
    pub gate: SharedGate,
    pub observer: Option<Observer>,
    pub interrupt_timeout: Duration,
    /// The folders beside the chat's own where edits may be accepted without asking.
    pub writable: Vec<PathBuf>,
}

impl Setup {
    pub fn new(spawner: Arc<dyn Spawner>, gate: SharedGate) -> Self {
        Self {
            spawner,
            gate,
            observer: None,
            interrupt_timeout: INTERRUPT_TIMEOUT,
            writable: Vec::new(),
        }
    }
}

/// The chat's own folder and others, which may be given from there.
pub fn folders<'a>(own: &Path, others: impl IntoIterator<Item = &'a PathBuf>) -> Vec<PathBuf> {
    let mut all = vec![own.to_owned()];
    for other in others {
        let other = own.join(other);
        if !all.contains(&other) {
            all.push(other);
        }
    }
    all
}

/// Why a question has no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoAnswer {
    NotSent(String),
    /// It ended, or its input closed.
    Ended,
    Timeout,
}

/// Why a JSON-RPC request did nothing, in words for the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    Refused {
        code: i64,
        kind: Option<String>,
        message: String,
    },
    Stopped(String),
    Timeout(String),
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Refused { message, .. } | Self::Stopped(message) | Self::Timeout(message)) =
            self;
        f.write_str(message)
    }
}

struct Running<K> {
    control: Arc<dyn ProcessControl>,
    start: u64,
    reader: JoinHandle<()>,
    kept: K,
}

/// The one process of a session. `K` is what has to live as long as it runs.
pub struct Process<K = ()> {
    agent: &'static str,
    spawner: Arc<dyn Spawner>,
    close_wait: Duration,
    running: tokio::sync::Mutex<Option<Running<K>>>,
    starts: AtomicU64,
    pub lines: LineWriter,
    ids: AtomicU64,
    /// Who waits for an answer, by the ID of the question.
    waiting: Arc<Mutex<HashMap<String, oneshot::Sender<Value>>>>,
}

/// The right to start the process. Nobody else can until this is gone.
pub struct Start<'a, K> {
    process: &'a Process<K>,
    slot: MutexGuard<'a, Option<Running<K>>>,
}

/// What one process writes.
pub struct Output {
    lines: Lines<BufReader<Stdout>>,
    control: Arc<dyn ProcessControl>,
    start: u64,
}

impl<K> Process<K> {
    /// `agent` is the name people know it by. `close_wait` is how long it gets to end by itself.
    pub fn new(agent: &'static str, spawner: Arc<dyn Spawner>, close_wait: Duration) -> Self {
        Self {
            agent,
            spawner,
            close_wait,
            running: tokio::sync::Mutex::new(None),
            starts: AtomicU64::new(0),
            lines: LineWriter::new(agent),
            ids: AtomicU64::new(0),
            waiting: Arc::default(),
        }
    }

    pub async fn is_running(&self) -> bool {
        self.running.lock().await.is_some()
    }

    /// Looks at what is kept for the process, if it runs.
    pub async fn with<R>(&self, look: impl FnOnce(&mut K) -> R) -> Option<R> {
        let mut running = self.running.lock().await;
        running.as_mut().map(|running| look(&mut running.kept))
    }

    /// `None` when it already runs.
    pub async fn start(&self) -> Option<Start<'_, K>> {
        let slot = self.running.lock().await;
        slot.is_none().then_some(Start {
            process: self,
            slot,
        })
    }

    /// Closes its input and lets it end. One that takes too long is killed.
    pub async fn close(&self) {
        let running = {
            let mut running = self.running.lock().await;
            self.lines.close();
            running.take()
        };
        let Some(mut running) = running else {
            return;
        };
        let ended = tokio::time::timeout(self.close_wait, &mut running.reader);
        if ended.await.is_err() {
            running.control.kill().await;
            let _ = running.reader.await;
        }
    }

    /// Ends it and all it started, now.
    pub async fn kill(&self) {
        let control = {
            let running = self.running.lock().await;
            self.lines.abandon();
            running.as_ref().map(|running| Arc::clone(&running.control))
        };
        if let Some(control) = control {
            control.kill().await;
        }
    }

    /// Waits until the process behind `output` is gone, and gives its exit code. `None` when another one runs by now.
    pub async fn ended(&self, output: Output) -> Option<Option<i32>> {
        let code = output.control.wait().await;
        {
            let mut running = self.running.lock().await;
            match running.as_ref() {
                Some(kept) if kept.start == output.start => {
                    *running = None;
                    self.lines.close();
                }
                Some(_) => return None,
                None if !self.is_latest(&output) => return None,
                None => {}
            }
        }
        lock(&self.waiting).clear();
        Some(code)
    }

    pub fn is_latest(&self, output: &Output) -> bool {
        self.starts.load(Ordering::SeqCst) == output.start
    }

    pub fn next_id(&self) -> u64 {
        self.ids.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Keeps the answer with this ID for whoever holds the receiver.
    pub fn expect(&self, id: &str) -> oneshot::Receiver<Value> {
        let (send, receive) = oneshot::channel();
        lock(&self.waiting).insert(id.to_owned(), send);
        receive
    }

    /// Whether the answer with this ID was still to come.
    pub fn forget(&self, id: &str) -> bool {
        lock(&self.waiting).remove(id).is_some()
    }

    /// Hands an answer to who waits for it. `false` when nobody does.
    pub fn answer(&self, id: &str, answer: Value) -> bool {
        let waiter = lock(&self.waiting).remove(id);
        waiter.map(|waiter| waiter.send(answer)).is_some()
    }

    pub fn answer_all(&self, answer: &Value) {
        for (_, waiter) in lock(&self.waiting).drain() {
            let _ = waiter.send(answer.clone());
        }
    }

    /// Sends a question now. What comes back waits for its answer.
    pub fn ask(
        &self,
        id: &str,
        question: impl fmt::Display,
        wait: Duration,
    ) -> impl Future<Output = Result<Value, NoAnswer>> + Send + 'static {
        let answer = self.expect(id);
        let sent = self.lines.send(question);
        let (id, waiting) = (id.to_owned(), Arc::clone(&self.waiting));
        async move {
            let result = match sent.await {
                Err(error) => Err(NoAnswer::NotSent(error)),
                Ok(()) => match tokio::time::timeout(wait, answer).await {
                    Ok(answered) => return answered.map_err(|_| NoAnswer::Ended),
                    Err(_) => Err(NoAnswer::Timeout),
                },
            };
            lock(&waiting).remove(&id);
            result
        }
    }

    /// Sends a JSON-RPC request now. What comes back waits for its result.
    pub fn call(
        &self,
        mut request: Value,
        wait: Duration,
    ) -> impl Future<Output = Result<Value, CallError>> + Send + 'static {
        let id = self.next_id();
        request["id"] = id.into();
        let asked = self.ask(&id.to_string(), request, wait);
        let agent = self.agent;
        async move {
            let mut answer = asked.await.map_err(|why| match why {
                NoAnswer::NotSent(why) => CallError::Stopped(why),
                NoAnswer::Ended => {
                    CallError::Stopped(format!("{agent} stopped before it answered."))
                }
                NoAnswer::Timeout => CallError::Timeout(format!("{agent} didn't answer in time.")),
            })?;
            let error = &answer["error"];
            if error.is_null() {
                return Ok(answer["result"].take());
            }
            let code = error["code"].as_i64().unwrap_or(0);
            let message = redact_secrets(error["message"].as_str().unwrap_or(""));
            Err(CallError::Refused {
                code,
                kind: error["data"]["kind"].as_str().map(str::to_owned),
                message: match message.trim() {
                    "" => format!("{agent} refused the request ({code})."),
                    message => message.to_owned(),
                },
            })
        }
    }
}

impl<K> Start<'_, K> {
    /// Starts the process. `read` gets its output and lasts as long as it does.
    pub async fn run<R>(
        mut self,
        spec: CommandSpec,
        kept: K,
        read: impl FnOnce(Output) -> R,
    ) -> io::Result<()>
    where
        R: Future<Output = ()> + Send + 'static,
    {
        let spawned = self.process.spawner.spawn(spec).await?;
        let start = self.process.starts.fetch_add(1, Ordering::SeqCst) + 1;
        self.process.lines.open(spawned.stdin);
        let output = Output {
            lines: BufReader::new(spawned.stdout).lines(),
            control: Arc::clone(&spawned.control),
            start,
        };
        *self.slot = Some(Running {
            control: spawned.control,
            start,
            reader: tokio::spawn(read(output)),
            kept,
        });
        Ok(())
    }
}

impl Output {
    /// The next line. `None` when there are no more.
    pub async fn line(&mut self) -> Option<String> {
        self.lines.next_line().await.ok().flatten()
    }

    /// The next line that is JSON.
    pub async fn json(&mut self, observer: Option<&Observer>) -> Option<Value> {
        loop {
            let line = self.line().await?;
            if let Ok(value) = serde_json::from_str::<Value>(line.trim()) {
                if let Some(observer) = observer {
                    observer(&value);
                }
                return Some(value);
            }
        }
    }

    pub fn kill(&self) -> BoxFuture<'static, ()> {
        self.control.kill()
    }
}

/// Waits until `done`, and looks each time `changed` tells. `false` when that takes too long.
pub async fn wait_until(changed: &Notify, wait: Duration, done: impl Fn() -> bool) -> bool {
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        let notified = changed.notified();
        if done() {
            return true;
        }
        if tokio::time::timeout_at(deadline, notified).await.is_err() {
            return done();
        }
    }
}

#[cfg(test)]
#[path = "process_tests.rs"]
mod tests;
