//! The app's side of ordinary agents' runs. Misty's background program knows each run, serves its tools with no window
//! open, and asks its owner. The run's id is the one the screen uses for the turn.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::future::BoxFuture;
use misty_core::protocol::agent_runs::{
    read, write, AgentAnswer, AgentCall, AgentNotice, AgentRun, AgentRunEnded,
};
use misty_core::protocol::{ClientMessage, HostError, Reply};
use serde_json::Value;
use tokio::time::Instant;

use crate::agents::run_control::tool_policy::RunFacts;

const START_LIMIT: Duration = Duration::from_secs(20);
/// The owner may be asked, and has ten minutes to answer.
const CALL_LIMIT: Duration = Duration::from_secs(11 * 60);
const TRY_AGAIN: Duration = Duration::from_secs(20);
const MOST_TITLE: usize = 80;
/// A run is registered after the runs above it, and agents start each other two levels deep.
const MOST_ABOVE: usize = 3;
const KEPT_STOPPED: usize = 64;

const NO_RUN: &str = "This run has no Space tools.";
const SIGNED_OUT: &str = "Sign in to Misty to use Space tools.";
const NOT_NOW: &str = "Space tools aren't available right now.";
const OLD_HOST: &str =
    "Misty's background program is an older version. Space tools come back once it restarts.";
const NOT_ANSWERING: &str =
    "Misty's background program isn't answering, so nothing in a Space can be read or changed now.";
const NO_ANSWER: &str =
    "Misty's background program stopped answering, so it isn't known whether this happened. \
Look before you try it again.";

/// Why a check has no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Missed {
    /// The run has no Space tools now, and nothing was done. The text is for the agent.
    NotReady(String),
    /// It was asked, and what became of it isn't known.
    Unanswered(String),
}

/// Why a message to the background program has no reply.
#[derive(Debug)]
enum Lost {
    Unsent(String),
    Host(HostError),
}

type Ask =
    Arc<dyn Fn(ClientMessage, Duration) -> BoxFuture<'static, Result<Reply, Lost>> + Send + Sync>;
type Signed = Arc<dyn Fn() -> Option<String> + Send + Sync>;

struct State {
    run: AgentRun,
    ready: bool,
    sent_end: bool,
    why: String,
    mcp_port: Option<u16>,
    mcp_token: Option<String>,
    tried: Option<Instant>,
    seconds: u64,
    cents: i64,
}

struct Slot {
    parent: String,
    over: AtomicBool,
    state: tokio::sync::Mutex<State>,
}

enum EndPlan {
    Tracked(AgentRunEnded),
    Untracked(AgentRunEnded),
}

struct Runs {
    ask: Ask,
    signed: Signed,
    slots: Mutex<HashMap<String, Arc<Slot>>>,
    recently_stopped: Mutex<VecDeque<String>>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct Started {
    ready: bool,
    why: String,
    mcp_port: Option<u16>,
    mcp_token: Option<String>,
}

impl Runs {
    fn over(ask: Ask, signed: Signed) -> Self {
        Self {
            ask,
            signed,
            slots: Mutex::default(),
            recently_stopped: Mutex::default(),
        }
    }

    fn note_stopped(&self, run_id: &str) -> bool {
        let mut stopped = self
            .recently_stopped
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if stopped.iter().any(|seen| seen == run_id) {
            return false;
        }
        if stopped.len() == KEPT_STOPPED {
            stopped.pop_front();
        }
        stopped.push_back(run_id.to_owned());
        true
    }

    fn clear_stopped(&self, run_id: &str) {
        self.recently_stopped
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|seen| seen != run_id);
    }

    fn is_open(&self, run_id: &str) -> bool {
        self.slot(run_id)
            .is_some_and(|slot| !slot.over.load(Ordering::SeqCst))
    }

    fn forget(&self, run_id: &str) {
        self.note_stopped(run_id);
        if let Some(slot) = self.slots().remove(run_id) {
            slot.over.store(true, Ordering::SeqCst);
        }
    }

