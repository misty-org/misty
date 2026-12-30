//! Takes this person's turns in shared workspaces, with no window open.
//!
//! The server decides whose turn it is and hands out one turn at a time. This computer asks for its next turn when
//! something changed in a workspace it has the project of, runs only its own owner's messages, and gives the turn
//! back when the work is saved and pushed. `shared_turn` is one turn from start to end.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use misty_core::project::shared_workspace::{Known, Place};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::{watch, Notify};

use super::{lock, now_ms, RemoteControl};
use crate::host::remote::realtime::{Failure, Realtime};

const TICK: Duration = Duration::from_secs(30);
/// Once the server is known to say when something changed, asking by the clock is only for what was missed.
const QUIET_MS: u64 = 5 * 60_000;
/// How long to leave a workspace alone that this person can't open anymore.
const REFUSED_MS: u64 = 60 * 60_000;
/// Several changes at once are looked at once.
const CALM: Duration = Duration::from_millis(500);

const HEARTBEAT: Duration = Duration::from_secs(10);
/// The server gives a turn up after 60 seconds without a word.
const LOST_AFTER: Duration = Duration::from_secs(75);
const SOONEST: Duration = Duration::from_secs(1);

pub(super) fn encoded(id: &str) -> String {
    url::form_urlencoded::byte_serialize(id.as_bytes()).collect()
}

pub(super) fn path_of(known: &Known) -> String {
    format!(
        "/spaces/{}/shared-workspaces/{}",
        encoded(&known.space_id),
        encoded(&known.id)
    )
}

pub(super) fn text_of(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_owned()
}

/// What an answer holds, whether or not it is wrapped in its name.
pub(super) fn inner<'a>(answer: &'a Value, name: &str) -> &'a Value {
    if answer[name].is_object() {
        &answer[name]
    } else {
        answer
    }
}

/// Saved turns are sent as an object. A server may also keep one as text.
pub(super) fn document_of(value: &Value) -> Value {
    match &value["document"] {
        Value::String(text) => serde_json::from_str(text).unwrap_or(Value::Null),
        document => document.clone(),
    }
}

/// A turn as the server hands it out.
#[derive(Clone, Debug, Default)]
pub(super) struct Turn {
    pub(super) id: String,
    pub(super) chat_id: String,
    pub(super) user_id: String,
    pub(super) device_id: String,
    pub(super) engine_id: String,
    pub(super) text: String,
}

impl Turn {
    fn read(value: &Value) -> Option<Self> {
        let turn = Self {
            id: text_of(value, "id"),
            chat_id: text_of(value, "chat_id"),
            user_id: text_of(value, "user_id"),
            device_id: text_of(value, "device_id"),
            engine_id: text_of(value, "engine_id"),
            text: text_of(value, "text"),
        };
        (!turn.id.is_empty()).then_some(turn)
    }
}

/// What the server last said about a turn that runs here. Later ones win.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Order {
    Go,
    /// Someone canceled it. What the agent did so far is still saved.
    Stop,
    /// It isn't this computer's turn anymore, so nothing may be sent.
    Gone,
}

fn said_no(failure: &Failure) -> bool {
    matches!(failure, Failure::SignedOut) || matches!(failure.status(), Some(403 | 404 | 409 | 410))
}

/// Whether asking again would get the same answer.
fn refused(failure: &Failure) -> bool {
    failure
        .status()
        .is_some_and(|status| (400..500).contains(&status) && !matches!(status, 408 | 425 | 429))
}

/// One pending question answer queued on the server for a running turn.
#[derive(Clone, Debug, Deserialize)]
pub(super) struct PendingQuestionAnswer {
    pub(super) request_id: String,
    #[serde(default)]
    pub(super) answered_by_user_id: String,
    #[serde(default)]
    pub(super) answered_by_name: String,
    pub(super) answer: Value,
}

