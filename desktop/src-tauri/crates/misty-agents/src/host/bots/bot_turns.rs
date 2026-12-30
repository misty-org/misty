//! Keeps what this computer's Bots did on the owner's server, so every device can read a Bot's thread while this
//! computer sleeps. A turn is written here first and leaves only without secrets and outside paths, so a lost
//! connection or a restart never loses one.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::engine::clean_turn::{clean_own_turn, clean_turn};
use misty_core::protocol::HostEvent;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::host::bots::cron::iso;
use crate::host::remote::realtime::{Failure, Realtime};
use crate::host::remote::remote_control::lock;
use crate::host::runs::run_family::encoded;
use misty_core::clock::now_ms_u64 as now_ms;

const FOLDER: &str = "bot_turns";
const SESSIONS: &str = "/me/agent-sessions";
/// How often a running turn is sent. A long one goes less often, because it is sent whole.
const SOON: Duration = Duration::from_millis(350);
const LATER: Duration = Duration::from_secs(3);
const TRIES: usize = 3;
const LONG: usize = 64 * 1024;
const KEPT_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// What the person or a schedule asked for.
pub(crate) struct Asked {
    pub session: String,
    pub bot_id: String,
    pub run_id: String,
    pub provider: String,
    pub prompt: String,
    pub files: Vec<Value>,
    /// Where the chat of an agent that a Bot or another chat started is, in Work. A Bot's own turn has none.
    pub in_work: Option<InWork>,
}

/// An agent's own chat in one of the owner's workspaces.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct InWork {
    pub workspace_id: String,
    pub thread_id: Option<String>,
    pub title: String,
    pub started_by: Value,
}

/// A turn as other devices may read it, waiting to reach the server.
#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    session: String,
    #[serde(default)]
    bot_id: String,
    run_id: String,
    provider: String,
    state: String,
    started_ms: u64,
    document: String,
    #[serde(default)]
    in_work: Option<InWork>,
}

impl Kept {
    /// What the owner's lists say about it.
    fn status(&self) -> &'static str {
        match self.state.as_str() {
            "running" => "working",
            "needs_you" | "failed" => "needs_you",
            _ => "idle",
        }
    }

    fn over(&self) -> bool {
        !matches!(self.state.as_str(), "running" | "needs_you")
    }

    /// Ends a turn whose agent stopped with this program.
    fn interrupted(mut self) -> Self {
        if self.over() {
            return self;
        }
        if let Ok(mut turn) = serde_json::from_str::<Value>(&self.document) {
            if let Some(events) = turn["events"].as_array_mut() {
                events.push(json!({
                    "run_id": self.run_id,
                    "seq": events.len() + 1,
                    "kind": "canceled",
                    "timestamp": iso(now_ms()),
                    "payload": { "reason": "interrupted" },
                }));
            }
            turn["status"] = json!("canceled");
            self.document = turn.to_string();
        }
        self.state = "canceled".to_owned();
        self
    }
}

/// Outcome returned when `BotTurns::follow` finishes observing one turn.
#[derive(Debug, Clone, Default)]
pub(crate) struct TurnFollowResult {
    pub state: String,
    pub last_assistant_text: String,
    /// Why a failed turn failed.
    pub failure: String,
    pub cost_cents: i64,
}

/// One turn while its agent works.
pub(crate) struct Turn {
    asked: Asked,
    started_ms: u64,
    events: Vec<Value>,
    /// Where each step's last report is, so a later one replaces it.
    places: HashMap<String, usize>,
    waiting: HashSet<String>,
    /// Who answered each `input_request` (by `requestId`) so subsequent engine upserts preserve attribution.
    question_responders: HashMap<String, (String, String)>,
    state: &'static str,
}

impl Turn {
    pub(crate) fn new(asked: Asked) -> Self {
        let mut turn = Self {
            asked,
            started_ms: now_ms(),
            events: Vec::new(),
            places: HashMap::new(),
            waiting: HashSet::new(),
            question_responders: HashMap::new(),
            state: "running",
        };
        turn.put(None, "accepted", json!({}));
        turn
    }

