use super::*;
use crate::engine::providers::codex::failures::reset_of;

fn asking(asked: Asked, params: Value) -> Asking {
    Asking {
        id: json!(7),
        asked,
        kind: RequestKind::Command,
        params,
        rule: None,
        target: None,
        action: ApprovalAction::Unavailable,
        prompt: String::new(),
        reason: None,
        wall: None,
    }
}

fn started_turn(state: &mut State) {
    let input = TurnInput {
        turn: TurnId::from("t1"),
        text: "hi".into(),
        attachments: vec![],
        sender: "ana".into(),
        intent: InputIntent::TurnStart,
    };
    state.opened("main", Some("m".into()), None);
    state.begin_turn(&input, 1);
}

fn items(outputs: &[Effect]) -> Vec<crate::engine::items::Item> {
    outputs
        .iter()
        .filter_map(|effect| match effect {
            Effect::Out(EngineOutput::ItemUpserted(item)) => Some((**item).clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn every_decision_maps_to_codexs_own_answer() {
    let command = asking(Asked::Command, Value::Null);
    let cases = [
        (ApprovalDecision::AllowOnce, "accept"),
        (ApprovalDecision::AllowThread, "acceptForSession"),
        (ApprovalDecision::AllowAlways, "acceptForSession"),
        (ApprovalDecision::Deny, "decline"),
        (ApprovalDecision::DenyWithNote("no".into()), "decline"),
        (ApprovalDecision::Cancel, "cancel"),
    ];
    for (decision, named) in cases {
        assert_eq!(
            approval_reply(&command, &decision),
            json!({ "decision": named })
        );
    }
    let permissions = asking(
        Asked::Permissions,
        json!({ "permissions": { "network": { "enabled": true } } }),
    );
    assert_eq!(
        approval_reply(&permissions, &ApprovalDecision::AllowThread),
        json!({ "permissions": { "network": { "enabled": true } }, "scope": "session" })
    );
    assert_eq!(
        approval_reply(&permissions, &ApprovalDecision::Deny),
        json!({ "permissions": {}, "scope": "turn" })
    );
    let elicitation = asking(Asked::Elicitation, Value::Null);
    assert_eq!(
        approval_reply(&elicitation, &ApprovalDecision::AllowOnce),
        json!({ "action": "accept", "content": {} })
    );
    assert_eq!(
        approval_reply(&elicitation, &ApprovalDecision::Cancel),
        json!({ "action": "cancel" })
    );
    assert_eq!(
        approval_reply(&elicitation, &ApprovalDecision::Deny),
        json!({ "action": "decline" })
    );
}

#[test]
fn a_command_rule_prefers_codexs_proposed_amendment() {
    let mut params = wire::CommandExecutionRequestApprovalParams {
        command: Some("/bin/zsh -lc 'python3 -c 1'".into()),
        ..Default::default()
    };
    assert_eq!(
        command_rule(&params).as_deref(),
        Some("Shell(/bin/zsh -lc 'python3 -c 1')")
    );
    params.proposed_execpolicy_amendment = Some(vec!["python3".into(), "-c".into(), "1".into()]);
    assert_eq!(
        command_rule(&params).as_deref(),
        Some("Shell(python3 -c 1)")
    );
    params.proposed_execpolicy_amendment = None;
    params.command = Some("  ".into());
    assert_eq!(command_rule(&params), None);
}

#[test]
fn limits_are_named_by_how_long_their_window_is() {
    let snapshot = wire::RateLimitSnapshot {
        limit_id: Some("codex".into()),
        primary: Some(wire::RateLimitWindow {
            resets_at: Some(10),
            used_percent: 130,
            window_duration_mins: Some(300),
        }),
        secondary: Some(wire::RateLimitWindow {
            resets_at: None,
            used_percent: 20,
            window_duration_mins: Some(43_200),
        }),
        ..Default::default()
    };
    let windows = limit_windows(&snapshot);
    assert_eq!(windows[0].id, "codex/primary");
    assert_eq!(windows[0].kind, KIND_SESSION);
    assert_eq!(windows[0].used_percent, 100.0);
    assert_eq!(windows[0].window_seconds, Some(18_000));
    assert_eq!(windows[1].kind, KIND_MONTHLY);
    assert_eq!(reset_of(Some(&snapshot)), Some(10_000));
}

#[test]
fn answers_are_keyed_by_codexs_question_ids() {
    let ids = HashMap::from([("Pick one?".to_owned(), "q1".to_owned())]);
    assert_eq!(
        answer_map(&ids, &json!({ "Pick one?": "Yes" })).unwrap(),
        json!({ "answers": { "q1": { "answers": ["Yes"] } } })
    );
    assert_eq!(
        answer_map(&ids, &json!({ "q1": ["A", "B"] })).unwrap(),
        json!({ "answers": { "q1": { "answers": ["A", "B"] } } })
    );
    assert!(answer_map(&ids, &json!({ "Something else?": "x" })).is_err());
    assert!(answer_map(&ids, &json!("x")).is_err());
    assert_eq!(
        answer_map(&ids, &Value::Null).unwrap(),
        json!({"answers":{}})
    );
}

#[test]
fn a_question_becomes_an_input_request_and_its_answer_replies() {
    let mut state = State::new(ThreadId::from("thread"), None, false);
    started_turn(&mut state);
    let effects = state.on_message(
        &json!({
            "id": 4,
            "method": "item/tool/requestUserInput",
            "params": {
                "isBlocking": true,
                "itemId": "call",
                "threadId": "main",
                "turnId": "n1",
                "questions": [{ "header": "", "id": "q1", "question": "Which?", "options": [{ "label": "A", "description": "first" }] }]
            }
        }),
        2,
    );
    let request = items(&effects)
        .into_iter()
        .find_map(|item| match item.body {
            ItemBody::InputRequest {
                request_id,
                questions,
                ..
            } => {
                assert_eq!(questions[0].header.as_deref(), Some("Q1"));
                assert_eq!(
                    questions[0].options[0].description.as_deref(),
                    Some("first")
                );
                Some(request_id)
            }
            _ => None,
        })
        .unwrap();
    let answered = state
        .answer(
            &request,
            RequestAnswer::Input(json!({ "Which?": "A" })),
            "ana",
            3,
        )
        .unwrap();
    assert!(answered.contains(&Effect::Reply {
        id: json!(4),
        result: json!({ "answers": { "q1": { "answers": ["A"] } } })
    }));
}

#[test]
fn an_unknown_server_request_is_refused_and_a_dynamic_tool_fails() {
    let mut state = State::new(ThreadId::from("thread"), None, false);
    started_turn(&mut state);
    let refused = state.on_message(
        &json!({ "id": 9, "method": "attestation/generate", "params": {} }),
        2,
    );
    assert!(matches!(&refused[0], Effect::ReplyError { id, .. } if *id == json!(9)));
    let tool = state.on_message(
        &json!({ "id": 10, "method": "item/tool/call", "params": {} }),
        2,
    );
    assert_eq!(
        tool,
        vec![Effect::Reply {
            id: json!(10),
            result: json!({ "contentItems": [], "success": false })
        }]
    );
}

#[test]
fn a_subagents_items_sit_under_its_spawn_and_its_end_settles_it() {
    let mut state = State::new(ThreadId::from("thread"), None, false);
    started_turn(&mut state);
    let spawn = json!({
        "type": "collabAgentToolCall",
        "id": "spawn-1",
        "tool": "spawnAgent",
        "prompt": "Look around\nmore",
        "receiverThreadIds": ["child"],
        "senderThreadId": "main",
        "agentsStates": {},
        "status": "completed"
    });
    let spawned = items(&state.on_message(
        &json!({ "method": "item/completed", "params": { "threadId": "main", "turnId": "n", "item": spawn } }),
        2,
    ));
    let subagent = spawned.last().unwrap().clone();
    assert!(matches!(subagent.body, ItemBody::Subagent { .. }));
    assert_eq!(subagent.title.as_deref(), Some("Look around"));
    assert_eq!(subagent.status, ItemStatus::Running);
    let child = items(&state.on_message(
        &json!({ "method": "item/started", "params": { "threadId": "child", "turnId": "c", "item": {
            "type": "commandExecution", "id": "cmd", "command": "ls", "commandActions": [], "cwd": "/w", "status": "inProgress"
        } } }),
        3,
    ));
    assert_eq!(child[0].parent_id.as_ref(), Some(&subagent.id));
    state.on_message(
        &json!({ "method": "item/completed", "params": { "threadId": "child", "turnId": "c", "item": {
            "type": "agentMessage", "id": "m", "text": "found it"
        } } }),
        4,
    );
    let ended = items(&state.on_message(
        &json!({ "method": "turn/completed", "params": { "threadId": "child", "turn": { "id": "c", "items": [], "status": "completed" } } }),
        5,
    ));
    assert_eq!(ended[0].status, ItemStatus::Completed);
    assert!(
        matches!(&ended[0].body, ItemBody::Subagent { result: Some(said), .. } if said == "found it")
    );
    assert!(state.book.turn_open().is_some());
}

#[test]
fn an_item_codex_added_later_still_shows_as_a_tool_row() {
    let mut state = State::new(ThreadId::from("thread"), None, false);
    started_turn(&mut state);
    let shown = items(&state.on_message(
        &json!({ "method": "item/completed", "params": { "threadId": "main", "turnId": "n", "item": {
            "type": "somethingNew", "id": "x1", "detail": 3
        } } }),
        2,
    ));
    match &shown.last().unwrap().body {
        ItemBody::Tool { name, input, .. } => {
            assert_eq!(name, "somethingNew");
            assert_eq!(input["detail"], 3);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_thread_grant_answers_the_same_command_without_a_card() {
    let mut state = State::new(ThreadId::from("thread"), None, false);
    started_turn(&mut state);
    let ask = json!({ "id": 1, "method": "item/commandExecution/requestApproval", "params": {
        "itemId": "c1", "threadId": "main", "turnId": "n", "startedAtMs": 1, "command": "make test"
    } });
    let gate = state.on_message(&ask, 2);
    let Effect::Gate { native, .. } = &gate[0] else {
        panic!("{gate:?}");
    };
    let card = state.gate_result(native, GateVerdict::Ask, 3);
    let request = items(&card)
        .into_iter()
        .find_map(|item| item.body.request_id().cloned())
        .unwrap();
    state
        .answer(
            &request,
            RequestAnswer::Approval(ApprovalDecision::AllowThread),
            "ana",
            4,
        )
        .unwrap();
    let again = state.on_message(
        &json!({ "id": 2, "method": "item/commandExecution/requestApproval", "params": {
            "itemId": "c2", "threadId": "main", "turnId": "n", "startedAtMs": 5, "command": "make test"
        } }),
        5,
    );
    // The guard looks first, whatever was granted.
    let Effect::Gate {
        native,
        granted: true,
        ..
    } = &again[0]
    else {
        panic!("{again:?}");
    };
    let passed = state.gate_result(native, GateVerdict::Allow, 6);
    assert!(items(&passed).is_empty());
    assert!(
        matches!(&passed[..], [Effect::Reply { id, result }] if *id == json!(2) && result["decision"] == "accept"),
        "{passed:?}"
    );
}

#[test]
fn file_changes_count_their_lines_by_kind() {
    let body = file_change_body(&[
        wire::FileUpdateChange {
            diff: "one\ntwo\n".into(),
            kind: wire::PatchChangeKind::Add,
            path: "/w/a.txt".into(),
        },
        wire::FileUpdateChange {
            diff: "--- a\n+++ b\n@@ -1 +1 @@\n-x\n+y\n+z\n".into(),
            kind: wire::PatchChangeKind::Update {
                move_path: Some("/w/c.txt".into()),
            },
            path: "/w/b.txt".into(),
        },
    ]);
    match body {
        ItemBody::FileChange {
            path,
            changes,
            additions,
            deletions,
            ..
        } => {
            assert_eq!(path, "/w/a.txt");
            assert_eq!(additions, Some(4));
            assert_eq!(deletions, Some(1));
            assert_eq!(changes[1].kind, FileChangeKind::Move);
            assert_eq!(changes[1].move_to.as_deref(), Some("/w/c.txt"));
        }
        other => panic!("{other:?}"),
    }
}

fn effect_outputs(effects: &[Effect]) -> Vec<EngineOutput> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Out(output) => Some(output.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_plan_keeps_its_turn_open_until_answered_and_a_stop_then_ends_it() {
    let mut state = State::new(ThreadId::from("thread"), None, true);
    started_turn(&mut state);
    state.turn_started("n1");
    let plan = state.on_message(
        &json!({
            "method": "item/completed",
            "params": {
                "threadId": "main",
                "turnId": "n1",
                "item": { "id": "p1", "type": "plan", "text": "## Plan\n\n1. Do it.\n" },
            },
        }),
        2,
    );
    assert!(items(&plan)
        .iter()
        .any(|item| item.kind() == "proposed_plan" && item.status == ItemStatus::Waiting));
    let ended = state.on_message(
        &json!({
            "method": "turn/completed",
            "params": {
                "threadId": "main",
                "turn": { "id": "n1", "status": "completed", "items": [], "error": null },
            },
        }),
        3,
    );
    let ended = effect_outputs(&ended);
    assert!(!ended
        .iter()
        .any(|output| matches!(output, EngineOutput::Terminal(_))));
    assert!(ended.iter().any(|output| matches!(
        output,
        EngineOutput::TurnUpdated(record) if record.status == TurnStatus::Waiting
    )));
    assert!(state.between());
    assert_eq!(state.book.turn_open(), Some(&TurnId::from("t1")));
    assert_eq!(state.native_turn(), None);
    state.book.set_stop(Stop::Interrupt);
    let stopped = state.end_held(4);
    assert!(stopped.iter().any(|output| matches!(
        output,
        EngineOutput::Terminal(terminal) if terminal.outcome == TerminalOutcome::Interrupted
    )));
    assert!(stopped.iter().any(|output| matches!(
        output,
        EngineOutput::ItemUpserted(item)
            if item.kind() == "proposed_plan" && item.status == ItemStatus::Cancelled
    )));
    assert_eq!(state.book.turn_open(), None);
}

#[test]
fn a_changed_patch_cannot_receive_the_previous_approval() {
    let mut state = State::new(ThreadId::from("thread"), None, false);
    started_turn(&mut state);
    let body = file_change_body(&[wire::FileUpdateChange {
        path: "/p/one".into(),
        kind: wire::PatchChangeKind::Add,
        diff: "first".into(),
    }]);
    let (id, _) = state.book.turn.as_mut().unwrap().store.begin(
        body,
        Some(NativeRef::Strong("patch".into())),
        None,
        2,
    );
    let ask = state.on_request(
        &json!(5),
        wire::server_request::ITEM_FILE_CHANGE_REQUEST_APPROVAL,
        &json!({"itemId":"patch"}),
        3,
    );
    assert!(matches!(&ask[..], [Effect::Gate { .. }]));
    let waiting = state.gate_result("5", GateVerdict::Ask, 4);
    let request = items(&waiting)
        .into_iter()
        .find_map(|item| match item.body {
            ItemBody::ApprovalRequest {
                request_id,
                action: Some(ApprovalAction::FileChange { .. }),
                ..
            } => Some(request_id),
            _ => None,
        })
        .unwrap();
    state
        .book
        .turn
        .as_mut()
        .unwrap()
        .store
        .update(&id, 5, |item| {
            if let ItemBody::FileChange { changes, .. } = &mut item.body {
                changes[0].diff = Some("second".into());
            }
        });
    assert!(state
        .answer(
            &request,
            RequestAnswer::Approval(ApprovalDecision::AllowOnce),
            "ana",
            6
        )
        .is_err());
    let deny = state
        .answer(
            &request,
            RequestAnswer::Approval(ApprovalDecision::Deny),
            "ana",
            7,
        )
        .unwrap();
    assert!(deny
        .iter()
        .any(|effect| matches!(effect,Effect::Reply{result,..} if result["decision"]=="decline")));
}

#[test]
fn a_command_that_only_looks_says_at_what() {
    let actions = |value: Value| serde_json::from_value::<Vec<wire::CommandAction>>(value).unwrap();
    let read = |name: &str| json!({ "type": "read", "command": "cat", "name": name, "path": format!("/w/{name}") });
    assert_eq!(
        looked_at(&actions(json!([read("cart.ts")]))).as_deref(),
        Some("Read cart.ts")
    );
    assert_eq!(
        looked_at(&actions(json!([
            { "type": "search", "command": "rg", "query": "total", "path": "src/cart" },
            { "type": "listFiles", "command": "ls", "path": null },
            read("a.ts"),
        ])))
        .as_deref(),
        Some("Searched total in cart, Listed files and 1 more")
    );
    assert_eq!(
        looked_at(&actions(
            json!([read("a.ts"), { "type": "unknown", "command": "rm a.ts" }])
        )),
        None
    );
    assert_eq!(looked_at(&[]), None);
}

fn running(plan_mode: bool) -> State {
    let mut state = State::new(ThreadId::from("thread"), None, plan_mode);
    started_turn(&mut state);
    state.turn_started("n1");
    state
}

fn tell(state: &mut State, method: &str, params: Value, now: i64) -> Vec<Effect> {
    state.on_message(&json!({ "method": method, "params": params }), now)
}

fn step(state: &mut State, method: &str, item: Value, now: i64) -> Vec<Effect> {
    tell(
        state,
        method,
        json!({ "threadId": "main", "turnId": "n1", "item": item }),
        now,
    )
}

fn end(state: &mut State, status: &str, error: Value, now: i64) -> Vec<Effect> {
    tell(
        state,
        "turn/completed",
        json!({ "threadId": "main", "turn": { "id": "n1", "status": status, "items": [], "error": error } }),
        now,
    )
}

fn command(status: &str) -> Value {
    json!({
        "type": "commandExecution", "id": "c1", "command": "sleep 9", "commandActions": [],
        "cwd": "/w", "status": status, "processId": "p1"
    })
}

fn place_of(effects: &[Effect], wanted: impl Fn(&EngineOutput) -> bool) -> Option<usize> {
    effects
        .iter()
        .position(|effect| matches!(effect, Effect::Out(output) if wanted(output)))
}

fn is_end(output: &EngineOutput) -> bool {
    matches!(output, EngineOutput::Terminal(_))
}

#[test]
fn each_part_of_the_reasoning_is_a_step() {
    let mut state = running(false);
    for (index, words) in [(0, "First"), (1, "Second")] {
        tell(
            &mut state,
            "item/reasoning/summaryTextDelta",
            json!({ "threadId": "main", "turnId": "n1", "itemId": "r", "summaryIndex": index, "delta": words }),
            2,
        );
    }
    let done = items(&step(
        &mut state,
        "item/completed",
        json!({ "type": "reasoning", "id": "r", "summary": ["First.", "Second.", " "], "content": [] }),
        3,
    ));
    let said: Vec<(&str, ItemStatus)> = done
        .iter()
        .filter_map(|item| match &item.body {
            ItemBody::Reasoning { text, .. } => Some((text.as_str(), item.status)),
            _ => None,
        })
        .collect();
    assert_eq!(
        said,
        [
            ("First.", ItemStatus::Completed),
            ("Second.", ItemStatus::Completed)
        ]
    );
}

#[test]
fn a_command_that_goes_on_outlives_its_turn() {
    let mut state = running(false);
    step(&mut state, "item/started", command("inProgress"), 2);
    let ended = end(&mut state, "completed", Value::Null, 3);
    let told = place_of(&ended, |output| {
        matches!(output, EngineOutput::BackgroundWork { pending: 1 })
    });
    assert!(told.unwrap() < place_of(&ended, is_end).unwrap());
    let Some(Effect::CheckCommands { items: asked }) = ended.last() else {
        panic!("{ended:?}");
    };
    let live = HashSet::from(["p1".to_owned()]);
    assert!(state.settle_exited(asked, &live, 4).is_empty());
    assert_eq!(state.background_pending(), 1);
    let late = step(&mut state, "item/completed", command("completed"), 5);
    let done = items(&late);
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].turn_id, TurnId::from("t1"));
    assert_eq!(done[0].status, ItemStatus::Completed);
    assert!(late.contains(&Effect::Out(EngineOutput::BackgroundWork { pending: 0 })));
    assert_eq!(state.book.turn_open(), None);
}

#[test]
fn a_stop_is_for_the_commands_of_its_own_turn() {
    let mut state = running(false);
    step(&mut state, "item/started", command("inProgress"), 2);
    assert_eq!(state.running_commands(), ["p1"]);
    end(&mut state, "completed", Value::Null, 3);
    assert!(state.running_commands().is_empty());
}

#[test]
fn a_command_codex_no_longer_runs_is_not_left_open() {
    let mut state = running(false);
    step(&mut state, "item/started", command("inProgress"), 2);
    let ended = end(&mut state, "completed", Value::Null, 3);
    let Some(Effect::CheckCommands { items: asked }) = ended.last() else {
        panic!("{ended:?}");
    };
    let out = state.settle_exited(asked, &HashSet::new(), 4);
    assert!(
        matches!(&out[0], EngineOutput::ItemUpserted(item) if item.status == ItemStatus::Cancelled)
    );
    assert_eq!(out[1], EngineOutput::BackgroundWork { pending: 0 });
}

#[test]
fn a_helper_known_only_by_its_activity_has_a_row_and_outlives_the_turn() {
    let mut state = running(false);
    let begun = items(&step(
        &mut state,
        "item/started",
        json!({ "type": "subAgentActivity", "id": "a", "agentPath": "scout", "agentThreadId": "child", "kind": "started" }),
        2,
    ));
    let row = begun.last().unwrap().clone();
    assert!(matches!(row.body, ItemBody::Subagent { .. }));
    assert_eq!(row.title.as_deref(), Some("scout"));
    tell(
        &mut state,
        "turn/started",
        json!({ "threadId": "child", "turn": { "id": "c", "items": [], "status": "inProgress" } }),
        2,
    );
    assert_eq!(state.helper_turns(), [("child".to_owned(), "c".to_owned())]);
    let ended = end(&mut state, "completed", Value::Null, 3);
    assert!(items(&ended).iter().all(|item| item.id != row.id));
    let last = tell(
        &mut state,
        "item/completed",
        json!({ "threadId": "child", "turnId": "c", "item": { "type": "agentMessage", "id": "m", "text": "found it" } }),
        4,
    );
    assert!(last.is_empty());
    let done = tell(
        &mut state,
        "turn/completed",
        json!({ "threadId": "child", "turn": { "id": "c", "items": [], "status": "completed" } }),
        5,
    );
    let told = items(&done);
    let told = told.last().unwrap();
    assert_eq!((&told.id, told.status), (&row.id, ItemStatus::Completed));
    assert!(
        matches!(&told.body, ItemBody::Subagent { result: Some(said), .. } if said == "found it")
    );
    assert!(done.contains(&Effect::Out(EngineOutput::BackgroundWork { pending: 0 })));
}

#[test]
fn a_stop_ends_what_the_turn_started() {
    let mut state = running(false);
    let id = items(&step(&mut state, "item/started", command("inProgress"), 2))[0]
        .id
        .clone();
    state.book.set_stop(Stop::Interrupt);
    let ended = end(&mut state, "interrupted", Value::Null, 3);
    assert!(items(&ended)
        .iter()
        .any(|item| item.id == id && item.status == ItemStatus::Interrupted));
    assert_eq!(state.background_pending(), 0);
}

#[test]
fn tries_share_one_row_and_a_cut_off_answer_goes() {
    let mut state = running(false);
    let answer = |id: &str, text: &str| json!({ "type": "agentMessage", "id": id, "text": text, "phase": "final_answer" });
    let delta = |id: &str, text: &str| json!({ "threadId": "main", "turnId": "n1", "itemId": id, "delta": text });
    step(&mut state, "item/started", answer("m1", ""), 2);
    tell(&mut state, "item/agentMessage/delta", delta("m1", "Hal"), 2);
    let mut rows = Vec::new();
    for words in ["Reconnecting... 1/5", "Reconnecting... 2/5"] {
        rows.extend(items(&tell(
            &mut state,
            "error",
            json!({ "threadId": "main", "turnId": "n1", "willRetry": true, "error": { "message": words } }),
            3,
        )));
    }
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].id, rows[1].id);
    assert!(matches!(
        &rows[1].body,
        ItemBody::Error { retry: Some(retry), .. } if retry.attempt == 2 && retry.max_attempts == Some(5)
    ));
    let on = items(&tell(
        &mut state,
        "item/agentMessage/delta",
        delta("m2", "Hallo"),
        4,
    ));
    assert!(on
        .iter()
        .any(|item| item.id == rows[0].id && item.status == ItemStatus::Completed));
    let done = items(&step(
        &mut state,
        "item/completed",
        answer("m2", "Hallo"),
        5,
    ));
    assert!(done.iter().any(|item| {
        item.status == ItemStatus::Cancelled
            && matches!(&item.body, ItemBody::AssistantMessage { text, .. } if text.is_empty())
    }));
}

#[test]
fn an_overloaded_codex_is_asked_again_in_the_same_turn() {
    let mut state = running(false);
    let busy = json!({ "message": "Busy", "codexErrorInfo": "serverOverloaded" });
    let ended = end(&mut state, "failed", busy.clone(), 3);
    assert!(place_of(&ended, is_end).is_none());
    assert!(ended.contains(&Effect::Again {
        turn: TurnId::from("t1"),
        attempt: 1,
        after_ms: 2_000
    }));
    assert_eq!(state.book.turn_open(), Some(&TurnId::from("t1")));
    assert_eq!(state.native_turn(), None);
    assert!(state.between());
    assert_eq!(state.take_again(&TurnId::from("t1"), 2), None);
    assert_eq!(state.take_again(&TurnId::from("t1"), 1), Some(false));
    assert_eq!(state.take_again(&TurnId::from("t1"), 1), None);
    state.turn_started("n1");
    for now in 4..8 {
        assert!(place_of(&end(&mut state, "failed", busy.clone(), now), is_end).is_none());
    }
    assert!(place_of(&end(&mut state, "failed", busy, 9), is_end).is_some());
}

#[test]
fn a_steer_waits_until_codex_has_it() {
    let mut state = running(false);
    let status = |outputs: &[EngineOutput]| {
        outputs.iter().rev().find_map(|output| match output {
            EngineOutput::SteerUpdated { status, .. } => Some(*status),
            _ => None,
        })
    };
    let heard = |id: &str, client: &str| {
        json!({
            "type": "userMessage", "id": id, "clientId": client,
            "content": [{ "type": "text", "text": "x" }]
        })
    };
    let sent = state.steered("and this", &[], "ana", "s1", 2);
    assert_eq!(status(&sent), Some(SteerStatus::Pending));
    let got = effect_outputs(&step(&mut state, "item/completed", heard("u1", "s1"), 3));
    assert_eq!(status(&got), Some(SteerStatus::Completed));
    step(&mut state, "item/completed", heard("u2", "s2"), 4);
    let known = state.steered("early", &[], "ana", "s2", 5);
    assert_eq!(status(&known), Some(SteerStatus::Completed));
    state.steered("late", &[], "ana", "s3", 6);
    state.book.set_stop(Stop::Interrupt);
    let ended = effect_outputs(&end(&mut state, "interrupted", Value::Null, 7));
    assert_eq!(status(&ended), Some(SteerStatus::Cancelled));
}

#[test]
fn a_picture_sent_while_it_works_is_shown_with_the_message() {
    let mut state = running(false);
    let picture = Attachment {
        name: "shot.png".into(),
        mime: Some("image/png".into()),
        path: None,
        data: None,
    };
    let sent = state.steered("Like this", &[picture.clone()], "ana", "u1", 1);
    assert!(sent
        .iter()
        .filter_map(EngineOutput::item)
        .any(|item| matches!(
            &item.body,
            ItemBody::UserMessage { attachments, .. } if *attachments == [picture.clone()]
        )));
}

#[test]
fn a_prompt_codex_never_took_is_told() {
    let dropped = |effects: &[Effect]| {
        effects.iter().find_map(|effect| match effect {
            Effect::Out(EngineOutput::Terminal(terminal)) => Some(terminal.prompt_dropped),
            _ => None,
        })
    };
    let mut state = running(false);
    state.book.set_stop(Stop::Interrupt);
    let ended = end(&mut state, "interrupted", Value::Null, 2);
    assert_eq!(dropped(&ended), Some(true));
    let mut state = running(false);
    step(&mut state, "item/started", command("inProgress"), 2);
    state.book.set_stop(Stop::Interrupt);
    let ended = end(&mut state, "interrupted", Value::Null, 3);
    assert_eq!(dropped(&ended), Some(false));
}

#[test]
fn a_question_codex_does_not_wait_for_is_answered_with_a_message() {
    let ask = json!({
        "type": "agentMessage", "id": "q", "text": "", "delivery": "async",
        "questions": [{ "title": "Which color?", "options": ["Red", "Blue"] }]
    });
    let mut state = running(false);
    let asked = step(&mut state, "item/completed", ask.clone(), 2);
    assert!(place_of(&asked, |output| matches!(
        output,
        EngineOutput::TurnUpdated(_)
    ))
    .is_none());
    let request = items(&asked)[0].body.request_id().cloned().unwrap();
    let answered = state
        .answer(
            &request,
            RequestAnswer::Input(json!({ "Which color?": "Blue" })),
            "ana",
            3,
        )
        .unwrap();
    assert!(answered.contains(&Effect::Steer {
        text: "Which color?\nBlue".into()
    }));
    let mut state = running(false);
    step(&mut state, "item/completed", ask, 2);
    let ended = items(&end(&mut state, "completed", Value::Null, 3));
    assert!(ended
        .iter()
        .any(|item| item.kind() == "input_request" && item.status == ItemStatus::Cancelled));
    assert!(ended.iter().any(|item| matches!(
        &item.body,
        ItemBody::AssistantMessage { text, .. } if text.contains("Which color?")
    )));
}

#[test]
fn a_turn_codex_starts_itself_goes_on_in_the_last_one() {
    let mut state = running(false);
    end(&mut state, "completed", Value::Null, 2);
    let stale = step(
        &mut state,
        "item/completed",
        json!({ "type": "agentMessage", "id": "old", "text": "late" }),
        3,
    );
    assert!(stale.is_empty());
    assert_eq!(state.book.turn_open(), None);
    tell(
        &mut state,
        "turn/started",
        json!({ "threadId": "main", "turn": { "id": "n2", "items": [], "status": "inProgress" } }),
        4,
    );
    assert_eq!(state.book.turn_open(), Some(&TurnId::from("t1+1")));
    assert_eq!(state.native_turn(), Some("n2"));
}

#[test]
fn a_turn_counts_all_of_its_calls() {
    let mut state = running(false);
    let usage = |total: i64, last: i64| {
        let used = |count: i64| {
            json!({
                "inputTokens": count, "cachedInputTokens": 0, "outputTokens": 0,
                "reasoningOutputTokens": 0, "totalTokens": count
            })
        };
        json!({ "threadId": "main", "turnId": "n1", "tokenUsage": { "total": used(total), "last": used(last) } })
    };
    tell(&mut state, "thread/tokenUsage/updated", usage(110, 10), 2);
    tell(&mut state, "thread/tokenUsage/updated", usage(140, 30), 3);
    let ended = effect_outputs(&end(&mut state, "completed", Value::Null, 4));
    let usage = ended
        .iter()
        .find_map(|output| match output {
            EngineOutput::TurnUpdated(record) => record.usage,
            _ => None,
        })
        .unwrap();
    assert_eq!((usage.input_uncached, usage.total), (40, 40));
    assert_eq!(usage.context_used, Some(30));
}

#[test]
fn mcp_tools_have_their_full_name_and_a_refused_command_is_cancelled() {
    let mut state = running(false);
    let tool = items(&step(
        &mut state,
        "item/completed",
        json!({
            "type": "mcpToolCall", "id": "t", "server": "docs", "tool": "find", "status": "completed",
            "arguments": {}, "result": { "content": [{ "type": "text", "text": "hi" }] }
        }),
        2,
    ));
    assert!(tool.iter().any(|item| matches!(
        &item.body,
        ItemBody::Tool { name, server, output, .. }
            if name == "mcp__docs__find"
                && server.as_deref() == Some("docs")
                && *output == Some(json!({ "content": "hi" }))
    )));
    let refused = items(&step(&mut state, "item/completed", command("declined"), 3));
    assert_eq!(refused.last().unwrap().status, ItemStatus::Cancelled);
}

#[test]
fn a_plan_outside_plan_mode_is_an_answer() {
    let mut state = running(false);
    let told = items(&step(
        &mut state,
        "item/completed",
        json!({ "type": "plan", "id": "p", "text": "1. Do it" }),
        2,
    ));
    assert_eq!(told[0].kind(), "assistant_message");
}

#[test]
fn a_config_warning_is_kept_for_the_first_turn_and_said_once() {
    let mut state = State::new(ThreadId::from("thread"), None, false);
    let warning = json!({ "summary": "Bad key", "details": null });
    assert!(tell(&mut state, "configWarning", warning.clone(), 1).is_empty());
    let input = TurnInput {
        turn: TurnId::from("t1"),
        text: "hi".into(),
        attachments: vec![],
        sender: "ana".into(),
        intent: InputIntent::TurnStart,
    };
    let begun = state.begin_turn(&input, 2);
    assert!(begun.iter().any(|output| matches!(
        output,
        EngineOutput::ItemUpserted(item)
            if matches!(&item.body, ItemBody::Notice { message, .. } if message == "Bad key")
    )));
    assert!(tell(&mut state, "configWarning", warning, 3).is_empty());
}

#[test]
fn a_step_the_guard_holds_is_answered_once_by_the_person() {
    let mut state = State::new(ThreadId::from("thread"), None, false);
    started_turn(&mut state);
    state.watch_steps();
    let input = json!({ "command": "git reset --hard", "cwd": "/w" });
    let ask = state.step_seen("i1", "Bash", input.clone());
    assert_eq!(ask.input["command"], "git reset --hard");
    let out = state
        .hold_step("i1", &input, "It loses work.".into(), 1)
        .unwrap();
    let request = out
        .iter()
        .filter_map(EngineOutput::item)
        .find_map(|item| match &item.body {
            ItemBody::ApprovalRequest {
                request_id,
                options,
                reason,
                ..
            } => {
                assert_eq!(*options, once_only_options());
                assert_eq!(reason.as_deref(), Some("It loses work."));
                Some(request_id.clone())
            }
            _ => None,
        })
        .unwrap();
    let always = RequestAnswer::Approval(ApprovalDecision::AllowAlways);
    let effects = state.answer(&request, always, "ana", 2).unwrap();
    assert!(effects.contains(&Effect::Step {
        step: "i1".into(),
        no: None,
        stop: false
    }));
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::Granted(_))));
    // Codex may ask about the same command itself. More than that is asked again, and so is the next one.
    let method = wire::server_request::ITEM_COMMAND_EXECUTION_REQUEST_APPROVAL;
    let asks = |state: &mut State, id: i32, more: Value| {
        let mut params = json!({ "itemId": "i1", "threadId": "n", "turnId": "n1", "startedAtMs": 1,
            "command": "git reset --hard", "cwd": "/w" });
        params
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let effects = state.on_request(&json!(id), method, &params, 3);
        matches!(effects.as_slice(), [Effect::Reply { .. }])
    };
    assert!(asks(&mut state, 1, json!({})));
    assert!(!asks(&mut state, 2, json!({})));
    state.watched.allowed.insert("i1".into());
    assert!(!asks(
        &mut state,
        3,
        json!({ "reason": "outside the sandbox" })
    ));
}
