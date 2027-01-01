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

use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::engine::bot_lockdown::{verify_reported_tools, BotLockdownConfig};
use crate::engine::gate::SharedGate;
use crate::engine::guard;
use crate::engine::harness::{
    AdapterError, EngineSession, ForkInput, InterruptError, NativeSession, OpenSession,
    RequestAnswer, RollbackTarget, Snapshot, SteerError, SteerInput, TurnInput,
};
use crate::engine::ids::{RequestId, TurnId};
use crate::engine::lock;
use crate::engine::output::{
    Disposition, EngineOutput, Failure, FailureClass, OutputSink, TerminalOutcome, TurnTerminal,
};
use crate::engine::private_files::{self, PrivateFile};
use crate::engine::process::{NoAnswer, Observer, Output, Process, Setup};
use crate::engine::turn_book::Stop;
use misty_core::clock::now_ms;

use args::Resume;
use translate::{Effect, State};
use worktrees::Worktrees;

pub const CONTROL_TIMEOUT: Duration = Duration::from_secs(10);
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long Claude Code may take to say that it will show its steps. It answers once it has started.
const GUARD_TIMEOUT: Duration = Duration::from_secs(60);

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

/// Where Claude Code keeps the steps of a session. They are only read.
fn steps_folder(
    input: &OpenSession,
    bot: Option<&BotLockdownConfig>,
    session: &str,
) -> Option<PathBuf> {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    if !session.chars().all(is_plain) {
        return None;
    }
    Some(own_folder(input, bot)?.join("tasks").join(session))
}

struct Launch {
    open: OpenSession,
    resume: Option<Resume>,
}

struct Shared {
    out: OutputSink,
    gate: SharedGate,
    observer: Option<Observer>,
    reported: Vec<String>,
    interrupt_timeout: Duration,
    bot_lockdown: Option<BotLockdownConfig>,
    state: Mutex<State>,
    launch: Mutex<Launch>,
    /// Keeps the file with Claude Code's MCP servers for as long as it runs.
    process: Process<Option<PrivateFile>>,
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
        format!("req_{}", self.process.next_id())
    }

    /// Sends a request now. What comes back waits for its answer.
    fn control(
        &self,
        request: Value,
        wait: Duration,
    ) -> impl Future<Output = Result<Value, NoAnswer>> + Send + 'static {
        let id = self.next_request_id();
        let request = answers::control_request(&id, request);
        self.process.ask(&id, request, wait)
    }
}

fn run_effects(shared: &Arc<Shared>, effects: Vec<Effect>) {
    for effect in effects {
        match effect {
            Effect::Out(output) => (shared.out)(output),
            Effect::Write(line) => drop(shared.process.lines.send(line)),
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
                shared.process.answer(&request_id, response);
            }
            Effect::Granted(grant) => shared.gate.granted(grant),
            // Only what the program says asks for these, and its reader sees to them.
            Effect::Tail(_) | Effect::Read(_) | Effect::Kill => {}
        }
    }
}

