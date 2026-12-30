//! The app's side of threads. `misty-agents` keeps the queue, runs the agents and saves every turn. The app sends it
//! tickets, makes a ticket's start when its turn has come, answers what an agent may do in the person's mode, and shows
//! what the agents say.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

use misty_agents::engine::adapter::{
    ForkInput, NativeSession, PlanDecision, RequestAnswer, RollbackTarget, Snapshot,
};
use misty_agents::engine::approvals::ApprovalDecision;
use misty_agents::engine::hosted::Call;
use misty_agents::engine::items::{ItemBody, ItemStatus, PlanReviewState};
use misty_agents::engine::output::{EngineOutput, TerminalOutcome};
use misty_agents::engine::{EngineKind, RequestId, TurnId};
use misty_core::clock::now_ms;
use misty_core::protocol::{ClientMessage, HostError, Reply};
use serde::Deserialize;
use serde_json::{json, Value};

use super::item_projection::{Payload, Projector};
use super::ticket_start::{kind_of, skills_for};
use super::{bridge, plan_review, runs, support};

#[path = "ticket_gate.rs"]
mod gate;

/// What windows hear about threads: `ticket`, `queue`, `removed`, `limit`, `chat_agents` and `wake_ended`.
pub(crate) const THREADS_EVENT: &str = "misty://threads";

/// A ticket as the host tells it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Ticket {
    pub(crate) id: String,
    pub(crate) account: String,
    pub(crate) thread: String,
    pub(crate) engine: String,
    pub(crate) folder: String,
    pub(crate) state: String,
    pub(crate) why: String,
    pub(crate) started_by: String,
    pub(crate) work: Work,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Work {
    pub(crate) text: String,
    pub(crate) attachments: Vec<Value>,
}

impl Ticket {
    fn is_over(&self) -> bool {
        matches!(
            self.state.as_str(),
            "done" | "failed" | "stopped" | "unknown"
        )
    }

    fn is_waiting(&self) -> bool {
        matches!(self.state.as_str(), "waiting" | "checking" | "sending")
    }
}

/// What a turn has said so far, for an app that opens in the middle of it.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct TurnNow {
    ticket: Ticket,
    said: Vec<(u64, String)>,
    seq: u64,
    request: Value,
}

struct Inner {
    projector: Projector,
    sent: u64,
    /// The last of its outputs that is shown.
    heard: u64,
    /// Outputs that came while the ones before them are still asked for.
    early: Option<Vec<(u64, String)>>,
    /// The ticket ended while they were asked for.
    over: Option<Ticket>,
    /// Its worker let go of it meanwhile, and closed the program or didn't.
    closed: Option<bool>,
    session_id: Option<String>,
    waiting: HashSet<String>,
    plans: HashMap<String, (RequestId, i64)>,
}

/// A ticket whose turn is shown.
struct Shown {
    ticket: String,
    account: String,
    thread: String,
    kind: EngineKind,
    folder: String,
    inner: Mutex<Inner>,
}

/// Files that a ticket's program reads, oldest ticket first.
type Staged = Vec<(String, Vec<PathBuf>)>;

static SHOWN: LazyLock<Mutex<HashMap<String, Arc<Shown>>>> = LazyLock::new(Default::default);
static STAGED: LazyLock<Mutex<HashMap<String, Staged>>> = LazyLock::new(Default::default);
static UNRESPONSIVE: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn shown(ticket: &str) -> Option<Arc<Shown>> {
    held(&SHOWN).get(ticket).cloned()
}

/// The turn a thread's agent did last, while its program is still open.
fn shown_in(account: &str, thread: &str, engine: Option<&str>) -> Option<Arc<Shown>> {
    held(&SHOWN)
        .values()
        .find(|one| {
            one.account == account
                && one.thread == thread
                && engine.is_none_or(|engine| one.kind.id() == engine)
        })
        .cloned()
}