    fn slots(&self) -> MutexGuard<'_, HashMap<String, Arc<Slot>>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn slot(&self, run_id: &str) -> Option<Arc<Slot>> {
        self.slots().get(run_id).cloned()
    }

    fn begin(&self, run: AgentRun) {
        self.clear_stopped(&run.run_id);
        let mut slots = self.slots();
        if let Some(slot) = slots.get(&run.run_id) {
            slot.over.store(false, Ordering::SeqCst);
            return;
        }
        let run_id = run.run_id.clone();
        let slot = Slot {
            parent: run.parent_run_id.clone(),
            over: AtomicBool::new(false),
            state: tokio::sync::Mutex::new(State {
                run,
                ready: false,
                sent_end: false,
                why: NOT_NOW.to_owned(),
                mcp_port: None,
                mcp_token: None,
                tried: None,
                seconds: 0,
                cents: 0,
            }),
        };
        slots.insert(run_id, Arc::new(slot));
    }

    /// Registers a run that isn't yet, after the run it works for.
    fn settle<'a>(&'a self, run_id: &'a str, above: usize) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let slot = self.slot(run_id).ok_or(NO_RUN)?;
            if above < MOST_ABOVE && !slot.parent.is_empty() && slot.parent != run_id {
                let _ = self.settle(&slot.parent, above + 1).await;
            }
            let mut state = slot.state.lock().await;
            if slot.over.load(Ordering::SeqCst) {
                return Err(NO_RUN.to_owned());
            }
            if state.ready {
                return Ok(());
            }
            if state.tried.is_some_and(|at| at.elapsed() < TRY_AGAIN) {
                return Err(state.why.clone());
            }
            let told = self.register(&state.run).await;
            state.tried = Some(Instant::now());
            match told {
                Ok((mcp_port, mcp_token)) => {
                    state.ready = true;
                    state.mcp_port = mcp_port;
                    state.mcp_token = mcp_token;
                    Ok(())
                }
                Err(why) => {
                    state.why.clone_from(&why);
                    Err(why)
                }
            }
        })
    }

    /// The port of Misty's tool server and the token this run opens it with.
    async fn register(&self, run: &AgentRun) -> Result<(Option<u16>, Option<String>), String> {
        let signed = (self.signed)();
        let signed_acct = signed.as_deref().unwrap_or("").trim();
        if run.account.is_empty() {
            // Allow local-only MCP tools when genuinely signed out; reject mismatched signed-in runs.
            if !signed_acct.is_empty() {
                return Err(SIGNED_OUT.to_owned());
            }
        } else if signed_acct != run.account.as_str() {
            return Err(SIGNED_OUT.to_owned());
        }
        let start = ClientMessage::AgentRunStart { run: write(run) };
        let Reply::Json(told) = (self.ask)(start, START_LIMIT).await.map_err(plain)? else {
            return Err(OLD_HOST.to_owned());
        };
        let told: Started = read(&told).map_err(|_| OLD_HOST.to_owned())?;
        if !told.ready {
            let why = told.why.trim();
            return Err(if why.is_empty() { NOT_NOW } else { why }.to_owned());
        }
        let mcp_port = told.mcp_port.filter(|p| *p != 0);
        let mcp_token = told
            .mcp_token
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty());
        Ok((mcp_port, mcp_token))
    }

    async fn mcp_servers(&self, run_id: &str) -> Option<Value> {
        let _ = self.settle(run_id, 0).await;
        let slot = self.slot(run_id)?;
        let state = slot.state.lock().await;
        let port = state.mcp_port?;
        let token = state.mcp_token.as_deref()?;
        Some(serde_json::json!({
            "misty": {
                "type": "http",
                "url": format!("http://127.0.0.1:{port}/mcp"),
                "headers": { "Authorization": format!("Bearer {token}") },
                "timeout": 600_000,
            }
        }))
    }

    /// The next use registers the run again.
    async fn unsettle(&self, run_id: &str) {
        if let Some(slot) = self.slot(run_id) {
            let mut state = slot.state.lock().await;
            state.ready = false;
            state.tried = None;
        }
    }

    async fn answer_to(
        &self,
        run_id: &str,
        message: impl Fn() -> ClientMessage,
    ) -> Result<AgentAnswer, Missed> {
        let mut again = false;
        loop {
            self.settle(run_id, 0).await.map_err(Missed::NotReady)?;
            let lost = match (self.ask)(message(), CALL_LIMIT).await {
                Ok(Reply::Json(answer)) => {
                    return read(&answer).map_err(|_| Missed::Unanswered(NO_ANSWER.to_owned()))
                }
                Ok(_) => return Err(Missed::Unanswered(NO_ANSWER.to_owned())),
                Err(lost) => lost,
            };
            match lost {
                // The background program was restarted and doesn't know the run yet.
                Lost::Host(HostError::NotFound(_)) if !again => {
                    again = true;
                    self.unsettle(run_id).await;
                }
                Lost::Unsent(_)
                | Lost::Host(
                    HostError::NotFound(_)
                    | HostError::Incompatible(_)
                    | HostError::Unsupported(_)
                    | HostError::NoHello,
                ) => {
                    self.unsettle(run_id).await;
                    return Err(Missed::NotReady(plain(lost)));
                }
                Lost::Host(HostError::Gone | HostError::Timeout) => {
                    return Err(Missed::Unanswered(NO_ANSWER.to_owned()))
                }
                Lost::Host(refused) => return Err(Missed::Unanswered(refused.to_string())),
            }
        }
    }

    async fn check(&self, call: AgentCall) -> Result<AgentAnswer, Missed> {
        let text = write(&call);
        self.answer_to(&call.run_id, || ClientMessage::AgentRunCheck {
            call: text.clone(),
        })
        .await
    }

    /// Adds up what a turn used. A run marked as over is ended too, unless it went on meanwhile.
    async fn used(&self, ended: AgentRunEnded) {
        let run_id = ended.run_id.clone();
        let Some(slot) = self.slot(&run_id) else {
            return;
        };
        let mut state = slot.state.lock().await;
        state.seconds = state.seconds.saturating_add(ended.seconds_used);
        state.cents = state.cents.saturating_add(ended.cents_used);
        if !slot.over.load(Ordering::SeqCst) {
            return;
        }
        let was_ready = std::mem::take(&mut state.ready);
        let should_stop = ended.state == "stopped"
            && !state.run.account.is_empty()
            && (self.signed)().as_deref() == Some(state.run.account.as_str());
        if !state.sent_end && (was_ready || should_stop) {
            state.sent_end = true;
            let ended = AgentRunEnded {
                seconds_used: state.seconds,
                cents_used: state.cents,
                ..ended
            };
            let message = ClientMessage::AgentRunEnd {
                ended: write(&ended),
            };
            let _ = (self.ask)(message, START_LIMIT).await;
        }
        state.tried = None;
        drop(state);
        let mut slots = self.slots();
        if slot.over.load(Ordering::SeqCst) {
            slots.remove(&run_id);
        }
    }

    async fn stop_untracked(&self, ended: AgentRunEnded) {
        if (self.signed)().is_none() {
            return;
        }
        let message = ClientMessage::AgentRunEnd {
            ended: write(&ended),
        };
        let _ = (self.ask)(message, START_LIMIT).await;
    }

    fn plan_end(&self, run_id: &str, stopped: bool) -> Option<EndPlan> {
        if run_id.is_empty() {
            return None;
        }
        if !stopped && !self.is_open(run_id) {
            return None;
        }
        if stopped && !self.note_stopped(run_id) {
            return None;
        }
        let ended = AgentRunEnded {
            run_id: run_id.to_owned(),
            state: if stopped { "stopped" } else { "done" }.to_owned(),
            seconds_used: 0,
            cents_used: 0,
        };
        if let Some(slot) = self.slot(run_id) {
            slot.over.store(true, Ordering::SeqCst);
            return Some(EndPlan::Tracked(ended));
        }
        (stopped && (self.signed)().is_some()).then_some(EndPlan::Untracked(ended))
    }

    async fn run_end(&self, plan: EndPlan) {
        match plan {
            EndPlan::Tracked(ended) => self.used(ended).await,
            EndPlan::Untracked(ended) => self.stop_untracked(ended).await,
        }
    }

    fn known(&self) -> Vec<String> {
        self.slots().keys().cloned().collect()
    }
}

