use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::Duration;

use crate::engine::harness::{RequestAnswer, TurnInput};
use crate::engine::approvals::{same_owner, Grant};
use crate::engine::gate::{Gate, GateAsk, GateVerdict};
use crate::engine::hosted::{self, Call, Driver, Hooks, HostedSpec};
use crate::engine::items::{Attachment, ItemBody};
use crate::engine::output::{EngineOutput, TerminalOutcome};
use crate::engine::transport::{CommandSpec, ProcessControl, Spawned, Spawner};
use crate::engine::turn_runner::Waker;
use crate::engine::RequestId;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures_util::future::BoxFuture;
use misty_core::project::run_log::{self, RunLog};
use misty_core::project::run_snapshots;
use misty_core::protocol::{
    EngineInfo, HostError, HostEvent, ProcessExit, Reply, RunNote, RunState,
};
use tokio::sync::{oneshot, watch};

use crate::host::clients::Clients;
use crate::host::runs::journal::RunJournal;
use crate::host::runs::processes::{Processes, SpawnRequest};
use crate::host::runs::run_table::Runs;

#[cfg(not(test))]
const VERDICT_WAIT: Duration = Duration::from_secs(60);
#[cfg(test)]
const VERDICT_WAIT: Duration = Duration::from_secs(5);
#[cfg(not(test))]
const ALONE_IDLE: Duration = Duration::from_secs(10 * 60);
#[cfg(test)]
const ALONE_IDLE: Duration = Duration::from_millis(400);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct SessionState {
    seq: u64,
    owner: Option<u64>,
    asks: HashMap<u64, oneshot::Sender<GateVerdict>>,
    waiting: BTreeSet<String>,
    wake: Option<String>,
    idle: u64,
    turn_from: Option<u64>,
    closed: bool,
}

struct Session {
    key: String,
    /// The conversation's own ID. The app's sessions have a longer key.
    conversation: String,
    run_id: String,
    account: String,
    engine: String,
    folder: PathBuf,
    driver: OnceLock<Arc<dyn Driver>>,
    journal: Option<Arc<RunJournal>>,
    state: Mutex<SessionState>,
}

impl Session {
    fn driver(&self) -> Result<Arc<dyn Driver>, HostError> {
        self.driver
            .get()
            .cloned()
            .ok_or_else(|| HostError::NotFound(format!("engine session {}", self.key)))
    }

    fn info(&self) -> EngineInfo {
        let state = lock(&self.state);
        let driver = self.driver.get();
        EngineInfo {
            session: self.key.clone(),
            run_id: self.run_id.clone(),
            account: self.account.clone(),
            engine: self.engine.clone(),
            folder: Some(self.folder.clone()),
            open_turn: driver
                .and_then(|driver| driver.open_turn())
                .map(|turn| turn.as_str().to_owned()),
            native_session: driver.and_then(|driver| driver.native_session()),
            seq: state.seq,
            turn_from: state
                .turn_from
                .map_or(state.seq, |from| from.saturating_sub(1)),
            request: self
                .journal
                .as_ref()
                .and_then(|journal| journal.meta().request),
            waiting: state.waiting.iter().cloned().collect(),
        }
    }
}

pub(crate) struct Engines {
    clients: Arc<Clients>,
    runs: Arc<Runs>,
    processes: Arc<Processes>,
    runtime: tokio::runtime::Handle,
    map: Mutex<HashMap<String, Arc<Session>>>,
    next: AtomicU64,
    me: Weak<Engines>,
    /// What runs do to files, for the owner's other devices.
    log: Arc<RunLog>,
}

pub(crate) struct OpenRequest {
    pub session: String,
    pub run_id: String,
    pub account: String,
    pub spec: String,
    pub grants: Vec<(PathBuf, bool)>,
    pub wake: bool,
}

/// Which session one of the owner's devices means.
pub(crate) struct Meant<'a> {
    /// Its key, or the ID of its conversation.
    pub session: Option<&'a str>,
    pub run_id: Option<&'a str>,
    /// What is being answered, if anything.
    pub request: Option<&'a str>,
    pub by: &'a str,
}

struct HostControl {
    processes: Arc<Processes>,
    key: String,
    exit: watch::Receiver<Option<ProcessExit>>,
}

async fn exit_code(mut exit: watch::Receiver<Option<ProcessExit>>) -> Option<i32> {
    loop {
        if let Some(exit) = *exit.borrow_and_update() {
            return exit.code;
        }
        if exit.changed().await.is_err() {
            return None;
        }
    }
}

