//! Kiro runs its helpers in its own session, and has requests of its own for steering and making a chat shorter.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use misty_core::clock::now_ms;
use serde_json::{json, Value};

use crate::engine::approvals::RequestKind;
use crate::engine::capabilities::{named_acp, with_helpers, Capabilities};
use crate::engine::harness::AdapterError;
use crate::engine::harness::{Trust, TurnInput};
use crate::engine::ids::TurnId;
use crate::engine::modes::{MistyMode, NativeMode};
use crate::engine::output::{Failure, FailureClass};
use crate::engine::providers::acp::agent::{Agent, Chosen, Opened};
use crate::engine::providers::acp::dialect::{parts_mut, told, Dialect, Told};
use crate::engine::providers::acp::{settle_session, CALL_TIMEOUT};
use futures_util::future::BoxFuture;

use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::dialect::{has_ended, is_tool, plain_path, text, Card, Helper};
use crate::engine::providers::acp::{lock, Shared, STEER_RPC_TIMEOUT};

const COMPACT: &str = "_kiro/session/compact";
const STEER: &str = "_session/steer";
const NOT_COMPACTED: &str = "Kiro could not compact the conversation.";
const COMPACT_TIMEOUT: Duration = Duration::from_secs(600);
/// Kiro drops a stop that comes before it began with the prompt.
const START_LOOKS: u32 = 40;
const START_LOOK_EVERY: Duration = Duration::from_millis(50);
pub const UNREAD: &str =
    "Kiro finished before it read what you added. Send it again if it still matters.";
/// Kiro reads its account's settings as a tool call nobody asked for.
const CLOUD_CONFIG: &str = "fetch_cloud_config";
const NOTE: &str = "[STEERING steer-";

/// Whether this message is for Kiro itself, to make the chat shorter. As a prompt it would only answer in words.
pub fn compacts(agent: &Value, message: &str) -> bool {
    message.trim() == "/compact"
        && agent["agentCapabilities"]["_meta"]["kiro"]["extensionMethods"]
            .as_array()
            .is_some_and(|methods| methods.iter().any(|method| method == COMPACT))
}

/// Makes the chat shorter in a turn of its own, without a prompt.
pub fn compact(shared: &Arc<Shared>, session: String, turn: TurnId) {
    let outputs = shared.state(|state| state.compacting("in_progress", now_ms()));
    shared.emit(outputs);
    let shared = Arc::clone(shared);
    tokio::spawn(async move {
        let params = json!({ "sessionId": session });
        let answer = match shared.call(COMPACT, params, COMPACT_TIMEOUT).await {
            // The end of the program ends the turn too.
            Err(AdapterError::SessionStopped) => return,
            answer => answer.is_ok_and(|answer| answer["success"] == true),
        };
        let outputs = shared.state(|state| {
            if state.turn_open() != Some(&turn) {
                return Vec::new();
            }
            let (status, failure) = if answer {
                ("completed", None)
            } else {
                let failure = Failure::new(FailureClass::ProviderError, NOT_COMPACTED);
                ("failed", Some(failure))
            };
            let mut outputs = state.compacting(status, now_ms());
            let result = Ok(json!({ "stopReason": "end_turn" }));
            outputs.extend(state.prompt_ended_as(result, failure, now_ms()));
            outputs
        });
        shared.emit(outputs);
    });
}

/// Gives Kiro a message while it works. It reads it at its next step.
pub async fn steer(shared: &Shared, session: &str, message: &str) -> bool {
    let params = json!({ "sessionId": session, "message": message });
    let answer = shared.call(STEER, params, STEER_RPC_TIMEOUT).await;
    let Some(answer) = answer.ok().filter(|answer| answer["queued"] == true) else {
        return false;
    };
    if let Some(message) = answer["messageId"].as_str() {
        shared.state(|state| state.steer_taken(message));
    }
    true
}

pub async fn ready_to_stop(shared: &Shared) {
    for _ in 0..START_LOOKS {
        let waits = lock(&shared.prompt).is_some();
        if !waits || shared.state(|state| state.prompt_began()) {
            return;
        }
        tokio::time::sleep(START_LOOK_EVERY).await;
    }
}

/// How much of the end of a text could still become a note.
fn note_start(text: &str) -> usize {
    (1..NOTE.len())
        .rev()
        .find(|length| text.ends_with(&NOTE[..*length]))
        .unwrap_or(0)
}