    /// Returns the live open `input_request` item for `request_id` tracked directly from engine output,
    /// returning `None` if `request_id` belongs to an approval/plan or is already answered/closed.
    pub(crate) fn open_input_request(&self, request_id: &str) -> Option<&Value> {
        let request_id = request_id.trim();
        if request_id.is_empty() {
            return None;
        }
        let mut matched: Option<&Value> = None;
        for event in &self.events {
            match event["kind"].as_str() {
                Some("approval_request" | "approval_decision") => {
                    if event["payload"]["approval_id"].as_str() == Some(request_id) {
                        return None;
                    }
                }
                Some("item") => {
                    let item = &event["payload"]["item"];
                    let kind = item["type"].as_str().unwrap_or_default();
                    let req = item["requestId"].as_str().unwrap_or_default();
                    let id = item["id"].as_str().unwrap_or_default();
                    if matches!(kind, "approval_request" | "proposed_plan")
                        && (req == request_id || id == request_id)
                    {
                        return None;
                    }
                    if kind == "input_request" && req == request_id {
                        matched = Some(item);
                    }
                }
                _ => {}
            }
        }
        let item = matched?;
        let open = matches!(
            item["status"].as_str(),
            Some("pending" | "running" | "waiting")
        );
        (open && item["answers"].is_null()).then_some(item)
    }

    /// Records who answered an `input_request` so the turn's saved document carries attribution
    /// immediately and keeps it across follow-up `item_upserted` updates from the engine.
    /// First responder wins so a losing race cannot overwrite the accepted answer's attribution.
    pub(crate) fn record_input_answer_attribution(
        &mut self,
        request_id: &str,
        user_id: &str,
        user_name: &str,
    ) -> bool {
        let request_id = request_id.trim();
        if request_id.is_empty() || self.question_responders.contains_key(request_id) {
            return false;
        }
        self.question_responders.insert(
            request_id.to_owned(),
            (user_id.to_owned(), user_name.to_owned()),
        );
        let mut updated = false;
        for event in &mut self.events {
            if event["kind"].as_str() != Some("item") {
                continue;
            }
            let item = &mut event["payload"]["item"];
            if item["type"].as_str() == Some("input_request")
                && item["requestId"].as_str().map(str::trim) == Some(request_id)
            {
                if let Some(map) = item.as_object_mut() {
                    if !user_id.is_empty() {
                        map.insert("answeredByUserId".to_owned(), json!(user_id));
                    }
                    if !user_name.is_empty() {
                        map.insert("answeredByName".to_owned(), json!(user_name));
                    }
                    updated = true;
                }
            }
        }
        updated
    }

    pub(crate) fn over(&self) -> bool {
        !matches!(self.state, "running" | "needs_you")
    }

    fn put(&mut self, step: Option<String>, kind: &str, payload: Value) {
        if let Some(known) = step.as_ref().and_then(|step| self.places.get(step)) {
            self.events[*known]["kind"] = json!(kind);
            self.events[*known]["payload"] = payload;
            return;
        }
        if let Some(step) = step {
            self.places.insert(step, self.events.len());
        }
        self.events.push(json!({
            "run_id": self.asked.run_id,
            "seq": self.events.len() + 1,
            "kind": kind,
            "timestamp": iso(now_ms()),
            "payload": payload,
        }));
    }

    fn waits(&mut self, request: String, waits: bool) {
        if waits {
            self.waiting.insert(request);
        } else {
            self.waiting.remove(&request);
        }
        self.state = if self.waiting.is_empty() {
            "running"
        } else {
            "needs_you"
        };
    }

    pub(crate) fn end(&mut self, state: &'static str, payload: Value) {
        // Started coding agents outlive the Bot's reply, so running subagent items
        // stay open unless the turn itself was explicitly canceled.
        if state == "canceled" {
            for event in &mut self.events {
                let item = &mut event["payload"]["item"];
                if item["type"] == "subagent"
                    && matches!(
                        item["status"].as_str(),
                        Some("pending" | "running" | "waiting")
                    )
                {
                    item["status"] = json!("cancelled");
                }
            }
        }
        self.put(None, state, payload);
        self.state = state;
    }