impl ProcessControl for HostControl {
    fn kill(&self) -> BoxFuture<'static, ()> {
        let _ = self.processes.kill(&self.key);
        let exit = self.exit.clone();
        Box::pin(async move {
            exit_code(exit).await;
        })
    }

    fn wait(&self) -> BoxFuture<'static, Option<i32>> {
        let gone = self.processes.exit_of(&self.key);
        let exit = self.exit.clone();
        Box::pin(async move {
            match gone {
                Some(exit) => exit.code,
                None => exit_code(exit).await,
            }
        })
    }
}

struct HostSpawner {
    processes: Arc<Processes>,
    run_id: String,
    account: String,
    grants: Vec<(PathBuf, bool)>,
    next: Arc<AtomicU64>,
    runtime: tokio::runtime::Handle,
}

fn text(value: &std::ffi::OsStr) -> String {
    value.to_string_lossy().into_owned()
}

pub(crate) fn host_spec(spec: &CommandSpec) -> misty_core::protocol::CommandSpec {
    misty_core::protocol::CommandSpec {
        program: text(spec.program.as_os_str()),
        args: spec.args.iter().map(|arg| text(arg)).collect(),
        env: spec
            .env
            .iter()
            .map(|(key, value)| (text(key), Some(text(value))))
            .collect(),
        cwd: Some(spec.cwd.clone()),
        process_group: true,
        windows_hide_console: true,
        windows_kill_on_close: true,
    }
}

impl Spawner for HostSpawner {
    fn spawn(&self, spec: CommandSpec) -> BoxFuture<'static, std::io::Result<Spawned>> {
        let request = SpawnRequest {
            process: format!(
                "host.{}.{}",
                self.next.fetch_add(1, Ordering::Relaxed),
                self.run_id
            ),
            run_id: self.run_id.clone(),
            account: self.account.clone(),
            spec: host_spec(&spec),
            stdin: misty_core::protocol::StdinMode::Piped,
            grants: self.grants.clone(),
        };
        let processes = self.processes.clone();
        let runtime = self.runtime.clone();
        Box::pin(async move {
            let _entered = runtime.enter();
            let local = processes
                .spawn_local(request)
                .map_err(|error| match error {
                    HostError::NotFound(why) => {
                        std::io::Error::new(std::io::ErrorKind::NotFound, why)
                    }
                    other => std::io::Error::other(other.to_string()),
                })?;
            Ok(Spawned {
                stdin: Box::new(local.stdin),
                stdout: Box::new(local.stdout),
                control: Arc::new(HostControl {
                    processes,
                    key: local.key,
                    exit: local.exit,
                }),
            })
        })
    }
}

/// For a call that uses no tools.
struct RefuseEverything;

impl Gate for RefuseEverything {
    fn decide(&self, _ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
        Box::pin(async { GateVerdict::Deny("Nothing may be used here.".to_owned()) })
    }
}

struct HostGate {
    engines: Weak<Engines>,
    session: Arc<OnceLock<Weak<Session>>>,
}

impl Gate for HostGate {
    fn decide(&self, ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
        let engines = self.engines.upgrade();
        let session = self.session.get().and_then(Weak::upgrade);
        Box::pin(async move {
            let (Some(engines), Some(session)) = (engines, session) else {
                return GateVerdict::Ask;
            };
            engines.ask_owner(&session, &ask).await
        })
    }

    fn granted(&self, grant: Grant) {
        let (Some(engines), Some(session)) = (
            self.engines.upgrade(),
            self.session.get().and_then(Weak::upgrade),
        ) else {
            return;
        };
        if let Ok(grant) = serde_json::to_string(&grant) {
            let event = HostEvent::EngineGranted {
                session: session.key.clone(),
                grant,
            };
            engines.to_owner(&session, event.clone());
            engines.clients.broadcast_sinks(event);
        }
    }
}

fn reply_json<T: serde::Serialize>(value: &T) -> Result<Reply, HostError> {
    serde_json::to_string(value)
        .map(Reply::Engine)
        .map_err(|error| HostError::Failed(error.to_string()))
}

fn parse<T: serde::de::DeserializeOwned>(raw: &str, what: &str) -> Result<T, HostError> {
    serde_json::from_str(raw)
        .map_err(|error| HostError::Denied(format!("that isn't {what}: {error}")))
}

