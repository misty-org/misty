//! The live sessions behind every engine: one warm process per conversation, its turns, its
//! questions and its plans. What differs between engines lives in `claude_core`, `codex_core` and
//! `acp_core`.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, Weak};

use misty_agents::engine::adapter::{
    NativeSession, PlanDecision, RequestAnswer, RuntimePolicy, Selection, TurnInput,
};
use misty_agents::engine::approvals::ApprovalDecision;
use misty_agents::engine::engine::AcpFlavor;
use misty_agents::engine::gate::{Gate, GateAsk, GateVerdict};
use misty_agents::engine::hosted::{Call, HostedSpec};
use misty_agents::engine::items::{Attachment, InputIntent, ItemBody, ItemStatus, PlanReviewState};
use misty_agents::engine::modes::MistyMode;
use misty_agents::engine::output::{EngineOutput, TerminalOutcome};
use misty_agents::engine::turn_runner::SendOutcome;
use misty_agents::engine::{EngineKind, RequestId, ThreadId, TurnId};
use futures_util::future::BoxFuture;
use serde_json::{json, Value};

use crate::agents::run_control::tool_policy::RunFacts;

use super::item_projection::{Payload, Projector};
use super::{acp_core, bridge, claude_core, codex_core, plan_review, support};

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
    kind: EngineKind,
    engine_run: String,
    account: String,
    conversation: String,
    folder: String,
    roots: Vec<PathBuf>,
    fingerprint: String,
    /// The background program started this one for a turn of its own. It closes after it, because the chat goes on in
    /// a process the app starts.
    once: bool,
    hosted: Arc<super::hosted::Hosted>,
    inner: Mutex<Inner>,
}

static LIVE: LazyLock<Mutex<HashMap<String, Arc<Live>>>> = LazyLock::new(Default::default);
static RUNS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn now_ms() -> i64 {
    plan_review::now_ms()
}

/// The engine a run names, when Misty has an adapter for it.
pub(crate) fn kind_of(engine: &str) -> Option<EngineKind> {
    EngineKind::from_id(engine).filter(|kind| *kind != EngineKind::ACP)
}

fn live_of(run_id: &str) -> Option<Arc<Live>> {
    let key = held(&RUNS).get(run_id).cloned()?;
    held(&LIVE).get(&key).cloned()
}

pub(super) fn mode_of(launch: &str) -> MistyMode {
    match launch {
        "bypass" => MistyMode::FullAccess,
        "plan" => MistyMode::Plan,
        "auto" => MistyMode::AcceptEdits,
        _ => MistyMode::Supervised,
    }
}

