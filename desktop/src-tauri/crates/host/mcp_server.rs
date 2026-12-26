//! Headless Host MCP Tool Server (Milestones 4 & 5).
//!
//! Answers MCP JSON-RPC calls directly inside `misty-agents host` on port `47601`
//! with ZERO desktop window required for host-issued run tokens:
//! - Evaluates EVERY `tools/call` through `misty_tools::evaluate_call` BEFORE execution.
//! - Tracks & propagates `TaintState` (`private` + `from_outside` + `sources`).
//! - Authenticates server calls strictly with the job's short-lived capability-limited
//!   **run pass** (`Authorization: Bearer mrp_<token>`) — NEVER the owner's full session token!
//! - Handles `GateDecision::Ask` via server `owner_bot_questions` (< 5 min in-call wait,
//!   10-min expiry -> marks stale call permanently closed & instructs Bot to skip and carry on).
//! - Immediately refuses `ActionHome::Window` actions when no desktop window is open
//!   (`"Misty isn't open on this computer. Nothing was done."`).
//! - Tracks open MCP sessions and emits `notifications/tools/list_changed` on tool changes.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use misty_tools::{
    catalog, evaluate_call, field_json_schema, lookup, ActionHome, ActionSafety, BotCardScope,
    CallerKind, GateDecision, GateInput, PermissionMode, ReadSensitivity, TaintState,
};
use serde_json::{json, Value};
use session::{verify_signed_record, DOMAIN_APPROVAL_ANSWER};
use tokio::sync::broadcast;

use crate::bot_card::{BotCardVerifier, SignedBotRecord, VerifiedBotCard};
use crate::bot_exchanges::BotExchangeCoordinator;
use crate::bot_helpers::HelperPlan;
use crate::bot_jobs::{ActiveBotJob, LocalJobDb, RecordedFact, SkippedStep};
use crate::device_trust::DeviceTrust;
use crate::mcp_proxy::McpProxy;
use crate::remote_control::RemoteControl;

#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "bounded strictly to canonicalized job scratch folders and signed-card allowed projects"
)]
#[path = "mcp_dispatch.rs"]
mod dispatch;
#[path = "mcp_teams.rs"]
mod teams;

pub const WINDOW_CLOSED_MESSAGE: &str = "Misty isn't open on this computer. Nothing was done.";
/// < 5 min in-call wait before telling the Bot to skip and carry on.
pub const APPROVAL_IN_CALL_WAIT: Duration = Duration::from_secs(285);
/// How long an agent waits for one call to Misty: an approval, and then the work it allows.
const CALL_LIMIT: Duration = Duration::from_secs(600);

tokio::task_local! {
    /// Turns true when the agent hangs up on the call being answered.
    pub(crate) static CALLER_GONE: tokio::sync::watch::Receiver<bool>;
}

/// The agent gave up on this call, so an approval would start work nobody is waiting for.
fn caller_gone() -> bool {
    CALLER_GONE.try_with(|gone| *gone.borrow()).unwrap_or(false)
}
const APPROVAL_POLL_INTERVAL: Duration = Duration::from_millis(500);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_iso() -> String {
    crate::cron::iso(now_secs() * 1000)
}

/// Registered host-side MCP context for one running Bot job.
#[derive(Clone)]
pub(crate) struct HostMcpRun {
    pub run_token: String,
    pub job_id: String,
    pub bot_id: String,
    pub provider: String,
    pub caller: CallerKind,
    pub mode: PermissionMode,
    pub card: BotCardScope,
    pub daily_minutes_limit: i64,
    pub daily_usd_limit_cents: i64,
    /// Short-lived server run pass (`mrp_<token>`). NEVER the owner's full session token!
    pub run_pass_token: String,
    pub api_base: Option<String>,
    pub active_job: Option<Arc<Mutex<ActiveBotJob>>>,
    /// Optional strict tool allowlist (e.g. `auto.script_tools` for `AutomationScript` runs).
    pub allowed_tools: Option<Vec<String>>,
    /// True ONLY for already-verified signed automation script executions.
    pub script_is_approved: bool,
    pub origin_kind: String,
    pub parent_job_id: String,
    pub inside_ask_turn: bool,
}

pub(crate) struct DispatchContext<'a> {
    pub taint: &'a TaintState,
    pub target_bot: Option<&'a VerifiedBotCard>,
    pub owner_approved: bool,
}

struct RunRuntime {
    config: HostMcpRun,
    taint: TaintState,
    /// Actions approved for the remainder of this run (`allowed_run`).
    run_approved_actions: HashSet<String>,
    /// Calls that timed out / closed — late answers MUST NOT resurrect them.
    stale_calls: HashSet<String>,
}

/// Tracks open MCP sessions so we can broadcast `notifications/tools/list_changed`.
#[derive(Clone)]
pub struct McpSessionInfo {
    pub session_id: String,
    pub run_token: String,
    pub pending_notifications: Vec<Value>,
}

pub struct HostMcpServer {
    runs: Mutex<HashMap<String, RunRuntime>>,
    sessions: Mutex<HashMap<String, McpSessionInfo>>,
    notifications: broadcast::Sender<Value>,
    trust: Option<Arc<DeviceTrust>>,
    card_verifier: Option<Arc<BotCardVerifier>>,
    local_db: Option<Arc<LocalJobDb>>,
    exchanges: Arc<BotExchangeCoordinator>,
    mcp_proxy: Mutex<Option<Arc<McpProxy>>>,
    http: reqwest::Client,
    approval_wait: Duration,
    /// Starts agents for a Bot's job.
    control: Mutex<Weak<RemoteControl>>,
}

impl Default for HostMcpServer {
    fn default() -> Self {
        let (tx, _) = broadcast::channel(64);
        Self {
            runs: Mutex::new(HashMap::new()),
            sessions: Mutex::new(HashMap::new()),
            notifications: tx,
            trust: None,
            card_verifier: None,
            local_db: None,
            exchanges: Arc::new(BotExchangeCoordinator::default()),
            mcp_proxy: Mutex::new(None),
            http: crate::realtime::http_client()
                .timeout(Duration::from_secs(20))
                .build()
                .unwrap_or_default(),
            approval_wait: APPROVAL_IN_CALL_WAIT,
            control: Mutex::default(),
        }
    }
}

impl HostMcpServer {
    pub(crate) fn new(
        trust: Arc<DeviceTrust>,
        card_verifier: Arc<BotCardVerifier>,
        local_db: Arc<LocalJobDb>,
        exchanges: Arc<BotExchangeCoordinator>,
    ) -> Arc<Self> {
        let (tx, _) = broadcast::channel(64);
        Arc::new(Self {
            runs: Mutex::new(HashMap::new()),
            sessions: Mutex::new(HashMap::new()),
            notifications: tx,
            trust: Some(trust),
            card_verifier: Some(card_verifier),
            local_db: Some(local_db),
            exchanges,
            mcp_proxy: Mutex::new(None),
            http: crate::realtime::http_client()
                .timeout(Duration::from_secs(20))
                .build()
                .unwrap_or_default(),
            approval_wait: APPROVAL_IN_CALL_WAIT,
            control: Mutex::default(),
        })
    }

    pub(crate) fn attach_mcp_proxy(&self, proxy: Arc<McpProxy>) {
        *lock(&self.mcp_proxy) = Some(proxy);
    }

    pub(crate) fn attach_control(&self, control: Weak<RemoteControl>) {
        *lock(&self.control) = control;
    }