/// The host's name for the program that does a thread's turns with one agent.
pub(crate) fn session_key(account: &str, thread: &str, engine: &str) -> String {
    format!("{engine}\n{account}\n{thread}\ntickets")
}

/// The agent, account and thread in the name of a program.
pub(crate) fn thread_of(session: &str) -> &str {
    session
        .rsplit_once('\n')
        .map_or(session, |(thread, _)| thread)
}

/// Asks the host something about threads.
pub(crate) async fn ask(about: Value) -> Result<Value, String> {
    let reply = crate::host::current()?
        .request(ClientMessage::Threads {
            ask: about.to_string(),
        })
        .await
        .map_err(|error| match error {
            HostError::Failed(why) => why,
            other => crate::host::failed(other),
        })?;
    match reply {
        Reply::Json(answer) => serde_json::from_str(&answer).map_err(|error| error.to_string()),
        _ => Err("Misty's background program is an older version. Restart Misty.".into()),
    }
}

fn ask_later(about: Value) {
    tauri::async_runtime::spawn(async move {
        if let Err(why) = ask(about).await {
            eprintln!("[threads] {why}");
        }
    });
}

fn tell_windows(event: &str, what: Value) {
    #[cfg(not(test))]
    if let Some(app) = runs::app() {
        use tauri::Emitter;
        let _ = app.emit(event, what);
    }
    #[cfg(test)]
    let _ = (event, what);
}

/// Passes news about threads on to the windows.
pub(crate) fn tell(what: Value) {
    tell_windows(THREADS_EVENT, what);
}

/// Something happened to a ticket.
pub(crate) fn heard(event: &str) {
    let Ok(event) = serde_json::from_str::<Value>(event) else {
        return;
    };
    let id = event["ticket"].as_str().unwrap_or_default();
    match event["type"].as_str().unwrap_or_default() {
        "ticket" => {
            if let Ok(ticket) = serde_json::from_value(event["ticket"].clone()) {
                changed(&ticket);
            }
            tell(event);
        }
        "queue" => {
            for ticket in event["tickets"].as_array().into_iter().flatten() {
                if let Ok(ticket) = serde_json::from_value::<Ticket>(ticket.clone()) {
                    runs::set_queued(&ticket.id, ticket.state == "waiting");
                }
            }
            tell(event);
        }
        "removed" => {
            runs::forget(id);
            tell(event);
        }
        "prepare" => {
            if let Ok(ticket) = serde_json::from_value(event["ticket"].clone()) {
                make_ready(ticket, event["request"].clone());
            }
        }
        "output" => {
            if let (Some(shown), Some(output)) = (shown(id), event["output"].as_str()) {
                shown.deliver(event["seq"].as_u64().unwrap_or(0), output.to_owned());
            }
        }
        "gate" => gate::decide(
            id,
            event["ask"].as_u64().unwrap_or(0),
            event["gate"].as_str().unwrap_or_default(),
        ),
        "frame" => {
            let frame = event["frame"].as_str().unwrap_or_default();
            if let (Some(shown), Ok(frame)) = (shown(id), serde_json::from_str(frame)) {
                shown.note_frame(&frame);
            }
        }
        "closed" => closed(id, event["closed"].as_bool() == Some(true)),
        "unresponsive" => {
            let waiting = event["waiting"].as_bool() == Some(true);
            if waiting {
                held(&UNRESPONSIVE).insert(id.to_owned());
            } else {
                held(&UNRESPONSIVE).remove(id);
            }
            tell_windows(
                "engine-stop-unresponsive",
                json!({ "runId": id, "waiting": waiting }),
            );
        }
        "limit" => tell_windows(
            "engine-limit-resuming",
            json!({
                "runId": id,
                "resumedRunId": event["next"],
                "resetAtMs": event["resetAtMs"],
            }),
        ),
        _ => {}
    }
}