    fn result_summary(&self) -> TurnFollowResult {
        let last = |kind: &str, field: &str| {
            self.events
                .iter()
                .rev()
                .find(|event| event["kind"] == kind)
                .and_then(|event| event["payload"][field].as_str())
                .unwrap_or("")
                .to_owned()
        };
        let cost_cents = self
            .events
            .iter()
            .rev()
            .find(|e| e["kind"].as_str() == Some("usage"))
            .and_then(|e| {
                let u = &e["payload"]["usage"];
                u["total_cost_usd"]
                    .as_f64()
                    .or_else(|| u["cost_usd"].as_f64())
                    .or_else(|| u["costUsd"].as_f64())
            })
            .map(|usd| (usd * 100.0).round() as i64)
            .unwrap_or(0);
        TurnFollowResult {
            state: self.state.to_owned(),
            last_assistant_text: last("message", "text"),
            failure: last("failed", "error"),
            cost_cents,
        }
    }

    /// Adds what the agent reported. Answers whether there is something new to show.
    pub(crate) fn hear(&mut self, output: &Value) -> bool {
        let data = &output["data"];
        match output["type"].as_str() {
            Some("item_upserted") if data["turnId"] == self.asked.run_id.as_str() => {
                self.item(data)
            }
            Some("item_delta") => self.delta(data),
            Some("usage_updated") => {
                self.put(Some("usage".to_owned()), "usage", json!({ "usage": data }));
                true
            }
            Some("terminal") if data["turnId"] == self.asked.run_id.as_str() => {
                match data["outcome"].as_str() {
                    Some("completed") => self.end("completed", json!({})),
                    Some("failed") => {
                        self.end("failed", json!({ "error": data["failure"]["message"] }));
                    }
                    _ => self.end("canceled", json!({})),
                }
                true
            }
            _ => false,
        }
    }

    fn item(&mut self, item: &Value) -> bool {
        let id = item["id"].as_str().unwrap_or_default();
        let step = Some(format!("item:{id}"));
        match item["type"].as_str() {
            Some("assistant_message") => {
                if item["text"].as_str().unwrap_or_default().is_empty() {
                    return false;
                }
                self.put(
                    step,
                    "message",
                    json!({ "item_id": id, "text": item["text"] }),
                );
            }
            Some("reasoning") => {
                if item["text"].as_str().unwrap_or_default().is_empty() {
                    return false;
                }
                self.put(step, "reasoning_delta", json!({ "text": item["text"] }));
            }
            Some("approval_request") => {
                let request = item["requestId"].as_str().unwrap_or(id).to_owned();
                if item["answer"].is_null() {
                    self.put(
                        step,
                        "approval_request",
                        json!({ "approval_id": request, "tool": item["kind"], "summary": item["prompt"] }),
                    );
                    self.waits(request, true);
                } else {
                    self.put(
                        Some(format!("answer:{id}")),
                        "approval_decision",
                        json!({
                            "approval_id": request,
                            "decision": item["answer"]["decision"],
                            "actor_user_id": item["answer"]["byUser"],
                        }),
                    );
                    self.waits(request, false);
                }
            }
            Some("user_message")
                if matches!(item["intent"].as_str(), Some("turn_start" | "queued_turn")) =>
            {
                return false;
            }
            Some(kind) => {
                let open = matches!(
                    item["status"].as_str(),
                    Some("pending" | "running" | "waiting")
                );
                let mut stored = item.clone();
                match kind {
                    "input_request" => {
                        self.waits(id.to_owned(), open && item["answers"].is_null());
                        if let Some(req_id) = item["requestId"].as_str().map(str::trim) {
                            if let Some((uid, uname)) = self.question_responders.get(req_id) {
                                if let Some(map) = stored.as_object_mut() {
                                    if !uid.is_empty() {
                                        map.insert("answeredByUserId".to_owned(), json!(uid));
                                    }
                                    if !uname.is_empty() {
                                        map.insert("answeredByName".to_owned(), json!(uname));
                                    }
                                }
                            }
                        }
                    }
                    "proposed_plan" => self.waits(
                        id.to_owned(),
                        item["streaming"] == false && item["review"]["state"] == "waiting",
                    ),
                    _ => {}
                }
                self.put(step, "item", json!({ "item": stored }));
            }
            None => return false,
        }
        true
    }