/// Why, in words the agent can pass on.
fn plain(lost: Lost) -> String {
    match lost {
        Lost::Unsent(why) => why,
        Lost::Host(HostError::Incompatible(_) | HostError::Unsupported(_) | HostError::NoHello) => {
            OLD_HOST.to_owned()
        }
        Lost::Host(HostError::Gone | HostError::Timeout) => NOT_ANSWERING.to_owned(),
        Lost::Host(HostError::NotFound(_)) => NOT_NOW.to_owned(),
        Lost::Host(refused) => refused.to_string(),
    }
}

async fn send(message: ClientMessage, limit: Duration) -> Result<Reply, Lost> {
    let hub = crate::host::current().map_err(Lost::Unsent)?;
    let client = hub.client().await.map_err(|error| match error {
        HostError::Gone | HostError::Timeout => Lost::Unsent(NOT_ANSWERING.to_owned()),
        error => Lost::Host(error),
    })?;
    client
        .request_within(message, limit)
        .await
        .map_err(Lost::Host)
}

static RUNS: LazyLock<Runs> = LazyLock::new(|| {
    Runs::over(
        Arc::new(|message, limit| Box::pin(send(message, limit))),
        Arc::new(crate::host::signed_account),
    )
});

fn title_of(body: &Value) -> String {
    let named = |name: &str| body[name].as_str().map(str::trim).filter(|s| !s.is_empty());
    let first = named("title")
        .or_else(|| named("prompt"))
        .and_then(|text| text.lines().find(|line| !line.trim().is_empty()))
        .unwrap_or("");
    misty_agents::engine::redact::clip(
        &misty_agents::engine::redact::redact_secrets(first.trim()),
        MOST_TITLE,
    )
}