fn plan_title(plan: &str, kind: EngineKind) -> String {
    plan.lines()
        .map(|line| line.trim_start_matches('#').trim())
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(80).collect())
        .unwrap_or_else(|| format!("{} plan", kind.display_name()))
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
                "engine": self.kind.id(),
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
                    payloads.extend(self.plan(&mut inner, plan_id, markdown, review));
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
                let wait = if self.once {
                    std::time::Duration::ZERO
                } else {
                    super::registry::WARM_IDLE
                };
                self.reap_when_idle(idle, wait);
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
        #[cfg(not(test))]
        if (before == 0) != (after == 0) {
            crate::host::note_run(&self.engine_run, misty_core::protocol::RunNote::Waiting(after > 0));
        }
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
                    run_id: Some(self.engine_run.clone()),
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

    fn skills_for(&self, text: &str) -> Vec<(String, String)> {
        if self.kind == EngineKind::Codex {
            codex_core::skills_for(text, &self.folder)
        } else {
            Vec::new()
        }
    }

    /// Codex ends its turn before the person answers its plan, so the session has to wait.
    fn holds_codex_plan(&self, inner: &Inner) -> bool {
        self.kind == EngineKind::Codex && !inner.plans.is_empty()
    }

    /// Whether the running process can take this turn too.
    fn can_take(&self, launch: &Launch, fingerprint: &str) -> bool {
        self.fingerprint == fingerprint
            && self.hosted.open_turn().is_none()
            && !self.holds_codex_plan(&held(&self.inner))
            // Claude Code takes a turn's cost limit only when it starts.
            && !(launch.kind == EngineKind::Claude && launch.runner.caps.turn_cost_usd.is_some())
    }

    fn reap_when_idle(self: &Arc<Self>, idle: u64, wait: std::time::Duration) {
        let live = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            let Some(live) = live.upgrade() else {
                return;
            };
            let still = {
                let inner = held(&live.inner);
                inner.idle == idle && !inner.closing && !live.holds_codex_plan(&inner)
            };
            if still
                && live.hosted.open_turn().is_none()
                && (live.kind != EngineKind::Claude || live.hosted.background().await == 0)
            {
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

impl Gate for MistyGate {
    fn decide(&self, ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
        let live = self.live.get().and_then(Weak::upgrade);
        Box::pin(async move {
            let Some(live) = live else {
                return GateVerdict::Deny("This run has ended.".into());
            };
            let chat = held(&live.inner).chat_run.clone().unwrap_or_default();
            let Some(body) = super::runs::request_of(&chat) else {
                return GateVerdict::Deny("This run has ended.".into());
            };
            let facts = RunFacts::of_request(&chat, &body);
            let folder = std::path::Path::new(&live.folder);
            let answers = super::folder_answers::now(&chat, folder, &live.roots);
            let (reach, roots) = match answers {
                Ok(answers) => answers,
                Err(error) => return GateVerdict::Deny(error),
            };
            let (kind, touches) = match live.kind {
                EngineKind::Claude => claude_core::touches(&ask),
                EngineKind::Codex => codex_core::touches(&ask),
                EngineKind::Acp(_) => acp_core::touches(&ask),
            };
            if let Some(why) = super::folder_answers::refusal(&reach, kind, &touches, folder) {
                return GateVerdict::Deny(why);
            }
            match live.kind {
                EngineKind::Claude => claude_core::decide(&ask, &facts, &chat),
                EngineKind::Codex => {
                    codex_core::verdict(facts.mode_kind(), facts.planning, &ask, &roots)
                }
                EngineKind::Acp(_) => acp_core::verdict(&ask, &roots, facts.planning),
            }
        })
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

pub(crate) struct Launch {
    pub(crate) kind: EngineKind,
    pub(crate) run_id: String,
    pub(crate) account: String,
    pub(crate) conversation: String,
    pub(crate) folder: String,
    /// Where the agent keeps its own notes for the project.
    pub(crate) notes: Option<PathBuf>,
    pub(crate) session: Option<String>,
    pub(crate) prompt: String,
    pub(crate) images: Vec<String>,
    pub(crate) model: Option<String>,
    pub(crate) effort: Option<String>,
    pub(crate) profile_id: Option<String>,
    pub(crate) permission: String,
    pub(crate) sandboxed: bool,
    pub(crate) mcp_servers: Option<Value>,
    pub(crate) system: Option<String>,
    pub(crate) key: Vec<String>,
    pub(crate) runner: super::core_runner::RunnerOptions,
}

/// What an engine needs to start, before a session is opened or reused.
pub(super) struct Prepared {
    pub(super) req: super::SendRequest,
    pub(super) bin: PathBuf,
    pub(super) args: Vec<OsString>,
    pub(super) env: Vec<(OsString, OsString)>,
    pub(super) extra_dirs: Vec<PathBuf>,
    pub(super) attachments: Vec<Attachment>,
    pub(super) config: Value,
    /// Anything else that means a running session can't be reused.
    pub(super) identity: Value,
    pub(super) cleanup: Vec<PathBuf>,
}

async fn prepare(launch: &Launch) -> Result<Prepared, String> {
    let engine = launch.kind.id();
    let gemini = launch.kind == EngineKind::Acp(AcpFlavor::Gemini);
    support::state().ok_or_else(super::not_ready)?;
    let model = match launch.model.clone() {
        Some(model) => Some(model),
        None if gemini => None,
        None => super::models::usable::model_for_run(engine).await,
    };
    let folders =
        super::folder_answers::for_launch(&launch.run_id, &launch.folder, launch.notes.as_deref())?;
    let full_access = mode_of(&launch.permission) == MistyMode::FullAccess;
    if let Some(refusal) =
        super::folder_answers::cannot_start(launch.kind, full_access, &launch.folder, &folders)
    {
        return Err(refusal);
    }
    let mut started = super::prepare_launch(
        engine,
        &launch.folder,
        launch.session.clone(),
        launch.prompt.clone(),
        Vec::new(),
        Some(launch.images.clone()),
        model,
        launch.effort.clone(),
        Some(launch.permission.clone()),
        folders,
        launch.profile_id.clone(),
        launch.mcp_servers.clone(),
        launch.system.clone(),
    )?;
    if launch.kind == EngineKind::Codex {
        super::codex_provider_env::apply(&mut started.built.command).await;
    }
    let command = started.built.command.as_std();
    let mut prepared = Prepared {
        bin: PathBuf::from(&started.bin),
        args: Vec::new(),
        env: command
            .get_envs()
            .filter_map(|(key, value)| Some((key.to_owned(), value?.to_owned())))
            .collect(),
        extra_dirs: started
            .req
            .additional_dirs
            .iter()
            .map(PathBuf::from)
            .collect(),
        attachments: Vec::new(),
        config: Value::Null,
        identity: Value::Null,
        cleanup: std::mem::take(&mut started.built.cleanup_files),
        req: started.req,
    };
    let ready = match launch.kind {
        EngineKind::Claude => claude_core::prepare(&mut prepared, launch),
        EngineKind::Codex => {
            let command = started.built.command.as_std();
            codex_core::prepare(&mut prepared, launch, command);
            Ok(())
        }
        EngineKind::Acp(flavor) => acp_core::prepare(&mut prepared, launch, flavor).await,
    };
    if let Err(error) = ready {
        super::cleanup_staged_files(&prepared.cleanup);
        return Err(error);
    }
    Ok(prepared)
}

/// What a running process was started with. A turn that needs anything else gets a new process,
/// which picks up the conversation. The MCP servers carry a token, so only their hash is in here.
fn fingerprint(launch: &Launch, prepared: &Prepared) -> String {
    let servers = prepared.req.mcp_servers.as_ref().map(Value::to_string);
    json!({
        "bin": prepared.bin,
        "folder": launch.folder,
        "permission": launch.permission,
        "model": prepared.req.model,
        "effort": prepared.req.effort,
        "profile": launch.profile_id,
        "tier": prepared.req.service_tier,
        "dirs": prepared.req.additional_dirs,
        "closed": prepared.req.closed_folders.iter().map(|(root, access)| {
            json!([root, *access == misty_core::files::Access::Read])
        }).collect::<Vec<_>>(),
        "mcp": servers.map(|servers| blake3::hash(servers.as_bytes()).to_hex().to_string()),
        "identity": prepared.identity,
        "key": launch.key,
        "caps": launch.runner.caps,
    })
    .to_string()
}

pub(crate) async fn launch(launch: Launch) -> Result<(), String> {
    let mut prepared = prepare(&launch).await?;
    let key = if launch.conversation.is_empty() {
        launch.run_id.clone()
    } else {
        format!(
            "{}\n{}\n{}",
            launch.kind.id(),
            launch.account,
            launch.conversation
        )
    };
    let fingerprint = fingerprint(&launch, &prepared);
    let input = TurnInput {
        turn: TurnId::from(launch.run_id.as_str()),
        text: prepared.req.prompt.clone(),
        attachments: std::mem::take(&mut prepared.attachments),
        sender: launch.account.clone(),
        intent: InputIntent::TurnStart,
    };
    let requested = json!({
        "model": prepared.req.model,
        "effort": prepared.req.effort,
        "reportsServed": true,
    });
    let kept = held(&LIVE).get(&key).cloned();
    let reused = match kept {
        Some(live) if live.can_take(&launch, &fingerprint) => Some(live),
        Some(live) => {
            close(live);
            None
        }
        None => None,
    };
    let live = match reused {
        Some(live) => {
            super::cleanup_staged_files(&prepared.cleanup);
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
    let skills = live.skills_for(&input.text);
    match hosted.send(input, &launch.run_id, skills).await {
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

fn hooks(
    slot: &Arc<OnceLock<Weak<Live>>>,
    kind: EngineKind,
    folder: PathBuf,
) -> super::hosted::Hooks {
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
        frames: Some(Arc::new(move |frame: &Value| match kind {
            EngineKind::Claude => super::claude::note_frame(frame),
            EngineKind::Codex => codex_core::note_frame(frame),
            EngineKind::Acp(_) => {
                super::reported::acp_update_in(kind.id(), Some(&folder), &frame["params"]);
            }
        })),
        closed: Arc::new(move || {
            if let Some(live) = closed_slot.get().and_then(Weak::upgrade) {
                close(live);
            }
        }),
    }
}

/// How the host starts the engine's process.
fn hosted_spec(launch: &Launch, prepared: &Prepared) -> HostedSpec {
    let thread = if launch.conversation.is_empty() {
        launch.run_id.clone()
    } else {
        launch.conversation.clone()
    };
    let mut spec = HostedSpec {
        engine: launch.kind,
        thread: ThreadId::from(thread.as_str()),
        folder: PathBuf::from(&launch.folder),
        extra_dirs: prepared.extra_dirs.clone(),
        binary: prepared.bin.clone(),
        env: super::hosted::run_env(&prepared.env, super::resolve::cli_search_path()),
        resume: prepared
            .req
            .session_id
            .clone()
            .map(|session_id| NativeSession {
                session_id,
                ..NativeSession::default()
            }),
        selection: Selection::new(
            prepared.req.model.clone(),
            prepared.req.effort.clone(),
            None,
        ),
        policy: RuntimePolicy::of(mode_of(&launch.permission), launch.sandboxed),
        mcp: Value::Null,
        system: None,
        budget_usd: None,
        args: prepared
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect(),
        reported_modes: Vec::new(),
        thread_config: Value::Null,
        writable: Vec::new(),
        observe: Vec::new(),
        caps: launch.runner.caps,
        interrupt_timeout_ms: None,
    };
    match launch.kind {
        EngineKind::Claude => claude_core::tune(&mut spec, launch, prepared),
        EngineKind::Codex => codex_core::tune(&mut spec, launch, prepared),
        EngineKind::Acp(_) => acp_core::tune(&mut spec, launch, prepared),
    }
    spec
}

async fn open_live(
    launch: &Launch,
    key: &str,
    fingerprint: String,
    prepared: Prepared,
) -> Result<Arc<Live>, String> {
    let slot: Arc<OnceLock<Weak<Live>>> = Arc::new(OnceLock::new());
    let folder = PathBuf::from(&launch.folder);
    let mut roots = vec![folder.clone()];
    roots.extend(prepared.extra_dirs.iter().cloned());
    let spec = hosted_spec(launch, &prepared);
    support::mcp::register_run(&launch.run_id, &launch.folder);
    let opened = super::hosted::open(
        super::hosted::Open {
            live_key: key.to_owned(),
            run_id: launch.run_id.clone(),
            body: super::runs::request_of(&launch.run_id),
            spec,
            waker: launch.runner.waker.clone(),
        },
        hooks(&slot, launch.kind, folder),
    )
    .await;
    let hosted = match opened {
        Ok(hosted) => hosted,
        Err(error) => {
            super::cleanup_staged_files(&prepared.cleanup);
            return Err(error);
        }
    };
    let live = Arc::new(Live {
        key: key.to_owned(),
        kind: launch.kind,
        engine_run: launch.run_id.clone(),
        account: launch.account.clone(),
        conversation: launch.conversation.clone(),
        folder: launch.folder.clone(),
        roots,
        fingerprint,
        once: false,
        hosted,
        inner: Mutex::new(Inner {
            chat_run: Some(launch.run_id.clone()),
            projector: Projector::default(),
            seq: 0,
            session_id: prepared.req.session_id.clone(),
            cleanup: prepared.cleanup,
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

pub(crate) fn adopt(
    info: &misty_core::protocol::EngineInfo,
    chat_run: &str,
    conversation: &str,
    folder: &str,
    once: bool,
) {
    let Some(kind) = kind_of(&info.engine) else {
        return;
    };
    let key = super::hosted::live_key_of(&info.session).to_owned();
    if held(&LIVE).contains_key(&key) {
        return;
    }
    let slot: Arc<OnceLock<Weak<Live>>> = Arc::new(OnceLock::new());
    let hosted = super::hosted::adopt(info, hooks(&slot, kind, PathBuf::from(folder)));
    let mut projector = Projector::default();
    if let Some(turn) = info.open_turn.as_deref() {
        projector.expect_turn(&TurnId::from(turn));
    }
    let live = Arc::new(Live {
        key: key.clone(),
        kind,
        engine_run: info.run_id.clone(),
        account: info.account.clone(),
        conversation: conversation.to_owned(),
        folder: folder.to_owned(),
        roots: writable_roots(chat_run, Some(PathBuf::from(folder))),
        fingerprint: String::new(),
        once,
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
    let running = live.hosted.open_turn().is_some_and(|turn| {
        turn.as_str() == run_id || turn.as_str().starts_with(&format!("{run_id}+"))
    });
    if !running {
        return false;
    }
    bridge::cancel(run_id);
    let hosted = Arc::clone(&live.hosted);
    let by = live.account.clone();
    let run = run_id.to_owned();
    tokio::spawn(async move {
        super::core_runner::stop_hosted(hosted, &by, &run).await;
    });
    true
}

/// Stops a run's turn, when it has one, and then closes its engine with all it left running.
pub(crate) fn end(run_id: &str) {
    let Some(live) = live_of(run_id) else {
        return;
    };
    let run = run_id.to_owned();
    tokio::spawn(async move {
        if live.hosted.open_turn().is_some() {
            super::core_runner::stop_hosted(Arc::clone(&live.hosted), &live.account, &run).await;
        }
        close(live);
    });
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
    let answer = match answers {
        Some(answers) => RequestAnswer::Input(answers),
        None if live.kind == EngineKind::Claude => RequestAnswer::Input(json!({})),
        None => RequestAnswer::Approval(ApprovalDecision::Deny),
    };
    Some(live.hosted.answer_by(request, answer, &account).await)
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

pub(crate) async fn context_usage(account: &str, conversation: &str) -> Option<Value> {
    let live = held(&LIVE)
        .values()
        .find(|live| {
            live.kind == EngineKind::Claude
                && live.account == account
                && live.conversation == conversation
        })
        .cloned()?;
    live.hosted
        .call(Call::ContextUsage)
        .await
        .ok()
        .filter(|usage| !usage.is_null())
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
    let skills = live.skills_for(&input.text);
    Some(match live.hosted.send(input, message_id, skills).await {
        Ok(SendOutcome::Steered) => Ok(true),
        Ok(_) => Ok(false),
        Err(error) => Err(error.to_string()),
    })
}

#[cfg(test)]
#[path = "live_runs_tests.rs"]
mod tests;
