mod about;
pub mod answers;
pub mod args;
mod limits;
mod members;
pub(crate) mod results;
pub mod steps;
mod tail;
pub mod translate;
mod worktrees;

pub use about::Claude;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{mpsc, oneshot};

use crate::engine::approvals::may_steer_or_stop;
use crate::engine::bot_lockdown::{verify_reported_tools, BotLockdownConfig};
use crate::engine::gate::SharedGate;
use crate::engine::guard;
use crate::engine::harness::{
    is_agent_command, AdapterError, EngineSession, ForkInput, InterruptError, NativeSession,
    OpenSession, RequestAnswer, RollbackTarget, Snapshot, SteerError, SteerInput, TurnInput,
};
use crate::engine::ids::{RequestId, TurnId};
use crate::engine::line_writer::LineWriter;
use crate::engine::lock;
use crate::engine::output::{
    Disposition, EngineOutput, Failure, FailureClass, OutputSink, TerminalOutcome, TurnTerminal,
};
use crate::engine::private_files::{self, PrivateFile};
use crate::engine::transport::{ProcessControl, Spawner};
use misty_core::clock::now_ms;

use args::Resume;
use translate::{Effect, State, Stop};
use worktrees::Worktrees;

pub const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(10);
pub const CONTROL_TIMEOUT: Duration = Duration::from_secs(10);
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long Claude Code may take to say that it will show its steps. It answers once it has started.
const GUARD_TIMEOUT: Duration = Duration::from_secs(60);

pub type Observer = Arc<dyn Fn(&Value) + Send + Sync>;

#[derive(Clone)]
pub struct ClaudeAdapter {
    spawner: Arc<dyn Spawner>,
    gate: SharedGate,
    observer: Option<Observer>,
    reported_modes: Vec<String>,
    interrupt_timeout: Duration,
    bot_lockdown: Option<BotLockdownConfig>,
}

impl ClaudeAdapter {
    pub fn new(spawner: Arc<dyn Spawner>, gate: SharedGate) -> Self {
        Self {
            spawner,
            gate,
            observer: None,
            reported_modes: Vec::new(),
            interrupt_timeout: INTERRUPT_TIMEOUT,
            bot_lockdown: None,
        }
    }

    pub fn with_bot_lockdown(mut self, config: BotLockdownConfig) -> Self {
        self.bot_lockdown = Some(config);
        self
    }

    pub fn with_interrupt_timeout(mut self, timeout: Duration) -> Self {
        self.interrupt_timeout = timeout;
        self
    }

    pub fn with_observer(mut self, observer: Observer) -> Self {
        self.observer = Some(observer);
        self
    }

    pub fn with_reported_modes(mut self, modes: Vec<String>) -> Self {
        self.reported_modes = modes;
        self
    }

    /// Where Claude Code keeps the steps of a session. They are only read.
    fn steps_folder(&self, input: &OpenSession, session: &str) -> Option<PathBuf> {
        if !session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            return None;
        }
        let home = own_folder(input, self.bot_lockdown.as_ref())?;
        Some(home.join("tasks").join(session))
    }

    pub fn open(&self, input: OpenSession, out: OutputSink) -> ClaudeSession {
        let resume = input.resume.as_ref().map(|native| Resume {
            session: native.session_id.clone(),
            at: native.last_message.clone().filter(|at| !at.is_empty()),
            fork: native.fork,
        });
        let native = input
            .resume
            .as_ref()
            .filter(|native| !native.fork)
            .map(|native| native.session_id.clone());
        let mut state = State::new(input.thread.clone(), native.clone());
        state.set_pictures(crate::engine::pictures::folder());
        if let Some(folder) = native.and_then(|session| self.steps_folder(&input, &session)) {
            state.keep_steps(steps::Steps::saved_in(&folder));
        }
        let shared = Arc::new(Shared {
            out,
            spawner: Arc::clone(&self.spawner),
            gate: Arc::clone(&self.gate),
            observer: self.observer.clone(),
            reported: self.reported_modes.clone(),
            interrupt_timeout: self.interrupt_timeout,
            bot_lockdown: self.bot_lockdown.clone(),
            state: Mutex::new(state),
            launch: Mutex::new(Launch {
                open: input,
                resume,
            }),
            proc: tokio::sync::Mutex::new(None),
            lines: LineWriter::new("Claude Code"),
            waiters: Mutex::new(HashMap::new()),
            generation: AtomicU64::new(0),
            next_request: AtomicU64::new(0),
        });
        ClaudeSession { shared }
    }
}

