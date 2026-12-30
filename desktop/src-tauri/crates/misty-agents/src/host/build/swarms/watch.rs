//! Follows what the agents of a swarm do: their newest words, what they ask permission for, why a turn failed, and
//! whether one goes in circles or stands still. What an agent says about itself doesn't count here, only what it did.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash as _, Hasher as _};
use std::sync::{Arc, Mutex};

use misty_core::protocol::HostEvent;
use serde_json::{json, Value};

use super::store::{self, Broke};
use super::{lock, now, short, RemoteControl};
use crate::engine::items::{Item, ItemBody};
use crate::engine::output::{EngineOutput, Failure, FailureClass, TerminalOutcome};
use crate::host::runs::journal::conversation_of;

/// The same call with the same result, with no file changed in between.
const SAME_CALLS: u32 = 4;
/// The same error, whatever was tried in between.
const SAME_ERRORS: u32 = 6;
/// Nothing at all came from the agent for this long.
const SILENT: i64 = 15 * 60;
/// A build or a test may take longer than that.
const SILENT_IN_A_CALL: i64 = 60 * 60;
const MOST_ASKS: usize = 20;
/// A longer command is read and answered in its chat, so nobody allows one they saw only the beginning of.
const MOST_PROMPT: usize = 2_500;

/// Something an agent waits for its owner to answer.
#[derive(Debug, Clone)]
pub(super) struct OpenAsk {
    pub session: String,
    pub request: String,
    /// `approval` or `question`.
    pub kind: &'static str,
    /// What the card that asks needs, in the same words as in the chat itself.
    pub asked: Value,
    pub at: i64,
}

#[derive(Debug, Clone, Default)]
struct Heard {
    turn: String,
    last: i64,
    words: String,
    broke: Option<Broke>,
    trouble: Option<String>,
    counted: HashSet<String>,
    open_calls: HashSet<String>,
    calls: HashMap<u64, u32>,
    errors: HashMap<u64, u32>,
}

#[derive(Default)]
pub(super) struct Hearing {
    /// By conversation, for the chats of a swarm only.
    chats: Mutex<HashMap<String, Heard>>,
    asks: Mutex<BTreeMap<(String, String), OpenAsk>>,
    /// Agents that chats of a swarm started themselves, already written down: their swarm, and whose they are.
    helpers: Mutex<HashMap<String, (String, String)>>,
}

impl Hearing {
    fn change(&self, conversation: &str, turn: &str, change: impl FnOnce(&mut Heard)) {
        let mut chats = lock(&self.chats);
        let heard = chats.entry(conversation.to_owned()).or_default();
        if heard.turn != turn {
            *heard = Heard {
                turn: turn.to_owned(),
                ..Heard::default()
            };
        }
        heard.last = now();
        change(heard);
    }

    fn touch(&self, conversation: &str) {
        if let Some(heard) = lock(&self.chats).get_mut(conversation) {
            heard.last = now();
        }
    }

    pub(super) fn words(&self, conversation: &str) -> String {
        lock(&self.chats)
            .get(conversation)
            .map(|heard| heard.words.clone())
            .unwrap_or_default()
    }

    pub(super) fn broke(&self, conversation: &str) -> Option<Broke> {
        lock(&self.chats)
            .get(conversation)
            .and_then(|heard| heard.broke.clone())
    }

    /// Starts counting again, for a turn that is new.
    pub(super) fn forget(&self, conversation: &str) {
        lock(&self.chats).remove(conversation);
    }

    pub(super) fn asks_of(&self, conversation: &str) -> Vec<OpenAsk> {
        lock(&self.asks)
            .range((conversation.to_owned(), String::new())..)
            .take_while(|((of, _), _)| of == conversation)
            .map(|(_, ask)| ask.clone())
            .take(MOST_ASKS)
            .collect()
    }

    /// The swarm an agent works for that one of its chats started, and that chat's part.
    pub(super) fn place_of_helper(&self, conversation: &str) -> Option<(String, String)> {
        lock(&self.helpers).get(conversation).cloned()
    }

    /// The conversations of the agents that chats of this swarm started.
    pub(super) fn helpers_of(&self, swarm: &str) -> Vec<String> {
        lock(&self.helpers)
            .iter()
            .filter(|(_, (of, _))| of == swarm)
            .map(|(conversation, _)| conversation.clone())
            .collect()
    }

    fn drop_asks_of_session(&self, session: &str) {
        lock(&self.asks).retain(|_, ask| ask.session != session);
    }

