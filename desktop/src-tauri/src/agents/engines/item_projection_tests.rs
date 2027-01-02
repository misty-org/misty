use misty_agents::engine::approvals::ApprovalDecision;
use misty_agents::engine::gate::GateVerdict;
use misty_agents::engine::harness::{RequestAnswer, TurnInput};
use misty_agents::engine::items::{InputIntent, ItemBody};
use misty_agents::engine::providers::claude::translate::{Effect, State};
use misty_agents::engine::{RequestId, ThreadId, TurnId};
use serde_json::Value;

use super::*;

fn inbound(fixture: &str) -> Vec<Value> {
    fixture
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|entry| entry["type"] == "emit_inbound")
        .map(|entry| entry["frame"].clone())
        .collect()
}

struct Played {
    state: State,
    projector: Projector,
    payloads: Vec<Payload>,
    /// What the person was last asked.
    request: Option<RequestId>,
}

impl Played {
    fn new() -> Self {
        Self {
            state: State::new(ThreadId::from("thread"), None),
            projector: Projector::default(),
            payloads: Vec::new(),
            request: None,
        }
    }

    fn start(&mut self, turn: &str, text: &str) {
        let input = TurnInput {
            turn: TurnId::from(turn),
            text: text.into(),
            attachments: vec![],
            sender: "ana".into(),
            intent: InputIntent::TurnStart,
        };
        self.projector.expect_turn(&input.turn);
        for output in self.state.begin_turn(&input, 1) {
            self.payloads.extend(self.projector.project(&output));
        }
    }

    fn effects(&mut self, effects: Vec<Effect>, ask: bool) -> Option<String> {
        let mut gate = None;
        for effect in effects {
            match effect {
                Effect::Out(output) => {
                    if let Some(ItemBody::ApprovalRequest { request_id, .. }) =
                        output.item().map(|item| &item.body)
                    {
                        self.request = Some(request_id.clone());
                    }
                    self.payloads.extend(self.projector.project(&output));
                }
                Effect::Gate { native, .. } => gate = Some(native),
                _ => {}
            }
        }
        if let Some(native) = gate.clone() {
            let verdict = if ask {
                GateVerdict::Ask
            } else {
                GateVerdict::Allow
            };
            let more = self.state.gate_result(&native, verdict, 2);
            self.effects(more, ask);
        }
        gate
    }

    fn play(&mut self, frames: &[Value], ask: bool) -> Option<String> {
        let mut asked = None;
        for frame in frames {
            let effects = self.state.on_frame(frame, 2);
            if let Some(native) = self.effects(effects, ask) {
                asked = Some(native);
            }
        }
        asked
    }

    fn kinds(&self) -> Vec<&'static str> {
        self.payloads.iter().map(|payload| payload.kind).collect()
    }

    fn text(&self, kind: &str) -> String {
        self.payloads
            .iter()
            .filter(|payload| payload.kind == kind)
            .filter_map(|payload| payload.data.as_str())
            .collect()
    }
}

#[test]
fn a_plain_answer_projects_to_the_events_the_bridge_reads() {
    let mut played = Played::new();
    played.start("t1", "Reply with exactly the word: ready");
    played.play(
        &inbound(include_str!(
            "../../../crates/misty-agents/testdata/claude/plain_answer.ndjson"
        )),
        true,
    );
    let kinds = played.kinds();
    assert!(kinds.contains(&"session"));
    assert!(kinds.contains(&"usage"));
    assert_eq!(kinds.last(), Some(&"done"));
    assert!(played.text("delta").to_lowercase().contains("ready"));
    let done = played.payloads.last().unwrap();
    assert_eq!(done.data["warm"], true);
}