/// Where Claude Code keeps its own files. Misty only reads there.
fn own_folder(input: &OpenSession, bot: Option<&BotLockdownConfig>) -> Option<PathBuf> {
    let known = |name: &str| {
        input
            .env
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
            .or_else(|| std::env::var_os(name))
            .filter(|value| !value.is_empty())
    };
    match bot {
        Some(bot) => Some(bot.isolated_config_dir.clone()),
        None => known("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| {
            ["HOME", "USERPROFILE"]
                .into_iter()
                .find_map(known)
                .map(|home| PathBuf::from(home).join(".claude"))
        }),
    }
}

struct Launch {
    open: OpenSession,
    resume: Option<Resume>,
}

struct Proc {
    control: Arc<dyn ProcessControl>,
    generation: u64,
    reader: tokio::task::JoinHandle<()>,
    /// Its MCP servers, for as long as it runs.
    _mcp_config: Option<PrivateFile>,
}

struct Shared {
    out: OutputSink,
    spawner: Arc<dyn Spawner>,
    gate: SharedGate,
    observer: Option<Observer>,
    reported: Vec<String>,
    interrupt_timeout: Duration,
    bot_lockdown: Option<BotLockdownConfig>,
    state: Mutex<State>,
    launch: Mutex<Launch>,
    proc: tokio::sync::Mutex<Option<Proc>>,
    lines: LineWriter,
    waiters: Mutex<HashMap<String, oneshot::Sender<Value>>>,
    generation: AtomicU64,
    next_request: AtomicU64,
}

impl Shared {
    fn emit(&self, outputs: Vec<EngineOutput>) {
        for output in outputs {
            (self.out)(output);
        }
    }

    fn state<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
        change(&mut lock(&self.state))
    }

    fn next_request_id(&self) -> String {
        format!(
            "req_{}",
            self.next_request.fetch_add(1, Ordering::SeqCst) + 1
        )
    }

    async fn control(&self, request: Value, wait: Duration) -> Result<Value, InterruptError> {
        let id = self.next_request_id();
        let (send, receive) = oneshot::channel();
        lock(&self.waiters).insert(id.clone(), send);
        if let Err(error) = self
            .lines
            .send(answers::control_request(&id, request))
            .await
        {
            lock(&self.waiters).remove(&id);
            return Err(InterruptError::Transport(error));
        }
        match tokio::time::timeout(wait, receive).await {
            Ok(Ok(response)) => Ok(response),
            Ok(Err(_)) => Err(InterruptError::NotActive),
            Err(_) => {
                lock(&self.waiters).remove(&id);
                Err(InterruptError::Timeout)
            }
        }
    }
}

fn run_effects(shared: &Arc<Shared>, effects: Vec<Effect>) {
    for effect in effects {
        match effect {
            Effect::Out(output) => (shared.out)(output),
            Effect::Write(line) => drop(shared.lines.send(line)),
            Effect::Wall { native, ask } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let wall = shared.gate.wall(ask).await;
                    let effects = shared.state(|state| state.wall_result(&native, wall));
                    run_effects(&shared, effects);
                });
            }
            Effect::Gate {
                native,
                ask,
                granted,
            } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let verdict = guard::gate::ask(&shared.gate, ask, granted).await;
                    let effects =
                        shared.state(|state| state.gate_result(&native, verdict, now_ms()));
                    run_effects(&shared, effects);
                });
            }
            Effect::Response {
                request_id,
                response,
            } => {
                if let Some(waiter) = lock(&shared.waiters).remove(&request_id) {
                    let _ = waiter.send(response);
                }
            }
            Effect::Granted(grant) => shared.gate.granted(grant),
            // Only what the program says asks for these, and its reader sees to them.
            Effect::Tail(_) | Effect::Read(_) | Effect::Kill => {}
        }
    }
}