/// This computer's hold on a turn. One task tells the server that it still works, with the newest document when there
/// is one, so everything arrives in order and at most once a second.
pub(super) struct Claim {
    path: String,
    realtime: Arc<Realtime>,
    order: watch::Sender<Order>,
    answers_seq: watch::Sender<u64>,
    heard: Mutex<Instant>,
    waiting: Mutex<Option<Value>>,
    pending_answers: Mutex<Vec<PendingQuestionAnswer>>,
    delivered_request_ids: Mutex<Vec<String>>,
    changes: Mutex<u64>,
    ask: Notify,
}

impl Claim {
    fn new(realtime: Arc<Realtime>, known: &Known, turn: &str) -> Self {
        Self {
            path: format!("{}/turns/{}", path_of(known), encoded(turn)),
            realtime,
            order: watch::channel(Order::Go).0,
            answers_seq: watch::channel(0).0,
            heard: Mutex::new(Instant::now()),
            waiting: Mutex::new(None),
            pending_answers: Mutex::new(Vec::new()),
            delivered_request_ids: Mutex::new(Vec::new()),
            changes: Mutex::new(0),
            ask: Notify::new(),
        }
    }

    pub(super) fn order(&self) -> Order {
        *self.order.borrow()
    }

    pub(super) fn orders(&self) -> watch::Receiver<Order> {
        self.order.subscribe()
    }

    pub(super) fn answers(&self) -> watch::Receiver<u64> {
        let mut rx = self.answers_seq.subscribe();
        if !lock(&self.pending_answers).is_empty() {
            rx.mark_changed();
        }
        rx
    }

    pub(super) fn take_pending_answers(&self) -> Vec<PendingQuestionAnswer> {
        std::mem::take(&mut *lock(&self.pending_answers))
    }

    pub(super) fn mark_delivered(&self, request_id: String) {
        if request_id.trim().is_empty() {
            return;
        }
        let mut list = lock(&self.delivered_request_ids);
        if !list.iter().any(|existing| existing == &request_id) {
            list.push(request_id);
        }
        drop(list);
        self.ask.notify_one();
    }

    fn snapshot_delivered(&self) -> Vec<String> {
        lock(&self.delivered_request_ids).clone()
    }

    fn clear_delivered(&self, sent: &[String]) {
        if sent.is_empty() {
            return;
        }
        let mut list = lock(&self.delivered_request_ids);
        list.retain(|id| !sent.iter().any(|confirmed| confirmed == id));
    }

    fn tell(&self, order: Order) {
        self.order.send_if_modified(|now| {
            let later = order > *now;
            if later {
                *now = order;
            }
            later
        });
    }

    /// The next document to show everyone. One that wasn't sent yet is replaced.
    pub(super) fn show(&self, document: Value) {
        *lock(&self.waiting) = Some(document);
    }

    fn hear(&self, answer: &Result<Value, Failure>) {
        match answer {
            Ok(answer) => {
                *lock(&self.heard) = Instant::now();
                if answer["stop"] == true {
                    self.tell(Order::Stop);
                }
                if let Some(items) = answer["pending_answers"].as_array() {
                    let mut added = false;
                    let mut queue = lock(&self.pending_answers);
                    for raw in items {
                        if let Ok(parsed) =
                            serde_json::from_value::<PendingQuestionAnswer>(raw.clone())
                        {
                            if !parsed.request_id.trim().is_empty()
                                && !queue
                                    .iter()
                                    .any(|existing| existing.request_id == parsed.request_id)
                            {
                                queue.push(parsed);
                                added = true;
                            }
                        }
                    }
                    drop(queue);
                    if added {
                        let next = self.answers_seq.borrow().wrapping_add(1);
                        let _ = self.answers_seq.send(next);
                    }
                }
            }
            Err(failure) if said_no(failure) => self.tell(Order::Gone),
            Err(_) => {
                if lock(&self.heard).elapsed() > LOST_AFTER {
                    self.tell(Order::Gone);
                }
            }
        }
    }

    async fn beat(&self) -> Result<Value, Failure> {
        let delivered = self.snapshot_delivered();
        let body = if delivered.is_empty() {
            json!({})
        } else {
            json!({ "delivered_request_ids": delivered })
        };
        let answer = self
            .realtime
            .call(&format!("{}/heartbeat", self.path), body)
            .await;
        if answer.is_ok() {
            self.clear_delivered(&delivered);
        }
        answer
    }