async fn read_output(shared: Arc<Shared>, mut output: Output) {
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
        let value = tokio::select! {
            value = output.json(shared.observer.as_ref()) => match value {
                Some(value) => value,
                None => break,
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
                    output.kill().await;
                    let (thread_id, open_turn) = {
                        let thread_id = lock(&shared.launch).open.thread.clone();
                        let open_turn = shared.state(|state| state.book.turn_open().cloned());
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
                drop(
                    shared
                        .process
                        .lines
                        .send(answers::control_request(&id, news)),
                );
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
            output.kill().await;
        }
    }
    if shared.process.ended(output).await.is_none() {
        return;
    }
    let outputs = shared.state(|state| {
        let outputs = state.process_ended(now_ms());
        state.reset_process();
        outputs
    });
    shared.emit(outputs);
}

async fn ensure_process(shared: &Arc<Shared>) -> Result<(), AdapterError> {
    let Some(start) = shared.process.start().await else {
        return Ok(());
    };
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
    start
        .run(spec, mcp_config, |output| {
            let outputs = shared.state(|state| {
                let outputs = state.work_lost(now_ms());
                state.reset_process();
                outputs
            });
            shared.emit(outputs);
            read_output(Arc::clone(shared), output)
        })
        .await
        .map_err(|error| AdapterError::Transport(error.to_string()))?;
    if shared.gate.guards() {
        show_steps(shared);
    }
    Ok(())
}

/// Asks Claude Code to show the guard every step. The message of the turn goes out right after it, and Claude Code
/// reads the two in order. The person is told when it doesn't agree.
fn show_steps(shared: &Arc<Shared>) {
    shared.state(State::watch_steps);
    let asked = shared.control(answers::show_every_step(), GUARD_TIMEOUT);
    let shared = Arc::clone(shared);
    tokio::spawn(async move {
        let answered = match asked.await {
            Ok(response) => response["subtype"] == "success",
            Err(NoAnswer::Timeout) => false,
            // It stopped, and says so itself.
            Err(_) => return,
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
    pub fn open(
        setup: Setup,
        reported: Vec<String>,
        bot_lockdown: Option<BotLockdownConfig>,
        input: OpenSession,
        out: OutputSink,
    ) -> Self {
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
        let steps = native.and_then(|native| steps_folder(&input, bot_lockdown.as_ref(), &native));
        if let Some(folder) = steps {
            state.keep_steps(steps::Steps::saved_in(&folder));
        }
        let shared = Arc::new(Shared {
            out,
            gate: setup.gate,
            observer: setup.observer,
            reported,
            interrupt_timeout: setup.interrupt_timeout,
            bot_lockdown,
            state: Mutex::new(state),
            launch: Mutex::new(Launch {
                open: input,
                resume,
            }),
            process: Process::new("Claude Code", setup.spawner, CLOSE_TIMEOUT),
        });
        Self { shared }
    }

    pub fn native_session(&self) -> Option<String> {
        self.shared
            .state(|state| state.native_session().map(str::to_owned))
    }

    pub fn open_turn(&self) -> Option<TurnId> {
        self.shared.state(|state| state.book.turn_open().cloned())
    }

    pub async fn running(&self) -> bool {
        self.shared.process.is_running().await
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
            if let Err(error) = self.shared.process.lines.send(&frame).await {
                let outputs = self
                    .shared
                    .state(|state| state.failed_to_send(&error, now_ms()));
                self.shared.emit(outputs);
                return Err(AdapterError::TurnStart {
                    refused_before_prompt: true,
                    message: error,
                });
            }
            Ok(())
        })
    }

    fn steer(&mut self, input: SteerInput) -> BoxFuture<'_, Result<(), SteerError>> {
        Box::pin(async move {
            self.shared.state(|state| {
                let (turn, text) = (&input.turn, &input.text);
                state.book.may_steer(turn, text, &input.sender)
            })?;
            let frame = answers::steer_message(
                &input.text,
                &images_of(&input.attachments),
                &input.client_message_id,
            );
            self.shared
                .process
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
            self.shared
                .state(|state| state.book.set_stop(Stop::Interrupt));
            let request = json!({ "subtype": "interrupt" });
            let wait = self.shared.interrupt_timeout;
            match self.shared.control(request, wait).await {
                Ok(_) | Err(NoAnswer::Ended) => Ok(()),
                Err(NoAnswer::NotSent(error)) => Err(InterruptError::Transport(error)),
                Err(NoAnswer::Timeout) => {
                    let outputs = self
                        .shared
                        .state(|state| state.book.interrupt_unanswered(now_ms()));
                    self.shared.emit(outputs);
                    Err(InterruptError::Timeout)
                }
            }
        })
    }

    fn force_stop(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.shared.state(|state| state.book.set_stop(Stop::Force));
            self.shared.process.kill().await;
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
            let (said, rest): (Vec<_>, Vec<_>) = effects
                .into_iter()
                .partition(|effect| matches!(effect, Effect::Write(_)));
            for effect in said {
                if let Effect::Write(line) = effect {
                    let sent = self.shared.process.lines.send(line).await;
                    sent.map_err(AdapterError::Transport)?;
                }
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
            self.shared.process.close().await;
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
            self.shared.process.close().await;
        })
    }
}

#[cfg(test)]
#[path = "launch_tests.rs"]
mod launch_tests;