/// Reads the pictures of a message. Their contents aren't in the message itself, so no record of it holds them.
#[allow(
    clippy::disallowed_methods,
    reason = "the app and the message queue name only pictures the person attached"
)]
fn load_images(attachments: &mut [Attachment], folder: &Path) -> Result<(), HostError> {
    for attachment in attachments {
        let image = attachment
            .mime
            .as_deref()
            .is_some_and(|mime| mime.starts_with("image/"));
        let Some(path) = attachment.path.as_deref().filter(|_| image) else {
            continue;
        };
        attachment.data = if let Some(url) = path.strip_prefix("data:") {
            url.split_once(',').map(|(_, data)| data.to_owned())
        } else {
            let path = folder.join(path.trim_start_matches("file://"));
            let bytes = std::fs::read(path).map_err(|error| {
                HostError::Failed(format!("{} can't be read: {error}", attachment.name))
            })?;
            Some(STANDARD.encode(bytes))
        };
    }
    Ok(())
}

impl Engines {
    pub(crate) fn new(
        clients: Arc<Clients>,
        runs: Arc<Runs>,
        processes: Arc<Processes>,
        runtime: tokio::runtime::Handle,
    ) -> Arc<Self> {
        let log = {
            let (stores, owns) = (runs.clone(), runs.clone());
            RunLog::new(
                move || {
                    let apps = misty_core::protocol::paths::misty_root();
                    let mut all = vec![stores.journal().snapshots()];
                    all.extend(apps.iter().flat_map(|root| run_snapshots::stores_in(root)));
                    all
                },
                move |account| owns.journal().knows_account(account),
            )
        };
        run_log::serve(&log);
        Arc::new_cyclic(|me| Self {
            log,
            clients,
            runs,
            processes,
            runtime,
            map: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
            me: me.clone(),
        })
    }

    fn get(&self, key: &str) -> Result<Arc<Session>, HostError> {
        lock(&self.map)
            .get(key)
            .cloned()
            .ok_or_else(|| HostError::NotFound(format!("engine session {key}")))
    }

    /// The key of the session that is meant. Other devices only know the conversation of a session the app opened, and
    /// that finds nobody else's. A conversation can have an idle session next to the one that works.
    pub(crate) fn find(&self, meant: &Meant<'_>) -> Option<String> {
        lock(&self.map)
            .values()
            .filter_map(|session| {
                let exact = meant.session.is_none_or(|named| named == session.key);
                let own = meant.session == Some(session.conversation.as_str())
                    && same_owner(&session.account, meant.by);
                if !exact && !own {
                    return None;
                }
                let info = session.info();
                let open = info.open_turn.as_deref();
                // An agent that goes on by itself names its turn after the run, as in `run-1+1`.
                let runs = |run: &str| {
                    run == info.run_id
                        || open
                            .is_some_and(|turn| turn == run || turn.split('+').next() == Some(run))
                };
                if !meant.run_id.is_none_or(runs) {
                    return None;
                }
                let asks = meant
                    .request
                    .is_some_and(|request| info.waiting.iter().any(|waiting| waiting == request));
                Some(((asks, open.is_some(), exact), info.session))
            })
            .max_by_key(|(fit, _)| *fit)
            .map(|(_, key)| key)
    }

    pub(crate) fn session_info(&self, key: &str) -> Option<EngineInfo> {
        lock(&self.map).get(key).map(|session| session.info())
    }

    #[cfg(unix)]
    pub(crate) fn count(&self) -> usize {
        lock(&self.map).len()
    }

    #[cfg(unix)]
    pub(crate) fn busy(&self) -> bool {
        lock(&self.map).values().any(|session| {
            session
                .driver
                .get()
                .is_some_and(|driver| driver.open_turn().is_some())
                || !lock(&session.state).waiting.is_empty()
        })
    }

    // A paired PTY needs only active personal roots. Avoid inspecting drivers,
    // prompts and journals when authorizing its output stream.
    pub(crate) fn personal_folders(&self, account: &str) -> Vec<PathBuf> {
        lock(&self.map)
            .values()
            .filter(|session| session.account == account)
            .map(|session| session.folder.clone())
            .collect()
    }

    /// Every open session of a conversation, whoever started it.
    pub(crate) fn of_conversation(&self, conversation: &str) -> Vec<EngineInfo> {
        lock(&self.map)
            .values()
            .filter(|session| session.conversation == conversation)
            .map(|session| session.info())
            .collect()
    }

    pub(crate) fn list(&self) -> Vec<EngineInfo> {
        lock(&self.map)
            .values()
            .map(|session| session.info())
            .collect()
    }

    fn to_owner(&self, session: &Session, event: HostEvent) -> bool {
        let owner = lock(&session.state).owner;
        owner.is_some_and(|owner| self.clients.send(owner, event))
    }

