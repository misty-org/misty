use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, Weak};

use engine::acp::client_policy;
use engine::adapter::{
    NativeSession, PlanDecision, RequestAnswer, RuntimePolicy, Selection, TurnInput,
};
use engine::approvals::{ApprovalDecision, Grant, Grants};
use engine::engine::AcpFlavor;
use engine::gate::{Gate, GateAsk, GateVerdict};
use engine::items::{Attachment, InputIntent, ItemBody, ItemStatus, PlanReviewState};
use engine::modes::MistyMode;
use engine::output::{EngineOutput, TerminalOutcome};
use engine::turn_runner::SendOutcome;
use engine::{EngineKind, RequestId, ThreadId, TurnId};
use futures_util::future::BoxFuture;
use serde_json::{json, Value};

use crate::agents::run_control::tool_policy::RunFacts;

use super::item_projection::{Payload, Projector};
use super::{bridge, plan_review, support};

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
    engine: &'static str,
    kind: EngineKind,
    engine_run: String,
    account: String,
    folder: String,
    roots: Vec<PathBuf>,
    fingerprint: String,
    hosted: Arc<super::hosted::Hosted>,
    inner: Mutex<Inner>,
}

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

pub(crate) fn flavor_of(engine: &str) -> Option<AcpFlavor> {
    match engine {
        "grok" => Some(AcpFlavor::Grok),
        "gemini" => Some(AcpFlavor::Gemini),
        "agy" => Some(AcpFlavor::Agy),
        "opencode" => Some(AcpFlavor::OpenCode),
        "cursor" => Some(AcpFlavor::Cursor),
        "kiro" => Some(AcpFlavor::Kiro),
        "pi" => Some(AcpFlavor::Pi),
        "muse" => Some(AcpFlavor::Muse),
        "fx" => Some(AcpFlavor::Fx),
        _ => None,
    }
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

fn plan_title(plan: &str) -> String {
    plan.lines()
        .map(|line| line.trim_start_matches('#').trim())
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(80).collect())
        .unwrap_or_else(|| "Plan".to_owned())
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
                "engine": self.engine,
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
        if let EngineOutput::ItemUpserted(item) = &output {
            match &item.body {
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
                } => payloads.extend(self.plan(&mut inner, plan_id, markdown, review)),
                _ => {}
            }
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
        plan_id: &str,
        markdown: &str,
        review: &PlanReviewState,
    ) -> Vec<Payload> {
        let Some(state) = support::state() else {
            return Vec::new();
        };
        match review {
            PlanReviewState::Waiting { request_id } if !inner.plans.contains_key(plan_id) => {
                let native = plan_id
                    .split_once('/')
                    .map_or(plan_id, |(_, native)| native);
                let mut record = plan_review::PlanReview {
                    plan_id: plan_id.to_owned(),
                    engine: self.engine.to_owned(),
                    session_id: inner.session_id.clone().unwrap_or_default(),
                    workspace_path: self.folder.clone(),
                    run_id: Some(self.engine_run.clone()),
                    revision: 0,
                    title: plan_title(markdown),
                    content: markdown.to_owned(),
                    content_hash: plan_review::content_hash(markdown),
                    complete: true,
                    review_kind: plan_review::PlanReviewKind::NativeRequest,
                    native_plan_id: Some(native.to_owned()),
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
            if still && live.hosted.open_turn().is_none() {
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
            let chat = held(&live.inner).chat_run.clone();
            let Some(body) = chat.as_deref().and_then(super::runs::request_of) else {
                return GateVerdict::Deny("This run has ended.".into());
            };
            let facts = RunFacts::of_request(chat.as_deref().unwrap_or(""), &body);
            if let Some(channel) = super::claude_core::always_channel(&body) {
                let context = super::claude_core::always_context(
                    live.kind,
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
            verdict(&ask, &live.roots, facts.planning)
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
            .and_then(|body| super::claude_core::always_channel(&body))
        else {
            return;
        };
        let context = super::claude_core::always_context(
            live.kind,
            &channel,
            &live.account,
            grant.kind,
            grant.thread.clone().unwrap_or_else(|| ThreadId::from("")),
            Some(grant.rule.clone()),
        );
        held(&ALWAYS).record(&context, &ApprovalDecision::AllowAlways, grant.created_ms);
    }
}

pub(crate) fn verdict(ask: &GateAsk, roots: &[PathBuf], planning: bool) -> GateVerdict {
    client_policy::verdict(&ask.input, roots, planning && !ask.plan_approved)
}

pub(crate) struct Launch {
    pub(crate) engine: &'static str,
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
    pub(crate) system: Option<String>,
    pub(crate) key: Vec<String>,
    pub(crate) runner: super::core_runner::RunnerOptions,
}

fn attachments(images: &[String], folder: &str) -> Result<Vec<Attachment>, String> {
    images
        .iter()
        .map(|raw| {
            let (mime, data) = super::images::load_image(raw, std::path::Path::new(folder))?;
            Ok(Attachment {
                name: raw.clone(),
                mime: Some(mime),
                path: Some(raw.clone()),
                data: Some(data),
            })
        })
        .collect()
}

pub(crate) async fn launch(launch: Launch) -> Result<(), String> {
    let flavor = flavor_of(launch.engine).ok_or("That engine has no adapter.")?;
    if flavor == AcpFlavor::Gemini {
        super::gemini::verify_run(launch.runner.limits, launch.mcp_servers.as_ref())?;
    }
    let state = support::state().ok_or_else(super::not_ready)?;
    let model = match launch.model.clone() {
        Some(model) => Some(model),
        None if flavor == AcpFlavor::Gemini => None,
        None => super::models::usable::model_for_run(launch.engine).await,
    };
    let (prepared, cleanup) = super::acp_core_request(
        state,
        launch.engine,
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
        launch.system.clone(),
    )?;
    let gemini_context = if flavor == AcpFlavor::Gemini {
        super::gemini::preflight(&prepared.bin, &prepared.req.workspace).await?;
        // Never reuse old instructions or a stale connector token on another turn.
        Some(super::gemini::context_id(&prepared.req))
    } else {
        None
    };
    let key = if launch.conversation.is_empty() {
        launch.run_id.clone()
    } else {
        format!(
            "{}\n{}\n{}",
            launch.engine, launch.account, launch.conversation
        )
    };
    let fingerprint = json!({
        "bin": prepared.bin,
        "folder": launch.folder,
        "permission": launch.permission,
        "model": prepared.req.model,
        "effort": prepared.req.effort,
        "profile": launch.profile_id,
        "gemini_context": gemini_context,
        "dirs": prepared.req.additional_dirs,
        "key": launch.key,
        "caps": launch.runner.caps,
        "limits": launch.runner.limits.grok_args(&[]),
        "hosted": launch.runner.limits.hosted,
    })
    .to_string();
    let attachments = match attachments(&prepared.req.images, &launch.folder) {
        Ok(attachments) => attachments,
        Err(error) => {
            super::cleanup_staged_files(&cleanup);
            return Err(error);
        }
    };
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
        Some(live) if live.fingerprint == fingerprint && live.hosted.open_turn().is_none() => {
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
            super::cleanup_staged_files(&cleanup);
            bridge::redirect(&live.engine_run, &launch.run_id);
            live.hosted.set_waker(launch.runner.waker.clone());
            live
        }
        None => open_live(&launch, flavor, &key, fingerprint, prepared, cleanup).await?,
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

fn deny_rules() -> Vec<OsString> {
    super::transcripts::tool_read_rules(|path| path.to_string_lossy().replace('\\', "/"))
        .into_iter()
        .flat_map(|rule| [OsString::from("--deny"), OsString::from(rule)])
        .collect()
}

fn hooks(
    slot: &Arc<OnceLock<Weak<Live>>>,
    engine: &'static str,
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
        frames: Some(Arc::new(move |frame: &Value| {
            super::reported::acp_update_in(engine, Some(&folder), &frame["params"]);
        })),
        closed: Arc::new(move || {
            if let Some(live) = closed_slot.get().and_then(Weak::upgrade) {
                close(live);
            }
        }),
    }
}

async fn open_live(
    launch: &Launch,
    flavor: AcpFlavor,
    key: &str,
    fingerprint: String,
    prepared: super::CoreRequest,
    cleanup: Vec<PathBuf>,
) -> Result<Arc<Live>, String> {
    let slot: Arc<OnceLock<Weak<Live>>> = Arc::new(OnceLock::new());
    let engine = launch.engine;
    let folder = PathBuf::from(&launch.folder);
    let extra_dirs: Vec<PathBuf> = prepared
        .req
        .additional_dirs
        .iter()
        .map(PathBuf::from)
        .collect();
    let mut roots = vec![folder.clone()];
    roots.extend(extra_dirs.iter().cloned());
    let thread = if launch.conversation.is_empty() {
        launch.run_id.clone()
    } else {
        launch.conversation.clone()
    };
    let mut spec = super::claude_core::hosted_spec(
        EngineKind::Acp(flavor),
        &thread,
        &launch.folder,
        std::path::Path::new(&prepared.bin),
        &prepared.env,
        launch.runner.caps,
    );
    spec.extra_dirs = extra_dirs;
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
    spec.policy = RuntimePolicy::of(mode_of(&launch.permission), launch.sandboxed);
    spec.mcp = prepared.req.mcp_servers.clone().unwrap_or(Value::Null);
    spec.system = prepared.req.system.clone();
    spec.args = if flavor == AcpFlavor::Grok {
        super::claude_core::text_args(&deny_rules())
    } else {
        Vec::new()
    };
    if flavor == AcpFlavor::Grok && launch.runner.limits != Default::default() {
        let servers = tokio::task::spawn_blocking(|| crate::config::mcp::server_names(None))
            .await
            .map_err(|error| error.to_string())?;
        spec.args
            .extend(launch.runner.limits.grok_args(&servers));
        for (key, value) in launch.runner.limits.grok_env() {
            spec.env.retain(|(have, _)| have != key);
            spec.env.push(((*key).to_string(), (*value).to_string()));
        }
    }
    spec.writable = super::claude_core::writable_roots(&launch.run_id, Some(folder.clone()))
        .into_iter()
        .skip(1)
        .collect();
    spec.observe = vec!["session/update:available_commands_update".to_owned()];
    support::mcp::register_run(&launch.run_id, &launch.folder);
    let opened = super::hosted::open(
        super::hosted::Open {
            live_key: key.to_owned(),
            run_id: launch.run_id.clone(),
            body: super::runs::request_of(&launch.run_id),
            spec,
            waker: launch.runner.waker.clone(),
        },
        hooks(&slot, engine, folder),
    )
    .await;
    let hosted = match opened {
        Ok(hosted) => hosted,
        Err(error) => {
            super::cleanup_staged_files(&cleanup);
            return Err(error);
        }
    };
    let live = Arc::new(Live {
        key: key.to_owned(),
        engine,
        kind: EngineKind::Acp(flavor),
        engine_run: launch.run_id.clone(),
        account: launch.account.clone(),
        folder: launch.folder.clone(),
        roots,
        fingerprint,
        hosted,
        inner: Mutex::new(Inner {
            chat_run: Some(launch.run_id.clone()),
            projector: Projector::default(),
            seq: 0,
            session_id: prepared.req.session_id.clone(),
            cleanup,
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

pub(crate) fn adopt(info: &protocol::EngineInfo, chat_run: &str, folder: &str) {
    let (engine, flavor) = match info.engine.as_str() {
        "grok" => ("grok", AcpFlavor::Grok),
        "gemini" => ("gemini", AcpFlavor::Gemini),
        "agy" => ("agy", AcpFlavor::Agy),
        "opencode" => ("opencode", AcpFlavor::OpenCode),
        "cursor" => ("cursor", AcpFlavor::Cursor),
        "kiro" => ("kiro", AcpFlavor::Kiro),
        "pi" => ("pi", AcpFlavor::Pi),
        "muse" => ("muse", AcpFlavor::Muse),
        "fx" => ("fx", AcpFlavor::Fx),
        _ => return,
    };
    let key = super::hosted::live_key_of(&info.session).to_owned();
    if held(&LIVE).contains_key(&key) {
        return;
    }
    let slot: Arc<OnceLock<Weak<Live>>> = Arc::new(OnceLock::new());
    let hosted = super::hosted::adopt(info, hooks(&slot, engine, PathBuf::from(folder)));
    let mut projector = Projector::default();
    if let Some(turn) = info.open_turn.as_deref() {
        projector.expect_turn(&TurnId::from(turn));
    }
    let live = Arc::new(Live {
        key: key.clone(),
        engine,
        kind: EngineKind::Acp(flavor),
        engine_run: info.run_id.clone(),
        account: info.account.clone(),
        folder: folder.to_owned(),
        roots: super::claude_core::writable_roots(chat_run, Some(PathBuf::from(folder))),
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
        .filter(|turn| turn.as_str() == run_id)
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
    let answer = match answers {
        Some(answers) => RequestAnswer::Input(answers),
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
#[path = "acp_core_tests.rs"]
mod tests;