/// Where the memory a chat starts with came from, kept with its request.
pub(super) const MEMORY_FROM: &str = "memory_from";

/// The run as the background program keeps it: with what its agent is started with, so a turn it runs by itself while
/// Misty is closed is the same agent.
fn run_of(
    facts: &RunFacts,
    body: &Value,
    folder: Option<std::path::PathBuf>,
    instructions: String,
) -> AgentRun {
    let engine = |name: &str| body["engine"][name].as_str().unwrap_or("").to_owned();
    let parent = [&body["parent_run_id"], &body["delegated_from"]]
        .into_iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|id| !id.is_empty())
        .unwrap_or("");
    AgentRun {
        run_id: facts.run_id.clone(),
        account: facts.account.clone(),
        session_id: facts.conversation_id.clone(),
        title: title_of(body),
        engine: engine("id"),
        mode: if facts.planning {
            "ask"
        } else if facts.bypass {
            "bypass"
        } else if facts.accepts_edits {
            "approved_ahead"
        } else {
            "ask"
        }
        .to_owned(),
        folder: folder.filter(|folder| !folder.as_os_str().is_empty()),
        parent_run_id: parent.to_owned(),
        space_ids: Vec::new(),
        model: engine("model"),
        effort: engine("effort"),
        instructions,
        buddy: facts.buddy,
        planning: facts.planning,
        browser: body["browser"].as_bool() == Some(true),
        space_id: crate::artifacts::tools::space_of(body).unwrap_or_default(),
        memory: body[MEMORY_FROM].clone(),
    }
}

/// Returns the `HostMcpServer` HTTP MCP configuration for this chat run once registered with
/// `misty-agents host`. There is no app-side MCP server fallback.
pub(crate) async fn mcp_servers_for(run_id: &str) -> Option<Value> {
    let id = run_id.to_owned();
    let settled = tokio::spawn(async move { RUNS.mcp_servers(&id).await });
    tokio::time::timeout(START_LIMIT, settled)
        .await
        .ok()
        .and_then(|res| res.ok())
        .flatten()
}

/// Who a run is for. Buddy starts its runs without a window, so they don't say whose they are: the person who is signed
/// in here.
fn facts_of(run_id: &str, body: &Value, signed: impl FnOnce() -> Option<String>) -> RunFacts {
    let mut facts = RunFacts::of_request(run_id, body);
    if facts.buddy {
        facts.account = signed().unwrap_or_default();
    }
    facts
}

/// Registers a run that starts, or goes on, in the app. A Bot's jobs are the background program's own.
pub(crate) fn begin(run_id: &str) {
    let Some(body) = super::runs::request_of(run_id) else {
        return;
    };
    let facts = facts_of(run_id, &body, crate::host::signed_account);
    if facts.is_bot {
        return;
    }
    RUNS.begin(run_of(
        &facts,
        &body,
        super::runs::folder_of(run_id),
        super::runs::instructions_of(run_id, &body),
    ));
    settle_later(run_id.to_owned());
}

fn settle_later(run_id: String) {
    tauri::async_runtime::spawn(async move {
        let _ = RUNS.settle(&run_id, 0).await;
    });
}

/// Registers the open runs again with a background program that may not know them.
pub(crate) async fn register_all() {
    for run_id in RUNS.known() {
        RUNS.unsettle(&run_id).await;
        let _ = RUNS.settle(&run_id, 0).await;
    }
}