    async fn ask_owner(&self, session: &Arc<Session>, ask: &GateAsk) -> GateVerdict {
        let Ok(gate) = serde_json::to_string(ask) else {
            return GateVerdict::Ask;
        };
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (answer, answered) = oneshot::channel();
        let owner = {
            let mut state = lock(&session.state);
            let Some(owner) = state.owner else {
                return GateVerdict::Ask;
            };
            state.asks.insert(id, answer);
            owner
        };
        let gate_event = HostEvent::EngineGate {
            session: session.key.clone(),
            ask: id,
            gate,
        };
        self.clients.broadcast_sinks(gate_event.clone());
        let sent = self.clients.send(owner, gate_event);
        if !sent {
            lock(&session.state).asks.remove(&id);
            return GateVerdict::Ask;
        }
        match tokio::time::timeout(VERDICT_WAIT, answered).await {
            Ok(Ok(verdict)) => verdict,
            _ => {
                lock(&session.state).asks.remove(&id);
                GateVerdict::Ask
            }
        }
    }

    fn sink(&self, session: Arc<OnceLock<Weak<Session>>>) -> crate::engine::OutputSink {
        let engines = self.me.clone();
        Arc::new(move |output: EngineOutput| {
            let (Some(engines), Some(session)) =
                (engines.upgrade(), session.get().and_then(Weak::upgrade))
            else {
                return;
            };
            engines.on_output(&session, output);
        })
    }

    fn on_output(&self, session: &Arc<Session>, output: EngineOutput) {
        let Ok(raw) = serde_json::to_string(&output) else {
            return;
        };
        record_engine_output(&self.log, &session.folder, &output);
        if let EngineOutput::Terminal(end) = &output {
            let (store, run) = (self.runs.journal().snapshots(), end.turn_id.to_string());
            self.runtime
                .spawn_blocking(move || run_snapshots::finish_record(&store, &run));
        }
        let (seq, owner, waiting_changed, idle) = {
            let mut state = lock(&session.state);
            state.seq += 1;
            if state.turn_from.is_none() {
                state.turn_from = Some(state.seq);
            }
            let before = !state.waiting.is_empty();
            if let EngineOutput::ItemUpserted(item) = &output {
                if let Some(request) = item.body.request_id() {
                    if item.status.is_terminal() {
                        state.waiting.remove(request.as_str());
                    } else {
                        state.waiting.insert(request.as_str().to_owned());
                    }
                }
            }
            if matches!(output, EngineOutput::Terminal(_)) {
                state.waiting.clear();
                state.idle += 1;
                state.turn_from = None;
            }
            let after = !state.waiting.is_empty();
            (
                state.seq,
                state.owner,
                (before != after).then_some(after),
                state.idle,
            )
        };
        if let Some(journal) = session.journal.as_ref() {
            journal.append_output(seq, &raw, matches!(output, EngineOutput::ItemDelta(_)));
        }
        if let Some(waiting) = waiting_changed {
            let _ = self.runs.note(&session.run_id, RunNote::Waiting(waiting));
        }
        if let EngineOutput::SessionUpdated(record) = &output {
            if let Some(native) = record.native_session_id.as_deref() {
                if session
                    .journal
                    .as_ref()
                    .is_none_or(|journal| journal.meta().session_id.as_deref() != Some(native))
                {
                    let _ = self
                        .runs
                        .note(&session.run_id, RunNote::SessionId(native.to_owned()));
                }
            }
        }
        let output_event = HostEvent::EngineOutput {
            session: session.key.clone(),
            seq,
            output: raw,
        };
        self.clients.broadcast_sinks(output_event.clone());
        let delivered = owner.is_some_and(|owner| self.clients.send(owner, output_event));
        if let EngineOutput::Terminal(terminal) = &output {
            if !delivered {
                self.turn_ended_alone(session, &terminal.outcome);
                self.close_when_idle(session, idle);
            }
        }
    }

    fn turn_ended_alone(&self, session: &Session, outcome: &TerminalOutcome) {
        let Some(meta) = session.journal.as_ref().map(|journal| journal.meta()) else {
            return;
        };
        let failed = matches!(outcome, TerminalOutcome::Failed { .. });
        self.runs
            .notices()
            .turn_ended(&meta, failed, self.clients.apps() > 0);
    }