    /// Why this chat needs somebody to step in, or nothing. `given_at` is when its turn was given.
    pub(super) fn trouble(&self, conversation: &str, given_at: i64) -> Option<String> {
        if !self.asks_of(conversation).is_empty() {
            return None;
        }
        let chats = lock(&self.chats);
        let heard = chats.get(conversation);
        if let Some(trouble) = heard.and_then(|heard| heard.trouble.clone()) {
            return Some(trouble);
        }
        let last = heard.map_or(given_at, |heard| heard.last.max(given_at));
        let in_a_call = heard.is_some_and(|heard| !heard.open_calls.is_empty());
        let most = if in_a_call { SILENT_IN_A_CALL } else { SILENT };
        (now() - last > most).then(|| format!("Nothing came from it for {} minutes.", most / 60))
    }
}

fn hashed(parts: &[&str]) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut hash);
    hash.finish()
}

/// Listens to every agent of this program and keeps what it needs about the ones in a swarm.
pub(super) fn listen(control: &Arc<RemoteControl>) {
    let id = control
        .next_virtual_client
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let weak = Arc::downgrade(control);
    control.clients.insert_broadcast_sink(
        id,
        Arc::new(move |event| {
            let (session, output) = match event {
                HostEvent::EngineOutput {
                    session, output, ..
                } => (session, Some(output)),
                HostEvent::EngineClosed { session } => (session, None),
                _ => return,
            };
            let Some(control) = weak.upgrade() else {
                return;
            };
            if control.build.swarms.is_empty() {
                return;
            }
            match output {
                Some(output) => hear(&control, &session, &output),
                None => control.build.swarms.heard.drop_asks_of_session(&session),
            }
        }),
    );
}

fn hear(control: &Arc<RemoteControl>, session: &str, output: &str) {
    let swarms = &control.build.swarms;
    let conversation = conversation_of(session);
    let member = swarms.has(conversation);
    if output.starts_with("{\"type\":\"item_delta\"") {
        if member {
            swarms.heard.touch(conversation);
        }
        return;
    }
    if !member {
        if output.starts_with("{\"type\":\"turn_updated\"") {
            note_helper(control, conversation);
        }
        return;
    }
    let Ok(output) = serde_json::from_str::<EngineOutput>(output) else {
        return;
    };
    match output {
        EngineOutput::TurnUpdated(turn) => {
            swarms
                .heard
                .change(conversation, turn.turn_id.as_str(), |_| {});
        }
        EngineOutput::ItemUpserted(item) => {
            if hear_ask(control, session, conversation, &item) {
                control.build.swarms.poke();
                control.tell_swarm(conversation);
            }
            swarms
                .heard
                .change(conversation, item.turn_id.as_str(), |heard| {
                    count(heard, &item);
                });
        }
        EngineOutput::Terminal(ended) => {
            swarms.heard.drop_asks_of_session(session);
            swarms
                .heard
                .change(conversation, ended.turn_id.as_str(), |heard| {
                    if let TerminalOutcome::Failed { failure } = &ended.outcome {
                        heard.broke = Some(why_it_broke(failure));
                    }
                });
        }
        _ => swarms.heard.touch(conversation),
    }
}

/// Keeps an open request, or takes away one that was answered. Answers whether something changed.
fn hear_ask(control: &RemoteControl, session: &str, conversation: &str, item: &Item) -> bool {
    let (request, ask) = match &item.body {
        ItemBody::ApprovalRequest {
            request_id,
            kind,
            prompt,
            reason,
            options,
            answer,
            ..
        } => {
            let open = answer.is_none() && !item.status.is_terminal();
            let request = request_id.as_str().to_owned();
            let length = prompt.len() + reason.as_ref().map_or(0, String::len);
            let ask = open.then(|| OpenAsk {
                session: session.to_owned(),
                request: request.clone(),
                kind: "approval",
                asked: if length > MOST_PROMPT {
                    Value::Null
                } else {
                    json!({ "kind": kind, "prompt": prompt, "reason": reason, "options": options })
                },
                at: now(),
            });
            (request, ask)
        }
        ItemBody::InputRequest {
            request_id,
            questions,
            answers,
            ..
        } => {
            let open = answers.is_none() && !item.status.is_terminal();
            let request = request_id.as_str().to_owned();
            let ask = open.then(|| OpenAsk {
                session: session.to_owned(),
                request: request.clone(),
                kind: "question",
                asked: json!(questions),
                at: now(),
            });
            (request, ask)
        }
        _ => return false,
    };
    let mut asks = lock(&control.build.swarms.heard.asks);
    let key = (conversation.to_owned(), request);
    match ask {
        Some(ask) => {
            let since = asks.get(&key).map(|before| before.at);
            let is_new = since.is_none();
            asks.insert(
                key,
                OpenAsk {
                    at: since.unwrap_or(ask.at),
                    ..ask
                },
            );
            is_new
        }
        None => asks.remove(&key).is_some(),
    }
}

