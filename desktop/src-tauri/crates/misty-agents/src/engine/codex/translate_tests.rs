use super::*;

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
    assert!(state.turn_open().is_some());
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
    assert_eq!(
        again,
        vec![Effect::Reply {
            id: json!(2),
            result: json!({ "decision": "acceptForSession" })
        }]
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
    assert!(state.holds_plan());
    assert_eq!(state.turn_open(), Some(&TurnId::from("t1")));
    assert_eq!(state.native_turn(), None);
    state.set_stop(Stop::Interrupt);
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
    assert_eq!(state.turn_open(), None);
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
    let (id, _) = state.turn.as_mut().unwrap().store.begin(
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
    state.turn.as_mut().unwrap().store.update(&id, 5, |item| {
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