fn make_ready(ticket: Ticket, request: Value) {
    let Some(app) = runs::app() else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let answer = match runs::prepare(&app, &ticket, request).await {
            Ok(prepared) => json!({ "prepared": prepared }),
            Err(why) => json!({ "refused": why }),
        };
        let ready = json!({ "ask": "ready", "id": ticket.id, "answer": answer });
        if let Err(why) = ask(ready).await {
            eprintln!("[threads] a ticket couldn't be started: {why}");
        }
    });
}

/// Keeps what a ticket's program reads until that program is closed.
pub(super) fn keep_staged(ticket: &Ticket, files: Vec<PathBuf>) {
    let key = session_key(&ticket.account, &ticket.thread, &ticket.engine);
    let mut all = held(&STAGED);
    let of_program = all.entry(key).or_default();
    of_program.retain(|(id, old)| {
        let again = *id == ticket.id;
        if again {
            super::cleanup_staged_files(old);
        }
        !again
    });
    of_program.push((ticket.id.clone(), files));
}

fn drop_staged(ticket: &str, and_before: bool) {
    let mut all = held(&STAGED);
    for of_program in all.values_mut() {
        let Some(at) = of_program.iter().position(|(id, _)| id == ticket) else {
            continue;
        };
        let from = if and_before { 0 } else { at };
        for (_, files) in of_program.drain(from..=at) {
            super::cleanup_staged_files(&files);
        }
    }
    all.retain(|_, of_program| !of_program.is_empty());
}

/// The ticket's worker let go of it. The program is closed, or goes on with the thread's next ticket.
fn closed(ticket: &str, program: bool) {
    if program {
        drop_staged(ticket, true);
    }
    let Some(one) = shown(ticket) else {
        return;
    };
    {
        let mut inner = held(&one.inner);
        if inner.early.is_some() {
            inner.closed = Some(program);
            return;
        }
        one.push(
            &mut inner,
            vec![Payload {
                kind: "process_closed",
                data: Value::Null,
            }],
        );
    }
    held(&SHOWN).remove(ticket);
    support::mcp::mark_run_ended(ticket);
}

fn changed(ticket: &Ticket) {
    if ticket.is_waiting() {
        runs::set_queued(&ticket.id, ticket.state == "waiting");
        if ticket.state == "waiting" {
            drop_staged(&ticket.id, false);
        }
        return;
    }
    if shown(&ticket.id).is_none() {
        if !ticket.is_over() {
            show(ticket);
        } else if runs::is_known(&ticket.id) {
            // It never got to its agent.
            drop_staged(&ticket.id, false);
            bridge::open(&ticket.id, false);
            if let Some(state) = support::state() {
                state.sink.push(json!({
                    "runId": ticket.id, "kind": "over", "data": ending(ticket),
                }));
            }
            return;
        }
    }
    if ticket.is_over() {
        if let Some(one) = shown(&ticket.id) {
            one.end(ticket);
        }
    }
}

/// How a ticket ended, for a turn whose agent didn't say so itself.
fn ending(ticket: &Ticket) -> Value {
    match ticket.state.as_str() {
        "done" => json!({}),
        "stopped" => json!({ "stopped": true }),
        _ => json!({
            "why": match ticket.why.trim() {
                "" => "The agent stopped before it finished.",
                why => why,
            },
        }),
    }
}

fn show(ticket: &Ticket) {
    let Some(kind) = kind_of(&ticket.engine) else {
        return;
    };
    let from_here = runs::was_prepared(&ticket.id);
    let mut projector = Projector::default();
    projector.expect_turn(&TurnId::from(ticket.id.as_str()));
    let one = Arc::new(Shown {
        ticket: ticket.id.clone(),
        account: ticket.account.clone(),
        thread: ticket.thread.clone(),
        kind,
        folder: ticket.folder.clone(),
        inner: Mutex::new(Inner {
            projector,
            sent: 0,
            heard: 0,
            early: (!from_here).then(Vec::new),
            over: None,
            closed: None,
            session_id: None,
            waiting: HashSet::new(),
            plans: HashMap::new(),
        }),
    });
    held(&SHOWN).insert(ticket.id.clone(), one.clone());
    support::mcp::register_run(&ticket.id, &ticket.folder);
    if from_here {
        runs::set_queued(&ticket.id, false);
        one.open();
    } else {
        tauri::async_runtime::spawn(async move { one.catch_up().await });
    }
}