    fn delta(&mut self, delta: &Value) -> bool {
        let (Some(id), Some(chunk)) = (delta["itemId"].as_str(), delta["chunk"].as_str()) else {
            return false;
        };
        let kind = match delta["field"].as_str() {
            Some("text") => "message",
            Some("reasoning") => "reasoning_delta",
            _ => return false,
        };
        let step = format!("item:{id}");
        let said = self
            .places
            .get(&step)
            .and_then(|place| self.events[*place]["payload"]["text"].as_str())
            .unwrap_or_default();
        let text = format!("{said}{chunk}");
        self.put(Some(step), kind, json!({ "item_id": id, "text": text }));
        true
    }

    pub(crate) fn state(&self) -> &'static str {
        self.state
    }

    /// Why the agent failed, in its own words.
    pub(crate) fn error(&self) -> Option<&str> {
        let last = self.events.iter().rev();
        last.filter(|event| event["kind"] == "failed")
            .find_map(|event| event["payload"]["error"].as_str())
    }

    /// The turn as other people may read it: without secrets and without paths outside `folder`.
    pub(crate) fn document(&self, folder: &str) -> Option<String> {
        clean_turn(&self.whole(), folder)
    }

    fn whole(&self) -> String {
        let started = iso(self.started_ms);
        json!({
            "run": {
                "id": self.asked.run_id,
                "owner_user_id": "",
                "actor_kind": "human",
                "session_id": self.asked.session,
                "prompt": self.asked.prompt,
                "files": self.asked.files,
                "created_at": started,
            },
            "events": self.events,
            "nextSeq": self.events.len() + 1,
            "status": self.state,
        })
        .to_string()
    }

    /// The turn as its owner may read it on their other devices.
    fn kept(&self, folder: &str) -> Option<Kept> {
        Some(Kept {
            session: self.asked.session.clone(),
            bot_id: self.asked.bot_id.clone(),
            run_id: self.asked.run_id.clone(),
            provider: self.asked.provider.clone(),
            state: self.state.to_owned(),
            started_ms: self.started_ms,
            document: clean_own_turn(&self.whole(), folder)?,
            in_work: self.asked.in_work.clone(),
        })
    }
}

pub(crate) struct BotTurns {
    folder: PathBuf,
    realtime: Arc<Realtime>,
    /// Turns this program is following now.
    open: Mutex<HashSet<PathBuf>>,
    /// Agents' chats in Work that the server has. One that is gone since was deleted by its owner, and stays gone.
    in_work: Mutex<HashSet<String>>,
    sending: tokio::sync::Mutex<()>,
}

impl BotTurns {
    pub(crate) fn new(dir: &Path, realtime: Arc<Realtime>) -> Arc<Self> {
        Arc::new(Self {
            folder: dir.join(FOLDER),
            realtime,
            open: Mutex::default(),
            in_work: Mutex::default(),
            sending: tokio::sync::Mutex::default(),
        })
    }

    fn path(&self, run_id: &str) -> PathBuf {
        let name = format!("{:x}", Sha256::digest(run_id.as_bytes()));
        self.folder.join(format!("{}.json", &name[..32]))
    }