    fn control(&self) -> Result<Arc<RemoteControl>, String> {
        lock(&self.control)
            .upgrade()
            .ok_or_else(|| "Misty can't start agents right now.".to_owned())
    }

    pub(crate) fn mcp_proxy_ref(&self) -> Option<Arc<McpProxy>> {
        lock(&self.mcp_proxy).clone()
    }

    pub(crate) fn exchanges_ref(&self) -> &BotExchangeCoordinator {
        &self.exchanges
    }

    pub(crate) fn local_db_ref(&self) -> Option<&LocalJobDb> {
        self.local_db.as_deref()
    }

    #[cfg(test)]
    pub(crate) fn with_approval_wait(self: Arc<Self>, wait: Duration) -> Arc<Self> {
        let inner = Self {
            runs: Mutex::new(HashMap::new()),
            sessions: Mutex::new(HashMap::new()),
            notifications: self.notifications.clone(),
            trust: self.trust.clone(),
            card_verifier: self.card_verifier.clone(),
            local_db: self.local_db.clone(),
            exchanges: Arc::clone(&self.exchanges),
            mcp_proxy: Mutex::new(lock(&self.mcp_proxy).clone()),
            http: self.http.clone(),
            approval_wait: wait,
            control: Mutex::new(lock(&self.control).clone()),
        };
        std::mem::swap(&mut *lock(&inner.runs), &mut *lock(&self.runs));
        Arc::new(inner)
    }

    pub(crate) fn register_run(&self, run: HostMcpRun) {
        let initial_taint = run
            .active_job
            .as_ref()
            .map(|j| lock(j).taint.clone())
            .unwrap_or_default();
        let token = run.run_token.clone();
        lock(&self.runs).insert(
            token,
            RunRuntime {
                config: run,
                taint: initial_taint,
                run_approved_actions: HashSet::new(),
                stale_calls: HashSet::new(),
            },
        );
    }

    pub(crate) fn unregister_run(&self, run_token: &str) {
        lock(&self.runs).remove(run_token);
        lock(&self.sessions).retain(|_, s| s.run_token != run_token);
    }

    /// Revokes ALL Bot MCP tokens immediately (called by `stop_all_bots()`).
    pub(crate) fn revoke_all_bot_runs(&self) -> Vec<String> {
        let mut runs = lock(&self.runs);
        let removed: Vec<String> = runs
            .iter()
            .filter(|(_, r)| r.config.caller != CallerKind::OrdinaryChat)
            .map(|(k, _)| k.clone())
            .collect();
        for token in &removed {
            runs.remove(token);
        }
        lock(&self.sessions).retain(|_, s| !removed.contains(&s.run_token));
        removed
    }

    pub(crate) fn is_host_token(&self, token: &str) -> bool {
        lock(&self.runs).contains_key(token)
    }

    /// Builds the real MCP server config object passed to Claude/Codex (fixes `mcp: Value::Null`!).
    pub(crate) fn mcp_config_for(port: u16, run_token: &str) -> Value {
        json!({
            "misty": {
                "type": "http",
                "url": format!("http://127.0.0.1:{port}/mcp"),
                "headers": {
                    "Authorization": format!("Bearer {run_token}"),
                },
                // Claude Code gives up on a call after a minute unless told otherwise, and the owner gets longer
                // than that to answer.
                "timeout": CALL_LIMIT.as_millis() as u64,
            }
        })
    }

    /// Emits `notifications/tools/list_changed` to all open MCP sessions.
    pub(crate) fn notify_tools_list_changed(&self) {
        let note = json!({
            "jsonrpc": "2.0",
            "method": "notifications/tools/list_changed",
            "params": {},
        });
        for session in lock(&self.sessions).values_mut() {
            session.pending_notifications.push(note.clone());
        }
        let _ = self.notifications.send(note);
    }

    pub(crate) fn take_pending_notifications(&self, session_id: &str) -> Vec<Value> {
        lock(&self.sessions)
            .get_mut(session_id)
            .map(|s| std::mem::take(&mut s.pending_notifications))
            .unwrap_or_default()
    }

    pub fn subscribe_notifications(&self) -> broadcast::Receiver<Value> {
        self.notifications.subscribe()
    }

    #[cfg(test)]
    pub(crate) fn taint_of(&self, run_token: &str) -> Option<TaintState> {
        lock(&self.runs).get(run_token).map(|r| r.taint.clone())
    }