impl Shown {
    /// Ends the turn behind everything its agent said. Nothing happens when the agent ended it already.
    fn end(&self, ticket: &Ticket) {
        let mut inner = held(&self.inner);
        if inner.early.is_some() {
            inner.over = Some(ticket.clone());
            return;
        }
        self.push(
            &mut inner,
            vec![Payload {
                kind: "over",
                data: ending(ticket),
            }],
        );
    }

    fn open(&self) {
        bridge::open(&self.ticket, true);
        let request = runs::request_of(&self.ticket).unwrap_or_default();
        self.push(
            &mut held(&self.inner),
            vec![Payload {
                kind: "launch",
                data: json!({
                    "model": request["engine"]["model"].as_str().filter(|model| !model.is_empty()),
                    "effort": request["engine"]["effort"].as_str().filter(|effort| !effort.is_empty()),
                    "reportsServed": true,
                }),
            }],
        );
    }

    /// Gets what this app hasn't heard of the turn, and goes on from there.
    async fn catch_up(self: Arc<Self>) {
        let now = ask(json!({ "ask": "turn", "id": self.ticket }))
            .await
            .and_then(|now| {
                serde_json::from_value::<TurnNow>(now).map_err(|error| error.to_string())
            });
        let now = match now {
            Ok(now) => now,
            Err(why) => {
                eprintln!("[threads] a turn couldn't be followed: {why}");
                self.go_on(None);
                return;
            }
        };
        if !runs::is_known(&self.ticket) {
            runs::adopt(&now.ticket, now.request);
            self.open();
            // A window couldn't follow it before.
            tell(json!({ "type": "shown", "ticket": self.ticket }));
        }
        let from = held(&self.inner).heard;
        for (seq, output) in now.said {
            if seq > from || (seq == 0 && from == 0) {
                self.hear(&output);
            }
        }
        {
            let mut inner = held(&self.inner);
            inner.heard = inner.heard.max(now.seq);
        }
        self.go_on(now.ticket.is_over().then_some(now.ticket));
    }

    /// Everything that was missed is there, so what came meanwhile follows.
    fn go_on(&self, over: Option<Ticket>) {
        self.let_early_in();
        let (over, was_closed) = {
            let mut inner = held(&self.inner);
            (inner.over.take().or(over), inner.closed.take())
        };
        if let Some(over) = over {
            self.end(&over);
        }
        if let Some(program) = was_closed {
            closed(&self.ticket, program);
        }
    }

    fn let_early_in(&self) {
        loop {
            let early = {
                let mut inner = held(&self.inner);
                match inner.early.take() {
                    Some(early) if !early.is_empty() => {
                        inner.early = Some(Vec::new());
                        early
                    }
                    _ => return,
                }
            };
            for (seq, output) in early {
                self.take(seq, &output);
            }
        }
    }

    fn deliver(&self, seq: u64, output: String) {
        {
            let mut inner = held(&self.inner);
            if let Some(early) = inner.early.as_mut() {
                early.push((seq, output));
                return;
            }
        }
        self.take(seq, &output);
    }

    fn take(&self, seq: u64, output: &str) {
        if seq > 0 {
            let mut inner = held(&self.inner);
            if seq <= inner.heard {
                return;
            }
            inner.heard = seq;
        }
        self.hear(output);
    }

    fn hear(&self, output: &str) {
        match serde_json::from_str::<EngineOutput>(output) {
            Ok(output) => self.on_output(&output),
            Err(error) => {
                eprintln!("[threads] an agent said something this app can't read: {error}")
            }
        }
    }