#[derive(Debug, Default)]
pub struct Steering {
    /// Kiro has begun with the prompt, so a stop sent now is heard.
    pub started: bool,
    /// Messages Kiro took but hasn't read yet.
    unread: Vec<String>,
    read: HashSet<String>,
    notes: bool,
    in_note: bool,
    held: String,
    dropped: HashSet<String>,
}

impl Steering {
    /// Whether nobody needs to see this. Takes the notes Kiro writes for its own app out of its words.
    pub fn drops(&mut self, update: &mut Value) -> bool {
        let kiro = &update["_meta"]["kiro"];
        let kind = update["sessionUpdate"].as_str().unwrap_or("");
        match kind {
            "session_info_update" => match kiro["kind"].as_str() {
                Some("turn_start") => self.started = true,
                Some("steering_injected") => {
                    let read = kiro["messageId"].as_str().unwrap_or("");
                    self.unread.retain(|message| message != read);
                    self.read.insert(read.to_owned());
                    self.notes = true;
                    self.in_note = false;
                    self.held.clear();
                }
                Some("steering_cleared") => self.notes = false,
                _ => {}
            },
            "agent_message_chunk"
            | "agent_message"
            | "agent_thought_chunk"
            | "agent_thought"
            | "plan"
            | "plan_update" => self.started = true,
            _ if is_tool(update) => {
                self.started = true;
                let call = update["toolCallId"].as_str().unwrap_or("").to_owned();
                if kiro["toolId"] == CLOUD_CONFIG {
                    self.dropped.insert(call.clone());
                }
                if self.dropped.contains(&call) {
                    if has_ended(update) {
                        self.dropped.remove(&call);
                    }
                    return true;
                }
            }
            _ => {}
        }
        if self.notes && update["sessionUpdate"] == "agent_message_chunk" {
            if let Some(said) = update["content"]["text"].as_str().map(str::to_owned) {
                update["content"]["text"] = json!(self.without_notes(&said));
            }
        }
        false
    }

    fn without_notes(&mut self, said: &str) -> String {
        let mut rest = std::mem::take(&mut self.held) + said;
        let mut seen = String::new();
        while !rest.is_empty() {
            if self.in_note {
                let Some(end) = rest.find(']') else {
                    break;
                };
                rest = rest.split_off(end + 1);
                self.in_note = false;
            } else if let Some(start) = rest.find(NOTE) {
                seen.push_str(rest[..start].trim_end());
                rest = rest.split_off(start + NOTE.len());
                self.in_note = true;
            } else {
                self.held = rest.split_off(rest.len() - note_start(&rest));
                seen.push_str(&rest);
                break;
            }
        }
        seen
    }
}

/// The helper whose step this is.
pub fn child(update: &Value) -> Option<String> {
    let kiro = &update["_meta"]["kiro"];
    text(kiro, "agentSubtaskId")
        .filter(|_| kiro["kind"] != "agent-subtask")
        .map(str::to_owned)
}

pub fn helper(call: &Call) -> Option<Helper> {
    let kiro = &call.get("_meta")["kiro"];
    let child = text(kiro, "agentSubtaskId").filter(|_| kiro["kind"] == "agent-subtask")?;
    let input = call.input();
    Some(Helper {
        title: text(input, "name").map(str::to_owned),
        prompt: text(input, "prompt")
            .or_else(|| call.title())
            .map(str::to_owned),
        child: Some(child.to_owned()),
        answer: call.answer(),
        ..Helper::default()
    })
}

/// What Kiro's question is about, which it tells beside the call.
pub fn card(params: &Value, call: &Value) -> Card {
    let kiro = &params["_meta"]["kiro"];
    if kiro["type"] == "turn_approval" {
        let mut files: Vec<String> = Vec::new();
        for file in kiro["files"].as_array().into_iter().flatten() {
            let Some(path) = file.as_str().or_else(|| file["path"].as_str()) else {
                continue;
            };
            let path = plain_path(path);
            if !path.trim().is_empty() && !files.contains(&path) {
                files.push(path);
            }
        }
        return Card {
            prompt: (!files.is_empty()).then(|| files.join("\n")),
            kind: Some(RequestKind::FileChange),
        };
    }
    let consent = &kiro["consent"];
    let Some(resource) = text(consent, "resource") else {
        return Card::default();
    };
    let input = &call["rawInput"];
    let told = ["command", "path", "file_path"]
        .iter()
        .any(|key| text(input, key).is_some())
        || call["locations"]
            .as_array()
            .is_some_and(|at| !at.is_empty());
    let capability = text(consent, "capability").or_else(|| text(kiro, "toolId"));
    let reads = capability == Some("fs_read") || call["kind"] == "read";
    let kind = match capability {
        Some("fs_write") => Some(RequestKind::FileChange),
        Some("fs_read") => Some(RequestKind::FileRead),
        _ => None,
    };
    Card {
        prompt: (!told).then(|| {
            if reads {
                format!("Read {resource}")
            } else {
                resource.to_owned()
            }
        }),
        kind: kind.filter(|_| matches!(call["kind"].as_str(), None | Some("" | "other"))),
    }
}