    /// Handles a single JSON-RPC 2.0 MCP message for an authenticated host-issued token.
    pub(crate) async fn handle_rpc(
        &self,
        run_token: &str,
        session_id: Option<&str>,
        message: &Value,
        window_open: bool,
    ) -> Option<Value> {
        let method = message["method"].as_str().unwrap_or("");
        let id = message.get("id").filter(|v| !v.is_null()).cloned();
        match method {
            "initialize" => {
                let sid = session_id
                    .map(str::to_owned)
                    .unwrap_or_else(|| crate::remote_control::random_id("mcps_"));
                lock(&self.sessions).insert(
                    sid.clone(),
                    McpSessionInfo {
                        session_id: sid.clone(),
                        run_token: run_token.to_owned(),
                        pending_notifications: Vec::new(),
                    },
                );
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id.unwrap_or(Value::Null),
                    "result": {
                        "protocolVersion": "2025-03-26",
                        "capabilities": {
                            "tools": { "listChanged": true }
                        },
                        "serverInfo": {
                            "name": "misty-host",
                            "version": crate::server::VERSION,
                        },
                        "sessionId": sid,
                    }
                }))
            }
            "notifications/initialized" | "notifications/cancelled" => None,
            "ping" => Some(json!({
                "jsonrpc": "2.0",
                "id": id.unwrap_or(Value::Null),
                "result": {},
            })),
            "tools/list" => {
                let tools = self.list_tools_for(run_token);
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id.unwrap_or(Value::Null),
                    "result": { "tools": tools },
                }))
            }
            "tools/call" => {
                let id = id.unwrap_or(Value::Null);
                let params = &message["params"];
                let raw_name = params["name"].as_str().unwrap_or("");
                let arguments = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let result = self
                    .call_tool(run_token, raw_name, &arguments, window_open)
                    .await;
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": result,
                }))
            }
            other => id.map(|id| {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": -32601,
                        "message": format!("Method '{other}' is not supported by Misty host MCP."),
                    }
                })
            }),
        }
    }

    fn list_tools_for(&self, run_token: &str) -> Vec<Value> {
        let (caller, allowed_tools) = lock(&self.runs)
            .get(run_token)
            .map(|r| (r.config.caller, r.config.allowed_tools.clone()))
            .unwrap_or((CallerKind::Bot, None));
        catalog()
            .iter()
            .filter(|spec| match spec.fixed_limit {
                misty_tools::FixedLimit::Never => false,
                misty_tools::FixedLimit::NeverForBots => caller == CallerKind::OrdinaryChat,
                _ => true,
            })
            .filter(|spec| {
                allowed_tools
                    .as_ref()
                    .is_none_or(|list| list.iter().any(|t| t == &spec.full_name()))
            })
            .map(|spec| {
                let mut props = serde_json::Map::new();
                for field in spec.allowed_fields {
                    props.insert((*field).to_owned(), field_json_schema(field));
                }
                json!({
                    "name": format!("{}_{}", spec.domain, spec.action),
                    "description": spec.summary,
                    "inputSchema": {
                        "type": "object",
                        "properties": props,
                        "required": spec.required_fields,
                        "additionalProperties": false,
                    }
                })
            })
            .collect()
    }

    /// Evaluates `misty_tools::evaluate_call`, handles approvals/taint/limits, and executes.
    pub(crate) async fn call_tool(
        &self,
        run_token: &str,
        raw_name: &str,
        arguments: &Value,
        window_open: bool,
    ) -> Value {
        let Some((domain, action)) = split_tool_name(raw_name) else {
            return tool_error(&format!("Unknown Misty tool '{raw_name}'."));
        };
        let Some(spec) = lookup(&domain, &action) else {
            return tool_error(&format!(
                "Unknown action '{domain}.{action}' is refused by Misty."
            ));
        };

        // 1. Check stop_all_bots kill switch & daily cap BEFORE evaluating.
        if self.trust.as_ref().is_some_and(|t| t.bots_halted()) {
            return tool_error("All Bots are stopped on this computer. Nothing was done.");
        }
        let (config, taint, already_approved_for_run) = {
            let guard = lock(&self.runs);
            let Some(rt) = guard.get(run_token) else {
                return tool_error("This run's Misty tool token is no longer valid.");
            };
            let full = spec.full_name();
            (
                rt.config.clone(),
                rt.taint.clone(),
                rt.run_approved_actions.contains(&full),
            )
        };

        if let Some(db) = self.local_db.as_ref() {
            if let Err(limit_msg) = db.check_daily_cap(
                &config.bot_id,
                &config.provider,
                config.daily_minutes_limit,
                config.daily_usd_limit_cents,
                None,
            ) {
                return tool_error(&limit_msg);
            }
        }

        // Enforce strict per-run tool allowlist (e.g. approved script_tools on AutomationScript).
        if let Some(allowed) = config.allowed_tools.as_ref() {
            let full = spec.full_name();
            if !allowed.iter().any(|t| t == &full) {
                return tool_error(&format!(
                    "Tool '{full}' is not in this run's approved tool list."
                ));
            }
        }

        // Window-only actions fail immediately when Misty isn't open (zero 90s hang!).
        if spec.home == ActionHome::Window && !window_open {
            return tool_error(WINDOW_CLOSED_MESSAGE);
        }

        // B8: Fetch real target Bot verified card for `bots.delegate` (so Rule C fires!)
        // and real `is_public` memory state for `memory.write` / `memory.move` BEFORE gate evaluation!
        let target_bot = if domain == "bots" && action == "delegate" {
            let to_bot_id = arguments
                .get("toBotId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if to_bot_id.is_empty() {
                None
            } else {
                match self.fetch_verified_target_bot(&config, to_bot_id).await {
                    Ok(card) => Some(card),
                    Err(why) => return tool_error(&why),
                }
            }
        } else {
            None
        };

        let target_is_public_memory =
            if domain == "memory" && matches!(action.as_str(), "write" | "move") {
                match self
                    .lookup_memory_is_public(&config, &action, arguments)
                    .await
                {
                    Ok(is_pub) => is_pub,
                    Err(why) => return tool_error(&why),
                }
            } else {
                arguments
                    .get("is_public")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            };

        let involved_teams = if domain == "teams" {
            match self.lookup_involved_teams(&config, arguments).await {
                Ok(teams) => teams,
                Err(why) => return tool_error(&why),
            }
        } else {
            None
        };

        // 2. Evaluate unified guardrail gate BEFORE any execution.
        let gate_input = GateInput {
            caller: config.caller,
            mode: config.mode,
            domain: &domain,
            action: &action,
            params: arguments,
            taint: &taint,
            card: &config.card,
            target_bot_card: target_bot.as_ref().map(|b| &b.scope),
            target_is_public_memory,
            involved_teams: involved_teams.as_deref(),
            automation_has_script: arguments
                .get("scriptText")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty()),
            script_is_approved: config.script_is_approved,
        };
        let decision = evaluate_call(&gate_input);
        // Agents are checked before the owner is asked, so the question names the folder and shows each task.
        let helper_plan = if domain == "helpers"
            && action == "start"
            && !matches!(decision, GateDecision::Deny { .. })
        {
            match self
                .control()
                .and_then(|control| control.plan_helpers(&config, arguments))
            {
                Ok(plan) => Some(plan),
                Err(why) => return tool_error(&why),
            }
        } else {
            None
        };
        let mut owner_approved = false;
        match decision {
            GateDecision::Deny { reason } => {
                self.record_fact(
                    &config,
                    RecordedFact {
                        at: now_iso(),
                        kind: "refused".into(),
                        summary: format!("{}: {reason}", spec.full_name()),
                        exit_code: None,
                        passed: Some(false),
                        url: None,
                        details: None,
                    },
                );
                return tool_error(&reason);
            }
            GateDecision::Ask { reason }
                if !(already_approved_for_run
                    && spec.fixed_limit != misty_tools::FixedLimit::AlwaysAsk) =>
            {
                let call_id = crate::remote_control::random_id("qcall_");
                match self
                    .ask_owner(
                        &config,
                        &call_id,
                        &OwnerQuestion {
                            action: spec.full_name(),
                            summary: helper_plan.as_ref().map_or(reason, HelperPlan::question),
                            details: helper_plan
                                .as_ref()
                                .map_or_else(|| arguments.clone(), HelperPlan::details),
                            audience: format!("{:?}", spec.audience).to_lowercase(),
                            taint_sources: taint.sources.clone(),
                        },
                    )
                    .await
                {
                    ApprovalOutcome::AllowedOnce => {
                        owner_approved = true;
                    }
                    ApprovalOutcome::AllowedRun => {
                        owner_approved = true;
                        if let Some(rt) = lock(&self.runs).get_mut(run_token) {
                            rt.run_approved_actions.insert(spec.full_name());
                        }
                    }
                    ApprovalOutcome::Refused(why) => {
                        self.record_skipped(&config, &spec.full_name(), &why);
                        return tool_error(&format!(
                            "Owner refused {} ({why}). Skip this step and carry on with the rest of your job.",
                            spec.full_name()
                        ));
                    }
                    ApprovalOutcome::TimedOut => {
                        if let Some(rt) = lock(&self.runs).get_mut(run_token) {
                            rt.stale_calls.insert(call_id);
                        }
                        self.record_skipped(
                            &config,
                            &spec.full_name(),
                            "Timed out waiting for owner approval",
                        );
                        return tool_error(&format!(
                            "Approval for {} timed out and this request is permanently closed. Skip this step and carry on with the rest of your job.",
                            spec.full_name()
                        ));
                    }
                }
            }
            GateDecision::Ask { .. } => {
                owner_approved = true;
            }
            GateDecision::Allow => {}
        }

        // M5: Deduplicate write actions carrying an idempotent `requestId` via ActiveBotJob journal.
        if spec.effective_safety(arguments) != ActionSafety::Read {
            if let Some(req_id) = arguments
                .get("requestId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if let Some(job) = config.active_job.as_ref() {
                    let call_key = format!("{}.{}:{req_id}", domain, action);
                    if !lock(job).mark_journal_call_once(&call_key) {
                        return json!({
                            "content": [{
                                "type": "text",
                                "text": json!({
                                    "deduplicated": true,
                                    "requestId": req_id,
                                    "action": spec.full_name(),
                                }).to_string()
                            }],
                            "isError": false,
                        });
                    }
                }
            }
        }

        // 3. Execute action using the job's short-lived capability-limited RUN PASS (`mrp_<token>`).
        let dispatch_ctx = DispatchContext {
            taint: &taint,
            target_bot: target_bot.as_ref(),
            owner_approved,
        };
        let exec_result = match (domain.as_str(), helper_plan) {
            ("helpers", Some(plan)) if owner_approved => match self.control() {
                Ok(control) => control.start_helpers(&config, plan).await,
                Err(why) => Err(why),
            },
            ("helpers", None) if action == "wait" => match self.control() {
                Ok(control) => control.wait_for_helpers(&config).await,
                Err(why) => Err(why),
            },
            _ => {
                self.execute_action(&config, &domain, &action, arguments, &dispatch_ctx)
                    .await
            }
        };

        // 4. Propagate taint marks (`private` + `from_outside`) on successful reads.
        match exec_result {
            Ok(data) => {
                self.propagate_taint(run_token, &config, spec.read_sensitivity, &spec.full_name());
                // An agent reads the project's files as well as whatever it met outside.
                if domain == "helpers" {
                    self.propagate_taint(
                        run_token,
                        &config,
                        ReadSensitivity::Private,
                        &spec.full_name(),
                    );
                }
                json!({
                    "content": [{ "type": "text", "text": data.to_string() }],
                    "isError": false,
                })
            }
            Err(why) => tool_error(&why),
        }
    }

    fn propagate_taint(
        &self,
        run_token: &str,
        config: &HostMcpRun,
        sensitivity: ReadSensitivity,
        source: &str,
    ) {
        let mut runs = lock(&self.runs);
        if let Some(rt) = runs.get_mut(run_token) {
            match sensitivity {
                ReadSensitivity::Private => {
                    rt.taint.private = true;
                    if !rt.taint.sources.iter().any(|s| s == source) {
                        rt.taint.sources.push(source.to_owned());
                    }
                }
                ReadSensitivity::Outside => {
                    rt.taint.from_outside = true;
                    if !rt.taint.sources.iter().any(|s| s == source) {
                        rt.taint.sources.push(source.to_owned());
                    }
                }
                ReadSensitivity::Public => {}
            }
            if let Some(job) = config.active_job.as_ref() {
                lock(job).taint = rt.taint.clone();
            }
        }
    }

    pub(crate) fn http_client(&self) -> &reqwest::Client {
        &self.http
    }

    pub(crate) fn record_fact_public(&self, config: &HostMcpRun, fact: RecordedFact) {
        self.record_fact(config, fact);
    }

    fn record_fact(&self, config: &HostMcpRun, fact: RecordedFact) {
        if let Some(job) = config.active_job.as_ref() {
            lock(job).record_fact(fact);
        }
    }

    fn record_skipped(&self, config: &HostMcpRun, step: &str, reason: &str) {
        if let Some(job) = config.active_job.as_ref() {
            let mut g = lock(job);
            g.skipped.push(SkippedStep {
                step: step.to_owned(),
                reason: reason.to_owned(),
            });
            g.record_fact(RecordedFact {
                at: now_iso(),
                kind: "skipped".into(),
                summary: format!("{step}: {reason}"),
                exit_code: None,
                passed: None,
                url: None,
                details: None,
            });
        }
    }

    /// Posts an approval question to the server using the job's run pass (`mrp_<token>`)
    /// and polls up to `self.approval_wait` (< 5 min). Verifies owner's `DOMAIN_APPROVAL_ANSWER`
    /// signature from a confirmed device's `user_present_jkt` before accepting!
    pub(crate) async fn ask_owner(
        &self,
        config: &HostMcpRun,
        call_id: &str,
        question: &OwnerQuestion,
    ) -> ApprovalOutcome {
        let Some(base) = config.api_base.as_deref().filter(|b| !b.is_empty()) else {
            return ApprovalOutcome::TimedOut;
        };
        if !config.run_pass_token.starts_with("mrp_") {
            return ApprovalOutcome::Refused("Missing capability-limited run pass.".into());
        }
        let create_url = format!("{}/me/bots/questions", base.trim_end_matches('/'));
        let body = json!({
            "id": call_id,
            "bot_id": config.bot_id,
            "job_id": config.job_id,
            "action": question.action,
            "summary": question.summary,
            "details_json": question.details,
            "taint_sources": question.taint_sources,
            "audience": question.audience,
            // The card goes away when nobody waits for the answer anymore.
            "ttl_seconds": self.approval_wait.as_secs().max(1),
        });
        let created = self
            .http
            .post(&create_url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", config.run_pass_token),
            )
            .json(&body)
            .send()
            .await;
        let Ok(resp) = created else {
            return ApprovalOutcome::TimedOut;
        };
        if !resp.status().is_success() {
            return ApprovalOutcome::Refused(format!(
                "Server could not create approval question ({})",
                resp.status()
            ));
        }
        let created_json: Value = resp.json().await.unwrap_or(Value::Null);
        let qid = created_json["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(call_id)
            .to_owned();

        let poll_url = format!("{}/me/bots/questions/{qid}", base.trim_end_matches('/'));
        let deadline = tokio::time::Instant::now() + self.approval_wait;
        loop {
            if tokio::time::Instant::now() >= deadline || caller_gone() {
                return ApprovalOutcome::TimedOut;
            }
            if let Ok(r) = self
                .http
                .get(&poll_url)
                .header(
                    reqwest::header::AUTHORIZATION,
                    format!("Bearer {}", config.run_pass_token),
                )
                .send()
                .await
            {
                if r.status().is_success() {
                    if let Ok(q) = r.json::<Value>().await {
                        match q["state"].as_str().unwrap_or("pending") {
                            "allowed_once" | "allowed_run" | "allowed_always" => {
                                if caller_gone() {
                                    return ApprovalOutcome::TimedOut;
                                }
                                if self.verify_answer_signature(&qid, &q) {
                                    return if q["state"] == "allowed_run"
                                        || q["state"] == "allowed_always"
                                    {
                                        ApprovalOutcome::AllowedRun
                                    } else {
                                        ApprovalOutcome::AllowedOnce
                                    };
                                }
                                return ApprovalOutcome::Refused(
                                    "Approval answer signature could not be verified.".into(),
                                );
                            }
                            "refused" | "canceled" => {
                                return ApprovalOutcome::Refused("Refused by owner.".into());
                            }
                            "timed_out" => return ApprovalOutcome::TimedOut,
                            _ => {}
                        }
                    }
                }
            }
            tokio::time::sleep(APPROVAL_POLL_INTERVAL).await;
        }
    }

    fn verify_answer_signature(&self, question_id: &str, question: &Value) -> bool {
        let Some(trust) = self.trust.as_ref() else {
            return true;
        };
        let device_id = question["answered_by_device_id"].as_str().unwrap_or("");
        let sig = question["answer_signature"].as_str().unwrap_or("");
        let state = question["state"].as_str().unwrap_or("");
        let Ok(jkt) = trust.user_present_key_of(device_id) else {
            return false;
        };
        // Locked canonical sorted-key JSON payload for `misty.bot.approval.v1`:
        // `{"decision":"<state>","question_id":"<question_id>"}` (matching Go/Desktop/Mobile).
        let payload = json!({
            "decision": state,
            "question_id": question_id,
        })
        .to_string();
        verify_signed_record(sig, DOMAIN_APPROVAL_ANSWER, payload.as_bytes(), &jkt).is_ok()
    }

    /// Fetches and verifies the target Bot's signed card via `GET /me/bots/{toBotId}` using
    /// the job's run pass so Rule C (`from_outside` taint escalation) and `BotExchangeCoordinator`
    /// evaluate against verified capabilities. Fails closed if unavailable or invalid!
    async fn fetch_verified_target_bot(
        &self,
        config: &HostMcpRun,
        to_bot_id: &str,
    ) -> Result<VerifiedBotCard, String> {
        let Some(base) = config.api_base.as_deref().filter(|b| !b.is_empty()) else {
            return Err("Server connection is unavailable to verify target Bot card.".into());
        };
        if !config.run_pass_token.starts_with("mrp_") {
            return Err("Missing capability-limited run pass to verify target Bot card.".into());
        }
        let encoded: String = url::form_urlencoded::byte_serialize(to_bot_id.as_bytes()).collect();
        let url = format!("{}/me/bots/{encoded}", base.trim_end_matches('/'));
        let resp = self
            .http
            .get(&url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", config.run_pass_token),
            )
            .send()
            .await
            .map_err(|e| format!("Could not fetch target Bot card: {}", e.without_url()))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Target Bot '{to_bot_id}' could not be loaded ({}).",
                resp.status()
            ));
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("Could not decode target Bot record: {e}"))?;
        let bot_val = body.get("bot").unwrap_or(&body);
        if bot_val["card_signature"]
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
        {
            return Err(format!(
                "Target Bot '{to_bot_id}' is missing an owner-signed card and cannot receive delegated jobs."
            ));
        }
        let record: SignedBotRecord = serde_json::from_value(bot_val.clone())
            .map_err(|e| format!("Target Bot '{to_bot_id}' card cannot be parsed: {e}"))?;
        if let Some(verifier) = self.card_verifier.as_ref() {
            verifier
                .verify_before_run(&record, None)
                .map_err(|e| format!("Target Bot '{to_bot_id}' card verification failed: {e}"))
        } else {
            Err("Bot card verifier is not configured on this host.".into())
        }
    }

    /// Looks up the real current `is_public` state of a memory file BEFORE `evaluate_call`
    /// runs for `memory.write` / `memory.move`, failing closed on server/network errors.
    async fn lookup_memory_is_public(
        &self,
        config: &HostMcpRun,
        action: &str,
        arguments: &Value,
    ) -> Result<bool, String> {
        if arguments.get("is_public").and_then(Value::as_bool) == Some(true) {
            return Ok(true);
        }
        let Some(base) = config.api_base.as_deref().filter(|b| !b.is_empty()) else {
            return Ok(false);
        };
        if !config.run_pass_token.starts_with("mrp_") {
            return Err(
                "Missing capability-limited run pass to check memory file visibility.".into(),
            );
        }
        let base = base.trim_end_matches('/');
        let file_id = arguments
            .get("fileId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if !file_id.is_empty() {
            let enc_id: String = url::form_urlencoded::byte_serialize(file_id.as_bytes()).collect();
            let url = format!("{base}/me/memory-files/{enc_id}");
            let resp = self
                .http
                .get(&url)
                .header(
                    reqwest::header::AUTHORIZATION,
                    format!("Bearer {}", config.run_pass_token),
                )
                .send()
                .await
                .map_err(|e| {
                    format!(
                        "Could not check memory file visibility: {}",
                        e.without_url()
                    )
                })?;
            if resp.status().as_u16() == 404 {
                return Ok(false);
            }
            if !resp.status().is_success() {
                return Err(format!(
                    "Could not verify whether memory file '{file_id}' is public ({}).",
                    resp.status()
                ));
            }
            let body: Value = resp
                .json()
                .await
                .map_err(|e| format!("Could not decode memory file metadata: {e}"))?;
            let is_pub = body["is_public"]
                .as_bool()
                .or_else(|| body["file"]["is_public"].as_bool())
                .unwrap_or(false);
            return Ok(is_pub);
        }
        if action == "write" {
            let space_id = arguments
                .get("spaceId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let path = arguments
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if space_id.is_empty() || path.is_empty() {
                return Ok(false);
            }
            let query = {
                let mut ser = url::form_urlencoded::Serializer::new(String::new());
                ser.append_pair("space_id", space_id);
                ser.append_pair("prefix", path);
                ser.append_pair("include_teammates", "false");
                ser.finish()
            };
            let url = format!("{base}/me/memory-files?{query}");
            let resp = self
                .http
                .get(&url)
                .header(
                    reqwest::header::AUTHORIZATION,
                    format!("Bearer {}", config.run_pass_token),
                )
                .send()
                .await
                .map_err(|e| {
                    format!(
                        "Could not check memory file visibility: {}",
                        e.without_url()
                    )
                })?;
            if resp.status().as_u16() == 404 {
                return Ok(false);
            }
            if !resp.status().is_success() {
                return Err(format!(
                    "Could not verify whether memory file '{path}' is public ({}).",
                    resp.status()
                ));
            }
            let body: Value = resp
                .json()
                .await
                .map_err(|e| format!("Could not decode memory file list: {e}"))?;
            let is_pub = body["files"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|f| f["path"].as_str() == Some(path))
                .and_then(|f| f["is_public"].as_bool())
                .unwrap_or(false);
            return Ok(is_pub);
        }
        Ok(false)
    }

    /// Executes an approved tool locally (code_work/files/office) or against real Misty server REST
    /// routes authenticated STRICTLY with the job's run pass (`mrp_<token>`).
    async fn execute_action(
        &self,
        config: &HostMcpRun,
        domain: &str,
        action: &str,
        arguments: &Value,
        ctx: &DispatchContext<'_>,
    ) -> Result<Value, String> {
        self.dispatch_action(config, domain, action, arguments, ctx)
            .await
    }
}

