use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, Weak};

use engine::adapter::{
    NativeSession, PlanDecision, RequestAnswer, RuntimePolicy, Selection, TurnInput,
};
use engine::approvals::{ApprovalDecision, AskContext, Grant, Grants};
use engine::gate::{Gate, GateAsk, GateVerdict};
use engine::hosted::{Call, HostedSpec};
use engine::items::{Attachment, InputIntent, ItemBody, ItemStatus, PlanReviewState};
use engine::modes::MistyMode;
use engine::output::{EngineOutput, TerminalOutcome};
use engine::turn_runner::{Caps, SendOutcome};
use engine::{EngineKind, RequestId, ThreadId, TurnId};
use futures_util::future::BoxFuture;
use serde_json::{json, Value};

use crate::agents::run_control::tool_policy::RunFacts;

use super::item_projection::{Payload, Projector};
use super::modes::ModeKind;
use super::{bridge, gate_policy, plan_review, support};

struct Inner {
    chat_run: Option<String>,
    projector: Projector,
    seq: u64,
    session_id: Option<String>,
    cleanup: Vec<PathBuf>,
    idle: u64,
    closing: bool,
    waiting: usize,
    plans: HashMap<String, (RequestId, i64)>,
}

struct Live {
    key: String,
    engine_run: String,
    account: String,
    conversation: String,
    fingerprint: String,
    hosted: Arc<super::hosted::Hosted>,
    inner: Mutex<Inner>,
}

const FRAMES: [&str; 4] = [
    "rate_limit_event",
    "system/init",
    "system/background_tasks_changed",
    "system/task_updated",
];

static LIVE: LazyLock<Mutex<HashMap<String, Arc<Live>>>> = LazyLock::new(Default::default);
static RUNS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
static ALWAYS: LazyLock<Mutex<Grants>> = LazyLock::new(Default::default);

pub(crate) fn always_store() -> &'static Mutex<Grants> {
    &ALWAYS
}

fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn now_ms() -> i64 {
    plan_review::now_ms()
}

pub(crate) fn owns(run_id: &str) -> bool {
    held(&RUNS).contains_key(run_id)
}

fn live_of(run_id: &str) -> Option<Arc<Live>> {
    let key = held(&RUNS).get(run_id).cloned()?;
    held(&LIVE).get(&key).cloned()
}

fn mode_of(launch: &str) -> MistyMode {
    match launch {
        "bypass" => MistyMode::FullAccess,
        "plan" => MistyMode::Plan,
        "auto" => MistyMode::AcceptEdits,
        _ => MistyMode::Supervised,
    }
}

impl Live {
    fn push(&self, inner: &mut Inner, payloads: Vec<Payload>) {
        let Some(state) = support::state() else {
            return;
        };
        for Payload { kind, data } in payloads {
            if kind == "session" {
                inner.session_id = data.as_str().map(str::to_owned);
            }
            inner.seq += 1;
            state.sink.push(json!({
                "runId": self.engine_run,
                "sessionId": inner.session_id,
                "engine": "claude",
                "seq": inner.seq,
                "kind": kind,
                "data": data,
                "ts": now_ms(),
            }));
        }
    }