    fn push(&self, inner: &mut Inner, payloads: Vec<Payload>) {
        let Some(state) = support::state() else {
            return;
        };
        for Payload { kind, data } in payloads {
            if kind == "session" {
                inner.session_id = data.as_str().map(str::to_owned);
            }
            inner.sent += 1;
            state.sink.push(json!({
                "runId": self.ticket,
                "sessionId": inner.session_id,
                "engine": self.kind.id(),
                "seq": inner.sent,
                "kind": kind,
                "data": data,
                "ts": now_ms(),
            }));
        }
    }

    fn on_output(&self, output: &EngineOutput) {
        let mut inner = held(&self.inner);
        let mut payloads = inner.projector.project_with_items(output);
        match output {
            EngineOutput::SessionUpdated(record) => {
                if let Some(report) = record.mcp.as_ref() {
                    support::mcp::record_from_run(
                        &self.ticket,
                        record.native_session_id.as_deref(),
                        report
                            .servers
                            .iter()
                            .map(|server| (server.name.clone(), server.status.clone()))
                            .collect(),
                        report.tools.clone(),
                    );
                }
            }
            EngineOutput::TurnUpdated(record) => super::thread_turns::note_native(
                &self.ticket,
                record.native.turn_id.as_deref(),
                record.native.message_ids.last().map(String::as_str),
            ),
            EngineOutput::ItemUpserted(item) => match &item.body {
                ItemBody::ApprovalRequest { request_id, .. }
                | ItemBody::InputRequest { request_id, .. } => {
                    if item.status == ItemStatus::Waiting {
                        inner.waiting.insert(request_id.to_string());
                    } else if item.status.is_terminal() {
                        inner.waiting.remove(request_id.as_str());
                    }
                }
                ItemBody::ProposedPlan {
                    plan_id,
                    markdown,
                    review,
                    ..
                } => payloads.extend(self.plan(&mut inner, plan_id, markdown, review)),
                _ => {}
            },
            EngineOutput::Terminal(terminal) => {
                inner.waiting.clear();
                if matches!(
                    terminal.outcome,
                    TerminalOutcome::Interrupted | TerminalOutcome::Cancelled
                ) {
                    payloads.push(Payload {
                        kind: "over",
                        data: json!({ "stopped": true }),
                    });
                }
            }
            _ => {}
        }
        self.push(&mut inner, payloads);
    }

    fn plan(
        &self,
        inner: &mut Inner,
        plan_id: &str,
        markdown: &str,
        review: &PlanReviewState,
    ) -> Vec<Payload> {
        let Some(state) = support::state() else {
            return Vec::new();
        };
        match review {
            PlanReviewState::Waiting { request_id } if !inner.plans.contains_key(plan_id) => {
                let markdown = markdown.trim();
                if markdown.is_empty() {
                    return Vec::new();
                }
                let native = if self.kind == EngineKind::Codex {
                    request_id.to_string()
                } else {
                    plan_id
                        .split_once('/')
                        .map_or(plan_id, |(_, native)| native)
                        .to_owned()
                };
                let mut record = plan_review::PlanReview {
                    plan_id: plan_id.to_owned(),
                    engine: self.kind.id().to_owned(),
                    session_id: inner.session_id.clone().unwrap_or_default(),
                    workspace_path: self.folder.clone(),
                    run_id: Some(self.ticket.clone()),
                    revision: 0,
                    title: plan_title(markdown, self.kind),
                    content: markdown.to_owned(),
                    content_hash: plan_review::content_hash(markdown),
                    complete: true,
                    review_kind: plan_review::PlanReviewKind::NativeRequest,
                    native_plan_id: Some(native),
                    exec_permission: "auto".to_owned(),
                    status: plan_review::PlanStatus::AwaitingReview,
                    execution: plan_review::PlanExecution::NotStarted,
                    decision: None,
                    decision_intent_at: None,
                    applied_at: None,
                    created_at: 0,
                    updated_at: 0,
                    superseded_by: None,
                };
                match plan_review::record_review(&state.db, &record) {
                    Ok(revision) => record.revision = revision,
                    Err(_) => return Vec::new(),
                }
                inner
                    .plans
                    .insert(plan_id.to_owned(), (request_id.clone(), record.revision));
                serde_json::to_value(&record)
                    .map(|data| {
                        vec![Payload {
                            kind: "plan_review",
                            data,
                        }]
                    })
                    .unwrap_or_default()
            }
            PlanReviewState::Waiting { .. } | PlanReviewState::Draft => Vec::new(),
            _ => match inner.plans.remove(plan_id) {
                Some((_, revision)) => {
                    let status = match review {
                        PlanReviewState::Approved { .. } => {
                            plan_review::PlanDecision::Approve.settled_status()
                        }
                        PlanReviewState::KeepPlanning { .. } => {
                            plan_review::PlanDecision::RequestChanges.settled_status()
                        }
                        _ => plan_review::PlanStatus::Expired,
                    };
                    vec![Payload {
                        kind: "plan_review_settled",
                        data: json!({
                            "planId": plan_id,
                            "revision": revision,
                            "status": status.as_str(),
                        }),
                    }]
                }
                None => Vec::new(),
            },
        }
    }