    fn close_when_idle(&self, session: &Arc<Session>, idle: u64) {
        let engines = self.me.clone();
        let session = Arc::downgrade(session);
        self.runtime.spawn(async move {
            tokio::time::sleep(ALONE_IDLE).await;
            let (Some(engines), Some(session)) = (engines.upgrade(), session.upgrade()) else {
                return;
            };
            let still = {
                let state = lock(&session.state);
                state.owner.is_none() && state.idle == idle && !state.closed
            };
            let quiet = session
                .driver
                .get()
                .is_some_and(|driver| driver.open_turn().is_none());
            if still && quiet {
                let _ = engines
                    .runs
                    .note(&session.run_id, RunNote::State(RunState::Exited));
                engines.close_session(&session).await;
            }
        });
    }

    fn waker(&self, session: Arc<OnceLock<Weak<Session>>>) -> Waker {
        let engines = self.me.clone();
        Arc::new(move |wake| {
            let (Some(engines), Some(session)) =
                (engines.upgrade(), session.get().and_then(Weak::upgrade))
            else {
                return;
            };
            let Ok(raw) = serde_json::to_string(&wake) else {
                return;
            };
            let delivered = engines.to_owner(
                &session,
                HostEvent::EngineWake {
                    session: session.key.clone(),
                    wake: raw.clone(),
                },
            );
            if !delivered {
                lock(&session.state).wake = Some(raw);
            }
        })
    }

    pub(crate) fn open(&self, client: u64, request: OpenRequest) -> Result<Reply, HostError> {
        if request.session.is_empty() || request.session.len() > 512 {
            return Err(HostError::Denied("that isn't an engine session".into()));
        }
        let spec: HostedSpec = parse(&request.spec, "an engine session")?;
        if lock(&self.map).contains_key(&request.session) {
            return Err(HostError::Denied(format!(
                "engine session {} is already open",
                request.session
            )));
        }
        let journal = self.runs.journal().open(&request.run_id, &request.account);
        if let Some(journal) = &journal {
            journal.update(|meta| {
                meta.conversation = Some(request.session.clone());
                meta.folder = Some(spec.folder.clone());
                meta.engine
                    .get_or_insert_with(|| spec.engine.id().to_owned());
            });
        }
        let slot: Arc<OnceLock<Weak<Session>>> = Arc::new(OnceLock::new());
        let session = Arc::new(Session {
            key: request.session.clone(),
            conversation: spec.thread.to_string(),
            run_id: request.run_id.clone(),
            account: request.account.clone(),
            engine: spec.engine.id().to_owned(),
            folder: spec.folder.clone(),
            driver: OnceLock::new(),
            journal,
            state: Mutex::new(SessionState {
                owner: Some(client),
                ..SessionState::default()
            }),
        });
        let _ = slot.set(Arc::downgrade(&session));
        let engines = self.me.clone();
        let frames_slot = Arc::clone(&slot);
        let frames: hosted::FrameSink = Arc::new(move |frame| {
            let (Some(engines), Some(session)) =
                (engines.upgrade(), frames_slot.get().and_then(Weak::upgrade))
            else {
                return;
            };
            engines.to_owner(
                &session,
                HostEvent::EngineFrame {
                    session: session.key.clone(),
                    frame: frame.to_string(),
                },
            );
        });
        let _entered = self.runtime.enter();
        let driver = hosted::open(
            &spec,
            Hooks {
                spawner: Arc::new(HostSpawner {
                    processes: self.processes.clone(),
                    run_id: request.run_id.clone(),
                    account: request.account.clone(),
                    grants: request.grants,
                    next: Arc::new(AtomicU64::new(1)),
                    runtime: self.runtime.clone(),
                }),
                gate: Arc::new(HostGate {
                    engines: self.me.clone(),
                    session: Arc::clone(&slot),
                }),
                frames: Some(frames),
                out: self.sink(Arc::clone(&slot)),
                waker: request.wake.then(|| self.waker(Arc::clone(&slot))),
            },
        );
        let _ = session.driver.set(driver);
        lock(&self.map).insert(request.session.clone(), session.clone());
        tracing::info!(
            event = "host.engine.open",
            session = %request.session,
            engine = %session.engine,
            "an engine session opened"
        );
        Ok(Reply::Engine(serde_json::json!({ "seq": 0 }).to_string()))
    }

