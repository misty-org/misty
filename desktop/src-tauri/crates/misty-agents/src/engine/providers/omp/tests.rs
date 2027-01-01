use super::*;
use crate::engine::approvals::{ApprovalDecision, RequestKind};
use crate::engine::engine::{AcpFlavor, EngineKind};
use crate::engine::gate::{GateAsk, GateVerdict};
use crate::engine::harness::{RequestAnswer, TurnInput};
use crate::engine::ids::{ThreadId, TurnId};
use crate::engine::items::ItemBody;
use crate::engine::output::EngineOutput;
use crate::engine::providers::acp::agent::Flavor;
use crate::engine::providers::acp::translate::{Effect, State};

fn form(message: &str) -> Value {
    let value = json!({ "type": "string", "enum": ["Approve", "Deny"] });
    json!({
        "mode": "form",
        "message": message,
        "requestedSchema": { "type": "object", "properties": { "value": value } },
    })
}

fn state() -> State {
    let flavor = Flavor(AcpFlavor::Omp);
    let mut state = State::new(EngineKind::OMP, flavor, ThreadId::from("th"), None);
    state.opened("main", None, None, None);
    let turn = TurnInput {
        turn: TurnId::from("t1"),
        text: "hi".into(),
        attachments: vec![],
        sender: "ana".into(),
        intent: crate::engine::items::InputIntent::TurnStart,
    };
    state.begin_turn(&turn, 1);
    state
}

fn asks_gate(effects: Vec<Effect>) -> (String, GateAsk) {
    effects
        .into_iter()
        .find_map(|effect| match effect {
            Effect::Gate { native, ask, .. } => Some((native, ask)),
            _ => None,
        })
        .expect("Misty is asked")
}

fn written(effects: &[Effect]) -> Value {
    effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Write(line) => serde_json::from_str::<Value>(line).ok(),
            _ => None,
        })
        .expect("an answer")["result"]
        .clone()
}

fn command(state: &mut State, command: &str) -> Vec<Effect> {
    let params = json!({
        "options": [
            { "optionId": "allow_once", "name": "Allow once", "kind": "allow_once" },
            { "optionId": "reject_once", "name": "Reject", "kind": "reject_once" },
        ],
        "toolCall": { "title": command, "kind": "execute", "rawInput": { "command": command } },
    });
    state.on_agent_request(&json!(1), "session/request_permission", &params, 2)
}

#[test]
fn a_write_becomes_an_ordinary_question_with_its_file() {
    let mut state = state();
    let asked = form("Allow tool: write\nPath: notes.txt\nContent:\nhi");
    let (native, ask) =
        asks_gate(state.on_agent_request(&json!(7), "elicitation/create", &asked, 2));
    assert_eq!(ask.kind, RequestKind::FileChange);
    assert_eq!(ask.input["rawInput"]["path"], "notes.txt");

    let request = state
        .gate_result(&native, GateVerdict::Ask, 3)
        .into_iter()
        .find_map(|effect| match effect {
            Effect::Out(EngineOutput::ItemUpserted(item)) => match item.body {
                ItemBody::ApprovalRequest { request_id, .. } => Some(request_id),
                _ => None,
            },
            _ => None,
        })
        .expect("a card");
    let refused = state
        .answer(
            &request,
            RequestAnswer::Approval(ApprovalDecision::Deny),
            "ana",
            4,
        )
        .unwrap();
    let deny = json!({ "action": "accept", "content": { "value": "Deny" } });
    assert_eq!(written(&refused), deny);
}

#[test]
fn a_command_is_asked_about_once_and_only_that_command() {
    let mut state = state();
    let again = |state: &mut State, command: &str| {
        let asked = form(&format!("Allow tool: bash\nCommand: {command}"));
        state.on_agent_request(&json!(9), "elicitation/create", &asked, 5)
    };
    let (native, _) = asks_gate(command(&mut state, "ls"));
    state.gate_result(&native, GateVerdict::Allow, 3);

    let (_, other) = asks_gate(again(&mut state, "ls\nrm -r x"));
    assert_eq!(other.kind, RequestKind::Command);
    assert_eq!(written(&again(&mut state, "ls")), approved());
    asks_gate(again(&mut state, "ls"));

    let (native, _) = asks_gate(command(&mut state, "make"));
    state.gate_result(&native, GateVerdict::Deny("no".into()), 3);
    asks_gate(again(&mut state, "make"));
}

#[test]
fn an_edit_names_no_file_so_it_is_always_asked_about_and_other_forms_stay_questions() {
    let edit = permission(&form("Allow tool: edit\nPath: a.txt")).unwrap();
    assert_eq!(edit["toolCall"]["kind"], "edit");
    assert!(edit["toolCall"]["rawInput"].is_null());
    assert!(permission(&form("Which colour?")).is_none());
}

#[test]
fn a_limit_in_the_answer_only_tells_why_when_the_turn_fails() {
    let failure = limit_told("429 too many requests retry-after-ms=1500").unwrap();
    assert_eq!(failure.message, "429 too many requests");
    assert!(failure.reset_at_ms.is_some());
    assert!(limit_told("The answer is 429.").is_none());
}

#[test]
fn a_command_is_shown_without_its_echo() {
    let mut update = json!({ "status": "failed",
        "content": [{ "type": "content", "content": { "type": "text", "text": "$ ls" } }],
        "rawOutput": {
            "content": [{ "type": "text", "text": "no\n\nWall time: 0.2 seconds\n\nCommand exited with code 2" }],
            "details": { "exitCode": 2 },
        } });
    tidy(&mut update);
    assert_eq!(update["rawOutput"]["stdout"], "no");
    assert_eq!(update["rawOutput"]["exitCode"], 2);
}