    fn note_frame(&self, frame: &Value) {
        match self.kind {
            EngineKind::Claude => super::claude::note_frame(frame),
            EngineKind::Codex => super::codex_core::note_frame(frame),
            EngineKind::Acp(_) => super::reported::acp_update_in(
                self.kind.id(),
                Some(std::path::Path::new(&self.folder)),
                &frame["params"],
            ),
        }
    }

    async fn answer(&self, request: &str, answer: RequestAnswer) -> Result<(), String> {
        ask(json!({
            "ask": "answer",
            "id": self.ticket,
            "request": request,
            "answer": answer,
        }))
        .await
        .map(drop)
    }

    async fn call(&self, call: Call) -> Result<Value, String> {
        ask(json!({ "ask": "call", "id": self.ticket, "call": call })).await
    }
}

fn plan_title(plan: &str, kind: EngineKind) -> String {
    plan.lines()
        .map(|line| line.trim_start_matches('#').trim())
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(80).collect())
        .unwrap_or_else(|| format!("{} plan", kind.display_name()))
}

/// The app is connected to the host, for the first time or again. It follows what works there now, and answers with the
/// tickets that aren't over.
pub(crate) async fn connected() {
    let open = match ask(json!({ "ask": "open" })).await {
        Ok(open) => open,
        Err(why) => {
            eprintln!("[threads] the open tickets couldn't be read: {why}");
            return;
        }
    };
    if open["account"].as_str().unwrap_or("").is_empty() {
        // The host doesn't know yet who is signed in, and is asked again once it does.
        return;
    }
    let tickets: Vec<Ticket> = serde_json::from_value(open["tickets"].clone()).unwrap_or_default();
    *held(&UNRESPONSIVE) = serde_json::from_value(open["unresponsive"].clone()).unwrap_or_default();
    sweep_files(&tickets);
    caught_up(&tickets);
    for ticket in &tickets {
        if !ticket.is_waiting() && shown(&ticket.id).is_none() {
            show(ticket);
        }
    }
    tell(json!({ "type": "connected" }));
}

/// Once per start, deletes the files of messages that are over.
fn sweep_files(open: &[Ticket]) {
    static SWEPT: std::sync::Once = std::sync::Once::new();
    SWEPT.call_once(|| {
        let mut runs = runs::known();
        runs.extend(open.iter().map(|ticket| ticket.id.clone()));
        let pictures: Vec<PathBuf> = open
            .iter()
            .flat_map(|ticket| &ticket.work.attachments)
            .filter_map(|picture| picture["path"].as_str().map(PathBuf::from))
            .chain(runs::pictures())
            .collect();
        super::run_prompt::sweep_attached_files(&runs);
        super::images::sweep_pasted_images(&pictures);
    });
}