    fn on_output(self: &Arc<Self>, output: EngineOutput) {
        let mut inner = held(&self.inner);
        let mut payloads = inner.projector.project_with_items(&output);
        match &output {
            EngineOutput::SessionUpdated(record) => {
                if let Some(report) = record.mcp.as_ref() {
                    support::mcp::record_from_run(
                        &self.engine_run,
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
            EngineOutput::ItemUpserted(item) => match &item.body {
                ItemBody::ApprovalRequest { .. } | ItemBody::InputRequest { .. } => {
                    let before = inner.waiting;
                    if item.status == ItemStatus::Waiting {
                        inner.waiting += 1;
                    } else if item.status.is_terminal() {
                        inner.waiting = inner.waiting.saturating_sub(1);
                    }
                    self.note_waiting(before, inner.waiting);
                }
                ItemBody::ProposedPlan {
                    plan_id,
                    markdown,
                    review,
                    ..
                } => {
                    payloads.extend(self.plan(&mut inner, item, plan_id, markdown, review));
                }
                _ => {}
            },
            _ => {}
        }
        let terminal = match &output {
            EngineOutput::Terminal(terminal) => Some(terminal.clone()),
            _ => None,
        };
        self.push(&mut inner, payloads);
        let chat = inner.chat_run.clone();
        if let Some(terminal) = terminal {
            let stopped = matches!(
                terminal.outcome,
                TerminalOutcome::Interrupted | TerminalOutcome::Cancelled
            );
            if super::core_runner::keeps_session(&terminal) {
                inner.idle += 1;
                let idle = inner.idle;
                drop(inner);
                if stopped {
                    if let Some(chat) = chat {
                        bridge::cancel(&chat);
                    }
                }
                self.reap_when_idle(idle);
            } else {
                inner.closing = true;
                drop(inner);
                if stopped {
                    if let Some(chat) = chat {
                        bridge::cancel(&chat);
                    }
                }
                close(Arc::clone(self));
            }
        }
    }

    #[allow(unused_variables)]
    fn note_waiting(&self, before: usize, after: usize) {
        #[cfg(all(desktop, not(test)))]
        if (before == 0) != (after == 0) {
            crate::host::note_run(&self.engine_run, protocol::RunNote::Waiting(after > 0));
        }
    }

    fn plan(
        &self,
        inner: &mut Inner,
        item: &engine::Item,
        plan_id: &str,
        markdown: &str,
        review: &PlanReviewState,
    ) -> Vec<Payload> {
        let Some(state) = support::state() else {
            return Vec::new();
        };
        match review {
            PlanReviewState::Waiting { request_id } if !inner.plans.contains_key(plan_id) => {
                let native = plan_id.strip_prefix("claude/").unwrap_or(plan_id);
                let Some(mut record) =
                    super::claude::plan_record(native, &json!({ "plan": markdown }))
                else {
                    return Vec::new();
                };
                record.run_id = Some(self.engine_run.clone());
                record.session_id = inner.session_id.clone().unwrap_or_default();
                let _ = item;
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

    fn reap_when_idle(self: &Arc<Self>, idle: u64) {
        let live = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(super::registry::WARM_IDLE).await;
            let Some(live) = live.upgrade() else {
                return;
            };
            let still = {
                let inner = held(&live.inner);
                inner.idle == idle && !inner.closing
            };
            if still && live.hosted.open_turn().is_none() && live.hosted.background().await == 0 {
                close(live);
            }
        });
    }
}

fn close(live: Arc<Live>) {
    {
        let mut lives = held(&LIVE);
        if lives
            .get(&live.key)
            .is_some_and(|kept| Arc::ptr_eq(kept, &live))
        {
            lives.remove(&live.key);
        }
    }
    held(&RUNS).retain(|_, key| *key != live.key);
    tokio::spawn(async move {
        live.hosted.close().await;
        support::mcp::mark_run_ended(&live.engine_run);
        let mut inner = held(&live.inner);
        super::cleanup_staged_files(&std::mem::take(&mut inner.cleanup));
        live.push(
            &mut inner,
            vec![Payload {
                kind: "process_closed",
                data: Value::Null,
            }],
        );
    });
}

pub(crate) fn close_all() {
    let lives: Vec<Arc<Live>> = held(&LIVE).values().cloned().collect();
    for live in lives {
        close(live);
    }
}

pub(crate) fn close_idle() {
    let lives: Vec<Arc<Live>> = held(&LIVE).values().cloned().collect();
    for live in lives {
        if live.hosted.open_turn().is_none() {
            close(live);
        }
    }
}

struct MistyGate {
    live: Arc<OnceLock<Weak<Live>>>,
}

pub(crate) fn always_channel(body: &Value) -> Option<String> {
    [&body["engine"]["channel"], &body["agent_memory"]["conversation_id"]]
        .into_iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|channel| !channel.is_empty())
        .map(str::to_owned)
}

pub(crate) fn always_context(
    engine: EngineKind,
    channel: &str,
    member: &str,
    kind: engine::approvals::RequestKind,
    thread: ThreadId,
    rule: Option<String>,
) -> AskContext {
    AskContext {
        engine,
        thread,
        channel: channel.to_owned(),
        member: member.to_owned(),
        kind,
        rule,
        misty_tool: false,
    }
}

pub(crate) fn writable_roots(run_id: &str, folder: Option<PathBuf>) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = folder
        .or_else(|| super::runs::folder_of(run_id))
        .into_iter()
        .collect();
    let agent = super::runs::request_of(run_id).and_then(|body| {
        body["agent_id"]
            .as_str()
            .filter(|agent| !agent.is_empty())
            .map(str::to_owned)
    });
    if let (Some(agent), Some(app)) = (agent, super::runs::app()) {
        for grant in crate::agents::file_grants::live_for(&app, &agent).unwrap_or_default() {
            if grant.live() && grant.caps.writes() && !roots.contains(&grant.root) {
                roots.push(grant.root);
            }
        }
    }
    roots
}

pub(crate) fn claude_verdict(
    mode: ModeKind,
    planning: bool,
    ask: &GateAsk,
    roots: &[PathBuf],
) -> GateVerdict {
    let after_plan = planning && ask.plan_approved;
    let mut request = match ask.kind {
        engine::approvals::RequestKind::McpElicitation => gate_policy::Request::elicitation(
            &ask.tool,
            ask.input["message"].as_str().unwrap_or(""),
            ask.input["consentOnly"].as_bool().unwrap_or(false),
        ),
        _ => gate_policy::claude_request(&ask.tool, &ask.input),
    };
    let mode = if after_plan { ModeKind::Edits } else { mode };
    if after_plan
        && request.kind == gate_policy::RequestKind::FileChange
        && matches!(request.touches, gate_policy::Touches::Paths(_))
    {
        request.engine_decided = false;
        request.roots = roots.to_vec();
    }
    match gate_policy::verdict(mode, &request) {
        gate_policy::Verdict::Allow => GateVerdict::Allow,
        gate_policy::Verdict::Deny(message) => GateVerdict::Deny(message.into()),
        gate_policy::Verdict::Ask => GateVerdict::Ask,
    }
}

impl Gate for MistyGate {
    fn decide(&self, ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
        let live = self.live.get().and_then(Weak::upgrade);
        Box::pin(async move {
            let Some(live) = live else {
                return GateVerdict::Deny("This run has ended.".into());
            };
            let chat = held(&live.inner).chat_run.clone();
            let Some(body) = chat.as_deref().and_then(super::runs::request_of) else {
                return GateVerdict::Deny("This run has ended.".into());
            };
            let chat = chat.unwrap_or_default();
            let facts = RunFacts::of_request(&chat, &body);
            if super::mcp::names_misty_tool(&ask.tool) && !facts.planning {
                return GateVerdict::Allow;
            }
            if let Some(channel) = always_channel(&body) {
                let context = always_context(
                    EngineKind::Claude,
                    &channel,
                    &live.account,
                    ask.kind,
                    ask.thread.clone(),
                    ask.rule.clone(),
                );
                if held(&ALWAYS).find(&context).is_some() {
                    return GateVerdict::Allow;
                }
            }
            let roots = if facts.planning && ask.plan_approved {
                writable_roots(&chat, None)
            } else {
                Vec::new()
            };
            claude_verdict(facts.mode_kind(), facts.planning, &ask, &roots)
        })
    }

    fn granted(&self, grant: Grant) {
        let Some(live) = self.live.get().and_then(Weak::upgrade) else {
            return;
        };
        let chat = held(&live.inner).chat_run.clone();
        let Some(channel) = chat
            .as_deref()
            .and_then(super::runs::request_of)
            .and_then(|body| always_channel(&body))
        else {
            return;
        };
        let context = always_context(
            grant.engine,
            &channel,
            &live.account,
            grant.kind,
            grant.thread.clone().unwrap_or_else(|| ThreadId::from("")),
            Some(grant.rule.clone()),
        );
        held(&ALWAYS).record(&context, &ApprovalDecision::AllowAlways, grant.created_ms);
    }
}

pub(crate) struct Launch {
    pub(crate) run_id: String,
    pub(crate) account: String,
    pub(crate) conversation: String,
    pub(crate) folder: String,
    pub(crate) session: Option<String>,
    pub(crate) prompt: String,
    pub(crate) images: Vec<String>,
    pub(crate) model: Option<String>,
    pub(crate) effort: Option<String>,
    pub(crate) profile_id: Option<String>,
    pub(crate) permission: String,
    pub(crate) sandboxed: bool,
    pub(crate) mcp_servers: Option<Value>,
    pub(crate) allowed_tools: Option<Vec<String>>,
    pub(crate) system: Option<String>,
    pub(crate) key: Vec<String>,
    pub(crate) runner: super::core_runner::RunnerOptions,
}

fn attachments(prompt: &str, images: &[String], folder: &str) -> Result<Vec<Attachment>, String> {
    if images.is_empty() {
        return Ok(Vec::new());
    }
    let line = super::images::claude_stdin_message(prompt, images, std::path::Path::new(folder))?;
    let message: Value = serde_json::from_str(&line).map_err(|error| error.to_string())?;
    Ok(message["message"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"].as_str() == Some("image"))
        .enumerate()
        .map(|(at, block)| Attachment {
            name: images.get(at).cloned().unwrap_or_default(),
            mime: block["source"]["media_type"].as_str().map(str::to_owned),
            path: images.get(at).cloned(),
            data: block["source"]["data"].as_str().map(str::to_owned),
        })
        .collect())
}

pub(crate) async fn launch(launch: Launch) -> Result<(), String> {
    let state = support::state().ok_or_else(super::not_ready)?;
    let model = match launch.model.clone() {
        Some(model) => Some(model),
        None => super::models::usable::model_for_run("claude").await,
    };
    let prepared = super::claude_core_request(
        state,
        &launch.run_id,
        &launch.folder,
        launch.session.clone(),
        launch.prompt.clone(),
        launch.images.clone(),
        model,
        launch.effort.clone(),
        &launch.permission,
        launch.profile_id.clone(),
        launch.mcp_servers.clone(),
        launch.allowed_tools.clone(),
        launch.system.clone(),
    )?;
    let key = if launch.conversation.is_empty() {
        launch.run_id.clone()
    } else {
        format!("{}\n{}", launch.account, launch.conversation)
    };
    let fingerprint = json!({
        "bin": prepared.bin,
        "folder": launch.folder,
        "permission": launch.permission,
        "model": prepared.req.model,
        "effort": prepared.req.effort,
        "profile": launch.profile_id,
        "tier": prepared.req.service_tier,
        "dirs": prepared.req.additional_dirs,
        "tools": prepared.req.allowed_tools,
        "key": launch.key,
        "caps": launch.runner.caps,
        "limits": launch.runner.limits.claude_args(),
    })
    .to_string();
    let attachments = attachments(&prepared.req.prompt, &prepared.req.images, &launch.folder)?;
    let requested = json!({
        "model": prepared.req.model,
        "effort": prepared.req.effort,
        "reportsServed": true,
    });
    let input = TurnInput {
        turn: TurnId::from(launch.run_id.as_str()),
        text: prepared.req.prompt.clone(),
        attachments,
        sender: launch.account.clone(),
        intent: InputIntent::TurnStart,
    };
    let kept = held(&LIVE).get(&key).cloned();
    let reused = match kept {
        Some(live)
            if live.fingerprint == fingerprint
                && live.hosted.open_turn().is_none()
                && launch.runner.caps.turn_cost_usd.is_none() =>
        {
            Some(live)
        }
        Some(live) => {
            close(live);
            None
        }
        None => None,
    };
    let live = match reused {
        Some(live) => {
            bridge::redirect(&live.engine_run, &launch.run_id);
            live.hosted.set_waker(launch.runner.waker.clone());
            live
        }
        None => open_live(&launch, &key, fingerprint, prepared).await?,
    };
    {
        let mut inner = held(&live.inner);
        inner.chat_run = Some(launch.run_id.clone());
        inner.idle += 1;
        inner.projector.expect_turn(&input.turn);
        live.push(
            &mut inner,
            vec![Payload {
                kind: "launch",
                data: requested,
            }],
        );
    }
    {
        let mut runs = held(&RUNS);
        runs.retain(|_, kept| *kept != key);
        runs.insert(launch.run_id.clone(), key);
    }
    let hosted = Arc::clone(&live.hosted);
    match hosted.send(input, &launch.run_id, Vec::new()).await {
        Ok(SendOutcome::Started) => Ok(()),
        Ok(_) => {
            held(&RUNS).remove(&launch.run_id);
            Err("This thread already has a turn running.".into())
        }
        Err(error) => {
            held(&RUNS).remove(&launch.run_id);
            close(live);
            Err(error.to_string())
        }
    }
}

fn hooks(slot: &Arc<OnceLock<Weak<Live>>>) -> super::hosted::Hooks {
    let sink_slot = Arc::clone(slot);
    let closed_slot = Arc::clone(slot);
    super::hosted::Hooks {
        out: Arc::new(move |output| {
            if let Some(live) = sink_slot.get().and_then(Weak::upgrade) {
                live.on_output(output);
            }
        }),
        gate: Arc::new(MistyGate {
            live: Arc::clone(slot),
        }),
        frames: Some(Arc::new(super::claude::note_frame)),
        closed: Arc::new(move || {
            if let Some(live) = closed_slot.get().and_then(Weak::upgrade) {
                close(live);
            }
        }),
    }
}

pub(crate) fn text_args(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

pub(crate) fn hosted_spec(
    engine: EngineKind,
    thread: &str,
    folder: &str,
    binary: &std::path::Path,
    env: &[(OsString, OsString)],
    caps: Caps,
) -> HostedSpec {
    HostedSpec {
        engine,
        thread: ThreadId::from(thread),
        folder: PathBuf::from(folder),
        extra_dirs: Vec::new(),
        binary: binary.to_path_buf(),
        env: super::hosted::run_env(env, super::resolve::cli_search_path()),
        resume: None,
        selection: Selection::default(),
        policy: RuntimePolicy::of(MistyMode::Supervised, false),
        mcp: Value::Null,
        system: None,
        budget_usd: None,
        args: Vec::new(),
        reported_modes: Vec::new(),
        thread_config: Value::Null,
        writable: Vec::new(),
        observe: Vec::new(),
        caps,
        interrupt_timeout_ms: None,
    }
}

async fn open_live(
    launch: &Launch,
    key: &str,
    fingerprint: String,
    prepared: super::CoreRequest,
) -> Result<Arc<Live>, String> {
    let core = super::claude::core_launch(&prepared.req, &launch.permission)?;
    let slot: Arc<OnceLock<Weak<Live>>> = Arc::new(OnceLock::new());
    let mut env: Vec<(OsString, OsString)> = prepared.env;
    env.extend(core.env);
    let thread = if launch.conversation.is_empty() {
        launch.run_id.clone()
    } else {
        launch.conversation.clone()
    };
    let mut spec = hosted_spec(
        EngineKind::Claude,
        &thread,
        &launch.folder,
        std::path::Path::new(&prepared.bin),
        &env,
        launch.runner.caps,
    );
    spec.extra_dirs = core.extra_dirs;
    spec.resume = prepared
        .req
        .session_id
        .clone()
        .map(|session_id| NativeSession {
            session_id,
            ..NativeSession::default()
        });
    spec.selection = Selection::new(
        prepared.req.model.clone(),
        prepared.req.effort.clone(),
        None,
    );
    spec.policy = RuntimePolicy::of(
        if prepared.req.allowed_tools.is_some() {
            MistyMode::Plan
        } else {
            mode_of(&launch.permission)
        },
        launch.sandboxed,
    );
    spec.budget_usd = launch.runner.caps.turn_cost_usd;
    spec.args = text_args(&core.args);
    spec.args.extend(launch.runner.limits.claude_args());
    spec.reported_modes = super::modes::reported("claude").unwrap_or_default();
    spec.observe = FRAMES.iter().map(|frame| (*frame).to_owned()).collect();
    support::mcp::register_run(&launch.run_id, &launch.folder);
    let opened = super::hosted::open(
        super::hosted::Open {
            live_key: key.to_owned(),
            run_id: launch.run_id.clone(),
            body: super::runs::request_of(&launch.run_id),
            spec,
            waker: launch.runner.waker.clone(),
        },
        hooks(&slot),
    )
    .await;
    let hosted = match opened {
        Ok(hosted) => hosted,
        Err(error) => {
            super::cleanup_staged_files(&core.cleanup);
            return Err(error);
        }
    };
    let live = Arc::new(Live {
        key: key.to_owned(),
        engine_run: launch.run_id.clone(),
        account: launch.account.clone(),
        conversation: launch.conversation.clone(),
        fingerprint,
        hosted,
        inner: Mutex::new(Inner {
            chat_run: Some(launch.run_id.clone()),
            projector: Projector::default(),
            seq: 0,
            session_id: prepared.req.session_id.clone(),
            cleanup: core.cleanup,
            idle: 0,
            closing: false,
            waiting: 0,
            plans: HashMap::new(),
        }),
    });
    let _ = slot.set(Arc::downgrade(&live));
    held(&LIVE).insert(key.to_owned(), Arc::clone(&live));
    Ok(live)
}

pub(crate) fn adopt(info: &protocol::EngineInfo, chat_run: &str, conversation: &str) {
    let key = super::hosted::live_key_of(&info.session).to_owned();
    if held(&LIVE).contains_key(&key) {
        return;
    }
    let slot: Arc<OnceLock<Weak<Live>>> = Arc::new(OnceLock::new());
    let hosted = super::hosted::adopt(info, hooks(&slot));
    let mut projector = Projector::default();
    if let Some(turn) = info.open_turn.as_deref() {
        projector.expect_turn(&TurnId::from(turn));
    }
    let live = Arc::new(Live {
        key: key.clone(),
        engine_run: info.run_id.clone(),
        account: info.account.clone(),
        conversation: conversation.to_owned(),
        fingerprint: String::new(),
        hosted: Arc::clone(&hosted),
        inner: Mutex::new(Inner {
            chat_run: Some(chat_run.to_owned()),
            projector,
            seq: 0,
            session_id: info.native_session.clone(),
            cleanup: Vec::new(),
            idle: 0,
            closing: false,
            waiting: info.waiting.len(),
            plans: HashMap::new(),
        }),
    });
    let _ = slot.set(Arc::downgrade(&live));
    held(&LIVE).insert(key.clone(), live);
    held(&RUNS).insert(chat_run.to_owned(), key);
    super::hosted::follow(&hosted);
}

pub(crate) fn stop(run_id: &str) -> bool {
    let Some(live) = live_of(run_id) else {
        return false;
    };
    let Some(turn) = live
        .hosted
        .open_turn()
        .filter(|turn| turn.as_str() == run_id || turn.as_str().starts_with(&format!("{run_id}+")))
    else {
        return false;
    };
    let _ = turn;
    bridge::cancel(run_id);
    let hosted = Arc::clone(&live.hosted);
    let by = live.account.clone();
    let run = run_id.to_owned();
    tokio::spawn(async move {
        super::core_runner::stop_hosted(hosted, &by, &run).await;
    });
    true
}

pub(crate) async fn answer_question(
    run_id: &str,
    request_id: &str,
    answers: Option<Value>,
) -> Option<Result<(), String>> {
    let live = live_of(run_id)?;
    let request = RequestId::from(request_id);
    if !live.hosted.has_request(&request) {
        return None;
    }
    let account = live.account.clone();
    Some(
        live.hosted
            .answer_by(
                request,
                RequestAnswer::Input(answers.unwrap_or_else(|| json!({}))),
                &account,
            )
            .await,
    )
}

pub(crate) fn holds_plan(plan_id: &str) -> bool {
    held(&LIVE)
        .values()
        .any(|live| held(&live.inner).plans.contains_key(plan_id))
}

pub(crate) async fn answer_plan(
    plan_id: &str,
    decision: plan_review::PlanDecision,
    feedback: Option<String>,
) -> Result<(), String> {
    let found = held(&LIVE).values().find_map(|live| {
        held(&live.inner)
            .plans
            .get(plan_id)
            .map(|(request, _)| (Arc::clone(live), request.clone()))
    });
    let Some((live, request)) = found else {
        return Err("the native plan request is no longer parked for this session".into());
    };
    let answer = match decision {
        plan_review::PlanDecision::Approve => PlanDecision::Approve,
        _ => PlanDecision::KeepPlanning { note: feedback },
    };
    let account = live.account.clone();
    live.hosted
        .answer_by(request, RequestAnswer::Plan(answer), &account)
        .await
}

pub(crate) async fn answer_approval(
    run_id: &str,
    request_id: &str,
    decision: Value,
    by_user: Option<&str>,
) -> Result<(), String> {
    let decision: ApprovalDecision =
        serde_json::from_value(decision).map_err(|_| "That isn't an answer Misty knows.")?;
    let live = live_of(run_id).ok_or("That turn has ended.")?;
    let account = by_user.map_or_else(|| live.account.clone(), str::to_owned);
    live.hosted
        .answer_by(
            RequestId::from(request_id),
            RequestAnswer::Approval(decision),
            &account,
        )
        .await
}

// A session may span many turns. Its launch ID owns the MCP report.
// Never fall back to another chat in the same folder or a cold process.
pub(crate) fn mcp_session_run(account: &str, conversation: &str) -> Option<String> {
    let live = {
        let lives = held(&LIVE);
        let mut matches = lives.values().filter(|live| live.account == account && live.conversation == conversation);
        let only = matches.next()?.clone();
        if matches.next().is_some() {
            return None;
        }
        only
    };
    let open = !held(&live.inner).closing;
    open.then(|| live.engine_run.clone())
}

pub(crate) async fn context_usage(account: &str, conversation: &str) -> Option<Value> {
    let live = held(&LIVE)
        .values()
        .find(|live| live.account == account && live.conversation == conversation)
        .cloned()?;
    live.hosted
        .call(Call::ContextUsage)
        .await
        .ok()
        .filter(|usage| !usage.is_null())
}

pub(crate) async fn holds(account: &str, conversation: &str) -> bool {
    let live = held(&LIVE)
        .values()
        .find(|live| live.account == account && live.conversation == conversation)
        .cloned();
    match live {
        Some(live) => live.hosted.running().await,
        None => false,
    }
}

pub(crate) async fn stop_task(account: &str, conversation: &str, task: &str) -> Result<(), String> {
    let live = held(&LIVE)
        .values()
        .find(|live| live.account == account && live.conversation == conversation)
        .cloned()
        .ok_or("Claude Code isn't running for this chat.")?;
    live.hosted
        .call(Call::StopTask {
            task: task.to_owned(),
        })
        .await
        .map(|_| ())
}

pub(crate) async fn steer(
    run_id: &str,
    text: String,
    message_id: &str,
) -> Option<Result<bool, String>> {
    let live = live_of(run_id)?;
    let turn = live.hosted.open_turn()?;
    let input = TurnInput {
        turn,
        text,
        attachments: Vec::new(),
        sender: live.account.clone(),
        intent: InputIntent::Steer,
    };
    Some(
        match live.hosted.send(input, message_id, Vec::new()).await {
            Ok(SendOutcome::Steered) => Ok(true),
            Ok(_) => Ok(false),
            Err(error) => Err(error.to_string()),
        },
    )
}

#[cfg(test)]
#[path = "claude_core_tests.rs"]
mod tests;