    /// Asks an agent CLI one thing and waits for its answer, with the tokens it took. This is no conversation: it has
    /// no journal, notice or snapshot, no device can see it, and whatever it asks permission for is refused.
    pub(crate) async fn ask_once(
        &self,
        spec: HostedSpec,
        text: String,
        longest: Duration,
    ) -> Result<(String, u64), String> {
        let turn = spec.thread.to_string();
        let (heard, mut hears) = tokio::sync::mpsc::unbounded_channel();
        let driver = {
            let _entered = self.runtime.enter();
            hosted::open(
                &spec,
                Hooks {
                    spawner: Arc::new(HostSpawner {
                        processes: self.processes.clone(),
                        run_id: turn.clone(),
                        account: String::new(),
                        grants: vec![(spec.folder.clone(), true)],
                        next: Arc::new(AtomicU64::new(1)),
                        runtime: self.runtime.clone(),
                    }),
                    gate: Arc::new(RefuseEverything),
                    frames: None,
                    out: Arc::new(move |output| {
                        let _ = heard.send(output);
                    }),
                    waker: None,
                },
            )
        };
        let input = TurnInput {
            turn: crate::engine::TurnId::from(turn.as_str()),
            text,
            attachments: Vec::new(),
            sender: String::new(),
            intent: crate::engine::items::InputIntent::TurnStart,
        };
        let answered = tokio::time::timeout(longest, async {
            driver.send(input, turn.clone()).await?;
            let (mut answer, mut tokens) = (String::new(), 0);
            while let Some(output) = hears.recv().await {
                match output {
                    EngineOutput::UsageUpdated(usage) => {
                        tokens = tokens.max(usage.thread_total.unwrap_or(usage.total));
                    }
                    EngineOutput::ItemUpserted(item) => match item.body {
                        ItemBody::AssistantMessage { text, .. } => answer = text,
                        ItemBody::ApprovalRequest { .. } | ItemBody::InputRequest { .. } => {
                            return Err("the agent stopped to ask something".to_owned());
                        }
                        _ => {}
                    },
                    EngineOutput::Terminal(end) => {
                        return match end.outcome {
                            TerminalOutcome::Completed => Ok((answer, tokens)),
                            // Its words may quote what it read, and this ends up in a log.
                            TerminalOutcome::Failed { failure } => {
                                Err(format!("the agent failed ({:?})", failure.class))
                            }
                            _ => Err("the agent was stopped".to_owned()),
                        };
                    }
                    _ => {}
                }
            }
            Err("the agent closed before it answered".to_owned())
        })
        .await
        .unwrap_or_else(|_| Err("the agent took too long".to_owned()));
        driver.close().await;
        answered
    }