async fn read_output(
    shared: Arc<Shared>,
    stdout: crate::engine::transport::Stdout,
    control: Arc<dyn ProcessControl>,
    generation: u64,
) {
    let mut lines = BufReader::new(stdout).lines();
    let (folder, own, mut worktrees) = {
        let launch = lock(&shared.launch);
        (
            tail::OutputFolder::of(&launch.open.env, &launch.open.folder),
            own_folder(&launch.open, shared.bot_lockdown.as_ref()),
            // Only with full access does Claude Code run in its own sandbox.
            (shared.bot_lockdown.is_none()
                && args::native_mode(&launch.open.policy, &shared.reported).2)
                .then(|| Worktrees::of(&launch.open.folder)),
        )
    };
    let (printed, mut prints) = mpsc::channel::<tail::Said>(64);
    let (told, mut tells) = mpsc::channel::<members::Said>(64);
    loop {
        let line = tokio::select! {
            line = lines.next_line() => match line {
                Ok(Some(line)) => line,
                _ => break,
            },
            Some(said) = prints.recv() => {
                let outputs = shared.state(|state| match &said.chunk {
                    Some(chunk) => state.command_output(&said.native, chunk, now_ms()),
                    None => state.command_output_ended(&said.native, now_ms()),
                });
                shared.emit(outputs);
                continue;
            }
            Some(said) = tells.recv() => {
                let effects = shared.state(|state| state.member_said(&said, now_ms()));
                run_effects(&shared, effects);
                continue;
            }
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if let Some(observer) = shared.observer.as_ref() {
            observer(&value);
        }
        if value["type"].as_str() == Some("system") && value["subtype"].as_str() == Some("init") {
            if let Some(lockdown) = shared.bot_lockdown.as_ref() {
                let reported_tools: Vec<String> = value["tools"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                if let Err(reason) = verify_reported_tools(&reported_tools, lockdown) {
                    control.kill().await;
                    let (thread_id, open_turn) = {
                        let thread_id = lock(&shared.launch).open.thread.clone();
                        let open_turn = shared.state(|state| state.turn_open().cloned());
                        (thread_id, open_turn)
                    };
                    if let Some(turn_id) = open_turn {
                        shared.emit(vec![EngineOutput::Terminal(TurnTerminal {
                            thread_id,
                            turn_id,
                            outcome: TerminalOutcome::Failed {
                                failure: Failure::new(FailureClass::PermissionError, &reason),
                            },
                            disposition: Disposition::Broken,
                            prompt_dropped: true,
                        })]);
                    }
                    shared.state(State::reset_process);
                    break;
                }
            }
        }
        // Claude Code reads its input in order, so it knows of a new worktree before it hears that the step may begin.
        if value["request"]["subtype"] == "hook_callback" {
            if let Some(news) = worktrees.as_mut().and_then(Worktrees::news) {
                let id = shared.next_request_id();
                drop(shared.lines.send(answers::control_request(&id, news)));
            }
        }
        let effects = shared.state(|state| state.on_frame(&value, now_ms()));
        let mut rest = Vec::with_capacity(effects.len());
        let mut kill = false;
        for effect in effects {
            match effect {
                Effect::Tail(wanted) => tail::follow(folder.clone(), wanted, printed.clone()),
                Effect::Read(wanted) => members::follow(own.clone(), wanted, told.clone()),
                Effect::Kill => kill = true,
                other => rest.push(other),
            }
        }
        run_effects(&shared, rest);
        if kill {
            control.kill().await;
        }
    }
    let _ = control.wait().await;
    let current = {
        let mut proc = shared.proc.lock().await;
        match proc.as_ref() {
            Some(kept) if kept.generation == generation => {
                *proc = None;
                shared.lines.close();
                true
            }
            Some(_) => false,
            None => shared.generation.load(Ordering::SeqCst) == generation,
        }
    };
    if !current {
        return;
    }
    lock(&shared.waiters).clear();
    let outputs = shared.state(|state| {
        let mut outputs = state.process_ended(now_ms());
        state.reset_process();
        outputs.shrink_to_fit();
        outputs
    });
    shared.emit(outputs);
}

async fn ensure_process(shared: &Arc<Shared>) -> Result<(), AdapterError> {
    let mut proc = shared.proc.lock().await;
    if proc.is_some() {
        return Ok(());
    }
    let mcp_config = mcp_config(&lock(&shared.launch).open.mcp)
        .map_err(|error| AdapterError::Transport(error.to_string()))?;
    let spec = {
        let mut launch = lock(&shared.launch);
        let native = shared.state(|state| state.native_session().map(str::to_owned));
        let resume = launch.resume.take().or_else(|| {
            native.map(|session| Resume {
                session,
                at: None,
                fork: false,
            })
        });
        args::build_with_lockdown(
            &launch.open,
            resume.as_ref(),
            &shared.reported,
            mcp_config.as_ref().map(PrivateFile::path),
            shared.bot_lockdown.as_ref(),
        )
    };
    let spawned = shared
        .spawner
        .spawn(spec)
        .await
        .map_err(|error| AdapterError::Transport(error.to_string()))?;
    let generation = shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let outputs = shared.state(|state| {
        let outputs = state.work_lost(now_ms());
        state.reset_process();
        outputs
    });
    shared.emit(outputs);
    let reader = tokio::spawn(read_output(
        Arc::clone(shared),
        spawned.stdout,
        Arc::clone(&spawned.control),
        generation,
    ));
    shared.lines.open(spawned.stdin);
    *proc = Some(Proc {
        control: spawned.control,
        generation,
        reader,
        _mcp_config: mcp_config,
    });
    if shared.gate.guards() {
        show_steps(shared);
    }
    Ok(())
}

/// Asks Claude Code to show the guard every step. The message of the turn goes out right after it, and Claude Code
/// reads the two in order. The person is told when it doesn't agree.
fn show_steps(shared: &Arc<Shared>) {
    shared.state(State::watch_steps);
    let id = shared.next_request_id();
    let (send, receive) = oneshot::channel();
    lock(&shared.waiters).insert(id.clone(), send);
    let asked = answers::control_request(&id, answers::show_every_step());
    drop(shared.lines.send(asked));
    let shared = Arc::clone(shared);
    tokio::spawn(async move {
        let answered = match tokio::time::timeout(GUARD_TIMEOUT, receive).await {
            Ok(Ok(response)) => response["subtype"] == "success",
            // It stopped, and says so itself.
            Ok(Err(_)) => return,
            Err(_) => false,
        };
        if !answered {
            let outputs = shared.state(|state| state.unguarded(now_ms()));
            shared.emit(outputs);
        }
    });
}

/// The servers carry a token, so Claude Code reads them from a file of its own.
fn mcp_config(servers: &Value) -> std::io::Result<Option<PrivateFile>> {
    if servers.as_object().is_none_or(|servers| servers.is_empty()) {
        return Ok(None);
    }
    private_files::write_json(&json!({ "mcpServers": servers })).map(Some)
}

fn images_of(attachments: &[crate::engine::items::Attachment]) -> Vec<(String, String)> {
    attachments
        .iter()
        .filter_map(|attachment| {
            let mime = attachment.mime.as_deref()?;
            let data = attachment.data.as_deref()?;
            mime.starts_with("image/")
                .then(|| (mime.to_owned(), data.to_owned()))
        })
        .collect()
}

#[derive(Clone)]
pub struct ClaudeSession {
    shared: Arc<Shared>,
}

impl ClaudeSession {
    pub fn native_session(&self) -> Option<String> {
        self.shared
            .state(|state| state.native_session().map(str::to_owned))
    }

    pub fn open_turn(&self) -> Option<TurnId> {
        self.shared.state(|state| state.turn_open().cloned())
    }

    pub fn request_for_native(&self, native: &str) -> Option<RequestId> {
        self.shared.state(|state| state.request_for_native(native))
    }

    pub async fn running(&self) -> bool {
        self.shared.proc.lock().await.is_some()
    }

    pub async fn context_usage(&self) -> Option<Value> {
        if !self.running().await {
            return None;
        }
        let response = self
            .shared
            .control(json!({ "subtype": "get_context_usage" }), CONTROL_TIMEOUT)
            .await
            .ok()?;
        (response["subtype"].as_str() == Some("success")).then(|| response["response"].clone())
    }

    pub async fn stop_task(&self, task: &str) -> Result<(), String> {
        if !self.running().await {
            return Err("Claude Code isn't running for this chat.".into());
        }
        let response = self
            .shared
            .control(
                json!({ "subtype": "stop_task", "task_id": task }),
                CONTROL_TIMEOUT,
            )
            .await
            .map_err(|_| "Claude Code didn't answer.".to_string())?;
        match response["subtype"].as_str() {
            Some("success") => Ok(()),
            _ => Err(response["error"]
                .as_str()
                .unwrap_or("Claude Code couldn't stop that task.")
                .to_owned()),
        }
    }

    async fn shut(&self) {
        let proc = {
            let mut proc = self.shared.proc.lock().await;
            self.shared.lines.close();
            proc.take()
        };
        if let Some(proc) = proc {
            let reader = proc.reader;
            tokio::pin!(reader);
            if tokio::time::timeout(CLOSE_TIMEOUT, &mut reader)
                .await
                .is_err()
            {
                proc.control.kill().await;
                let _ = reader.await;
            }
        }
    }
}

impl EngineSession for ClaudeSession {
    fn start_turn(&mut self, input: TurnInput) -> BoxFuture<'_, Result<(), AdapterError>> {
        Box::pin(async move {
            if self.open_turn().is_some() {
                return Err(AdapterError::ThreadInUse);
            }
            ensure_process(&self.shared)
                .await
                .map_err(|error| AdapterError::TurnStart {
                    refused_before_prompt: true,
                    message: error.to_string(),
                })?;
            let outputs = self
                .shared
                .state(|state| state.begin_turn(&input, now_ms()));
            self.shared.emit(outputs);
            let frame = answers::user_message(&input.text, &images_of(&input.attachments));
            if let Err(error) = self.shared.lines.send(&frame).await {
                let outputs = self
                    .shared
                    .state(|state| state.failed_to_send(&error, now_ms()));
                self.shared.emit(outputs);
                return Err(AdapterError::TurnStart {
                    refused_before_prompt: true,
                    message: error,
                });
            }
            self.shared.state(State::mark_wrote);
            Ok(())
        })
    }

    fn steer(&mut self, input: SteerInput) -> BoxFuture<'_, Result<(), SteerError>> {
        Box::pin(async move {
            let (open, sender) = self.shared.state(|state| {
                (
                    state.turn_open().cloned(),
                    state.turn_sender().map(str::to_owned),
                )
            });
            let Some(open) = open.filter(|turn| *turn == input.turn) else {
                return Err(SteerError::NotActive);
            };
            let _ = open;
            if !may_steer_or_stop(sender.as_deref().unwrap_or(""), &input.sender) {
                return Err(SteerError::Declined(
                    "Only the person who sent this turn can steer it.".into(),
                ));
            }
            if is_agent_command(&input.text) {
                return Err(SteerError::Declined(
                    "A command needs a turn of its own.".into(),
                ));
            }
            let frame = answers::steer_message(
                &input.text,
                &images_of(&input.attachments),
                &input.client_message_id,
            );
            self.shared
                .lines
                .send(&frame)
                .await
                .map_err(|_| SteerError::NotActive)?;
            let outputs = self.shared.state(|state| {
                state.steered(
                    &input.text,
                    &input.attachments,
                    &input.sender,
                    &input.client_message_id,
                    now_ms(),
                )
            });
            self.shared.emit(outputs);
            Ok(())
        })
    }

    fn interrupt(&mut self, turn: TurnId) -> BoxFuture<'_, Result<(), InterruptError>> {
        Box::pin(async move {
            if self.open_turn().as_ref() != Some(&turn) {
                return Err(InterruptError::NotActive);
            }
            self.shared.state(|state| state.set_stop(Stop::Interrupt));
            match self
                .shared
                .control(
                    json!({ "subtype": "interrupt" }),
                    self.shared.interrupt_timeout,
                )
                .await
            {
                Ok(_) => Ok(()),
                Err(InterruptError::Timeout) => {
                    let outputs = self
                        .shared
                        .state(|state| state.interrupt_unanswered(now_ms()));
                    self.shared.emit(outputs);
                    Err(InterruptError::Timeout)
                }
                Err(InterruptError::NotActive) => Ok(()),
                Err(other) => Err(other),
            }
        })
    }

    fn force_stop(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.shared.state(|state| state.set_stop(Stop::Force));
            let control = {
                let proc = self.shared.proc.lock().await;
                self.shared.lines.abandon();
                proc.as_ref().map(|proc| Arc::clone(&proc.control))
            };
            if let Some(control) = control {
                control.kill().await;
            }
        })
    }

    fn answer_by<'a>(
        &'a self,
        request: RequestId,
        answer: RequestAnswer,
        by: &'a str,
    ) -> BoxFuture<'a, Result<(), AdapterError>> {
        Box::pin(async move {
            let effects = self
                .shared
                .state(|state| state.answer(&request, answer, by, now_ms()))
                .map_err(|_| AdapterError::UnknownRequest(request))?;
            let mut writes = Vec::new();
            let mut rest = Vec::new();
            for effect in effects {
                match effect {
                    Effect::Write(line) => writes.push(line),
                    other => rest.push(other),
                }
            }
            for line in writes {
                self.shared
                    .lines
                    .send(line)
                    .await
                    .map_err(AdapterError::Transport)?;
            }
            run_effects(&self.shared, rest);
            Ok(())
        })
    }

    fn rollback(
        &mut self,
        target: RollbackTarget,
    ) -> BoxFuture<'_, Result<Snapshot, AdapterError>> {
        Box::pin(async move {
            if self.open_turn().is_some() {
                return Err(AdapterError::ThreadInUse);
            }
            let Some(session) = self.native_session() else {
                return Err(AdapterError::Rollback(
                    "this thread has no engine session yet".into(),
                ));
            };
            self.shut().await;
            let at = match &target {
                RollbackTarget::ThreadStart => None,
                RollbackTarget::BeforeTurn { native_message, .. } => native_message.clone(),
            };
            let native = match at.clone() {
                Some(at) => {
                    lock(&self.shared.launch).resume = Some(Resume {
                        session: session.clone(),
                        at: Some(at.clone()),
                        fork: false,
                    });
                    Some(NativeSession {
                        session_id: session,
                        last_turn: None,
                        last_message: Some(at),
                        fork: false,
                    })
                }
                None => {
                    let thread = {
                        let mut launch = lock(&self.shared.launch);
                        launch.resume = None;
                        launch.open.thread.clone()
                    };
                    self.shared.state(|state| {
                        *state = State::new(thread, None);
                        state.set_pictures(crate::engine::pictures::folder());
                    });
                    None
                }
            };
            Ok(Snapshot {
                native,
                native_turns: Vec::new(),
                items: Vec::new(),
            })
        })
    }

    fn fork(&mut self, input: ForkInput) -> BoxFuture<'_, Result<NativeSession, AdapterError>> {
        Box::pin(async move {
            let Some(session) = self.native_session() else {
                return Err(AdapterError::Unsupported(
                    "fork a thread with no engine session",
                ));
            };
            Ok(NativeSession {
                session_id: session,
                last_turn: input.at.map(|turn| turn.0),
                last_message: input.native_turn,
                fork: true,
            })
        })
    }

    fn background_pending(&self) -> u32 {
        self.shared.state(|state| state.background())
    }

    fn close(self: Box<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            self.shut().await;
        })
    }
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod launch_tests;