/// A turn is over. `goes_on` is for one whose agent still has work in the background.
pub(crate) fn turn_over(run_id: &str, state: &str, seconds: u64, cents: i64, goes_on: bool) {
    let run_id = super::bridge::chat_run_of(run_id);
    if run_id.is_empty() {
        return;
    }
    let stopped = !goes_on && state == "stopped";
    if stopped && !RUNS.note_stopped(&run_id) {
        return;
    }
    let ended = AgentRunEnded {
        run_id: run_id.clone(),
        state: state.to_owned(),
        seconds_used: seconds,
        cents_used: cents,
    };
    let plan = if let Some(slot) = RUNS.slot(&run_id) {
        if !goes_on {
            slot.over.store(true, Ordering::SeqCst);
        }
        Some(EndPlan::Tracked(ended))
    } else if stopped && (RUNS.signed)().is_some() {
        Some(EndPlan::Untracked(ended))
    } else {
        None
    };
    let Some(plan) = plan else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        RUNS.run_end(plan).await;
    });
}

/// Whether the run is still open with the background program (including parked runs waiting on background work).
pub(crate) fn is_open(run_id: &str) -> bool {
    let run_id = super::bridge::chat_run_of(run_id);
    !run_id.is_empty() && RUNS.is_open(&run_id)
}

/// Ends a run with the background program. When `stopped` is true, notifies `misty-agents` with
/// `state: "stopped"` so any child Bots or agents in the same run family stop together.
pub(crate) fn end(run_id: &str, stopped: bool) {
    let run_id = super::bridge::chat_run_of(run_id);
    let Some(plan) = RUNS.plan_end(&run_id, stopped) else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        RUNS.run_end(plan).await;
    });
}

/// Ends a run that has nothing left to do, if it isn't already.
pub(crate) fn over(run_id: &str) {
    end(run_id, false);
}

fn call_of(
    run_id: &str,
    call_id: &str,
    action: &str,
    arguments: Value,
    outside: Vec<String>,
) -> AgentCall {
    AgentCall {
        run_id: super::bridge::chat_run_of(run_id),
        call_id: call_id.to_owned(),
        action: action.to_owned(),
        arguments,
        read_outside: outside,
    }
}

/// Asks whether the run may do something that the app then does itself.
pub(crate) async fn check(
    run_id: &str,
    call_id: &str,
    action: &str,
    arguments: Value,
    read_outside: Vec<String>,
) -> Result<AgentAnswer, Missed> {
    RUNS.check(call_of(run_id, call_id, action, arguments, read_outside))
        .await
}

fn asker(run_id: &str, question: &Value) -> RunFacts {
    match super::runs::request_of(run_id) {
        Some(body) => facts_of(run_id, &body, crate::host::signed_account),
        None => RunFacts {
            run_id: run_id.to_owned(),
            account: crate::host::signed_account().unwrap_or_default(),
            conversation_id: question["session_id"].as_str().unwrap_or("").to_owned(),
            ..RunFacts::default()
        },
    }
}

/// What the background program tells about a run the app registered.
pub(crate) fn noticed(notice: &str) {
    use crate::browser::agent_pages::action_confirm;
    let (Ok(notice), Some(app)) = (read::<AgentNotice>(notice), super::runs::app()) else {
        return;
    };
    match notice {
        AgentNotice::Question { run_id, question } => {
            action_confirm::show_kept(&app, &asker(&run_id, &question), &question);
        }
        AgentNotice::QuestionClosed { run_id, id } => {
            action_confirm::close_kept(&app, &asker(&run_id, &Value::Null).account, &id);
        }
        AgentNotice::Stopped { run_id } => {
            RUNS.forget(&super::bridge::chat_run_of(&run_id));
            tauri::async_runtime::spawn(async move {
                super::runs::cancel_from_host(&run_id);
            });
        }
        goes_on @ (AgentNotice::ChatWaiting { .. }
        | AgentNotice::ChatAgents { .. }
        | AgentNotice::ChatTurn { .. }
        | AgentNotice::WakeEnded { .. }) => crate::host::chat_turns::tell(&app, &goes_on),
        AgentNotice::CommEvent { account, event } => {
            crate::agents::comm_events::record_from_host(&app, &account, event);
        }
    }
}

#[cfg(test)]
#[path = "agent_host_tests.rs"]
mod tests;