/// Some of what the host said got lost.
pub(crate) fn lagged() {
    tauri::async_runtime::spawn(connected());
}

/// Every turn shown here gets what it missed, also when it ended meanwhile.
fn caught_up(open: &[Ticket]) {
    let shown: Vec<Arc<Shown>> = held(&SHOWN).values().cloned().collect();
    for one in shown {
        let is_open = open.iter().any(|ticket| ticket.id == one.ticket);
        {
            let mut inner = held(&one.inner);
            if inner.early.is_some() {
                continue;
            }
            inner.early = Some(Vec::new());
        }
        tauri::async_runtime::spawn(async move {
            let ticket = one.ticket.clone();
            one.catch_up().await;
            if !is_open {
                closed(&ticket, true);
            }
        });
    }
}

/// Stops a ticket, wherever it is.
pub(crate) fn stop(ticket: &str) {
    ask_later(json!({ "ask": "stop", "id": ticket }));
}

pub(crate) fn unresponsive(ticket: &str) -> bool {
    held(&UNRESPONSIVE).contains(ticket)
}

pub(crate) async fn force_stop(ticket: &str) -> Result<bool, String> {
    if !held(&UNRESPONSIVE).remove(ticket) {
        return Ok(false);
    }
    ask(json!({ "ask": "stop", "id": ticket, "force": true })).await?;
    Ok(true)
}

/// Closes the programs that do nothing, of one thread or of all.
pub(crate) async fn rest(thread: Option<&str>) {
    if let Err(why) = ask(json!({ "ask": "rest", "thread": thread })).await {
        eprintln!("[threads] idle agents couldn't be closed: {why}");
    }
}

pub(crate) fn rest_later(thread: Option<String>) {
    tauri::async_runtime::spawn(async move { rest(thread.as_deref()).await });
}

const NOT_WAITING: &str = "This question is no longer waiting.";

pub(crate) async fn answer_question(
    ticket: &str,
    request: &str,
    answers: Option<Value>,
) -> Result<(), String> {
    let one = shown(ticket)
        .filter(|one| held(&one.inner).waiting.contains(request))
        .ok_or(NOT_WAITING)?;
    let answer = match answers {
        Some(answers) => RequestAnswer::Input(answers),
        None if one.kind == EngineKind::Claude => RequestAnswer::Input(json!({})),
        None => RequestAnswer::Approval(ApprovalDecision::Deny),
    };
    one.answer(request, answer).await
}

pub(crate) async fn answer_approval(
    ticket: &str,
    request: &str,
    decision: Value,
) -> Result<(), String> {
    let decision: ApprovalDecision =
        serde_json::from_value(decision).map_err(|_| "That isn't an answer Misty knows.")?;
    shown(ticket)
        .ok_or("That turn has ended.")?
        .answer(request, RequestAnswer::Approval(decision))
        .await
}

fn with_plan(plan_id: &str) -> Option<(Arc<Shown>, RequestId)> {
    held(&SHOWN).values().find_map(|one| {
        held(&one.inner)
            .plans
            .get(plan_id)
            .map(|(request, _)| (one.clone(), request.clone()))
    })
}

pub(crate) fn holds_plan(plan_id: &str) -> bool {
    with_plan(plan_id).is_some()
}

pub(crate) async fn answer_plan(
    plan_id: &str,
    decision: plan_review::PlanDecision,
    feedback: Option<String>,
) -> Result<(), String> {
    let (one, request) = with_plan(plan_id).ok_or("Nothing waits for this plan any more.")?;
    let answer = match decision {
        plan_review::PlanDecision::Approve => PlanDecision::Approve,
        _ => PlanDecision::KeepPlanning { note: feedback },
    };
    one.answer(request.as_str(), RequestAnswer::Plan(answer))
        .await
}