    async fn send(&self, document: Value) -> Result<Value, Failure> {
        let change = {
            let mut changes = lock(&self.changes);
            *changes += 1;
            *changes
        };
        let delivered = self.snapshot_delivered();
        let body = if delivered.is_empty() {
            json!({ "document": document, "change": change })
        } else {
            json!({
                "document": document,
                "change": change,
                "delivered_request_ids": delivered,
            })
        };
        let answer = self.realtime.put(&self.path, body).await;
        if answer.is_ok() {
            self.clear_delivered(&delivered);
        }
        // One the server refuses isn't sent again. The heartbeat then says whether the turn goes on.
        if answer.as_ref().is_err_and(|failure| !refused(failure)) {
            lock(&self.waiting).get_or_insert(document);
        }
        answer
    }

    async fn keep(&self) {
        while self.order() != Order::Gone {
            let asked = tokio::select! {
                () = tokio::time::sleep(SOONEST) => false,
                () = self.ask.notified() => true,
            };
            let quiet = lock(&self.heard).elapsed() >= HEARTBEAT;
            if asked || quiet {
                let answer = self.beat().await;
                self.hear(&answer);
                continue;
            }
            let document = lock(&self.waiting).take();
            if let Some(document) = document {
                let answer = self.send(document).await;
                self.hear(&answer);
            }
        }
    }

    /// Gives the turn back. Answers false when the server couldn't be reached.
    pub(super) async fn finish(&self, body: &Value) -> bool {
        lock(&self.waiting).take();
        match self
            .realtime
            .call(&format!("{}/finish", self.path), body.clone())
            .await
        {
            Ok(_) => true,
            Err(failure) => {
                let over = refused(&failure);
                if over {
                    tracing::warn!(%failure, "the server had given a shared turn up already");
                }
                over
            }
        }
    }
}

/// A claim for as long as this lives.
pub(super) struct Held {
    pub(super) claim: Arc<Claim>,
    keeping: tokio::task::JoinHandle<()>,
    turn: String,
    claims: Arc<Claims>,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.keeping.abort();
        lock(&self.claims).remove(&self.turn);
    }
}

type Claims = Mutex<HashMap<String, Arc<Claim>>>;

#[derive(Default)]
struct Asked {
    all: bool,
    ids: HashSet<String>,
}

#[derive(Default)]
struct Watched {
    busy: bool,
    /// Something changed while it was busy.
    again: bool,
    next_ms: u64,
}

#[derive(Default)]
pub(super) struct SharedWorkspaces {
    wake: Arc<Notify>,
    asked: Mutex<Asked>,
    places: Mutex<HashMap<String, Watched>>,
    claims: Arc<Claims>,
    /// Whether the server says when something changed.
    hears: AtomicBool,
}

impl SharedWorkspaces {
    /// Whether to look at this workspace now. Only one task works in it at a time.
    fn enter(&self, id: &str, asked: bool) -> bool {
        let mut places = lock(&self.places);
        let place = places.entry(id.to_owned()).or_default();
        if place.busy {
            place.again |= asked;
            return false;
        }
        if !asked && now_ms() < place.next_ms {
            return false;
        }
        place.busy = true;
        true
    }

    /// Whether the task that works in this workspace is done.
    fn leave(&self, id: &str, next_ms: u64) -> bool {
        let mut places = lock(&self.places);
        let place = places.entry(id.to_owned()).or_default();
        if std::mem::take(&mut place.again) {
            return false;
        }
        place.busy = false;
        place.next_ms = next_ms;
        true
    }
}

impl RemoteControl {
    pub(crate) fn look_at_shared_workspaces(&self) {
        lock(&self.shared_workspaces.asked).all = true;
        self.shared_workspaces.wake.notify_one();
    }