#[test]
fn a_command_and_its_approval_project_to_tool_rows() {
    let mut played = Played::new();
    played.start("t1", "run it");
    let frames = inbound(include_str!(
        "../../../crates/misty-agents/testdata/claude/command_allow_once.ndjson"
    ));
    let asked_at = frames
        .iter()
        .position(|frame| frame["type"] == "control_request")
        .unwrap();
    played.play(&frames[..=asked_at], true).expect("an ask");
    let request = played.request.clone().expect("a request id");
    let answered = played
        .state
        .answer(
            &RequestId::from(request.0.as_str()),
            RequestAnswer::Approval(ApprovalDecision::AllowOnce),
            "ana",
            3,
        )
        .unwrap();
    played.effects(answered, true);
    played.play(&frames[asked_at + 1..], true);
    let tools: Vec<&Payload> = played
        .payloads
        .iter()
        .filter(|payload| payload.kind == "message" && payload.data["role"] == "tool")
        .collect();
    assert_eq!(tools[0].data["text"], "Bash");
    assert!(tools[0].data["toolCallId"]
        .as_str()
        .unwrap()
        .starts_with("toolu_"));
    let closed = tools
        .iter()
        .find(|payload| payload.data.get("result").is_some())
        .expect("the row closes with its result");
    assert!(closed.data["result"]["stdout"]
        .as_str()
        .unwrap()
        .contains("42"));
    assert_eq!(played.kinds().last(), Some(&"done"));
}

#[test]
fn a_subagent_projects_to_helper_events() {
    let mut played = Played::new();
    played.start("t1", "start a subagent");
    played.play(
        &inbound(include_str!(
            "../../../crates/misty-agents/testdata/claude/subagent.ndjson"
        )),
        false,
    );
    let helpers: Vec<&Payload> = played
        .payloads
        .iter()
        .filter(|payload| payload.kind == "helper")
        .collect();
    assert_eq!(helpers.first().unwrap().data["phase"], "started");
    assert!(helpers.iter().any(|helper| helper.data["phase"] == "ended"));
}

#[test]
fn a_continuation_after_the_turn_reopens_the_run() {
    let mut projector = Projector::default();
    projector.expect_turn(&TurnId::from("t1"));
    let record = |turn: &str| {
        let mut record = misty_agents::engine::output::TurnRecord::new(
            ThreadId::from("thread"),
            TurnId::from(turn),
            Some("ana".into()),
        );
        record.status = misty_agents::engine::output::TurnStatus::Running;
        EngineOutput::TurnUpdated(record)
    };
    assert!(projector.project(&record("t1")).is_empty());
    let resumed = projector.project(&record("t1+1"));
    assert_eq!(resumed[0].kind, "turn_resumed");
}

#[test]
fn every_output_travels_as_items_and_the_session_only_as_its_model() {
    let mut played = Played::new();
    played.start("t1", "Reply with exactly the word: ready");
    let frames = inbound(include_str!(
        "../../../crates/misty-agents/testdata/claude/plain_answer.ndjson"
    ));
    let mut projector = Projector::default();
    projector.expect_turn(&TurnId::from("t1"));
    let mut items = Vec::new();
    for frame in &frames {
        for effect in played.state.on_frame(frame, 2) {
            if let Effect::Out(output) = effect {
                let payloads = projector.project_with_items(&output);
                let carried = payloads.iter().find(|payload| payload.kind == "items");
                if let EngineOutput::SessionUpdated(session) = &output {
                    if let Some(carried) = carried {
                        let keys: Vec<_> = carried.data["data"]
                            .as_object()
                            .map(|data| data.keys().cloned().collect())
                            .unwrap_or_default();
                        assert_eq!(keys, ["effort", "model"]);
                    } else {
                        assert!(session.model.is_none() && session.effort.is_none());
                    }
                } else {
                    assert!(carried.is_some());
                }
                items.extend(carried.map(|payload| payload.data.clone()));
            }
        }
    }
    assert!(items
        .iter()
        .any(|output| output["type"] == "item_upserted"
            && output["data"]["type"] == "assistant_message"));
    assert!(items.iter().any(|output| output["type"] == "terminal"));
    assert!(items
        .iter()
        .any(|output| output["type"] == "session_updated" && output["data"]["model"].is_string()));
}