fn count(heard: &mut Heard, item: &Item) {
    let id = item.id.as_str().to_owned();
    if let ItemBody::AssistantMessage { text, .. } = &item.body {
        heard.words.clone_from(text);
        return;
    }
    let is_call = matches!(
        item.body,
        ItemBody::Command { .. } | ItemBody::Tool { .. } | ItemBody::Subagent { .. }
    );
    if !item.status.is_terminal() {
        if is_call {
            heard.open_calls.insert(id);
        }
        return;
    }
    heard.open_calls.remove(&id);
    if !heard.counted.insert(id) {
        return;
    }
    let (call, what, error) = match &item.body {
        ItemBody::FileChange { .. } => {
            heard.calls.clear();
            return;
        }
        ItemBody::Command {
            command,
            output,
            exit_code,
            failed_output,
            ..
        } => {
            let output = output.as_deref().unwrap_or_default();
            let failed = *failed_output || exit_code.is_some_and(|code| code != 0);
            (
                hashed(&["command", command, output]),
                format!(
                    "ran the same command {SAME_CALLS} times and got the same result: {command}"
                ),
                failed.then(|| hashed(&["error", output])),
            )
        }
        ItemBody::Tool {
            name,
            input,
            output,
            ..
        } => {
            let output = output.as_ref().map(Value::to_string).unwrap_or_default();
            (
                hashed(&["tool", name, &input.to_string(), &output]),
                format!("called {name} {SAME_CALLS} times and got the same result"),
                None,
            )
        }
        ItemBody::Error { failure, .. } => {
            let error = hashed(&["error", &failure.message]);
            note_error(heard, error);
            return;
        }
        _ => return,
    };
    let times = heard.calls.entry(call).or_insert(0);
    *times += 1;
    if *times >= SAME_CALLS && heard.trouble.is_none() {
        heard.trouble = Some(format!("It {}.", short(&what, 300)));
    }
    if let Some(error) = error {
        note_error(heard, error);
    }
}

fn note_error(heard: &mut Heard, error: u64) {
    let times = heard.errors.entry(error).or_insert(0);
    *times += 1;
    if *times >= SAME_ERRORS && heard.trouble.is_none() {
        heard.trouble = Some(format!("It got the same error {SAME_ERRORS} times."));
    }
}

fn why_it_broke(failure: &Failure) -> Broke {
    let kind = match failure.class {
        FailureClass::UsageLimit => "usage_limit",
        FailureClass::TransportError | FailureClass::ProviderError => "connection",
        FailureClass::SignInNeeded
        | FailureClass::PermissionError
        | FailureClass::ValidationError
        | FailureClass::CapReached => "owner",
        FailureClass::Unknown => "other",
    };
    Broke {
        kind: kind.to_owned(),
        message: short(&failure.message, 400),
        reset_at: failure.reset_at_ms.map(|at| at / 1000),
    }
}

/// An agent that a chat of a swarm started itself, or one that such an agent started. What it uses counts for the swarm.
fn note_helper(control: &Arc<RemoteControl>, conversation: &str) {
    let swarms = &control.build.swarms;
    if lock(&swarms.heard.helpers).contains_key(conversation) {
        return;
    }
    let runs = control.mcp_server.active_runs();
    let Some(mut run) = runs.iter().find(|run| run.session_id == conversation) else {
        return;
    };
    for _ in 0..4 {
        let above = run.parent_job_id.trim();
        if above.is_empty() {
            return;
        }
        let Some(parent) = runs.iter().find(|parent| parent.job_id == above) else {
            return;
        };
        if let Some((swarm, part)) = swarms.place_of(&parent.session_id) {
            lock(&swarms.heard.helpers)
                .insert(conversation.to_owned(), (swarm.clone(), part.clone()));
            let kept = store::change(control, |db| {
                store::add_helper(db, &swarm, &part, conversation)
            });
            if let Err(why) = kept {
                tracing::warn!(%why, "an agent of a swarm couldn't be counted");
            }
            swarms.count_again(conversation);
            return;
        }
        run = parent;
    }
}