    /// Follows a turn to its end and keeps the server up to date with it.
    pub(crate) async fn follow(
        self: Arc<Self>,
        asked: Asked,
        folder: String,
        device: String,
        mut events: UnboundedReceiver<HostEvent>,
    ) -> TurnFollowResult {
        let path = self.path(&asked.run_id);
        lock(&self.open).insert(path.clone());
        let mut turn = Turn::new(asked);
        let mut unsent = true;
        let mut next = tokio::time::Instant::now();
        let mut synced_status: Option<&'static str> = None;
        while !turn.over() {
            tokio::select! {
                event = events.recv() => match event {
                    Some(HostEvent::EngineOutput { output, .. }) => {
                        if let Ok(output) = serde_json::from_str(&output) {
                            unsent |= turn.hear(&output);
                        }
                    }
                    _ => turn.end(
                        "failed",
                        json!({ "error": "The agent closed before it finished." }),
                    ),
                },
                () = tokio::time::sleep_until(next), if unsent => {
                    if let Some(kept) = turn.kept(&folder) {
                        let status = kept.status();
                        let ok = if synced_status == Some(status) {
                            self.keep_turn_only(&path, &kept).await
                        } else {
                            self.keep(&path, &kept, &device).await
                        };
                        synced_status = ok.then_some(status);
                        let wait = if kept.document.len() > LONG { LATER } else { SOON };
                        next = tokio::time::Instant::now() + wait;
                    }
                    unsent = false;
                }
            }
        }
        if let Some(kept) = turn.kept(&folder) {
            let _ = self.keep(&path, &kept, &device).await;
            // How a turn ended shouldn't wait for the next connection because one request was lost.
            for _ in 0..TRIES {
                if !path.exists() {
                    break;
                }
                tokio::time::sleep(LATER).await;
                let _one = self.sending.lock().await;
                let _ = self.deliver(&path, &kept, &device).await;
            }
        }
        lock(&self.open).remove(&path);
        turn.result_summary()
    }

    async fn keep(&self, path: &Path, kept: &Kept, device: &str) -> bool {
        if let Err(error) = crate::host::terminal::persist::io::save_json_to_path(path, kept) {
            tracing::warn!(%error, "couldn't keep a Bot's turn");
        }
        let _one = self.sending.lock().await;
        self.deliver(path, kept, device).await
    }

    async fn keep_turn_only(&self, path: &Path, kept: &Kept) -> bool {
        if let Err(error) = crate::host::terminal::persist::io::save_json_to_path(path, kept) {
            tracing::warn!(%error, "couldn't keep a Bot's turn");
        }
        let _one = self.sending.lock().await;
        match self.send_turn(kept).await {
            Ok(_) => true,
            Err(Failure::SignedOut) => false,
            Err(why) => {
                tracing::debug!(%why, "a Bot's turn update has to wait");
                false
            }
        }
    }

