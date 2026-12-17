use std::collections::HashMap;

#[path = "space_step_clock.rs"]
mod step_clock;
#[path = "space_context.rs"]
mod context;
#[path = "space_controls.rs"]
mod controls;
#[path = "space_environment.rs"]
mod environment;
#[path = "space_runtime.rs"]
mod runtime;
use controls::PendingRequest;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use engine::adapter::{RequestAnswer, RuntimePolicy, Selection, TurnInput};
use engine::approvals::ApprovalDecision;
use engine::engine::EngineKind;
use engine::gate::GateVerdict;
use engine::hosted::HostedSpec;
use engine::ids::{ThreadId, TurnId};
use engine::items::{InputIntent, Item, ItemBody};
use engine::modes::MistyMode;
use engine::output::{DeltaField, EngineOutput, TerminalOutcome};
use engine::turn_runner::Caps;
use protocol::{HostEvent, ThreadRef};
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::clients::Clients;
use crate::engines::{Engines, OpenRequest};
use crate::realtime::Realtime;

pub(crate) const PROCESS_PREFIX: &str = "space-runner.";
pub(crate) const VIRTUAL_CLIENT_BASE: u64 = 1 << 61;
const MAX_NOTE_CHARS: usize = 8_000;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn random_id(prefix: &str) -> String {
    let mut bytes = [0_u8; 16];
    let _ = getrandom::fill(&mut bytes);
    let mut out = String::with_capacity(prefix.len() + 32);
    out.push_str(prefix);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn now_iso8601() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_owned())
}

fn segment(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }
}

fn resolve_engine_binary(kind: EngineKind) -> PathBuf {
    let name = kind.binary_name();
    let mut search_dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    if let Some(home) = home_dir() {
        search_dirs.push(home.join(".local").join("bin"));
        search_dirs.push(home.join(".npm-global").join("bin"));
        search_dirs.push(home.join(".cargo").join("bin"));
    }
    #[cfg(not(windows))]
    {
        search_dirs.push(PathBuf::from("/opt/homebrew/bin"));
        search_dirs.push(PathBuf::from("/usr/local/bin"));
    }
    for dir in search_dirs {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return candidate;
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                let with_ext = dir.join(format!("{name}.{ext}"));
                if with_ext.is_file() {
                    return with_ext;
                }
            }
        }
    }
    PathBuf::from(name)
}

pub(crate) fn map_decision(raw: &Value) -> Option<RequestAnswer> {
    if raw["kind"] == "input" {
        let value = raw.get("answer")?;
        if raw.get("decision").is_some()
            || !(value.is_null()
                || value.as_object().is_some_and(|answers| {
                    answers.values().all(|answer| {
                        answer.is_string()
                            || answer
                                .as_array()
                                .is_some_and(|parts| parts.iter().all(Value::is_string))
                    })
                }))
        {
            return None;
        }
        return Some(RequestAnswer::Input(value.clone()));
    }
    let (decision_str, note) = match raw {
        Value::Object(map) => (
            map.get("decision").and_then(Value::as_str)?,
            map.get("note").and_then(Value::as_str),
        ),
        Value::String(s) => (s.as_str(), None),
        _ => return None,
    };
    let decision = match decision_str {
        "allow_once" => ApprovalDecision::AllowOnce,
        "allow_thread" => ApprovalDecision::AllowThread,
        "allow_always" => ApprovalDecision::AllowAlways,
        "deny" => ApprovalDecision::Deny,
        "deny_with_note" => match note.map(str::trim).filter(|n| !n.is_empty()) {
            Some(trimmed) => {
                let capped: String = trimmed.chars().take(MAX_NOTE_CHARS).collect();
                ApprovalDecision::DenyWithNote(capped)
            }
            None => ApprovalDecision::Deny,
        },
        "cancel" => ApprovalDecision::Cancel,
        _ => return None,
    };
    Some(RequestAnswer::Approval(decision))
}

pub(crate) fn target_matches_device(
    target_device_id: Option<&str>,
    own_device_id: Option<&str>,
) -> bool {
    // Untargeted items belong to the foreground sender. Being the only
    // computer online is not consent to take the run.
    let Some(target) = target_device_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let Some(own) = own_device_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    own.eq_ignore_ascii_case(target)
}

pub(crate) fn extract_prompt_text(body: &Value) -> String {
    match body {
        Value::String(raw) => {
            if let Ok(parsed) = serde_json::from_str::<Value>(raw) {
                if let Some(text) = parsed.get("text").and_then(Value::as_str) {
                    return text.to_owned();
                }
            }
            raw.clone()
        }
        Value::Object(map) => map
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        _ => String::new(),
    }
}

#[derive(Default)]
struct TurnAccumulator {
    items: Vec<Item>,
    index: HashMap<String, usize>,
}

impl TurnAccumulator {
    // Never echo the engine's expanded input (reference history and document)
    // into the shared transcript. The original prompt is already on the server.
    fn visible(&self, output: &EngineOutput, protected: bool) -> Result<bool, String> {
        if let EngineOutput::ItemUpserted(item) = output {
            self.verify_request(item)?;
        }
        Ok(match output {
            EngineOutput::ItemUpserted(item) => match &item.body {
                ItemBody::UserMessage {
                    intent: InputIntent::TurnStart,
                    ..
                } => false,
                ItemBody::AssistantMessage { .. } => true,
                // Reject capability violations before hiding private events.
                // Otherwise an unexpected approval can wait forever with no UI.
                ItemBody::ApprovalRequest { .. }
                | ItemBody::InputRequest { .. }
                | ItemBody::ProposedPlan { .. }
                | ItemBody::Tool { .. }
                | ItemBody::FileRead { .. }
                | ItemBody::FileChange { .. }
                | ItemBody::Command { .. }
                | ItemBody::Search { .. }
                | ItemBody::McpApp { .. }
                | ItemBody::Subagent { .. }
                | ItemBody::Handoff { .. }
                    if protected =>
                {
                    return Err("A restricted provider requested an unapproved operation".into());
                }
                _ => !protected,
            },
            EngineOutput::ItemDelta(delta) => {
                self.index.contains_key(delta.item_id.as_str())
                    && (!protected || delta.field == DeltaField::Text)
            }
            _ => true,
        })
    }