/// What the owner is asked before a step of a Bot's job.
pub(crate) struct OwnerQuestion {
    pub action: String,
    pub summary: String,
    pub details: Value,
    pub audience: String,
    pub taint_sources: Vec<String>,
}

pub(crate) enum ApprovalOutcome {
    AllowedOnce,
    AllowedRun,
    Refused(String),
    TimedOut,
}

fn split_tool_name(raw: &str) -> Option<(String, String)> {
    let stripped = raw.strip_prefix("mcp__misty__").unwrap_or(raw);
    if let Some((d, a)) = stripped.split_once('.') {
        return Some((d.to_owned(), a.to_owned()));
    }
    stripped
        .split_once('_')
        .map(|(d, a)| (d.to_owned(), a.to_owned()))
}

fn tool_error(message: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": message }],
        "isError": true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::realtime::{MemoryVault, Vault};
    use session::ProofKey;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn mock_run_pass_server(
        expected_pass: String,
        signer_key: ProofKey,
        approve_question: bool,
    ) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let pass = expected_pass.clone();
                let key_secret = signer_key.secret();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 16384];
                    let n = stream.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first = req.lines().next().unwrap_or("");
                    let mut parts = first.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let path = parts.next().unwrap_or("");
                    let has_pass = req
                        .lines()
                        .any(|l| l.eq_ignore_ascii_case(&format!("authorization: Bearer {pass}")));
                    let (status, body) = if !has_pass {
                        ("401 Unauthorized", json!({"error": "missing run pass"}))
                    } else if method == "GET" && path.starts_with("/me/memory-files") {
                        (
                            "200 OK",
                            json!({"id": "mf_1", "path": "notes.md", "content": "private note", "files": [{"id": "mf_1", "path": "notes.md"}]}),
                        )
                    } else if method == "POST" && path == "/me/pages" {
                        (
                            "200 OK",
                            json!({"id": "page_draft_1", "title": "Draft Space reply"}),
                        )
                    } else if method == "POST" && path == "/me/bots/questions" {
                        ("200 OK", json!({"id": "q_1", "state": "pending"}))
                    } else if method == "GET" && path == "/me/bots/questions/q_1" {
                        if approve_question {
                            let key = ProofKey::from_secret(&key_secret).unwrap();
                            let payload = json!({"decision": "allowed_once", "question_id": "q_1"})
                                .to_string();
                            assert_eq!(
                                payload,
                                r#"{"decision":"allowed_once","question_id":"q_1"}"#
                            );
                            let sig = key
                                .sign_record(
                                    DOMAIN_APPROVAL_ANSWER,
                                    payload.as_bytes(),
                                    1,
                                    now_secs(),
                                )
                                .unwrap();
                            (
                                "200 OK",
                                json!({
                                    "id": "q_1",
                                    "state": "allowed_once",
                                    "answered_by_device_id": "dev_mac",
                                    "answer_signature": sig,
                                }),
                            )
                        } else {
                            ("200 OK", json!({"id": "q_1", "state": "pending"}))
                        }
                    } else {
                        ("404 Not Found", json!({"error": "not found"}))
                    };
                    let body_str = body.to_string();
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body_str}",
                        body_str.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                });
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn headless_mcp_enforces_gate_taint_run_pass_window_error_and_list_changed() {
        let dir = tempfile::tempdir().unwrap();
        let vault: Arc<dyn Vault> = Arc::new(MemoryVault::new());
        let trust = DeviceTrust::open(dir.path(), "owner_1", vault);
        let owner_key = ProofKey::generate().unwrap();
        trust
            .pin_self("dev_mac", owner_key.thumbprint(), "")
            .unwrap();
        let db = LocalJobDb::open(dir.path(), "owner_1");
        let verifier = BotCardVerifier::new(dir.path(), "owner_1", Arc::clone(&trust));
        let exchanges = Arc::new(BotExchangeCoordinator::default());
        let base = mock_run_pass_server("mrp_test_pass_123".into(), owner_key, true).await;

        let server = HostMcpServer::new(trust, verifier, db, exchanges)
            .with_approval_wait(Duration::from_millis(200));
        server.register_run(HostMcpRun {
            run_token: "host_tok_1".into(),
            job_id: "job_1".into(),
            bot_id: "bot_1".into(),
            provider: "claude".into(),
            caller: CallerKind::Bot,
            mode: PermissionMode::Ask,
            card: BotCardScope::default(),
            daily_minutes_limit: 60,
            daily_usd_limit_cents: 500,
            run_pass_token: "mrp_test_pass_123".into(),
            api_base: Some(base),
            active_job: None,
            allowed_tools: None,
            script_is_approved: false,
            origin_kind: "user".into(),
            parent_job_id: String::new(),
            inside_ask_turn: false,
        });

        // H7: tools/list returns real typed JSON Schemas (integer/boolean/array/object, not all string!).
        let listed = server
            .handle_rpc(
                "host_tok_1",
                None,
                &json!({"jsonrpc":"2.0","id":0,"method":"tools/list"}),
                false,
            )
            .await
            .unwrap();
        let tools = listed["result"]["tools"].as_array().unwrap();
        let mem_list = tools.iter().find(|t| t["name"] == "memory_list").unwrap();
        assert_eq!(
            mem_list["inputSchema"]["properties"]["includeTeammates"]["type"],
            "boolean"
        );
        let cmd_run = tools.iter().find(|t| t["name"] == "command_run").unwrap();
        assert_eq!(
            cmd_run["inputSchema"]["properties"]["argv"]["type"],
            "array"
        );
        assert_eq!(
            cmd_run["inputSchema"]["properties"]["timeoutSecs"]["type"],
            "integer"
        );

        // Initialize creates an MCP session; list_changed notifies open sessions.
        let init = server
            .handle_rpc(
                "host_tok_1",
                None,
                &json!({"jsonrpc":"2.0","id":1,"method":"initialize"}),
                false,
            )
            .await
            .unwrap();
        let sid = init["result"]["sessionId"].as_str().unwrap().to_owned();
        server.notify_tools_list_changed();
        let notes = server.take_pending_notifications(&sid);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0]["method"], "notifications/tools/list_changed");

        // Window-only tool returns immediate closed message without hanging!
        let win = server
            .call_tool(
                "host_tok_1",
                "app_navigate",
                &json!({"page": "work"}),
                false,
            )
            .await;
        assert_eq!(win["isError"], true);
        assert_eq!(win["content"][0]["text"], WINDOW_CLOSED_MESSAGE);

        // Fixed limit NeverForBots refuses terminals.open even in headless host.
        let term = server
            .call_tool("host_tok_1", "terminals_open", &json!({}), true)
            .await;
        assert_eq!(term["isError"], true);

        // Memory read succeeds via run pass and sets private taint!
        let read = server
            .call_tool(
                "host_tok_1",
                "memory_read",
                &json!({"path": "notes.md"}),
                false,
            )
            .await;
        assert_eq!(read["isError"], false);
        assert!(server.taint_of("host_tok_1").unwrap().private);

        // AlwaysAsk tool (`spaces.message_send`) triggers signed owner approval via run pass and succeeds.
        let send = server
            .call_tool(
                "host_tok_1",
                "spaces_message_send",
                &json!({"spaceId": "sp_1", "channelId": "general", "text": "Hi"}),
                false,
            )
            .await;
        assert_eq!(send["isError"], false, "{send}");
    }

    #[tokio::test]
    async fn unanswered_approval_times_out_and_tells_bot_to_skip_and_carry_on() {
        let dir = tempfile::tempdir().unwrap();
        let vault: Arc<dyn Vault> = Arc::new(MemoryVault::new());
        let trust = DeviceTrust::open(dir.path(), "owner_1", vault);
        let owner_key = ProofKey::generate().unwrap();
        trust
            .pin_self("dev_mac", owner_key.thumbprint(), "")
            .unwrap();
        let db = LocalJobDb::open(dir.path(), "owner_1");
        let verifier = BotCardVerifier::new(dir.path(), "owner_1", Arc::clone(&trust));
        let exchanges = Arc::new(BotExchangeCoordinator::default());
        let base = mock_run_pass_server("mrp_timeout_pass".into(), owner_key, false).await;

        let server = HostMcpServer::new(trust, verifier, db, exchanges)
            .with_approval_wait(Duration::from_millis(100));
        server.register_run(HostMcpRun {
            run_token: "host_tok_2".into(),
            job_id: "job_2".into(),
            bot_id: "bot_1".into(),
            provider: "claude".into(),
            caller: CallerKind::Bot,
            mode: PermissionMode::Ask,
            card: BotCardScope::default(),
            daily_minutes_limit: 60,
            daily_usd_limit_cents: 500,
            run_pass_token: "mrp_timeout_pass".into(),
            api_base: Some(base),
            active_job: None,
            allowed_tools: None,
            script_is_approved: false,
            origin_kind: "user".into(),
            parent_job_id: String::new(),
            inside_ask_turn: false,
        });

        let resp = server
            .call_tool(
                "host_tok_2",
                "spaces_message_send",
                &json!({"spaceId": "sp_1", "channelId": "general", "text": "Hi"}),
                false,
            )
            .await;
        assert_eq!(resp["isError"], true);
        let text = resp["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("permanently closed") && text.contains("Skip this step"),
            "{text}"
        );
    }

    #[tokio::test]
    async fn an_approval_that_comes_after_the_agent_hung_up_starts_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let vault: Arc<dyn Vault> = Arc::new(MemoryVault::new());
        let trust = DeviceTrust::open(dir.path(), "owner_1", vault);
        let owner_key = ProofKey::generate().unwrap();
        trust
            .pin_self("dev_mac", owner_key.thumbprint(), "")
            .unwrap();
        let db = LocalJobDb::open(dir.path(), "owner_1");
        let verifier = BotCardVerifier::new(dir.path(), "owner_1", Arc::clone(&trust));
        let exchanges = Arc::new(BotExchangeCoordinator::default());
        let base = mock_run_pass_server("mrp_timeout_pass".into(), owner_key, true).await;

        let server = HostMcpServer::new(trust, verifier, db, exchanges)
            .with_approval_wait(Duration::from_secs(5));
        server.register_run(HostMcpRun {
            run_token: "host_tok_2".into(),
            job_id: "job_2".into(),
            bot_id: "bot_1".into(),
            provider: "claude".into(),
            caller: CallerKind::Bot,
            mode: PermissionMode::Ask,
            card: BotCardScope::default(),
            daily_minutes_limit: 60,
            daily_usd_limit_cents: 500,
            run_pass_token: "mrp_timeout_pass".into(),
            api_base: Some(base),
            active_job: None,
            allowed_tools: None,
            script_is_approved: false,
            origin_kind: "user".into(),
            parent_job_id: String::new(),
            inside_ask_turn: false,
        });

        let (_hung_up, gone) = tokio::sync::watch::channel(true);
        let args = json!({"spaceId": "sp_1", "channelId": "general", "text": "Hi"});
        let resp = CALLER_GONE
            .scope(
                gone,
                server.call_tool("host_tok_2", "spaces_message_send", &args, false),
            )
            .await;
        assert_eq!(resp["isError"], true);
        let text = resp["content"][0]["text"].as_str().unwrap();
        assert!(
            text.contains("permanently closed") && text.contains("Skip this step"),
            "{text}"
        );
    }

    #[tokio::test]
    async fn b8_taint_escalation_public_memory_gate_office_worker_browser_routing_and_dedup() {
        use misty_office::docs;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let dir = tempfile::tempdir().unwrap();
        let vault: Arc<dyn Vault> = Arc::new(MemoryVault::new());
        let trust = DeviceTrust::open(dir.path(), "owner_1", vault);
        let owner_key = ProofKey::generate().unwrap();
        trust
            .pin_self("dev_mac", owner_key.thumbprint(), "")
            .unwrap();
        let verifier = BotCardVerifier::new(dir.path(), "owner_1", Arc::clone(&trust));
        let db = LocalJobDb::open(dir.path(), "owner_1");
        let exchanges = Arc::new(BotExchangeCoordinator::default());

        // Build a real .docx artifact for HeadlessOfficeWorker test.
        let opened = docs::open(None, None).unwrap();
        let dsid = opened["sessionId"].as_str().unwrap().to_owned();
        docs::action(
            dsid.clone(),
            "insertText".into(),
            Some(json!({ "text": "Hello Office" })),
        )
        .unwrap();
        let docx_bytes = docs::export(dsid.clone(), "docx".into()).unwrap();
        docs::close(dsid).unwrap();

        // Build a real owner-signed target Bot card with `command_line_enabled: true`.
        let target_card = json!({
            "job": "Code bot",
            "provider": "claude",
            "model": "sonnet",
            "allowed_spaces": ["sp_1"],
            "allowed_projects": ["/repo"],
            "sites": [],
            "open_web_enabled": false,
            "command_line_enabled": true,
            "allowed_network_hosts": [],
            "approved_actions": [],
            "permission_mode": "approved_ahead",
            "daily_minutes_limit": 120,
            "daily_usd_limit_cents": 500,
            "default_device_id": "dev_mac",
        });
        let target_payload = crate::bot_card::canonical_card_payload("bot_coder", 1, &target_card);
        let target_sig = owner_key
            .sign_record(session::DOMAIN_BOT_CARD, &target_payload, 1, now_secs())
            .unwrap();
        let target_bot_json = json!({
            "id": "bot_coder",
            "name": "Coder",
            "thread_id": "thr_coder",
            "provider": "claude",
            "model": "sonnet",
            "instructions": "Code",
            "default_device_id": "dev_mac",
            "usual_space_id": "sp_1",
            "permission_mode": "approved_ahead",
            "daily_minutes_limit": 120,
            "daily_usd_limit_cents": 500,
            "card_version": 1,
            "card": target_card,
            "card_signature": target_sig,
            "signed_by_device_id": "dev_mac",
            "requires_reconfirm": false,
        });

        let task_create_hits = Arc::new(AtomicUsize::new(0));
        let question_hits = Arc::new(AtomicUsize::new(0));
        let office_version_uploads = Arc::new(AtomicUsize::new(0));

        // Mock Misty REST server
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits_task = Arc::clone(&task_create_hits);
        let hits_q = Arc::clone(&question_hits);
        let hits_office = Arc::clone(&office_version_uploads);
        let docx_clone = docx_bytes.clone();
        let target_clone = target_bot_json.clone();
        let key_secret = owner_key.secret();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let hits_task = Arc::clone(&hits_task);
                let hits_q = Arc::clone(&hits_q);
                let hits_office = Arc::clone(&hits_office);
                let docx_clone = docx_clone.clone();
                let target_clone = target_clone.clone();
                let key_secret = key_secret.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let head_end = loop {
                        let n = stream.read(&mut tmp).await.unwrap_or(0);
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            break pos;
                        }
                    };
                    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
                    let content_len: usize = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse().ok())
                        })
                        .unwrap_or(0);
                    while buf.len() < head_end + 4 + content_len {
                        let n = stream.read(&mut tmp).await.unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                    }
                    let first = head.lines().next().unwrap_or("");
                    let mut parts = first.split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let path = parts.next().unwrap_or("");

                    if method == "GET" && path == "/spaces/sp_1/artifacts/doc_1/content" {
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            docx_clone.len()
                        );
                        let _ = stream.write_all(resp.as_bytes()).await;
                        let _ = stream.write_all(&docx_clone).await;
                        return;
                    }

                    let (status, body) = if method == "GET" && path == "/me/bots/bot_coder" {
                        ("200 OK", target_clone)
                    } else if method == "GET" && path.starts_with("/me/memory-files/mf_pub") {
                        (
                            "200 OK",
                            json!({"id": "mf_pub", "path": "shared.md", "is_public": true}),
                        )
                    } else if method == "GET" && path.starts_with("/me/memory-files?") {
                        (
                            "200 OK",
                            json!({"files": [{"id": "mf_pub", "path": "shared.md", "is_public": true}]}),
                        )
                    } else if method == "POST" && path == "/me/bots/questions" {
                        hits_q.fetch_add(1, Ordering::SeqCst);
                        ("200 OK", json!({"id": "q_esc", "state": "pending"}))
                    } else if method == "GET" && path == "/me/bots/questions/q_esc" {
                        let key = ProofKey::from_secret(&key_secret).unwrap();
                        let payload =
                            json!({"decision": "allowed_once", "question_id": "q_esc"}).to_string();
                        let sig = key
                            .sign_record(DOMAIN_APPROVAL_ANSWER, payload.as_bytes(), 1, now_secs())
                            .unwrap();
                        (
                            "200 OK",
                            json!({
                                "id": "q_esc",
                                "state": "allowed_once",
                                "answered_by_device_id": "dev_mac",
                                "answer_signature": sig,
                            }),
                        )
                    } else if method == "POST" && path == "/me/bots/exchanges/delegate" {
                        (
                            "201 Created",
                            json!({"id": "ex_1", "queue_entry_id": "q_child_1", "state": "waiting"}),
                        )
                    } else if method == "POST" && path == "/spaces/sp_1/tasks" {
                        hits_task.fetch_add(1, Ordering::SeqCst);
                        ("200 OK", json!({"id": "task_1", "title": "Ship fix"}))
                    } else if method == "GET" && path == "/spaces/sp_1/artifacts/doc_1" {
                        (
                            "200 OK",
                            json!({"id": "doc_1", "name": "brief.docx", "version": 1}),
                        )
                    } else if method == "POST" && path == "/spaces/sp_1/artifacts/uploads" {
                        ("404 Not Found", json!({"error": "no presigner"}))
                    } else if method == "POST" && path == "/spaces/sp_1/artifacts/doc_1/versions" {
                        hits_office.fetch_add(1, Ordering::SeqCst);
                        ("200 OK", json!({"id": "doc_1", "version": 2}))
                    } else if method == "GET" && path == "/spaces/sp_1/messages" {
                        (
                            "200 OK",
                            json!({"messages": [{"id": "m1", "text": "outside message"}]}),
                        )
                    } else {
                        ("404 Not Found", json!({"error": "not found"}))
                    };
                    let body_str = body.to_string();
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body_str}",
                        body_str.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                });
            }
        });

        // Mock CEF browser MCP upstream server
        let browser_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let browser_port = browser_listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = browser_listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 8192];
                    let _ = stream.read(&mut buf).await;
                    let body = json!({
                        "jsonrpc": "2.0",
                        "id": "1",
                        "result": {
                            "isError": false,
                            "content": [{ "type": "text", "text": "{\"tabId\":\"tab_cef_1\",\"title\":\"Example\"}" }]
                        }
                    })
                    .to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                });
            }
        });

        let proxy = Arc::new(McpProxy::default());
        let server = HostMcpServer::new(trust, verifier, db, Arc::clone(&exchanges))
            .with_approval_wait(Duration::from_millis(500));
        server.attach_mcp_proxy(Arc::clone(&proxy));

        let active_job = Arc::new(Mutex::new(ActiveBotJob::new(
            "job_parent".into(),
            "bot_reader".into(),
            "sess_1".into(),
            "q_1".into(),
            "claude".into(),
            "user".into(),
            String::new(),
            dir.path().to_path_buf(),
            TaintState::default(),
        )));

        server.register_run(HostMcpRun {
            run_token: "host_tok_b8".into(),
            job_id: "job_parent".into(),
            bot_id: "bot_reader".into(),
            provider: "claude".into(),
            caller: CallerKind::Bot,
            mode: PermissionMode::Bypass,
            card: BotCardScope {
                allowed_spaces: vec!["sp_1".into()],
                allowed_sites: vec!["example.com".into()],
                has_command_line: false,
                ..BotCardScope::default()
            },
            daily_minutes_limit: 120,
            daily_usd_limit_cents: 500,
            run_pass_token: "mrp_b8_pass".into(),
            api_base: Some(base),
            active_job: Some(Arc::clone(&active_job)),
            allowed_tools: None,
            script_is_approved: false,
            origin_kind: "user".into(),
            parent_job_id: String::new(),
            inside_ask_turn: false,
        });

        // 1. Reading Space messages sets `from_outside = true` taint!
        let msg_read = server
            .call_tool(
                "host_tok_b8",
                "spaces_messages_read",
                &json!({"spaceId": "sp_1", "channelId": "general"}),
                false,
            )
            .await;
        assert_eq!(msg_read["isError"], false);
        assert!(server.taint_of("host_tok_b8").unwrap().from_outside);

        // 2. B8 Rule C + H8: Delegating to verified `bot_coder` (more powerful) triggers approval question
        //    EVEN IN BYPASS MODE, then tracks child delegation via BotExchangeCoordinator!
        let before_q = question_hits.load(Ordering::SeqCst);
        let del = server
            .call_tool(
                "host_tok_b8",
                "bots_delegate",
                &json!({"toBotId": "bot_coder", "prompt": "Run tests"}),
                false,
            )
            .await;
        assert_eq!(del["isError"], false, "{del}");
        assert_eq!(
            question_hits.load(Ordering::SeqCst),
            before_q + 1,
            "Rule C must ask owner before tainted Bot delegates to more powerful Bot!"
        );
        let canceled = exchanges.cancel_children_of("job_parent");
        assert_eq!(canceled.len(), 1);
        assert_eq!(canceled[0].child_bot_id, "bot_coder");

        // 3. B8 Public memory edit gate: memory_write to a public file triggers approval EVEN IN BYPASS!
        let before_q2 = question_hits.load(Ordering::SeqCst);
        let pub_write = server
            .call_tool(
                "host_tok_b8",
                "memory_write",
                &json!({"spaceId": "sp_1", "path": "shared.md", "content": "updated"}),
                false,
            )
            .await;
        assert!(
            question_hits.load(Ordering::SeqCst) > before_q2,
            "public memory edit must trigger Ask! {pub_write}"
        );

        // 4. M5 Idempotent `requestId` dedup via `mark_journal_call_once`!
        let t1 = server
            .call_tool(
                "host_tok_b8",
                "teams_task_create",
                &json!({"spaceId": "sp_1", "teamId": "team_1", "title": "Ship fix", "requestId": "req_idem_1"}),
                false,
            )
            .await;
        assert_eq!(t1["isError"], false, "{t1}");
        let t2 = server
            .call_tool(
                "host_tok_b8",
                "teams_task_create",
                &json!({"spaceId": "sp_1", "teamId": "team_1", "title": "Ship fix", "requestId": "req_idem_1"}),
                false,
            )
            .await;
        assert_eq!(t2["isError"], false);
        assert!(t2["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("deduplicated"));
        assert_eq!(task_create_hits.load(Ordering::SeqCst), 1);

        // 5. M14 HeadlessOfficeWorker: docs_read and docs_edit upload new version via run pass!
        let dread = server
            .call_tool(
                "host_tok_b8",
                "docs_read",
                &json!({"spaceId": "sp_1", "artifactId": "doc_1"}),
                false,
            )
            .await;
        assert_eq!(dread["isError"], false, "{dread}");
        assert!(dread["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Hello Office"));

        let dedit = server
            .call_tool(
                "host_tok_b8",
                "docs_edit",
                &json!({
                    "spaceId": "sp_1",
                    "artifactId": "doc_1",
                    "baseVersion": 1,
                    "ops": [{ "action": "insertText", "payload": { "text": " World" } }]
                }),
                false,
            )
            .await;
        assert_eq!(dedit["isError"], false, "{dedit}");
        assert_eq!(office_version_uploads.load(Ordering::SeqCst), 1);

        // 6. M8 browser.* routing: without upstream returns actionable error; with upstream forwards to CEF!
        let closed_b = server
            .call_tool(
                "host_tok_b8",
                "browser_open",
                &json!({"url": "https://example.com"}),
                false,
            )
            .await;
        assert_eq!(closed_b["isError"], true);
        let closed_txt = closed_b["content"][0]["text"].as_str().unwrap();
        assert!(
            !closed_txt.contains("not executable in headless host mode"),
            "expected actionable browser error, got: {closed_txt}"
        );

        proxy.set_upstream(1, Some(browser_port));
        let open_b = server
            .call_tool(
                "host_tok_b8",
                "browser_open",
                &json!({"url": "https://example.com"}),
                true,
            )
            .await;
        assert_eq!(open_b["isError"], false, "{open_b}");
        assert!(open_b["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("tab_cef_1"));
    }
}
