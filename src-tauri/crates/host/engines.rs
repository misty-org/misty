use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::time::Duration;

use engine::adapter::{RequestAnswer, TurnInput};
use engine::approvals::Grant;
use engine::gate::{Gate, GateAsk, GateVerdict};
use engine::hosted::{self, Call, Driver, Hooks, HostedSpec};
use engine::output::{EngineOutput, TerminalOutcome};
use engine::transport::{CommandSpec, ProcessControl, Spawned, Spawner};
use engine::turn_runner::Waker;
use engine::RequestId;
use futures_util::future::BoxFuture;
use protocol::{
    EngineInfo, HostError, HostEvent, ProcessExit, Reply, RunNote, RunState, ThreadRef,
};
use tokio::sync::{oneshot, watch};

use crate::clients::Clients;
use crate::journal::RunJournal;
use crate::processes::{Processes, SpawnRequest};
use crate::runs::Runs;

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
    headless: bool,
    key: String,
    run_id: String,
    account: String,
    thread: Option<ThreadRef>,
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
            thread: self.thread.clone(),
            engine: self.engine.clone(),
            folder: (!self.headless).then(|| self.folder.clone()),
            open_turn: driver
                .and_then(|driver| driver.open_turn())
                .map(|turn| turn.as_str().to_owned()),
            native_session: driver
                .filter(|_| !self.headless)
                .and_then(|driver| driver.native_session()),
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
}

pub(crate) struct OpenRequest {
    pub session: String,
    pub run_id: String,
    pub account: String,
    pub thread: Option<ThreadRef>,
    pub spec: String,
    pub grants: Vec<(PathBuf, bool)>,
    pub wake: bool,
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
    headless: bool,
    processes: Arc<Processes>,
    run_id: String,
    account: String,
    thread: Option<ThreadRef>,
    grants: Vec<(PathBuf, bool)>,
    next: Arc<AtomicU64>,
    runtime: tokio::runtime::Handle,
}

fn text(value: &std::ffi::OsStr) -> String {
    value.to_string_lossy().into_owned()
}

pub(crate) fn host_spec(spec: &CommandSpec) -> protocol::CommandSpec {
    protocol::CommandSpec {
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
                "{}{}.{}",
                if self.headless {
                    crate::space_runner::PROCESS_PREFIX
                } else {
                    "host."
                },
                self.next.fetch_add(1, Ordering::Relaxed),
                self.run_id
            ),
            run_id: self.run_id.clone(),
            account: self.account.clone(),
            thread: self.thread.clone(),
            spec: host_spec(&spec),
            stdin: protocol::StdinMode::Piped,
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
            if !session.headless && session.thread.is_none() {
                engines.clients.broadcast_sinks(event);
            }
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

impl Engines {
    pub(crate) fn new(
        clients: Arc<Clients>,
        runs: Arc<Runs>,
        processes: Arc<Processes>,
        runtime: tokio::runtime::Handle,
    ) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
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

    // The background runner owns its event sink for the whole lease. Reopening
    // Desktop must not take it over or bypass server-authorized run controls.
    pub(crate) fn owned_by_runner(&self, key: &str) -> bool {
        self.get(key).is_ok_and(|session| session.headless)
    }

    pub(crate) fn session_info(&self, key: &str) -> Option<EngineInfo> {
        lock(&self.map).get(key).map(|session| session.info())
    }

    pub(crate) fn count(&self) -> usize {
        lock(&self.map).len()
    }

    pub(crate) fn busy(&self) -> bool {
        lock(&self.map).values().any(|session| {
            session
                .driver
                .get()
                .is_some_and(|driver| driver.open_turn().is_some())
                || !lock(&session.state).waiting.is_empty()
        })
    }

    #[cfg(test)]
    pub(crate) fn add_test_project(
        &self,
        account: &str,
        folder: PathBuf,
        thread: Option<ThreadRef>,
    ) {
        let key = folder.to_string_lossy().into_owned();
        lock(&self.map).insert(
            key.clone(),
            Arc::new(Session {
                headless: false,
                key,
                run_id: "test".into(),
                account: account.into(),
                thread,
                engine: "test".into(),
                folder,
                driver: OnceLock::new(),
                journal: None,
                state: Mutex::default(),
            }),
        );
    }

    // A paired PTY needs only active personal roots. Avoid inspecting drivers,
    // prompts and journals when authorizing its output stream.
    pub(crate) fn personal_folders(&self, account: &str) -> Vec<PathBuf> {
        lock(&self.map)
            .values()
            .filter(|session| {
                !session.headless && session.thread.is_none() && session.account == account
            })
            .map(|session| session.folder.clone())
            .collect()
    }

    pub(crate) fn list(&self) -> Vec<EngineInfo> {
        lock(&self.map)
            .values()
            // The desktop adopts orphaned engines on reconnect. Background
            // sessions already have an owner and must stay out of that flow.
            .filter(|session| !session.headless)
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
        if !session.headless && session.thread.is_none() {
            self.clients.broadcast_sinks(gate_event.clone());
        }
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

    fn sink(&self, session: Arc<OnceLock<Weak<Session>>>) -> engine::OutputSink {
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
        // A background turn's transcript lives on the server. Internal
        // provider events may contain a document or expanded history that
        // does not belong in a local replay log.
        if let Some(journal) = session.journal.as_ref().filter(|_| !session.headless) {
            journal.append_output(seq, &raw, matches!(output, EngineOutput::ItemDelta(_)));
        }
        if let Some(waiting) = waiting_changed {
            let _ = self.runs.note(&session.run_id, RunNote::Waiting(waiting));
        }
        if let EngineOutput::SessionUpdated(record) = &output {
            if let Some(native) = record
                .native_session_id
                .as_deref()
                .filter(|_| !session.headless)
            {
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
        if !session.headless && session.thread.is_none() {
            self.clients.broadcast_sinks(output_event.clone());
        }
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
        let journal =
            self.runs
                .journal()
                .open(&request.run_id, &request.account, request.thread.clone());
        let slot: Arc<OnceLock<Weak<Session>>> = Arc::new(OnceLock::new());
        let session = Arc::new(Session {
            headless: client >= crate::space_runner::VIRTUAL_CLIENT_BASE,
            key: request.session.clone(),
            run_id: request.run_id.clone(),
            account: request.account.clone(),
            thread: request.thread.clone(),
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
                    headless: session.headless,
                    processes: self.processes.clone(),
                    run_id: request.run_id.clone(),
                    account: request.account.clone(),
                    thread: request.thread.clone(),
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
        let input: TurnInput = parse(input, "a turn")?;
        driver.set_skills(skills);
        if !run_id.is_empty() && run_id != session.run_id {
            let _ = self.runs.note(&session.run_id, RunNote::Invocation(run_id));
        }
        Ok(Box::pin(async move {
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
                driver.stop(by, false).await
            };
            reply_json(&outcome)
        }))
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
        if !session.headless && session.thread.is_none() {
            self.clients.broadcast_sinks(closed_event.clone());
        }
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