    fn apply(&mut self, output: &EngineOutput) {
        match output {
            EngineOutput::ItemUpserted(item) => {
                let key = item.id.as_str().to_owned();
                if let Some(&idx) = self.index.get(&key) {
                    self.items[idx] = (**item).clone();
                } else {
                    let idx = self.items.len();
                    self.items.push((**item).clone());
                    self.index.insert(key, idx);
                }
            }
            EngineOutput::ItemDelta(delta) => {
                if let Some(&idx) = self.index.get(delta.item_id.as_str()) {
                    match (&mut self.items[idx].body, delta.field) {
                        (ItemBody::AssistantMessage { text, .. }, DeltaField::Text) => {
                            text.push_str(&delta.chunk);
                        }
                        (ItemBody::Reasoning { text, .. }, DeltaField::Reasoning) => {
                            text.push_str(&delta.chunk);
                        }
                        (ItemBody::Command { output, .. }, DeltaField::Output) => {
                            output
                                .get_or_insert_with(String::new)
                                .push_str(&delta.chunk);
                        }
                        (ItemBody::ProposedPlan { markdown, .. }, DeltaField::PlanMarkdown) => {
                            markdown.push_str(&delta.chunk);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn assistant_text(&self) -> String {
        let parts: Vec<&str> = self
            .items
            .iter()
            .filter_map(|item| match &item.body {
                ItemBody::AssistantMessage { text, .. } if !text.trim().is_empty() => {
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect();
        parts.join("\n\n")
    }
}

fn claimed_prompt<'a>(
    message: &'a Value,
    account: &str,
    queued_sender: &str,
    thread: &str,
) -> Result<(&'a str, String), String> {
    let id = message["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or("Missing prompt ID")?;
    if message["kind"] != "person"
        || message["thread_id"] != thread
        || account.is_empty()
        || message["sender_user_id"] != account
        || (!queued_sender.is_empty() && queued_sender != account)
    {
        return Err("Invalid prompt or initiator for this host".into());
    }
    Ok((id, account.to_owned()))
}

fn build_turn_body(
    run_id: &str,
    created_at: &str,
    live_seq: u64,
    content: &str,
    items: &[Item],
    state: &str,
) -> Value {
    json!({
        "v": 2,
        "invocationId": run_id,
        "message": {
            "role": "assistant",
            "content": content,
            "createdAt": created_at,
            "state": match state { "complete" => "completed", "stopped" => "canceled", other=>other },
            "invocationId": run_id,
            "progress": []
        },
        "items": items,
        "liveSeq": live_seq,
        "done": true,
    })
}

struct ActiveRun {
    session_key: String,
    run_id: String,
    sender: String,
    message_id: String,
    requests: HashMap<String, PendingRequest>,
    #[allow(dead_code)]
    thread: ThreadRef,
    #[allow(dead_code)]
    virtual_client: u64,
}

struct ResolvedAgent {
    engine: EngineKind,
    model: Option<String>,
    effort: Option<String>,
    instructions: Option<String>,
}

pub(crate) struct SpaceRunner {
    realtime: Arc<Realtime>,
    engines: Arc<Engines>,
    clients: Arc<Clients>,
    runtime: tokio::runtime::Handle,
    device_id: Mutex<Option<String>>,
    active: Mutex<HashMap<String, ActiveRun>>,
    next_virtual_client: AtomicU64,
    pending: Mutex<HashMap<String, Value>>,
    enabled: tokio::sync::watch::Sender<bool>,
}

impl SpaceRunner {
    pub(crate) fn new(
        realtime: Arc<Realtime>,
        engines: Arc<Engines>,
        clients: Arc<Clients>,
        runtime: tokio::runtime::Handle,
    ) -> Arc<Self> {
        Arc::new(Self {
            realtime,
            engines,
            clients,
            runtime,
            device_id: Mutex::new(None),
            active: Mutex::new(HashMap::new()),
            next_virtual_client: AtomicU64::new(VIRTUAL_CLIENT_BASE),
            pending: Mutex::new(HashMap::new()),
            enabled: tokio::sync::watch::channel(false).0,
        })
    }

    pub(crate) fn set_device_id(&self, device_id: Option<String>) {
        *lock(&self.device_id) = device_id;
    }

    pub(crate) fn set_enabled(&self, enabled: bool) {
        if !self.enabled.send_if_modified(|prev| {
            let changed = *prev != enabled;
            *prev = enabled;
            changed
        }) {
            return;
        }
        if enabled {
            return;
        }
        lock(&self.pending).clear();
        let mut active = lock(&self.active);
        for run in active.values_mut() {
            run.message_id.clear();
            self.runtime.spawn(self.engines.close(&run.session_key));
        }
    }

    pub(crate) fn publish_readiness(self: &Arc<Self>) {
        let Some(connection) = self.realtime.connection_id() else {
            return;
        };
        let realtime = self.realtime.clone();
        let mut enabled = self.enabled.subscribe();
        self.runtime.spawn(async move {
            let mut watch = realtime.watch_connection();
            while watch.borrow().as_deref() == Some(connection.as_str()) {
                let on = *enabled.borrow_and_update();
                let ready = if on {
                    runtime::ready_engines().await
                } else {
                    Vec::new()
                };
                if *enabled.borrow() != on {
                    continue;
                }
                if realtime.connection_id().as_deref() != Some(connection.as_str()) {
                    break;
                }
                realtime.send_raw(
                    json!({
                        "type": "device.readiness",
                        "environment_schema": 1,
                        "engines": ready,
                    })
                    .to_string(),
                );
                tokio::select! {
                    _ = watch.changed() => break,
                    _ = enabled.changed() => continue,
                    _ = tokio::time::sleep(std::time::Duration::from_secs(60)) => {}
                }
            }
        });
    }

    fn device_id(&self) -> Option<String> {
        lock(&self.device_id).clone()
    }

    pub(crate) fn handle_frame(self: &Arc<Self>, frame: &Value) {
        if !*self.enabled.borrow() {
            return;
        }
        match frame["type"].as_str() {
            Some("agent_stop") => {
                if let Some((key, _, by)) = self.control_target(frame) {
                    if let Ok(stop) = self.engines.stop(&key, by, frame["force"] == true) {
                        self.runtime.spawn(async move {
                            let _ = stop.await;
                        });
                    }
                }
            }
            Some("agent_answer") => self.handle_answer(frame),
            Some("agent_steer") => self.handle_steer(frame),
            Some("event") if frame["event"]["type"].as_str() == Some("agent_thread.queue_next") => {
                self.handle_queue_next(frame);
            }
            _ => {}
        }
    }

    fn handle_steer(&self, frame: &Value) {
        let thread_id = frame["thread_id"].as_str().unwrap_or("");
        let text = frame["text"].as_str().unwrap_or("");
        if thread_id.is_empty() || text.is_empty() {
            return;
        }
        let Some((session_key, run_id, sender)) = self.control_target(frame) else {
            return;
        };
        let input = TurnInput {
            turn: TurnId::from(run_id.as_str()),
            text: text.to_owned(),
            attachments: Vec::new(),
            sender,
            intent: InputIntent::Steer,
        };
        let Ok(input_json) = serde_json::to_string(&input) else {
            return;
        };
        let msg_id = random_id("steer-");
        match self
            .engines
            .send(&session_key, run_id, &input_json, msg_id, Vec::new())
        {
            Ok(fut) => {
                let thread_id = thread_id.to_owned();
                self.runtime.spawn(async move {
                    if let Err(error) = fut.await {
                        tracing::warn!(
                            event = "host.space_runner.steer_failed",
                            %thread_id,
                            ?error,
                            "couldn't deliver headless agent_steer"
                        );
                    }
                });
            }
            Err(error) => {
                tracing::warn!(
                    event = "host.space_runner.steer_failed",
                    thread_id,
                    ?error,
                    "couldn't schedule headless agent_steer"
                );
            }
        }
    }

    fn handle_queue_next(self: &Arc<Self>, frame: &Value) {
        if !*self.enabled.borrow() {
            return;
        }
        let event = &frame["event"];
        let payload = &event["payload"];
        let space_id = event["space_id"]
            .as_str()
            .or_else(|| payload["space_id"].as_str())
            .unwrap_or("")
            .to_owned();
        let conversation_id = payload["conversation_id"].as_str().unwrap_or("").to_owned();
        let thread_id = payload["thread_id"].as_str().unwrap_or("").to_owned();
        let entry_id = payload["entry_id"].as_str().unwrap_or("").to_owned();
        let target_device_id = payload["target_device_id"].as_str().map(str::to_owned);
        let sender_user_id = payload["sender_user_id"].as_str().unwrap_or("").to_owned();

        if space_id.is_empty()
            || conversation_id.is_empty()
            || thread_id.is_empty()
            || entry_id.is_empty()
        {
            return;
        }
        if !target_matches_device(target_device_id.as_deref(), self.device_id().as_deref()) {
            return;
        }

        let thread_ref = ThreadRef {
            space: space_id,
            channel: conversation_id,
            thread: thread_id.clone(),
        };
        let session_key = random_id("headless-");
        let run_id = random_id("run-");
        let virtual_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        if sender_user_id.is_empty()
            || self.realtime.status().account.as_deref() != Some(sender_user_id.as_str())
            || payload["target_user_id"]
                .as_str()
                .is_some_and(|target| target != sender_user_id)
        {
            return;
        }

        {
            let mut active = lock(&self.active);
            if active.contains_key(&thread_id) {
                lock(&self.pending).insert(thread_id, frame.clone());
                return;
            }
            active.insert(
                thread_id.clone(),
                ActiveRun {
                    session_key: session_key.clone(),
                    run_id: run_id.clone(),
                    sender: sender_user_id.clone(),
                    message_id: String::new(),
                    requests: HashMap::new(),
                    thread: thread_ref.clone(),
                    virtual_client,
                },
            );
        }

        let workflow_timeouts = payload["workflow_timeouts"] == true;
        let runner = Arc::clone(self);
        self.runtime.spawn(async move {
            runner
                .run_queued_turn(
                    thread_ref,
                    entry_id,
                    workflow_timeouts,
                    sender_user_id,
                    session_key,
                    run_id,
                    virtual_client,
                )
                .await;
        });
    }

    async fn resolve_agent(
        &self,
        space_id: &str,
        conversation_id: &str,
    ) -> Result<ResolvedAgent, String> {
        let path = format!("/spaces/{}", segment(space_id));
        let conversations = self
            .realtime
            .get(&format!("{path}/conversations"))
            .await
            .map_err(|_| "Couldn't load the agent channel")?;
        let agent_id = conversations["conversations"]
            .as_array()
            .and_then(|list| list.iter().find(|conv| conv["id"] == conversation_id))
            .and_then(|conv| conv["agent_id"].as_str())
            .filter(|id| !id.is_empty())
            .ok_or("This channel has no agent")?;
        let agents = self
            .realtime
            .get(&format!("{path}/agents"))
            .await
            .map_err(|_| "Couldn't load the channel agent")?;
        let agent = agents["agents"]
            .as_array()
            .and_then(|list| {
                list.iter()
                    .find(|item| item["agent_id"] == agent_id || item["id"] == agent_id)
            })
            .ok_or("The channel agent isn't available")?;
        let engine = agent["engine_id"]
            .as_str()
            .and_then(EngineKind::from_id)
            .ok_or("The configured engine isn't supported")?;
        let model = agent["engine_model"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned);
        let effort = agent["reasoning_effort"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned);
        let instructions = agent["instructions"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned);
        Ok(ResolvedAgent {
            engine,
            model,
            effort,
            instructions,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_queued_turn(
        self: Arc<Self>,
        thread_ref: ThreadRef,
        entry_id: String,
        workflow_timeouts: bool,
        fallback_sender: String,
        session_key: String,
        run_id: String,
        virtual_client: u64,
    ) {
        let mut claimed_on = None;
        let turn_nonce = random_id("turn-");
        let mut stored_id = None;
        let mut sink_registered = false;
        let mut engine_opened = false;

        let outcome = self
            .execute_queued_turn(
                &thread_ref,
                &entry_id,
                workflow_timeouts,
                &fallback_sender,
                &session_key,
                &run_id,
                virtual_client,
                &turn_nonce,
                &mut stored_id,
                &mut claimed_on,
                &mut sink_registered,
                &mut engine_opened,
            )
            .await;

        // Do not process a duplicate announcement of an already consumed
        // entry as a retry after an ambiguous execution outcome.
        let consumed = claimed_on.is_some() || engine_opened;
        if let Err(error) = outcome {
            // Stop accepting new controls before reporting the failure over
            // the network. A changed or expired request is no longer valid.
            let reply = lock(&self.active).get_mut(&thread_ref.thread)
                .map(|run| std::mem::take(&mut run.message_id))
                .filter(|id| !id.is_empty());
            if error == step_clock::EXPIRED && engine_opened {
                // Retire only this invocation before releasing its queue lease.
                // The per-turn session key is never reused for a later step.
                let _ = self.engines.close(&session_key).await;
                engine_opened = false;
            }
            tracing::warn!(
                event = "host.space_runner.turn_failed",
                thread_id = %thread_ref.thread,
                %entry_id,
                %error,
                "headless queued turn failed"
            );
            if let Some(connection) =
                claimed_on.filter(|id| self.realtime.connection_id().as_ref() == Some(id))
            {
                let body = build_turn_body(
                    &run_id,
                    &now_iso8601(),
                    0,
                    if error == step_clock::EXPIRED {
                        step_clock::EXPIRED
                    } else if engine_opened {
                        "The device couldn't confirm this turn. Check what happened before retrying."
                    } else {
                        "The device couldn't start this turn. Check its engine and permissions, then retry."
                    },
                    &[],
                    "failed",
                );
                let mut failed = json!({"body":body,"turn_nonce":turn_nonce,"connection_id":connection,"done":true,"outcome":"failed"});
                if let Some(id) = reply {
                    failed["reply_to"] = Value::String(id);
                }
                if self
                    .realtime
                    .store_turn(&thread_ref, stored_id.as_deref(), failed)
                    .await
                    .is_err()
                {
                    self.realtime.release_lease(&thread_ref, &connection).await;
                }
            }
        }

        if engine_opened {
            let _ = self.engines.close(&session_key).await;
        }
        if sink_registered {
            self.clients.remove_sink(virtual_client);
        }
        self.realtime.forget_run(&thread_ref, &run_id);
        let next = {
            let mut active = lock(&self.active);
            active.remove(&thread_ref.thread);
            lock(&self.pending).remove(&thread_ref.thread)
        };
        if let Some(frame) =
            next.filter(|frame| !consumed || frame["event"]["payload"]["entry_id"] != entry_id)
        {
            self.handle_queue_next(&frame);
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_queued_turn(
        &self,
        thread_ref: &ThreadRef,
        entry_id: &str,
        workflow_timeouts: bool,
        fallback_sender: &str,
        session_key: &str,
        run_id: &str,
        virtual_client: u64,
        turn_nonce: &str,
        stored_id: &mut Option<String>,
        claimed_on: &mut Option<String>,
        sink_registered: &mut bool,
        engine_opened: &mut bool,
    ) -> Result<(), String> {
        let mut enabled = self.enabled.subscribe();
        if !*enabled.borrow_and_update() {
            return Err("Remote control is off".into());
        }
        let mut connection = self.realtime.watch_connection();
        let connection_id = connection
            .borrow_and_update()
            .clone()
            .ok_or("No host connection")?;
        let sent = self
            .realtime
            .take_queue_entry(thread_ref, entry_id, &connection_id, workflow_timeouts)
            .await
            .map_err(|error| format!("take_queue_entry failed: {error:?}"))?;

        if sent["lease"].as_bool() != Some(true) {
            return Ok(());
        }
        *claimed_on = Some(connection_id.clone());
        if self.realtime.connection_id().as_deref() != Some(connection_id.as_str()) {
            return Err("The host disconnected during claim".into());
        }
        self.realtime
            .hold(Some(virtual_client), thread_ref.clone(), run_id.to_owned())
            .map_err(|error| format!("couldn't hold lease: {error}"))?;

        let message = &sent["message"];
        let account = self
            .realtime
            .status()
            .account
            .ok_or("No signed-in account")?;
        let (reply_to, sender) =
            claimed_prompt(message, &account, fallback_sender, &thread_ref.thread)?;
        if let Some(active) = lock(&self.active).get_mut(&thread_ref.thread) {
            active.sender = sender.clone();
            active.message_id = reply_to.to_owned();
        }

        let time_limit = step_clock::limit(workflow_timeouts, message)?;
        let prompt = extract_prompt_text(&message["body"]);
        if prompt.trim().is_empty() {
            return Err("claimed queue entry had no prompt text".to_owned());
        }

        let (mut environment, resolved) = if sent.get("environment_schema").is_some()
            || thread_ref.space.starts_with("domain_")
            || thread_ref.channel.starts_with("personal_agent_")
            || thread_ref.thread.starts_with("agent_mention_")
        {
            let (environment, agent) = environment::Environment::resolve(
                &self.realtime,
                thread_ref,
                &connection_id,
                &account,
                reply_to,
                &sent,
            )
            .await?;
            (Some(environment), agent)
        } else {
            (
                None,
                self.resolve_agent(&thread_ref.space, &thread_ref.channel)
                    .await?,
            )
        };
        let protected = environment.is_some();
        let device = self
            .device_id()
            .filter(|id| !id.is_empty())
            .ok_or("Missing host device")?;
        let binary = resolve_engine_binary(resolved.engine);
        if !runtime::signed_in(resolved.engine, &binary).await {
            return Err("The engine is unavailable or needs sign-in on this device".into());
        }
        let session = context::RunContext::new(
            &self.realtime,
            thread_ref,
            &sent,
            &device,
            &resolved,
            &binary,
            turn_nonce,
        )?;
        let folder = session.folder.clone();
        if !protected {
            crate::thread_folder::pull(&self.realtime, thread_ref, &folder).await?;
        }
        let (version, resume, mut prompt) = session
            .prepare(&self.realtime, thread_ref, message, prompt, !protected)
            .await?;
        let args = runtime::arguments(&resolved, &folder, protected)?;
        if let Some(policy) = environment.as_mut() {
            policy.recheck().await?;
            policy.add_document(&mut prompt);
        }
        if enabled.has_changed().unwrap_or(true)
            || self.realtime.connection_id().as_deref() != Some(connection_id.as_str())
            || self.realtime.status().account.as_deref() != Some(account.as_str())
        {
            return Err("The host lost its run lease during setup".into());
        }
        let spec = HostedSpec {
            engine: resolved.engine,
            thread: ThreadId::from(thread_ref.thread.as_str()),
            folder: folder.clone(),
            extra_dirs: Vec::new(),
            binary,
            env: context::runtime_env(),
            resume,
            selection: Selection::new(resolved.model, resolved.effort, None),
            policy: RuntimePolicy::of(MistyMode::Supervised, false),
            mcp: Value::Null,
            system: resolved.instructions,
            budget_usd: None,
            args,
            reported_modes: Vec::new(),
            thread_config: Value::Null,
            writable: if protected {
                Vec::new()
            } else {
                vec![folder.clone()]
            },
            observe: Vec::new(),
            caps: Caps::default(),
            interrupt_timeout_ms: None,
        };
        let spec_json = serde_json::to_string(&spec)
            .map_err(|error| format!("couldn't serialize HostedSpec: {error}"))?;

        if self.realtime.connection_id().as_deref() != Some(connection_id.as_str()) {
            return Err("The host lost its connection before engine startup".into());
        }
        let (event_tx, mut event_rx) = mpsc::unbounded_channel::<HostEvent>();
        let wanted_session = session_key.to_owned();
        let engines_for_gate = Arc::clone(&self.engines);
        self.clients.insert_sink(
            virtual_client,
            Arc::new(move |event| match &event {
                HostEvent::EngineGate { session, ask, .. } if session == &wanted_session => {
                    let gate = if protected {
                        GateVerdict::Deny("No tools in this environment".into())
                    } else {
                        GateVerdict::Ask
                    };
                    if let Ok(verdict) = serde_json::to_string(&gate) {
                        let _ = engines_for_gate.verdict(session, *ask, &verdict);
                    }
                }
                HostEvent::EngineOutput { session, .. } | HostEvent::EngineClosed { session }
                    if session == &wanted_session =>
                {
                    let _ = event_tx.send(event);
                }
                _ => {}
            }),
        );
        *sink_registered = true;

        self.engines
            .open(
                virtual_client,
                OpenRequest {
                    session: session_key.to_owned(),
                    run_id: run_id.to_owned(),
                    account,
                    thread: Some(thread_ref.clone()),
                    spec: spec_json,
                    grants: if protected {
                        Vec::new()
                    } else {
                        vec![(folder.clone(), true)]
                    },
                    wake: false,
                },
            )
            .map_err(|error| format!("couldn't open engine session: {error}"))?;
        *engine_opened = true;
        if enabled.has_changed().unwrap_or(true)
            || self.realtime.connection_id().as_deref() != Some(connection_id.as_str())
        {
            return Err("The host lost its connection during engine startup".into());
        }

        let input = TurnInput {
            turn: TurnId::from(run_id),
            text: prompt,
            attachments: Vec::new(),
            sender,
            intent: InputIntent::TurnStart,
        };
        let input_json = serde_json::to_string(&input)
            .map_err(|error| format!("couldn't serialize TurnInput: {error}"))?;
        let created_at = now_iso8601();
        let clock = step_clock::StepClock::start(time_limit);
        let send_fut = self
            .engines
            .send(
                session_key,
                run_id.to_owned(),
                &input_json,
                random_id("msg-"),
                Vec::new(),
            )
            .map_err(|error| format!("couldn't send turn to engine: {error}"))?;
        let delivered = tokio::select! {
            biased;
            _ = clock.expired() => return Err(step_clock::EXPIRED.into()),
            _ = connection.changed() => return Err("The host disconnected during engine startup".into()),
            _ = enabled.changed() => return Err("Remote control is off".into()),
            result = async {
                if let Some(policy) = &environment {
                    tokio::time::timeout_at(policy.launch_deadline()?, send_fut)
                        .await
                        .map_err(|_| "Timed out launching the restricted engine".to_owned())
                } else {
                    Ok(send_fut.await)
                }
            } => result?,
        };
        delivered.map_err(|error| format!("engine turn send failed: {error}"))?;

        let mut live_seq: u64 = 0;
        let mut acc = TurnAccumulator::default();
        let mut final_state = "failed";
        let mut failure_text: Option<String> = None;
        let mut latest_native_session_id: Option<String> = None;

        loop {
            let event = tokio::select! {
                biased;
                _ = clock.expired() => return Err(step_clock::EXPIRED.into()),
                _=connection.changed()=>return Err("The host disconnected from this run".into()),
                _=enabled.changed()=>return Err("Remote control is off".into()),
                result=async {
                    match environment.as_mut() {
                        Some(policy)=>policy.recv(&mut event_rx).await,
                        None=>Ok(event_rx.recv().await),
                    }
                }=>result?,
            };
            let Some(event) = event else { break };
            match event {
                HostEvent::EngineOutput { output, .. } => {
                    let Ok(parsed) = serde_json::from_str::<EngineOutput>(&output) else {
                        continue;
                    };
                    if !acc.visible(&parsed, protected)? {
                        continue;
                    }
                    acc.apply(&parsed);
                    match &parsed {
                        EngineOutput::SessionUpdated(record) => {
                            if let Some(native_id) = record
                                .native_session_id
                                .as_deref()
                                .filter(|id| !id.is_empty())
                            {
                                latest_native_session_id = Some(native_id.to_owned());
                            }
                        }
                        EngineOutput::ItemUpserted(item) => {
                            live_seq += 1;
                            let frame = json!({
                                "type": "agent_turn_event",
                                "thread_id": thread_ref.thread,
                                "turn_nonce": turn_nonce,
                                "event": {
                                    "v": 2,
                                    "seq": live_seq,
                                    "invocationId": run_id,
                                    "createdAt": created_at,
                                    "events": [],
                                    "upserts": [item],
                                    "deltas": [],
                                }
                            });
                            if item.body.request_id().is_some()
                                || matches!(
                                    item.body,
                                    ItemBody::ProposedPlan {
                                        streaming: false,
                                        ..
                                    }
                                )
                            {
                                let mut body = build_turn_body(
                                    run_id,
                                    &created_at,
                                    live_seq,
                                    &acc.assistant_text(),
                                    &acc.items,
                                    "streaming",
                                );
                                body["done"] = Value::Bool(false);
                                let snapshot = json!({"turn_nonce":turn_nonce,"body":body,"done":false,"reply_to":reply_to,"connection_id":connection_id});
                                let saved = tokio::select! {
                                    biased;
                                    _ = clock.expired() => return Err(step_clock::EXPIRED.into()),
                                    result = self.realtime.store_turn(thread_ref, stored_id.as_deref(), snapshot) =>
                                        result.map_err(|error| format!("couldn't store approval: {error:?}"))?,
                                };
                                *stored_id = Some(
                                    saved["message"]["id"]
                                        .as_str()
                                        .ok_or("missing turn id")?
                                        .to_owned(),
                                );
                                if saved["lease"] != true {
                                    return Err("Lost lease while saving the request".into());
                                }
                                if let Some(run) = lock(&self.active).get_mut(&thread_ref.thread) {
                                    run.checkpoint(item);
                                }
                            }
                            let _ = self.realtime.send(frame.to_string());
                        }
                        EngineOutput::ItemDelta(delta) => {
                            live_seq += 1;
                            let frame = json!({
                                "type": "agent_turn_event",
                                "thread_id": thread_ref.thread,
                                "turn_nonce": turn_nonce,
                                "event": {
                                    "v": 2,
                                    "seq": live_seq,
                                    "invocationId": run_id,
                                    "createdAt": created_at,
                                    "events": [],
                                    "upserts": [],
                                    "deltas": [delta],
                                }
                            });
                            let _ = self.realtime.send(frame.to_string());
                        }
                        EngineOutput::Terminal(terminal) => {
                            match &terminal.outcome {
                                TerminalOutcome::Completed => {
                                    final_state = "complete";
                                }
                                TerminalOutcome::Interrupted | TerminalOutcome::Cancelled => {
                                    final_state = "stopped";
                                }
                                TerminalOutcome::Failed { failure } => {
                                    final_state = "failed";
                                    if protected {
                                        failure_text = Some(
                                            "This device could not complete the restricted run."
                                                .into(),
                                        );
                                    } else if !failure.message.trim().is_empty() {
                                        failure_text = Some(failure.message.clone());
                                    }
                                }
                            }
                            break;
                        }
                        _ => {}
                    }
                }
                HostEvent::EngineClosed { .. } => {
                    final_state = "failed";
                    break;
                }
                _ => {}
            }
        }

        let duration_ms = clock.elapsed_ms();
        // Some providers reply before the task writing the answer has emitted
        // its settled item. Finish accepted deliveries, then fold those items
        // into the same final checkpoint even if Terminal won the race.
        self.finish_answers(&thread_ref.thread).await?;
        while let Ok(event) = event_rx.try_recv() {
            if let HostEvent::EngineOutput { output, .. } = event {
                if let Ok(parsed @ EngineOutput::ItemUpserted(_)) =
                    serde_json::from_str::<EngineOutput>(&output)
                {
                    if acc.visible(&parsed, protected)? {
                        acc.apply(&parsed);
                        live_seq += 1;
                    }
                }
            }
        }
        let mut content = acc.assistant_text();
        if content.trim().is_empty() {
            if let Some(err) = failure_text {
                content = err;
            }
        }
        if enabled.has_changed().unwrap_or(true) {
            return Err("Remote control is off".into());
        }
        if let Some(policy) = environment.as_mut() {
            policy.recheck().await?;
        } else if self.realtime.connection_id().as_deref() == Some(connection_id.as_str()) {
            if let Err(error) = crate::thread_folder::push(
                &self.realtime,
                thread_ref,
                &folder,
                turn_nonce,
                &connection_id,
            )
            .await
            {
                tracing::warn!(
                    event = "host.space_runner.folder_push_failed",
                    thread_id = %thread_ref.thread,
                    %error,
                    "headless folder push failed before store_turn"
                );
                content.push_str("\n\nThis device couldn't sync the working folder. Check the files here before continuing on another device.");
                final_state = "failed";
            }
            if final_state == "complete" {
                if let Some(id) = latest_native_session_id
                    .as_deref()
                    .filter(|v| !v.is_empty())
                {
                    session
                        .save(
                            &self.realtime,
                            thread_ref,
                            version,
                            id,
                            turn_nonce,
                            &connection_id,
                        )
                        .await;
                }
            }
        }

        let mut turn_body = build_turn_body(
            run_id,
            &created_at,
            live_seq,
            &content,
            &acc.items,
            final_state,
        );
        turn_body["message"]["durationMs"] = json!(duration_ms);
        let mut payload = json!({
            "body": turn_body,
            "connection_id":connection_id,
            "outcome": if final_state == "complete" { "done" } else { final_state },
            "turn_nonce": turn_nonce,
            "done": true,
        });
        if !reply_to.is_empty() {
            payload["reply_to"] = Value::String(reply_to.to_owned());
        }
        self.realtime
            .store_turn(thread_ref, stored_id.as_deref(), payload)
            .await
            .map_err(|error| format!("store_turn failed: {error:?}"))?;
        *claimed_on = None;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use std::path::Path;
    use std::time::Duration;

    use crate::journal::Journal;
    use crate::notify::Notices;
    use crate::processes::Processes;
    use crate::realtime::MemoryVault;
    use crate::runs::Runs;
    use crate::settings::Settings;

    #[test]
    fn restricted_runs_fail_instead_of_hiding_unapproved_operations() {
        use engine::ids::{ItemId, RequestId};
        let acc = TurnAccumulator::default();
        let event = |body| {
            EngineOutput::upserted(&Item::new(
                ItemId::from("i"),
                ThreadId::from("t"),
                TurnId::from("r"),
                1,
                body,
            ))
        };
        for item in [
            ItemBody::InputRequest {
                request_id: RequestId::from("q"),
                questions: vec![],
                answers: None,
                by_user: None,
            },
            ItemBody::FileRead {
                path: "wrong-file".into(),
                range: None,
            },
            ItemBody::Tool {
                name: "some-tool".into(),
                server: None,
                input: Value::Null,
                output: None,
                pictures: vec![],
            },
        ] {
            let output = event(item);
            assert!(acc.visible(&output, true).is_err());
            assert!(acc.visible(&output, false).unwrap());
        }
        let output = event(ItemBody::AssistantMessage {
            text: "visible".into(),
            streaming: false,
        });
        assert!(acc.visible(&output, true).unwrap());
        let output = event(ItemBody::UserMessage {
            text: "private document".into(),
            attachments: vec![],
            intent: InputIntent::TurnStart,
            sender: None,
        });
        assert!(!acc.visible(&output, true).unwrap());
        assert!(!acc.visible(&output, false).unwrap());
    }

    #[test]
    fn decision_mapping_covers_all_variants() {
        assert_eq!(
            map_decision(&json!({ "decision": "allow_once" })),
            Some(RequestAnswer::Approval(ApprovalDecision::AllowOnce))
        );
        assert_eq!(
            map_decision(&json!({ "decision": "allow_thread" })),
            Some(RequestAnswer::Approval(ApprovalDecision::AllowThread))
        );
        assert_eq!(
            map_decision(&json!({ "decision": "allow_always" })),
            Some(RequestAnswer::Approval(ApprovalDecision::AllowAlways))
        );
        assert_eq!(
            map_decision(&json!({ "decision": "deny" })),
            Some(RequestAnswer::Approval(ApprovalDecision::Deny))
        );
        assert_eq!(
            map_decision(&json!({ "decision": "deny_with_note", "note": "use staging instead" })),
            Some(RequestAnswer::Approval(ApprovalDecision::DenyWithNote(
                "use staging instead".to_owned()
            )))
        );
        assert_eq!(
            map_decision(&json!({ "decision": "deny_with_note", "note": "   " })),
            Some(RequestAnswer::Approval(ApprovalDecision::Deny))
        );
        assert_eq!(
            map_decision(&json!({ "decision": "cancel" })),
            Some(RequestAnswer::Approval(ApprovalDecision::Cancel))
        );
        assert_eq!(map_decision(&json!({ "decision": "unknown" })), None);
        assert_eq!(map_decision(&json!(42)), None);
    }

    #[test]
    fn queue_next_target_device_filtering_is_case_insensitive() {
        assert!(!target_matches_device(None, None));
        assert!(!target_matches_device(Some(""), Some("dev-1")));
        assert!(!target_matches_device(Some("   "), None));
        assert!(target_matches_device(Some("Dev-ABC"), Some("dev-abc")));
        assert!(!target_matches_device(Some("dev-1"), Some("dev-2")));
        assert!(!target_matches_device(Some("dev-1"), None));
    }

    #[test]
    fn claim_accepts_only_a_person_prompt_for_the_signed_in_user_and_target_thread() {
        let mut row = json!({"kind":"person","thread_id":"t","id":"p","sender_user_id":"alice"});
        assert_eq!(claimed_prompt(&row, "alice", "alice", "t").unwrap().0, "p");
        assert!(claimed_prompt(&row, "bob", "", "t").is_err());
        assert!(claimed_prompt(&row, "alice", "bob", "t").is_err());
        assert!(claimed_prompt(&row, "alice", "alice", "other").is_err());
        for bad_kind in ["comment", "agent", "move", ""] {
            row["kind"] = json!(bad_kind);
            assert!(claimed_prompt(&row, "alice", "", "t").is_err());
        }
    }

    #[test]
    fn structured_input_is_distinct_from_a_permission_decision() {
        for answer in [
            json!({"Which?":"One","Colors?":["red","blue"]}),
            Value::Null,
        ] {
            assert_eq!(
                map_decision(&json!({"kind":"input","answer":answer})),
                Some(RequestAnswer::Input(answer))
            );
        }
        for bad in [
            json!({"kind":"input","answer":{"x":false}}),
            json!({"kind":"input","answer":null,"decision":"allow_once"}),
            json!({"kind":"input"}),
            json!({"kind":"input","answer":"allow_always"}),
        ] {
            assert!(map_decision(&bad).is_none());
        }
    }

    #[test]
    fn extract_prompt_text_handles_object_and_string() {
        assert_eq!(
            extract_prompt_text(&json!({ "v": 1, "text": "hello world" })),
            "hello world"
        );
        assert_eq!(extract_prompt_text(&json!("plain text")), "plain text");
        assert_eq!(
            extract_prompt_text(&json!("{\"v\":1,\"text\":\"wrapped\"}")),
            "wrapped"
        );
        assert_eq!(extract_prompt_text(&json!(null)), "");
    }

    pub(crate) fn make_harness(
        root: &Path,
    ) -> (
        tokio::runtime::Runtime,
        Arc<SpaceRunner>,
        Arc<Engines>,
        Arc<Clients>,
    ) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let clients = Arc::new(Clients::default());
        let journal = Arc::new(Journal::new(root.join("runs")));
        let settings = Arc::new(Settings::load(root.join("settings.json")));
        let notices = Arc::new(Notices::native(settings));
        let runs = Runs::new(
            journal,
            clients.clone(),
            notices,
            root.join("api.sock"),
            None,
        );
        let processes = Processes::new(clients.clone(), runs.clone());
        let engines = Engines::new(clients.clone(), runs, processes, runtime.handle().clone());
        let realtime = Realtime::new(
            "test-session",
            Arc::new(MemoryVault::new()),
            Arc::new(|_| {}),
            Arc::new(|| 0),
        );
        let runner = SpaceRunner::new(
            realtime,
            engines.clone(),
            clients.clone(),
            runtime.handle().clone(),
        );
        runner.set_enabled(true);
        (runtime, runner, engines, clients)
    }

    #[test]
    fn queue_next_skips_mismatched_target_device_and_already_active_thread() {
        let root = tempfile::tempdir().unwrap();
        let (_runtime, runner, _engines, _clients) = make_harness(root.path());
        runner.set_device_id(Some("device-local".to_owned()));

        // Mismatched target_device_id should not insert into active.
        runner.handle_frame(&json!({
            "type": "event",
            "event": {
                "space_id": "sp-1",
                "type": "agent_thread.queue_next",
                "payload": {
                    "conversation_id": "ch-1",
                    "thread_id": "thr-1",
                    "entry_id": "ent-1",
                    "target_device_id": "device-other",
                    "sender_user_id": "u-1"
                }
            }
        }));
        assert!(!lock(&runner.active).contains_key("thr-1"));

        // Pre-seed thr-2 as active; a matching queue_next should leave the existing entry untouched.
        lock(&runner.active).insert(
            "thr-2".to_owned(),
            ActiveRun {
                session_key: "existing-sess".to_owned(),
                run_id: "existing-run".to_owned(),
                sender: "u-1".to_owned(),
                message_id: "m1".into(),
                requests: HashMap::new(),
                thread: ThreadRef {
                    space: "sp-1".to_owned(),
                    channel: "ch-1".to_owned(),
                    thread: "thr-2".to_owned(),
                },
                virtual_client: VIRTUAL_CLIENT_BASE,
            },
        );
        runner.handle_frame(&json!({
            "type": "event",
            "event": {
                "space_id": "sp-1",
                "type": "agent_thread.queue_next",
                "payload": {
                    "conversation_id": "ch-1",
                    "thread_id": "thr-2",
                    "entry_id": "ent-2",
                    "target_device_id": "DEVICE-LOCAL",
                    "sender_user_id": "u-1"
                }
            }
        }));
        assert_eq!(
            lock(&runner.active).get("thr-2").unwrap().session_key,
            "existing-sess"
        );
    }

    #[cfg(unix)]
    pub(crate) fn write_script(folder: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = folder.join(name);
        std::fs::write(&path, body).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    fn fake_claude_spec(folder: &Path, thread_id: &str, script: PathBuf) -> String {
        serde_json::to_string(&HostedSpec {
            engine: EngineKind::Claude,
            thread: ThreadId::from(thread_id),
            folder: folder.to_path_buf(),
            extra_dirs: vec![],
            binary: script,
            env: vec![("PATH".into(), "/usr/bin:/bin".into())],
            resume: None,
            selection: Selection::default(),
            policy: RuntimePolicy::of(MistyMode::Supervised, false),
            mcp: Value::Null,
            system: None,
            budget_usd: None,
            args: vec![],
            reported_modes: vec![],
            thread_config: Value::Null,
            writable: vec![],
            observe: vec![],
            caps: Caps::default(),
            interrupt_timeout_ms: None,
        })
        .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn agent_answer_routes_to_active_engine_session() {
        let root = tempfile::tempdir().unwrap();
        let work = root.path().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let script = write_script(
            &work,
            "fake-claude-answer",
            r#"#!/bin/sh
read line
echo '{"type":"system","subtype":"init","session_id":"sess-a","model":"haiku","tools":[],"mcp_servers":[]}'
echo '{"type":"control_request","request_id":"req-1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"echo hi"},"tool_use_id":"toolu_1","display_name":"Bash"}}'
read answer
printf '%s\n' "$answer" > answered.txt
echo '{"type":"result","subtype":"success","is_error":false,"result":"done","session_id":"sess-a","usage":{"input_tokens":1,"output_tokens":1}}'
cat > /dev/null
"#,
        );

        let (runtime, runner, engines, clients) = make_harness(root.path());
        let (tx, mut rx) = mpsc::unbounded_channel::<HostEvent>();
        let engines_gate = engines.clone();
        clients.insert_sink(
            99,
            Arc::new(move |event| {
                if let HostEvent::EngineGate { session, ask, .. } = &event {
                    let verdict = serde_json::to_string(&GateVerdict::Ask).unwrap();
                    let _ = engines_gate.verdict(session, *ask, &verdict);
                }
                let _ = tx.send(event);
            }),
        );

        let thread_ref = ThreadRef {
            space: "sp-1".into(),
            channel: "ch-1".into(),
            thread: "thr-ans".into(),
        };
        engines
            .open(
                99,
                OpenRequest {
                    session: "sess-ans".into(),
                    run_id: "run-ans".into(),
                    account: "acct".into(),
                    thread: Some(thread_ref.clone()),
                    spec: fake_claude_spec(&work, "thr-ans", script),
                    grants: vec![],
                    wake: false,
                },
            )
            .unwrap();

        let input = serde_json::to_string(&TurnInput {
            turn: TurnId::from("run-ans"),
            text: "please run".into(),
            attachments: vec![],
            sender: "user-1".into(),
            intent: InputIntent::TurnStart,
        })
        .unwrap();
        runtime.block_on(async {
            engines
                .send("sess-ans", "run-ans".into(), &input, "m-1".into(), vec![])
                .unwrap()
                .await
                .unwrap();

            // Wait for the approval request item to appear and capture its request_id.
            let (request_id,approval) = tokio::time::timeout(Duration::from_secs(10), async {
                while let Some(event) = rx.recv().await {
                    if let HostEvent::EngineOutput { output, .. } = event {
                        if let Ok(EngineOutput::ItemUpserted(item)) =
                            serde_json::from_str::<EngineOutput>(&output)
                        {
                            if let Some(req_id) = item.body.request_id() {
                                return (req_id.as_str().to_owned(),item);
                            }
                        }
                    }
                }
                panic!("approval request never arrived");
            })
            .await
            .unwrap();

            assert_eq!(serde_json::to_value(&approval).unwrap()["action"],
                json!({"type":"command","command":"echo hi"}));
            let mut run=ActiveRun {
                sender: "user-1".into(), session_key: "sess-ans".into(),
                run_id: "run-ans".into(), thread: thread_ref,
                virtual_client: 99, message_id: "m-1".into(),
                requests: HashMap::new(),
            };
            run.checkpoint(&approval);
            lock(&runner.active).insert("thr-ans".to_owned(),run);
            let deadline=(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()+60_000) as u64;
            // A second member, even with the right request and prompt, cannot decide.
            runner.handle_frame(&json!({
                "type": "agent_answer", "thread_id": "thr-ans",
                "invocation_id":"run-ans","request_id": request_id, "message_id":"m-1", "decision_id":"evil",
                "decision":{"decision":"deny"}, "by_user_id":"user-2","expires_at_ms":deadline
            }));
            let (out,mut receipts)=mpsc::unbounded_channel();
            runner.realtime.set_test_outgoing(out);
            let approved=json!({
                "type":"agent_answer", "thread_id":"thr-ans","invocation_id":"run-ans","request_id":request_id,
                "decision":{"decision":"allow_once"},"message_id":"m-1","decision_id":"d1","by_user_id":"user-1","expires_at_ms":deadline
            });
            // Incomplete operations are deny-only. No positive decision
            // should enter a provider queue without the exact reviewed action.
            let mut unavailable=(*approval).clone();
            if let ItemBody::ApprovalRequest { action,.. }=&mut unavailable.body {
                *action=Some(engine::approval_action::ApprovalAction::Unavailable);
            }
            {
                let mut active=lock(&runner.active);
                let run=active.get_mut("thr-ans").unwrap();
                run.requests.clear();
                run.checkpoint(&unavailable);
            }
            runner.handle_frame(&approved);
            {
                let mut active=lock(&runner.active);
                let run=active.get_mut("thr-ans").unwrap();
                assert!(matches!(run.requests.get(&request_id),
                    Some(PendingRequest::Approval{reviewable:false})));
                run.requests.clear();
                run.checkpoint(&approval);
            }
            for invalid in [json!(1),Value::Null,json!("tomorrow")] {
                let mut frame=approved.clone();
                frame["decision_id"]=json!("expired");
                frame["expires_at_ms"]=invalid;
                runner.handle_frame(&frame);
            }
            for scope in ["allow_always","allow_thread"] {
                let mut frame=approved.clone();
                frame["decision_id"]=json!("wrong-scope");
                frame["decision"]=json!({"decision":scope});
                runner.handle_frame(&frame);
            }
            let mut mismatched=approved.clone();
            mismatched["decision"]=json!({"kind":"input","answer":null});
            runner.handle_frame(&mismatched);
            runner.handle_frame(&approved);
            runner.handle_frame(&approved);
            let first=tokio::time::timeout(Duration::from_secs(5),receipts.recv()).await.unwrap().unwrap();
            assert_eq!(serde_json::from_str::<Value>(&first).unwrap()["decision_id"], "d1");
            // Simulate the first receipt being dropped. Re-delivery can only
            // confirm the same accepted decision, never invoke the provider again.
            tokio::time::timeout(Duration::from_secs(2),async {
                loop {
                    if matches!(lock(&runner.active)["thr-ans"].requests.get(&request_id),Some(PendingRequest::Delivered(_))) {break}
                    tokio::task::yield_now().await;
                }
            }).await.unwrap();
            let mut conflict=approved.clone();
            conflict["decision_id"]=json!("d2");
            runner.handle_frame(&conflict);
            let mut late=approved.clone();
            late["expires_at_ms"]=json!(1);
            runner.handle_frame(&late);
            assert_eq!(receipts.try_recv().unwrap(),first);

            // Wait for terminal output.
            tokio::time::timeout(Duration::from_secs(10), async {
                while let Some(event) = rx.recv().await {
                    if let HostEvent::EngineOutput { output, .. } = event {
                        if let Ok(EngineOutput::Terminal(_)) =
                            serde_json::from_str::<EngineOutput>(&output)
                        {
                            return;
                        }
                    }
                }
                panic!("terminal output never arrived");
            })
            .await
            .unwrap();

            let _ = engines.close("sess-ans").await;
        });

        let answered = std::fs::read_to_string(work.join("answered.txt")).unwrap();
        assert!(answered.contains("req-1"));
        assert!(answered.contains("allow"));
    }

    #[cfg(unix)]
    #[test]
    fn agent_steer_routes_to_active_engine_session() {
        let root = tempfile::tempdir().unwrap();
        let work = root.path().join("work");
        std::fs::create_dir_all(&work).unwrap();
        let script = write_script(
            &work,
            "fake-claude-steer",
            r#"#!/bin/sh
read first
echo '{"type":"system","subtype":"init","session_id":"sess-s","model":"haiku","tools":[],"mcp_servers":[]}'
echo '{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"working..."}}}'
read steer
printf '%s\n' "$steer" > steered.txt
echo '{"type":"result","subtype":"success","is_error":false,"result":"steered ok","session_id":"sess-s","usage":{"input_tokens":1,"output_tokens":1}}'
cat > /dev/null
"#,
        );

        let (runtime, runner, engines, clients) = make_harness(root.path());
        let (tx, mut rx) = mpsc::unbounded_channel::<HostEvent>();
        clients.insert_sink(
            100,
            Arc::new(move |event| {
                let _ = tx.send(event);
            }),
        );

        let thread_ref = ThreadRef {
            space: "sp-1".into(),
            channel: "ch-1".into(),
            thread: "thr-steer".into(),
        };
        engines
            .open(
                100,
                OpenRequest {
                    session: "sess-steer".into(),
                    run_id: "run-steer".into(),
                    account: "acct".into(),
                    thread: Some(thread_ref.clone()),
                    spec: fake_claude_spec(&work, "thr-steer", script),
                    grants: vec![],
                    wake: false,
                },
            )
            .unwrap();

        lock(&runner.active).insert(
            "thr-steer".to_owned(),
            ActiveRun {
                session_key: "sess-steer".to_owned(),
                run_id: "run-steer".to_owned(),
                sender: "user-1".to_owned(),
                message_id: "m-1".into(),
                requests: HashMap::new(),
                thread: thread_ref,
                virtual_client: 100,
            },
        );

        let input = serde_json::to_string(&TurnInput {
            turn: TurnId::from("run-steer"),
            text: "start working".into(),
            attachments: vec![],
            sender: "user-1".into(),
            intent: InputIntent::TurnStart,
        })
        .unwrap();
        runtime.block_on(async {
            engines
                .send(
                    "sess-steer",
                    "run-steer".into(),
                    &input,
                    "m-1".into(),
                    vec![],
                )
                .unwrap()
                .await
                .unwrap();

            // Wait for streaming delta so we know the turn is actively running.
            tokio::time::timeout(Duration::from_secs(10), async {
                while let Some(event) = rx.recv().await {
                    if let HostEvent::EngineOutput { output, .. } = event {
                        if let Ok(EngineOutput::ItemDelta(_)) =
                            serde_json::from_str::<EngineOutput>(&output)
                        {
                            return;
                        }
                    }
                }
                panic!("delta never arrived");
            })
            .await
            .unwrap();

            runner.handle_frame(&json!({
                "type":"agent_steer","thread_id":"thr-steer","text":"wrong actor",
                "message_id":"m-1","by_user_id":"user-2"
            }));
            runner.handle_frame(&json!({
                "type":"agent_steer","thread_id":"thr-steer","text":"old prompt",
                "message_id":"m-old","by_user_id":"user-1"
            }));
            // Only the initiator of this particular run can steer it.
            runner.handle_frame(&json!({
                "type": "agent_steer",
                "thread_id": "thr-steer",
                "text": "focus on tests first",
                "message_id": "m-1", "decision_id": "d1", "by_user_id": "user-1"
            }));

            // Wait for terminal output.
            tokio::time::timeout(Duration::from_secs(10), async {
                while let Some(event) = rx.recv().await {
                    if let HostEvent::EngineOutput { output, .. } = event {
                        if let Ok(EngineOutput::Terminal(_)) =
                            serde_json::from_str::<EngineOutput>(&output)
                        {
                            return;
                        }
                    }
                }
                panic!("terminal output never arrived");
            })
            .await
            .unwrap();

            let _ = engines.close("sess-steer").await;
        });

        let steered = std::fs::read_to_string(work.join("steered.txt")).unwrap();
        assert!(steered.contains("focus on tests first"));
    }
}