/// Adds something to what an agent is doing. False when it can't take it now.
pub(crate) async fn steer(ticket: &str, text: &str, message: &str) -> Result<bool, String> {
    let Some(one) = shown(ticket) else {
        return Ok(false);
    };
    let taken = ask(json!({
        "ask": "steer",
        "id": ticket,
        "text": text,
        "message": message,
        "skills": skills_for(one.kind, text, &one.folder),
    }))
    .await?;
    Ok(taken.as_bool() == Some(true))
}

/// Gives a message that waits to the turn that runs now. It leaves the queue once the agent has it.
async fn steer_with(id: &str, run: &str) -> Result<bool, String> {
    let waiting: TurnNow = serde_json::from_value(ask(json!({ "ask": "turn", "id": id })).await?)
        .map_err(|error| error.to_string())?;
    if !waiting.ticket.is_waiting() {
        return Ok(false);
    }
    let pictures: Vec<PathBuf> = waiting
        .ticket
        .work
        .attachments
        .iter()
        .filter_map(|picture| picture["path"].as_str().map(PathBuf::from))
        .collect();
    let text = misty_agents::engine::attached_files::with_attached_files(
        waiting.ticket.work.text,
        &pictures,
    );
    if !steer(run, &text, &format!("steer_{id}")).await? {
        return Ok(false);
    }
    runs::leave_pictures(id);
    ask(json!({ "ask": "remove", "id": id })).await?;
    Ok(true)
}

pub(crate) async fn context_usage(account: &str, thread: &str) -> Option<Value> {
    shown_in(account, thread, Some(EngineKind::Claude.id()))?
        .call(Call::ContextUsage)
        .await
        .ok()
        .filter(|usage| !usage.is_null())
}

/// Takes the agent's own session back to before a turn. None when its program isn't open.
pub(crate) async fn rollback(
    account: &str,
    thread: &str,
    engine: &str,
    target: RollbackTarget,
) -> Option<Result<Snapshot, String>> {
    let one = shown_in(account, thread, Some(engine))?;
    let snapshot = match one.call(Call::Rollback { target }).await {
        Ok(value) => serde_json::from_value::<Snapshot>(value)
            .map_err(|error| format!("Misty couldn't read the rollback result: {error}")),
        Err(error) => Err(error),
    };
    if snapshot
        .as_ref()
        .is_ok_and(|snapshot| snapshot.native.is_none())
    {
        rest(Some(thread)).await;
    }
    Some(snapshot)
}

/// Copies the agent's own session. None when its program isn't open.
pub(crate) async fn fork(
    account: &str,
    thread: &str,
    engine: &str,
    input: ForkInput,
) -> Option<Result<NativeSession, String>> {
    let one = shown_in(account, thread, Some(engine))?;
    Some(match one.call(Call::Fork { input }).await {
        Ok(value) => serde_json::from_value(value)
            .map_err(|error| format!("Misty couldn't read the fork result: {error}")),
        Err(error) => Err(error),
    })
}

/// Asks about threads from a window. What a window may ask is the queue and what a thread's agents do; the rest has
/// commands of its own.
#[tauri::command]
pub async fn threads_ask(webview: tauri::Webview, about: Value) -> Result<Value, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only Misty's own window can reach its agents.".into());
    }
    match about["ask"].as_str() {
        Some("open" | "remove" | "order" | "hold" | "agents") => ask(about).await,
        Some("change") => {
            let word = |name: &str| about[name].as_str().unwrap_or_default();
            ask(runs::change_of(word("id"), word("text")).await?).await
        }
        Some("steer_with") => {
            let word = |name: &str| about[name].as_str().unwrap_or_default();
            steer_with(word("id"), word("run")).await.map(Value::Bool)
        }
        Some("settings") => {
            let thread = about["thread"].as_str().unwrap_or_default().to_owned();
            ask(runs::settings_of(&thread, about["request"].clone())?).await
        }
        _ => Err("A window can't ask that.".into()),
    }
}

#[cfg(test)]
#[path = "tickets_tests.rs"]
mod tests;