impl Dialect for Steering {
    fn begin_turn(&mut self) {
        self.started = false;
        self.unread.clear();
        self.read.clear();
        self.held.clear();
    }

    fn read(&mut self, method: &str, params: &Value) -> Vec<Told> {
        let read = told(method, params).and_then(|(session, mut update)| {
            if self.drops(&mut update) {
                return None;
            }
            let child = child(&update);
            Some(Told::Update {
                routed: child.is_some(),
                session: child.or(session),
                update,
            })
        });
        read.into_iter().collect()
    }

    fn began(&self) -> bool {
        self.started
    }

    fn took(&mut self, message: &str) {
        if !self.read.contains(message) {
            self.unread.push(message.to_owned());
        }
    }

    fn unread(&self) -> Option<&'static str> {
        (!self.unread.is_empty()).then_some(UNREAD)
    }

    fn rest(&mut self) -> String {
        std::mem::take(&mut self.held)
    }
}

pub struct Kiro;

impl Agent for Kiro {
    fn id(&self) -> &'static str {
        "kiro"
    }
    fn name(&self) -> &'static str {
        "Kiro"
    }
    fn binary(&self) -> &'static str {
        "kiro-cli"
    }
    fn args(&self) -> &'static [&'static str] {
        // Its default server speaks an older protocol, so its current one is asked for.
        &["acp", "--agent-engine=v3", "--auth-method=cli"]
    }
    fn capabilities(&self) -> Capabilities {
        with_helpers(named_acp(true, false))
    }
    /// It names the file of a change by its address.
    fn tidy(&self, update: &mut Value) {
        let parts = parts_mut(update).into_iter().flatten();
        for part in parts.filter(|part| part["type"] == "diff") {
            if let Some(path) = part["path"].as_str().map(plain_path) {
                part["path"] = json!(path);
            }
        }
    }
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust::EVERY
    }
    fn native_mode(&self, mode: MistyMode, _listed: &[String]) -> Option<NativeMode> {
        Some(NativeMode::Kiro {
            autopilot: mode == MistyMode::FullAccess,
        })
    }
    fn model_option(&self) -> Option<&'static str> {
        Some("model")
    }
    fn settle_in<'a>(&'a self, opened: Opened<'a>) -> BoxFuture<'a, Result<Chosen, AdapterError>> {
        Box::pin(async move {
            let chosen = settle_session(opened).await?;
            set_autopilot(opened).await?;
            Ok(chosen)
        })
    }
    fn takes_message(&self, shared: &Arc<Shared>, session: &str, input: &TurnInput) -> bool {
        let takes = input.attachments.is_empty() && compacts(&lock(&shared.agent), &input.text);
        if takes {
            compact(shared, session.to_owned(), input.turn.clone());
        }
        takes
    }
    fn steer<'a>(
        &'a self,
        shared: &'a Shared,
        session: &'a str,
        text: &'a str,
        _blocks: &'a [Value],
    ) -> BoxFuture<'a, bool> {
        Box::pin(steer(shared, session, text))
    }
    fn before_stop<'a>(&'a self, shared: &'a Shared) -> BoxFuture<'a, ()> {
        Box::pin(ready_to_stop(shared))
    }
    fn dialect(&self) -> Box<dyn Dialect> {
        Box::<Steering>::default()
    }
    fn card(&self, params: &Value, call: &Value) -> Card {
        card(params, call)
    }
    fn helper(&self, _native: &str, call: &Call) -> Option<Helper> {
        helper(call)
    }
}

async fn set_autopilot(opened: Opened<'_>) -> Result<(), AdapterError> {
    let Some(NativeMode::Kiro { autopilot }) = opened.native else {
        return Ok(());
    };
    let offered = opened.result["configOptions"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|option| option["id"] == "autopilot");
    if offered {
        let value = if *autopilot { "on" } else { "off" };
        let params =
            json!({ "sessionId": opened.session, "configId": "autopilot", "value": value });
        opened
            .shared
            .call("session/set_config_option", params, CALL_TIMEOUT)
            .await?;
    }
    Ok(())
}
