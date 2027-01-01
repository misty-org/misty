//! Takes this person's turns in shared workspaces, with no window open.
//!
//! The order of a shared workspace is on the server, since everyone in it may change it. The server hands out one turn at
//! a time. This computer asks for its next turn when something changed in a workspace it has the project of and takes
//! only its own owner's messages. Such a turn becomes a ticket in this computer's queue, where a worker runs it
//! (`shared_turn`). While it waits and runs, this keeps the turn for the computer, shows everyone how it goes, passes on
//! stops and answers, and gives the turn back in the end.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use misty_core::project::shared_workspace::{save_json, Known, Place, TURN};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::{watch, Notify};

use super::lock;
use super::shared_turn::{end_of, told_to_stop, Live, Shared};
use super::ticket::{Setup, State, Ticket, Work};
use crate::host::remote::realtime::{Failure, Realtime};
use crate::host::remote::remote_control::RemoteControl;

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
/// How long a canceled agent may take to stop by itself.
const STOP_WAIT: Duration = Duration::from_secs(20);
const FINISH_WAITS: [u64; 6] = [1, 2, 4, 8, 15, 30];
/// What a ticket is held by until the server says that it is its turn.
pub(super) const FOR_ITS_TURN: &str = "shared";
/// An agent's message that the server never got is forgotten after this.
const NEVER_SENT_MS: i64 = 5 * 60_000;

fn now_ms() -> u64 {
    misty_core::clock::now_ms_u64()
}

/// The thread all turns of a shared workspace have on this computer, so one runs at a time in its checkout.
pub(super) const THREADS: &str = "shared:";