    /// A Space said that something changed in one of its shared workspaces.
    pub(super) fn heard_shared_workspace(&self, event: &Value) {
        let shared = &self.shared_workspaces;
        let payload = &event["payload"];
        let Some(id) = payload["workspace_id"].as_str() else {
            return;
        };
        shared.hears.store(true, Ordering::Relaxed);
        let own = payload["turn_id"]
            .as_str()
            .and_then(|turn| lock(&shared.claims).get(turn).cloned());
        if let Some(claim) = own {
            if payload["stop"] == true || payload["question_answer"] == true {
                claim.ask.notify_one();
            }
            return;
        }
        // Someone else's agent reports every second. That doesn't bring this computer's turn closer.
        if payload["state"] == "running" {
            return;
        }
        lock(&shared.asked).ids.insert(id.to_owned());
        shared.wake.notify_one();
    }

    pub(super) fn keep_shared_workspaces(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        let wake = Arc::clone(&self.shared_workspaces.wake);
        self.runtime.spawn(async move {
            loop {
                tokio::select! {
                    () = tokio::time::sleep(TICK) => {}
                    () = wake.notified() => {}
                }
                let Some(this) = weak.upgrade() else {
                    break;
                };
                this.look_at_queues();
                drop(this);
                tokio::time::sleep(CALM).await;
            }
        });
    }

    fn look_at_queues(self: &Arc<Self>) {
        let device = lock(&self.device_id).clone().unwrap_or_default();
        // Connecting looks at everything, so nothing asked now is missed.
        if device.is_empty() || !self.realtime.status().connected {
            return;
        }
        let asked = std::mem::take(&mut *lock(&self.shared_workspaces.asked));
        for known in Place::all(&self.host_dir) {
            let named = asked.all || asked.ids.contains(&known.id);
            if self.shared_workspaces.enter(&known.id, named) {
                let (this, device) = (self.clone(), device.clone());
                self.runtime
                    .spawn(async move { this.take_turns(&known, &device).await });
            }
        }
    }

    /// Runs this person's turns in one workspace, for as long as theirs is the next one.
    async fn take_turns(self: &Arc<Self>, known: &Known, device: &str) {
        loop {
            self.end_interrupted_turn(known).await;
            let rest = loop {
                match self.next_shared_turn(known, device).await {
                    Ok(Some(turn)) => {
                        if !self.run_shared_turn(known, turn, device).await {
                            break QUIET_MS;
                        }
                    }
                    Ok(None) if self.shared_workspaces.hears.load(Ordering::Relaxed) => {
                        break QUIET_MS
                    }
                    Err(failure) if matches!(failure.status(), Some(403 | 404 | 410)) => {
                        break REFUSED_MS
                    }
                    Ok(None) | Err(_) => break 0,
                }
            };
            if self.shared_workspaces.leave(&known.id, now_ms() + rest) {
                break;
            }
        }
    }

    async fn next_shared_turn(&self, known: &Known, device: &str) -> Result<Option<Turn>, Failure> {
        let answer = self
            .realtime
            .call(
                &format!("{}/next", path_of(known)),
                json!({ "device_id": device }),
            )
            .await?;
        Ok(Turn::read(inner(&answer, "turn")))
    }

    /// Keeps a turn this computer was given, until the answer is dropped.
    pub(super) fn hold_turn(&self, known: &Known, turn: &str) -> Held {
        let claim = Arc::new(Claim::new(self.realtime.clone(), known, turn));
        let claims = Arc::clone(&self.shared_workspaces.claims);
        lock(&claims).insert(turn.to_owned(), claim.clone());
        let keeps = claim.clone();
        Held {
            claim,
            keeping: self.runtime.spawn(async move { keeps.keep().await }),
            turn: turn.to_owned(),
            claims,
        }
    }

    /// One word to the server about a turn from before this program started: whether it is still this computer's.
    pub(super) async fn still_ours(&self, known: &Known, turn: &str) -> Result<bool, Failure> {
        match Claim::new(self.realtime.clone(), known, turn).beat().await {
            Ok(_) => Ok(true),
            Err(failure) if said_no(&failure) => Ok(false),
            Err(failure) => Err(failure),
        }
    }
}

#[cfg(all(test, unix))]
#[path = "shared_workspaces_tests.rs"]
mod tests;