    pub(crate) fn send(
        &self,
        key: &str,
        run_id: String,
        input: &str,
        client_message_id: String,
        skills: Vec<(String, String)>,
    ) -> Result<BoxFuture<'static, Result<Reply, HostError>>, HostError> {
        let session = self.get(key)?;
        let driver = session.driver()?;
        let mut input: TurnInput = parse(input, "a turn")?;
        load_images(&mut input.attachments, &session.folder)?;
        driver.set_skills(skills);
        if !run_id.is_empty() && run_id != session.run_id {
            let _ = self.runs.note(&session.run_id, RunNote::Invocation(run_id));
        }
        // The app notes what a folder holds before the runs it starts. Nobody else does for these.
        let first = (!lock(&session.state).owner.is_some_and(|owner| {
            self.clients.is_open(owner)
                    // An open app makes its own record of a ticket's turn.
                    || (owner == crate::host::threads::RUNNER_CLIENT && self.clients.apps() > 0)
        }))
        .then(|| self.runs.journal().snapshots());
        Ok(Box::pin(async move {
            if let Some(store) = first {
                let (run, chat) = (input.turn.to_string(), session.key.clone());
                let (account, folder) = (session.account.clone(), session.folder.clone());
                let _ = tokio::task::spawn_blocking(move || {
                    run_snapshots::begin_record(&store, run, account, chat, &folder);
                })
                .await;
            }
            driver
                .send(input, client_message_id)
                .await
                .map_err(HostError::Failed)
                .and_then(|outcome| reply_json(&outcome))
        }))
    }

    pub(crate) fn stop(
        &self,
        key: &str,
        by: String,
        force: bool,
    ) -> Result<BoxFuture<'static, Result<Reply, HostError>>, HostError> {
        let driver = self.get(key)?.driver()?;
        Ok(Box::pin(async move {
            let outcome = if force {
                driver.force_stop(by).await
            } else {
                // Escalate to process-group force_stop if graceful stop times out!
                driver.stop(by, true).await
            };
            reply_json(&outcome)
        }))
    }

    /// Force-stops every active engine session immediately (used by `stop_all_bots()`).
    pub(crate) async fn force_stop_sessions(&self, sessions: &[String], by: &str) -> usize {
        let mut stopped = 0usize;
        for key in sessions {
            if let Ok(driver) = self.get(key).and_then(|s| s.driver()) {
                let outcome = driver.force_stop(by.to_owned()).await;
                if matches!(
                    outcome,
                    crate::engine::turn_runner::StopOutcome::ForceStopped
                        | crate::engine::turn_runner::StopOutcome::Interrupted
                ) {
                    stopped += 1;
                }
            }
        }
        stopped
    }

    pub(crate) fn answer(
        &self,
        key: &str,
        request: String,
        answer: &str,
        by: String,
    ) -> Result<BoxFuture<'static, Result<Reply, HostError>>, HostError> {
        let driver = self.get(key)?.driver()?;
        let answer: RequestAnswer = parse(answer, "an answer")?;
        Ok(Box::pin(async move {
            driver
                .answer(RequestId::from(request.as_str()), answer, by)
                .await
                .map(|()| Reply::Done)
                .map_err(HostError::Failed)
        }))
    }

    pub(crate) fn call(
        &self,
        key: &str,
        call: &str,
    ) -> Result<BoxFuture<'static, Result<Reply, HostError>>, HostError> {
        let driver = self.get(key)?.driver()?;
        let call: Call = parse(call, "an engine call")?;
        Ok(Box::pin(async move {
            driver
                .call(call)
                .await
                .map_err(HostError::Failed)
                .and_then(|value| reply_json(&value))
        }))
    }

    pub(crate) fn close(&self, key: &str) -> BoxFuture<'static, Result<Reply, HostError>> {
        let session = self.get(key);
        let engines = self.me.upgrade();
        Box::pin(async move {
            let (Ok(session), Some(engines)) = (session, engines) else {
                return Ok(Reply::Done);
            };
            engines.close_session(&session).await;
            Ok(Reply::Done)
        })
    }

    async fn close_session(&self, session: &Arc<Session>) {
        let (asks, owner) = {
            let mut state = lock(&session.state);
            if state.closed {
                return;
            }
            state.closed = true;
            (std::mem::take(&mut state.asks), state.owner)
        };
        for (_, answer) in asks {
            let _ = answer.send(GateVerdict::Ask);
        }
        {
            let mut map = lock(&self.map);
            if map
                .get(&session.key)
                .is_some_and(|kept| Arc::ptr_eq(kept, session))
            {
                map.remove(&session.key);
            }
        }
        if let Some(driver) = session.driver.get().cloned() {
            driver.close().await;
        }
        let closed_event = HostEvent::EngineClosed {
            session: session.key.clone(),
        };
        self.clients.broadcast_sinks(closed_event.clone());
        if let Some(owner) = owner {
            self.clients.send(owner, closed_event);
        }
        tracing::info!(event = "host.engine.close", session = %session.key, "an engine session closed");
    }

    pub(crate) fn attach(&self, client: u64, key: &str, since: u64) -> Result<Reply, HostError> {
        let session = self.get(key)?;
        let (seq, wake) = {
            let mut state = lock(&session.state);
            state.owner = Some(client);
            (state.seq, state.wake.take())
        };
        if let Some(journal) = &session.journal {
            for (seq, output) in journal.outputs_since(since) {
                self.clients.send_always(
                    client,
                    HostEvent::EngineOutput {
                        session: key.to_owned(),
                        seq,
                        output,
                    },
                );
            }
        }
        if let Some(wake) = wake {
            self.clients.send_always(
                client,
                HostEvent::EngineWake {
                    session: key.to_owned(),
                    wake,
                },
            );
        }
        Ok(Reply::Engine(serde_json::json!({ "seq": seq }).to_string()))
    }

    /// Leaves a session to itself. It then closes once it was idle for a while.
    pub(crate) fn leave(&self, key: &str) {
        if let Ok(session) = self.get(key) {
            lock(&session.state).owner = None;
        }
    }

    pub(crate) fn verdict(&self, key: &str, ask: u64, verdict: &str) -> Result<Reply, HostError> {
        let session = self.get(key)?;
        let verdict: GateVerdict = parse(verdict, "a verdict")?;
        if let Some(answer) = lock(&session.state).asks.remove(&ask) {
            let _ = answer.send(verdict);
        }
        Ok(Reply::Done)
    }

    pub(crate) fn set_waker(&self, key: &str, wake: bool) -> Result<Reply, HostError> {
        let session = self.get(key)?;
        let driver = session.driver()?;
        let slot: Arc<OnceLock<Weak<Session>>> = Arc::new(OnceLock::new());
        let _ = slot.set(Arc::downgrade(&session));
        driver.set_waker(wake.then(|| self.waker(slot)));
        if !wake {
            lock(&session.state).wake = None;
        }
        Ok(Reply::Done)
    }

    pub(crate) fn client_gone(&self, client: u64) {
        let sessions: Vec<Arc<Session>> = lock(&self.map).values().cloned().collect();
        for session in sessions {
            let (asks, idle) = {
                let mut state = lock(&session.state);
                if state.owner != Some(client) {
                    continue;
                }
                state.owner = None;
                (std::mem::take(&mut state.asks), state.idle)
            };
            for (_, answer) in asks {
                let _ = answer.send(GateVerdict::Ask);
            }
            let open = session
                .driver
                .get()
                .is_some_and(|driver| driver.open_turn().is_some());
            if !open {
                self.close_when_idle(&session, idle);
            }
        }
    }

    #[cfg(unix)]
    pub(crate) fn close_idle(&self) -> BoxFuture<'static, ()> {
        let idle: Vec<Arc<Session>> = lock(&self.map)
            .values()
            .filter(|session| {
                session
                    .driver
                    .get()
                    .is_none_or(|driver| driver.open_turn().is_none())
                    && lock(&session.state).waiting.is_empty()
            })
            .cloned()
            .collect();
        let engines = self.me.upgrade();
        Box::pin(async move {
            let Some(engines) = engines else {
                return;
            };
            for session in idle {
                engines.close_session(&session).await;
            }
        })
    }
}