pub(super) fn thread_of(workspace: &str) -> String {
    format!("{THREADS}{workspace}")
}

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

    /// For a turn nobody here has anymore, so nothing of it is sent.
    pub(super) fn gone(realtime: Arc<Realtime>, known: &Known, turn: &str) -> Arc<Self> {
        let claim = Self::new(realtime, known, turn);
        claim.tell(Order::Gone);
        Arc::new(claim)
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
struct Held {
    claim: Arc<Claim>,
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
    /// The turns whose agents work right now, for everyone who reads along.
    live: Mutex<HashMap<String, Arc<Live>>>,
    /// Whether the server says when something changed.
    hears: AtomicBool,
}

impl SharedWorkspaces {
    /// This computer's hold on a turn, while it has one.
    pub(super) fn claim(&self, turn: &str) -> Option<Arc<Claim>> {
        lock(&self.claims).get(turn).cloned()
    }

    pub(super) fn now_live(&self, turn: &str, live: &Arc<Live>) {
        lock(&self.live).insert(turn.to_owned(), live.clone());
    }

    /// Looks at one workspace soon.
    pub(super) fn ask_for(&self, workspace: &str) {
        lock(&self.asked).ids.insert(workspace.to_owned());
        self.wake.notify_one();
    }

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
        lock(&self.threads.shared.asked).all = true;
        self.threads.shared.wake.notify_one();
    }

    /// A Space said that something changed in one of its shared workspaces.
    pub(crate) fn heard_shared_workspace(&self, event: &Value) {
        let shared = &self.threads.shared;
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

    pub(crate) fn keep_shared_workspaces(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        let wake = Arc::clone(&self.threads.shared.wake);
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
        let asked = std::mem::take(&mut *lock(&self.threads.shared.asked));
        for known in Place::all(&self.host_dir) {
            let named = asked.all || asked.ids.contains(&known.id);
            if self.threads.shared.enter(&known.id, named) {
                let (this, device) = (self.clone(), device.clone());
                self.runtime
                    .spawn(async move { this.take_turns(&known, &device).await });
            }
        }
    }

    /// Takes this person's turns in one workspace, for as long as theirs is the next one.
    async fn take_turns(self: &Arc<Self>, known: &Known, device: &str) {
        loop {
            let settled = self.settle_shared(known).await;
            let rest = loop {
                // One turn runs at a time, and the server has to know how the last one ended.
                if !settled {
                    break 0;
                }
                match self.next_shared_turn(known, device).await {
                    Ok(Some(turn)) => {
                        let Some(held) = self.take_shared_turn(known, &turn, device) else {
                            break QUIET_MS;
                        };
                        self.mind_shared_turn(known, held).await;
                    }
                    Ok(None) if self.threads.shared.hears.load(Ordering::Relaxed) => {
                        break QUIET_MS
                    }
                    Err(failure) if matches!(failure.status(), Some(403 | 404 | 410)) => {
                        break REFUSED_MS
                    }
                    Ok(None) | Err(_) => break 0,
                }
            };
            if self.threads.shared.leave(&known.id, now_ms() + rest) {
                break;
            }
        }
    }

    /// Saves a turn the server handed out as a ticket. None when it isn't one to run here.
    fn take_shared_turn(&self, known: &Known, turn: &Turn, device: &str) -> Option<Held> {
        let account = self.threads_account();
        if account.is_empty()
            || turn.user_id != account
            || !turn.device_id.eq_ignore_ascii_case(device)
            || !super::is_id(&turn.id)
        {
            tracing::warn!(turn = %turn.id, "refused a shared turn that isn't this person's, or not for this computer");
            return None;
        }
        let held = self.hold_turn(known, &turn.id);
        match self.add_shared_turn(known, turn) {
            Ok(()) => Some(held),
            Err(why) => {
                tracing::warn!(turn = %turn.id, %why, "a shared turn couldn't be saved, so it doesn't run");
                None
            }
        }
    }

    fn add_shared_turn(&self, known: &Known, turn: &Turn) -> Result<(), String> {
        // The app leaves the checkout alone while this is there.
        save_json(&known.place.file(TURN), &json!({ "turn": turn.id }))?;
        let store = self.threads.store()?;
        let thread = thread_of(&known.id);
        // An agent here wrote it, and its ticket has been waiting for this.
        if let Some(there) = store.get(&turn.id)? {
            if there.thread != thread || there.account != turn.user_id {
                return Err("another message has its name".to_owned());
            }
            store.change_waiting(&turn.id, |ticket| {
                ticket.held.clear();
                ticket.engine.clone_from(&turn.engine_id);
                turn.device_id.clone_into(&mut ticket.device);
            })?;
            self.threads.poke();
            return Ok(());
        }
        let ticket = Ticket {
            id: turn.id.clone(),
            thread,
            engine: turn.engine_id.clone(),
            device: turn.device_id.clone(),
            started_by: "shared".to_owned(),
            work: Work {
                shown: turn.text.clone(),
                text: turn.text.clone(),
                ..Work::default()
            },
            setup: Setup {
                shared: Some(Shared {
                    space: known.space_id.clone(),
                    workspace: known.id.clone(),
                    chat: turn.chat_id.clone(),
                    asked: true,
                    ..Shared::default()
                }),
                ..Setup::default()
            },
            ..self.empty_ticket()
        };
        self.add_ticket(ticket, &[], false).map(drop)
    }

    /// Keeps a turn for this computer until its ticket is over, and then tells the server how it ended.
    async fn mind_shared_turn(self: &Arc<Self>, known: &Known, held: Held) {
        let (id, claim) = (held.turn.clone(), held.claim.clone());
        let mut orders = claim.orders();
        let mut answers = claim.answers();
        let mut live: Option<Arc<Live>> = None;
        let mut unshown = false;
        let mut next = tokio::time::Instant::now();
        let mut give_up: Option<tokio::time::Instant> = None;
        loop {
            let changed = self.threads.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let ticket = match self.threads.store().and_then(|store| store.get(&id)) {
                Ok(Some(ticket)) => ticket,
                Ok(None) => break,
                Err(why) => {
                    tracing::warn!(turn = %id, %why, "a shared turn couldn't be read");
                    tokio::time::sleep(SOONEST).await;
                    continue;
                }
            };
            if ticket.state.is_over() {
                break;
            }
            // Another worker may have taken over, and begun to tell it again.
            let now = lock(&self.threads.shared.live).get(&id).cloned();
            if live.as_ref().map(Arc::as_ptr) != now.as_ref().map(Arc::as_ptr) {
                (live, unshown) = (now, true);
            }
            if let Some(live) = &live {
                for answer in claim.take_pending_answers() {
                    self.give_shared_answer(known, &ticket, live, answer).await;
                }
            }
            let news = async {
                match &live {
                    Some(live) => live.changed.notified().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                () = changed => {}
                Ok(()) = answers.changed() => {}
                () = news => unshown = true,
                () = tokio::time::sleep_until(next), if unshown && live.is_some() => {
                    unshown = false;
                    if let Some(live) = &live {
                        next = tokio::time::Instant::now() + live.show();
                    }
                }
                () = told_to_stop(&mut orders), if give_up.is_none() => {
                    give_up = Some(tokio::time::Instant::now() + STOP_WAIT);
                    let this = self.clone();
                    self.runtime.spawn(async move { this.stop_ticket(&ticket, false).await });
                }
                () = tokio::time::sleep_until(give_up.unwrap_or(next)), if give_up.is_some() => {
                    give_up = Some(tokio::time::Instant::now() + STOP_WAIT);
                    self.threads.runner.close(&ticket.session_key()).await;
                }
                () = tokio::time::sleep(TICK) => {}
            }
            if live.as_ref().is_some_and(|live| live.is_urgent()) {
                unshown = true;
                next = tokio::time::Instant::now();
            }
        }
        lock(&self.threads.shared.live).remove(&id);
        self.give_shared_turn_back(known, &held, &FINISH_WAITS)
            .await;
    }

    /// Tells the server how a turn ended. What can't reach it now is told when this computer is connected again.
    async fn give_shared_turn_back(&self, known: &Known, held: &Held, waits: &[u64]) -> bool {
        let Ok(store) = self.threads.store() else {
            return false;
        };
        let Ok(Some(ticket)) = store.get(&held.turn) else {
            return true;
        };
        let was_told = ticket
            .setup
            .shared
            .as_ref()
            .is_none_or(|shared| shared.told);
        if !was_told && held.claim.order() != Order::Gone {
            let body = end_of(&ticket);
            let mut sent = held.claim.finish(&body).await;
            for wait in waits {
                if sent {
                    break;
                }
                tokio::time::sleep(Duration::from_secs(*wait)).await;
                sent = held.claim.finish(&body).await;
            }
            if !sent {
                return false;
            }
        }
        self.shared_turn_is_told(known, ticket);
        true
    }

    /// Nothing is left to do for a turn, so the app may use the checkout again.
    fn shared_turn_is_told(&self, known: &Known, mut ticket: Ticket) {
        if let Some(shared) = &mut ticket.setup.shared {
            shared.told = true;
            // Everyone has it on the server now.
            shared.end = Value::Null;
        }
        if let Err(why) = self
            .threads
            .store()
            .and_then(|store| store.keep_setup(&ticket))
        {
            tracing::warn!(ticket = %ticket.id, %why, "a shared turn couldn't be closed");
            return;
        }
        let _ = std::fs::remove_file(known.place.file(TURN));
    }

    /// Brings the turns to their end that a restart or a lost connection left behind. False while the server can't be
    /// told.
    async fn settle_shared(self: &Arc<Self>, known: &Known) -> bool {
        let left = self
            .threads
            .store()
            .and_then(|store| store.of_thread(&self.threads_account(), &thread_of(&known.id)));
        let left = match left {
            Ok(left) => left,
            Err(why) => {
                tracing::warn!(%why, "the turns of a shared workspace couldn't be read");
                return false;
            }
        };
        let is_told = |ticket: &Ticket| {
            ticket
                .setup
                .shared
                .as_ref()
                .is_none_or(|shared| shared.told)
        };
        let (waiting, left): (Vec<_>, Vec<_>) = left
            .into_iter()
            .filter(|ticket| !is_told(ticket))
            .partition(|ticket| ticket.held == FOR_ITS_TURN);
        for mut ticket in left {
            let Ok(ours) = self.still_ours(known, &ticket.id).await else {
                return false;
            };
            if !ours {
                if !ticket.state.is_over() {
                    if let Ok(store) = self.threads.store() {
                        let _ = store.set_state(&ticket.id, State::Stopped, "");
                    }
                    ticket.state = State::Stopped;
                    self.tell_ticket(&ticket);
                    self.ticket_over(&ticket, "").await;
                }
                self.shared_turn_is_told(known, ticket);
                continue;
            }
            let held = self.hold_turn(known, &ticket.id);
            match ticket.state {
                State::Waiting | State::Checking => {
                    self.threads.poke();
                    self.mind_shared_turn(known, held).await;
                    continue;
                }
                State::Sending | State::Running | State::NeedsYou => {
                    self.cut_off_shared_turn(&mut ticket, &held.claim).await;
                }
                _ => {}
            }
            if !self.give_shared_turn_back(known, &held, &[]).await {
                return false;
            }
        }
        self.forget_canceled(known, waiting).await;
        true
    }

    /// Messages of agents here that were canceled or skipped while they waited in the workspace's queue.
    async fn forget_canceled(self: &Arc<Self>, known: &Known, waiting: Vec<Ticket>) {
        if waiting.is_empty() {
            return;
        }
        let queue = self
            .realtime
            .get(&format!("{}/queue", path_of(known)))
            .await;
        let queue = match &queue {
            Ok(queue) => queue["turns"].as_array().map(Vec::as_slice),
            // The person isn't in it anymore, so nothing of theirs gets its turn.
            Err(why) => matches!(why.status(), Some(403 | 404 | 410)).then_some(&[][..]),
        };
        let Some(queue) = queue else {
            return;
        };
        for ticket in waiting {
            let asked = ticket
                .setup
                .shared
                .as_ref()
                .is_some_and(|shared| shared.asked);
            let is_new = misty_core::clock::now_ms() - ticket.created_at < NEVER_SENT_MS;
            let waits = queue.iter().any(|turn| turn["id"] == ticket.id.as_str());
            if waits || (!asked && is_new) {
                continue;
            }
            self.stop_ticket(&ticket, false).await;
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
    fn hold_turn(&self, known: &Known, turn: &str) -> Held {
        let claim = Arc::new(Claim::new(self.realtime.clone(), known, turn));
        let claims = Arc::clone(&self.threads.shared.claims);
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
    async fn still_ours(&self, known: &Known, turn: &str) -> Result<bool, Failure> {
        match Claim::new(self.realtime.clone(), known, turn).beat().await {
            Ok(_) => Ok(true),
            Err(failure) if said_no(&failure) => Ok(false),
            Err(failure) => Err(failure),
        }
    }
}

#[cfg(all(test, unix))]
#[path = "shared_tests.rs"]
mod tests;