    /// Sends the turns that couldn't be sent before. Called when this computer connects.
    pub(crate) async fn send_kept(self: Arc<Self>, device: String) {
        let _one = self.sending.lock().await;
        let Ok(files) = std::fs::read_dir(&self.folder) else {
            return;
        };
        for path in files.flatten().map(|file| file.path()) {
            if path.extension().is_none_or(|kind| kind != "json")
                || lock(&self.open).contains(&path)
            {
                continue;
            }
            let Some(kept) = crate::host::terminal::persist::io::load_json::<Kept>(&path) else {
                continue;
            };
            if now_ms().saturating_sub(kept.started_ms) > KEPT_MS {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            self.deliver(&path, &kept.interrupted(), &device).await;
        }
    }

    async fn deliver(&self, path: &Path, kept: &Kept, device: &str) -> bool {
        match self.send(kept, device).await {
            Ok(true) if !kept.over() => true,
            Ok(sent) => {
                let _ = std::fs::remove_file(path);
                sent
            }
            Err(Failure::SignedOut) => false,
            Err(why) => {
                tracing::debug!(%why, "a Bot's turn has to wait");
                false
            }
        }
    }

    /// Answers false when the conversation isn't a Bot's thread or conversation.
    /// Recognizes both the Bot's primary `thread_id` AND every additional conversation
    /// (`bconv_...` / `/me/bot-conversations`) belonging to any Bot so 2nd+ conversations sync cleanly.
    async fn send(&self, kept: &Kept, device: &str) -> Result<bool, Failure> {
        if let Some(chat) = &kept.in_work {
            return self.send_in_work(kept, chat, device).await;
        }
        let bots = self.realtime.get("/me/bots").await?;
        let bot_list = bots["bots"].as_array();
        let mut conv_title: Option<String> = None;
        let mut resolved_bot_id = if !kept.bot_id.trim().is_empty() {
            Some(kept.bot_id.trim().to_owned())
        } else {
            None
        };

        let mut bot = resolved_bot_id
            .as_deref()
            .and_then(|bid| {
                bot_list
                    .into_iter()
                    .flatten()
                    .find(|b| b["id"].as_str() == Some(bid))
            })
            .or_else(|| {
                bot_list
                    .into_iter()
                    .flatten()
                    .find(|b| b["thread_id"] == kept.session.as_str())
            });

        if bot.is_none() || kept.session.starts_with("bconv_") {
            if let Ok(convs) = self.realtime.get("/me/bot-conversations").await {
                if let Some(conv) = convs["conversations"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|c| c["id"].as_str() == Some(kept.session.as_str()))
                {
                    if let Some(t) = conv["title"].as_str().filter(|s| !s.trim().is_empty()) {
                        conv_title = Some(t.to_owned());
                    }
                    if bot.is_none() {
                        if let Some(bid) = conv["bot_id"].as_str().filter(|s| !s.trim().is_empty())
                        {
                            resolved_bot_id = Some(bid.to_owned());
                            bot = bot_list
                                .into_iter()
                                .flatten()
                                .find(|b| b["id"].as_str() == Some(bid));
                        }
                    }
                }
            }
        }

        let Some(bot) = bot else {
            return Ok(false);
        };
        let bot_id = bot["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or(resolved_bot_id.as_deref())
            .unwrap_or_default();
        let title = conv_title
            .as_deref()
            .or_else(|| bot["name"].as_str())
            .unwrap_or("Bot");

        // The plain list leaves out Bots' conversations.
        let workspace = format!("bot:{bot_id}");
        let rows = self
            .realtime
            .get(&format!("{SESSIONS}?workspace_id={}", encoded(&workspace)))
            .await?;
        let row = rows["sessions"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|row| row["id"] == kept.session.as_str());
        let status = kept.status();
        let known = row.is_some_and(|row| {
            row["status"] == status && row["title"] == title && row["device_id"] == device
        });
        if !known {
            self.realtime
                .put(
                    SESSIONS,
                    json!({
                        "id": kept.session,
                        "workspace_id": workspace,
                        "device_id": device,
                        "engine_id": kept.provider,
                        "title": title,
                        "status": status,
                        "active_run_id": (!kept.over()).then_some(&kept.run_id),
                        "expected_revision": row.map_or(0, |row| row["revision"].as_i64().unwrap_or(0)),
                    }),
                )
                .await?;
        }
        self.send_turn(kept).await
    }

    /// Shows an agent's chat in the workspace it works in. Answers false when its owner deleted it there.
    async fn send_in_work(
        &self,
        kept: &Kept,
        chat: &InWork,
        device: &str,
    ) -> Result<bool, Failure> {
        let rows = self
            .realtime
            .get(&format!(
                "{SESSIONS}?workspace_id={}",
                encoded(&chat.workspace_id)
            ))
            .await?;
        let row = rows["sessions"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|row| row["id"] == kept.session.as_str());
        if row.is_none() && lock(&self.in_work).contains(&kept.session) {
            return Ok(false);
        }
        let status = kept.status();
        if row.is_none_or(|row| row["status"] != status) {
            // Its owner may have given it another name.
            let title = row
                .and_then(|row| row["title"].as_str())
                .unwrap_or(&chat.title);
            self.realtime
                .put(
                    SESSIONS,
                    json!({
                        "id": kept.session,
                        "workspace_id": chat.workspace_id,
                        "thread_id": row.map_or(json!(chat.thread_id), |row| row["thread_id"].clone()),
                        "device_id": device,
                        "engine_id": kept.provider,
                        "title": title,
                        "status": status,
                        "active_run_id": (!kept.over()).then_some(&kept.run_id),
                        "started_by": chat.started_by,
                        "expected_revision": row.map_or(0, |row| row["revision"].as_i64().unwrap_or(0)),
                    }),
                )
                .await?;
        }
        lock(&self.in_work).insert(kept.session.clone());
        self.send_turn(kept).await
    }

    async fn send_turn(&self, kept: &Kept) -> Result<bool, Failure> {
        let document: Value = serde_json::from_str(&kept.document)
            .map_err(|error| Failure::Server(error.to_string()))?;
        self.realtime
            .put(
                &format!("{SESSIONS}/{}/turns", kept.session),
                json!({ "turns": [{
                    "id": kept.run_id,
                    "state": kept.state,
                    "started_at": iso(kept.started_ms),
                    "document": document,
                }] }),
            )
            .await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn() -> Turn {
        Turn::new(Asked {
            session: "sess_1".to_owned(),
            bot_id: "bot_1".to_owned(),
            run_id: "run_1".to_owned(),
            provider: "claude".to_owned(),
            prompt: "Check the build".to_owned(),
            files: Vec::new(),
            in_work: None,
        })
    }

    fn item(body: Value) -> Value {
        let mut data = json!({ "id": "i1", "turnId": "run_1", "status": "running" });
        for (name, value) in body.as_object().unwrap() {
            data[name] = value.clone();
        }
        json!({ "type": "item_upserted", "data": data })
    }

    #[test]
    fn a_later_report_of_a_step_replaces_the_first() {
        let mut turn = turn();
        for text in ["Look", "ing"] {
            turn.hear(&json!({ "type": "item_delta", "data": { "itemId": "i1", "field": "text", "chunk": text } }));
        }
        assert_eq!(turn.events[1]["payload"]["text"], "Looking");
        turn.hear(&item(
            json!({ "type": "assistant_message", "text": "Looking now" }),
        ));
        assert_eq!(turn.events.len(), 2);
        assert_eq!(turn.events[1]["payload"]["text"], "Looking now");
    }

    #[test]
    fn a_question_waits_until_it_is_answered() {
        let mut turn = turn();
        let ask = json!({ "type": "approval_request", "requestId": "r1", "kind": "command", "prompt": "Run it?" });
        turn.hear(&item(ask.clone()));
        assert_eq!(turn.state, "needs_you");
        let mut answered = ask;
        answered["answer"] = json!({ "decision": "allow_once", "byUser": "u1" });
        turn.hear(&item(answered));
        assert_eq!(turn.state, "running");
        assert_eq!(turn.events.len(), 3);
    }

    #[test]
    fn another_turn_is_not_part_of_this_one() {
        let mut turn = turn();
        assert!(!turn.hear(
            &json!({ "type": "terminal", "data": { "turnId": "run_2", "outcome": "completed" } })
        ));
        assert!(turn.hear(
            &json!({ "type": "terminal", "data": { "turnId": "run_1", "outcome": "completed" } })
        ));
        assert!(turn.over());
    }

    #[test]
    fn a_turn_left_open_by_a_restart_is_ended() {
        let kept = turn().kept("/work").unwrap().interrupted();
        assert_eq!(kept.state, "canceled");
        let document: Value = serde_json::from_str(&kept.document).unwrap();
        assert_eq!(document["events"][1]["payload"]["reason"], "interrupted");
    }

    #[test]
    fn completing_a_turn_keeps_running_started_agents_alive() {
        let mut turn = turn();
        turn.hear(&item(json!({
            "type": "subagent",
            "status": "running",
            "title": "Claude Code: Fix bug"
        })));
        turn.end("completed", json!({}));
        let sub = turn
            .events
            .iter()
            .find(|e| e["payload"]["item"]["type"] == "subagent")
            .unwrap();
        assert_eq!(sub["payload"]["item"]["status"], "running");
    }
}