#[cfg(all(test, unix))]
#[allow(
    clippy::disallowed_methods,
    reason = "the test writes a stand-in engine and reads what it answered in its own temporary folder"
)]
#[path = "engines_tests.rs"]
mod tests;

/// Adapts `EngineOutput` into `misty_core::project::run_log::RunLog::record_step` so
/// `misty-core` stays independent of `misty-agents`.
fn record_engine_output(
    log: &misty_core::project::run_log::RunLog,
    folder: &std::path::Path,
    output: &EngineOutput,
) {
    use crate::engine::items::{Item, ItemBody};
    use misty_core::project::run_log::{absolutize_value, canonical_folder};
    use serde_json::{json, Map, Value};

    const LONGEST_COMMAND: usize = 32 * 1024;
    const PATHS: [&str; 6] = [
        "kind",
        "file_path",
        "filePath",
        "notebook_path",
        "path",
        "locations",
    ];

    fn told(folder: &std::path::Path, item: &Item) -> Option<Value> {
        let mut told = match &item.body {
            ItemBody::FileChange { path, changes, .. } => {
                let changes: Vec<Value> = serde_json::to_value(changes)
                    .ok()?
                    .as_array()?
                    .iter()
                    .map(|change| {
                        let mut told =
                            json!({ "path": change["path"], "moveTo": change["moveTo"] });
                        absolutize_value(folder, &mut told["path"]);
                        absolutize_value(folder, &mut told["moveTo"]);
                        told
                    })
                    .collect();
                let mut path = json!(path);
                absolutize_value(folder, &mut path);
                json!({ "type": "file_change", "path": path, "changes": changes })
            }
            ItemBody::Command { command, .. } => {
                let mut end = command.len().min(LONGEST_COMMAND);
                while !command.is_char_boundary(end) {
                    end -= 1;
                }
                json!({ "type": "command", "command": command[..end] })
            }
            ItemBody::Tool {
                name,
                server: None,
                input: Value::Object(input),
                ..
            } => {
                let input: Map<String, Value> = PATHS
                    .iter()
                    .filter_map(|key| {
                        let mut value = input.get(*key)?.clone();
                        if *key != "kind" {
                            absolutize_value(folder, &mut value);
                        }
                        Some(((*key).to_owned(), value))
                    })
                    .collect();
                if input.keys().all(|key| key == "kind") {
                    return None;
                }
                json!({ "type": "tool", "name": name, "input": input })
            }
            _ => return None,
        };
        told["id"] = json!(item.id.as_str());
        told["status"] = serde_json::to_value(item.status).ok()?;
        Some(told)
    }

    let real_folder = canonical_folder(folder);
    match output {
        EngineOutput::ItemUpserted(item) => {
            if let Some(value) = told(&real_folder, item) {
                log.record_step(
                    &real_folder,
                    item.turn_id.as_str(),
                    Some(item.id.as_str()),
                    Some(value),
                );
            }
        }
        EngineOutput::Terminal(end) => {
            log.record_step(&real_folder, end.turn_id.as_str(), None, None);
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "run_log_tests.rs"]
mod run_log_tests;
