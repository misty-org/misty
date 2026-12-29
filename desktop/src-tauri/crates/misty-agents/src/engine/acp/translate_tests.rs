use super::*;
use crate::engine::engine::AcpFlavor;

fn state(flavor: AcpFlavor) -> State {
    let mut state = State::new(
        EngineKind::Acp(flavor),
        Flavor(flavor),
        ThreadId::from("th"),
        None,
    );
    state.opened("main", None, None, None);
    state.begin_turn(
        &TurnInput {
            turn: TurnId::from("t1"),
            text: "hi".into(),
            attachments: vec![],
            sender: "ana".into(),
            intent: crate::engine::items::InputIntent::TurnStart,
        },
        1,
    );
    state
}

fn update(update: Value) -> Value {
    json!({ "sessionId": "main", "update": update })
}

fn outputs(effects: Vec<Effect>) -> Vec<EngineOutput> {
    effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Out(output) => Some(output),
            _ => None,
        })
        .collect()
}

fn writes(effects: &[Effect]) -> Vec<Value> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Write(line) => serde_json::from_str(line).ok(),
            _ => None,
        })
        .collect()
}

fn items(outputs: &[EngineOutput]) -> Vec<crate::engine::items::Item> {
    outputs
        .iter()
        .filter_map(|output| output.item().cloned())
        .collect()
}

fn permission(command: &str) -> Value {
    json!({
        "sessionId": "main",
        "options": [
            { "optionId": "always", "name": "Always", "kind": "allow_always" },
            { "optionId": "once", "name": "Yes", "kind": "allow_once" },
            { "optionId": "no", "name": "No", "kind": "reject_once" },
        ],
        "toolCall": {
            "toolCallId": "call-1",
            "kind": "execute",
            "title": format!("Execute `{command}`"),
            "rawInput": { "command": command },
        },
    })
}

fn card(state: &mut State, id: u64, command: &str) -> RequestId {
    let effects = state.on_agent_request(
        &json!(id),
        "session/request_permission",
        &permission(command),
        2,
    );
    let native = match &effects[0] {
        Effect::Gate { native, ask } => {
            assert_eq!(
                ask.rule.as_deref(),
                Some(format!("execute:{command}").as_str())
            );
            native.clone()
        }
        other => panic!("expected a gate ask, got {other:?}"),
    };
    let out = outputs(state.gate_result(&native, GateVerdict::Ask, 3));
    let card = items(&out)
        .into_iter()
        .find(|item| item.kind() == "approval_request")
        .unwrap();
    assert_eq!(card.status, ItemStatus::Waiting);
    assert!(out.iter().any(|output| matches!(
        output,
        EngineOutput::TurnUpdated(record) if record.status == TurnStatus::Waiting
    )));
    card.body.request_id().cloned().unwrap()
}

#[test]
fn allow_for_this_thread_answers_once_natively_and_passes_the_same_ask_again() {
    let mut state = state(AcpFlavor::Generic);
    let request = card(&mut state, 7, "make build");
    let effects = state
        .answer(
            &request,
            RequestAnswer::Approval(ApprovalDecision::AllowThread),
            "ana",
            4,
        )
        .unwrap();
    let sent = writes(&effects);
    assert_eq!(sent[0]["id"], 7);
    assert_eq!(sent[0]["result"]["outcome"]["optionId"], "once");
    let again = state.on_agent_request(
        &json!(8),
        "session/request_permission",
        &permission("make build"),
        5,
    );
    let sent = writes(&again);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["result"]["outcome"]["optionId"], "once");
    let other = state.on_agent_request(
        &json!(9),
        "session/request_permission",
        &permission("rm -rf x"),
        6,
    );
    assert!(matches!(other[0], Effect::Gate { .. }));
}

#[test]
fn always_hands_the_grant_to_misty_and_never_picks_the_engine_s_own_always() {
    let mut state = state(AcpFlavor::Grok);
    let request = card(&mut state, 1, "ls");
    let effects = state
        .answer(
            &request,
            RequestAnswer::Approval(ApprovalDecision::AllowAlways),
            "ana",
            4,
        )
        .unwrap();
    assert_eq!(writes(&effects)[0]["result"]["outcome"]["optionId"], "once");
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::Granted(grant) if grant.rule == "execute:ls")));
}

#[test]
fn deny_and_cancel_answer_as_the_engine_reads_them() {
    let mut state = state(AcpFlavor::Generic);
    let request = card(&mut state, 1, "ls");
    let effects = state
        .answer(
            &request,
            RequestAnswer::Approval(ApprovalDecision::DenyWithNote("no".into())),
            "ana",
            4,
        )
        .unwrap();
    assert_eq!(writes(&effects)[0]["result"]["outcome"]["optionId"], "no");
    let request = card(&mut state, 2, "pwd");
    let effects = state
        .answer(
            &request,
            RequestAnswer::Approval(ApprovalDecision::Cancel),
            "ana",
            5,
        )
        .unwrap();
    assert_eq!(
        writes(&effects)[0]["result"]["outcome"]["outcome"],
        "cancelled"
    );
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::CancelPrompt)));
    assert_eq!(state.stop(), Some(Stop::Cancel));
}

#[test]
fn a_card_waits_with_no_timeout_until_answered() {
    let mut state = state(AcpFlavor::Generic);
    let request = card(&mut state, 1, "ls");
    assert!(state.has_request(&request));
    assert!(!state.notice("still here", i64::MAX / 2).is_empty());
    assert!(state.has_request(&request));
}

#[test]
fn text_after_a_tool_starts_a_new_message() {
    let mut state = state(AcpFlavor::Generic);
    let mut all = Vec::new();
    all.extend(outputs(state.on_notification("session/update", &update(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "one" } })), 2)));
    all.extend(outputs(state.on_notification("session/update", &update(json!({ "sessionUpdate": "tool_call", "toolCallId": "c1", "title": "read", "kind": "read", "rawInput": { "path": "/a" } })), 3)));
    all.extend(outputs(state.on_notification("session/update", &update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "completed", "rawOutput": "body" })), 4)));
    all.extend(outputs(state.on_notification("session/update", &update(json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "two" } })), 5)));
    all.extend(state.prompt_ended(Ok(json!({ "stopReason": "end_turn" })), 6));
    let mut seen: Vec<crate::engine::items::Item> = Vec::new();
    for item in items(&all) {
        match seen.iter_mut().find(|kept| kept.id == item.id) {
            Some(kept) => *kept = item,
            None => seen.push(item),
        }
    }
    let texts: Vec<String> = seen
        .iter()
        .filter_map(|item| match &item.body {
            ItemBody::AssistantMessage { text, streaming } => {
                assert!(!streaming);
                Some(text.clone())
            }
            _ => None,
        })
        .collect();
    assert_eq!(texts, vec!["one", "two"]);
    assert!(seen.iter().all(|item| item.status.is_terminal()));
}

fn last_tool(out: &[EngineOutput]) -> (Option<String>, String, Value) {
    items(out)
        .into_iter()
        .rev()
        .find_map(|item| match item.body {
            ItemBody::Tool { name, input, .. } => Some((item.title, name, input)),
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_call_keeps_the_file_its_later_updates_name() {
    let mut state = state(AcpFlavor::Generic);
    let started = outputs(state.on_notification("session/update", &update(json!({ "sessionUpdate": "tool_call", "toolCallId": "c1", "title": "Read `src/cart.ts`", "kind": "read" })), 2));
    let (title, name, input) = last_tool(&started);
    assert_eq!(
        (title.as_deref(), name.as_str()),
        (Some("Read `src/cart.ts`"), "read")
    );
    assert!(input.is_null());
    let told = outputs(state.on_notification("session/update", &update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1", "rawInput": {}, "locations": [{ "path": "/w/src/cart.ts" }] })), 3));
    assert_eq!(last_tool(&told).2, json!({ "path": "/w/src/cart.ts" }));
    let done = outputs(state.on_notification("session/update", &update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "completed" })), 4));
    assert_eq!(last_tool(&done).2, json!({ "path": "/w/src/cart.ts" }));
}

#[test]
fn an_edit_told_only_as_a_diff_keeps_what_it_changed() {
    let mut state = state(AcpFlavor::Generic);
    let diff = json!([{ "type": "diff", "path": "/w/a.ts", "oldText": "one", "newText": "two" }]);
    let out = outputs(state.on_notification("session/update", &update(json!({ "sessionUpdate": "tool_call", "toolCallId": "c1", "title": "Edit a.ts", "kind": "edit", "content": diff })), 2));
    let (_, name, input) = last_tool(&out);
    assert_eq!(name, "edit");
    assert_eq!(
        input,
        json!({ "path": "/w/a.ts", "old_string": "one", "new_string": "two" })
    );
    let out = outputs(state.on_notification("session/update", &update(json!({ "sessionUpdate": "tool_call", "toolCallId": "c2", "title": "write", "rawInput": { "file_path": "/w/a.ts", "content": "x" }, "content": diff })), 3));
    assert_eq!(
        last_tool(&out).2,
        json!({ "file_path": "/w/a.ts", "content": "x" })
    );
}

#[test]
fn a_dead_process_settles_every_open_row_and_card() {
    let mut state = state(AcpFlavor::Generic);
    outputs(state.on_notification("session/update", &update(json!({ "sessionUpdate": "tool_call", "toolCallId": "c1", "title": "run", "kind": "execute" })), 2));
    card(&mut state, 3, "ls");
    let out = state.process_ended(9);
    let terminal = out
        .iter()
        .find_map(|output| match output {
            EngineOutput::Terminal(terminal) => Some(terminal.clone()),
            _ => None,
        })
        .unwrap();
    assert!(matches!(
        terminal.outcome,
        TerminalOutcome::Failed { ref failure } if failure.class == FailureClass::TransportError
    ));
    assert_eq!(terminal.disposition, Disposition::Broken);
    assert!(state.open_items().is_empty());
    assert!(state.turn_open().is_none());
}

#[test]
fn usage_reads_the_standard_field_and_grok_s_meta() {
    let standard = usage_of(&json!({ "usage": { "inputTokens": 100, "cachedReadTokens": 40, "outputTokens": 5, "thoughtTokens": 2 } })).unwrap();
    assert_eq!(standard.input_uncached, 60);
    assert_eq!(standard.input_cached, 40);
    assert_eq!(standard.reasoning, 2);
    assert_eq!(standard.total, 105);
    let grok = usage_of(&json!({ "_meta": { "usage": { "inputTokens": 32743, "cachedReadTokens": 22656, "cacheCreationTokens": 0, "outputTokens": 85, "reasoningTokens": 40 } } })).unwrap();
    assert_eq!(grok.total, 32743 + 85);
    assert!(usage_of(&json!({ "stopReason": "end_turn" })).is_none());
}

#[test]
fn a_rate_limit_error_is_a_usage_limit_failure() {
    let mut state = state(AcpFlavor::Generic);
    let out = state.prompt_ended(
        Err(rpc::RpcError::new(-32000, "Rate limit exceeded, try later")),
        3,
    );
    assert!(out.iter().any(|output| matches!(
        output,
        EngineOutput::Terminal(TurnTerminal { outcome: TerminalOutcome::Failed { failure }, .. })
            if failure.class == FailureClass::UsageLimit
    )));
}

#[test]
fn grok_questions_become_an_input_request_answered_by_label() {
    let mut state = state(AcpFlavor::Grok);
    let params = json!({ "sessionId": "main", "toolCallId": "q1", "questions": [
        { "question": "Which fruit?", "header": "Fruit", "options": [{ "label": "Pear" }, { "label": "Plum" }] }
    ]});
    let out = outputs(state.on_agent_request(&json!(5), "_x.ai/ask_user_question", &params, 2));
    let request = items(&out)
        .into_iter()
        .find(|item| item.kind() == "input_request")
        .unwrap();
    let request = request.body.request_id().cloned().unwrap();
    let effects = state
        .answer(
            &request,
            RequestAnswer::Input(json!({ "Which fruit?": "Plum" })),
            "ana",
            3,
        )
        .unwrap();
    let sent = writes(&effects);
    assert_eq!(sent[0]["result"]["outcome"], "accepted");
    assert_eq!(sent[0]["result"]["answers"]["Which fruit?"], "Plum");
}

#[test]
fn a_generic_agent_gets_no_vendor_extensions() {
    let mut state = state(AcpFlavor::Generic);
    let effects = state.on_agent_request(
        &json!(5),
        "_x.ai/ask_user_question",
        &json!({ "questions": [{ "question": "q" }] }),
        2,
    );
    assert_eq!(writes(&effects)[0]["error"]["code"], rpc::METHOD_NOT_FOUND);
    let effects = state.on_agent_request(
        &json!(6),
        "elicitation/create",
        &json!({ "mode": "form" }),
        2,
    );
    assert_eq!(writes(&effects)[0]["result"]["action"], "decline");
}

#[test]
fn grok_s_plan_is_a_card_approved_or_sent_back() {
    let mut state = state(AcpFlavor::Grok);
    let out = outputs(state.on_agent_request(
        &json!(4),
        "_x.ai/exit_plan_mode",
        &json!({ "sessionId": "main", "toolCallId": "p1", "planContent": "# Plan\n\nDo it." }),
        2,
    ));
    let plan = items(&out)
        .into_iter()
        .find(|item| item.kind() == "proposed_plan")
        .unwrap();
    let request = match &plan.body {
        ItemBody::ProposedPlan {
            plan_id,
            review: PlanReviewState::Waiting { request_id },
            markdown,
            ..
        } => {
            assert_eq!(plan_id, "grok/p1");
            assert!(markdown.contains("Do it."));
            request_id.clone()
        }
        other => panic!("{other:?}"),
    };
    let effects = state
        .answer(
            &request,
            RequestAnswer::Plan(PlanDecision::KeepPlanning {
                note: Some("Shorter".into()),
            }),
            "ana",
            3,
        )
        .unwrap();
    let sent = writes(&effects);
    assert_eq!(sent[0]["result"]["outcome"], "revise");
    assert_eq!(sent[0]["result"]["feedback"], "Shorter");
}

#[test]
fn grok_subagent_rows_nest_under_their_helper() {
    let mut state = state(AcpFlavor::Grok);
    let mut all = Vec::new();
    all.extend(outputs(state.on_notification("session/update", &update(json!({ "sessionUpdate": "tool_call", "toolCallId": "s1", "title": "spawn_subagent", "rawInput": { "prompt": "look around", "run_in_background": false } })), 2)));
    all.extend(outputs(state.on_notification("session/update", &json!({ "sessionId": "child", "update": { "sessionUpdate": "tool_call", "toolCallId": "k1", "title": "read" } }), 3)));
    all.extend(outputs(state.on_notification("session/update", &update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "s1", "status": "completed", "rawOutput": "found it" })), 4)));
    let seen = items(&all);
    let row = seen
        .iter()
        .find(|item| item.native.as_ref().is_some_and(|n| n.id() == "k1"))
        .unwrap();
    let helper = seen
        .iter()
        .find(|item| item.kind() == "tool" && item.native.as_ref().is_some_and(|n| n.id() == "s1"))
        .unwrap();
    assert_eq!(row.parent_id.as_ref(), Some(&helper.id));
    assert!(seen
        .iter()
        .any(|item| item.kind() == "subagent" && item.status == ItemStatus::Completed));
}

#[test]
fn history_replayed_while_loading_is_not_this_turn_s() {
    let mut state = state(AcpFlavor::Generic);
    state.set_loading(true);
    let out = outputs(state.on_notification(
        "session/update",
        &update(json!({ "sessionUpdate": "agent_message_chunk", "content": { "text": "old" } })),
        2,
    ));
    assert!(out.is_empty());
    state.set_loading(false);
    let out = outputs(state.on_notification(
        "session/update",
        &update(json!({ "sessionUpdate": "agent_message_chunk", "content": { "text": "new" } })),
        3,
    ));
    assert!(!out.is_empty());
}

fn write_params(path: &str) -> Value {
    json!({ "sessionId": "main", "path": path, "content": "pear" })
}

fn gate_of(effects: &[Effect]) -> (String, GateAsk) {
    match effects {
        [Effect::Gate { native, ask }] => (native.clone(), ask.clone()),
        other => panic!("expected one gate ask, got {other:?}"),
    }
}

#[test]
fn a_client_write_asks_the_gate_and_writes_only_once_allowed() {
    let mut state = state(AcpFlavor::Generic);
    let effects = state.on_fs_write(&json!(11), &write_params("/w/notes.txt"), false);
    let (native, ask) = gate_of(&effects);
    assert_eq!(ask.kind, RequestKind::FileChange);
    assert_eq!(ask.rule.as_deref(), Some("edit:/w/notes.txt"));
    let out = outputs(state.gate_result(&native, GateVerdict::Ask, 3));
    let card = items(&out)
        .into_iter()
        .find(|item| item.kind() == "approval_request")
        .unwrap();
    let request = card.body.request_id().cloned().unwrap();
    let effects = state
        .answer(
            &request,
            RequestAnswer::Approval(ApprovalDecision::AllowOnce),
            "ana",
            4,
        )
        .unwrap();
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::FsWrite { id, params } if *id == json!(11) && params["path"] == "/w/notes.txt"
    )));
    let again = state.on_fs_write(&json!(12), &write_params("/w/notes.txt"), false);
    assert!(matches!(again[0], Effect::Gate { .. }));
}

#[test]
fn a_client_write_denied_by_the_gate_or_the_person_is_an_error_and_writes_nothing() {
    let mut state = state(AcpFlavor::Generic);
    let (native, _) = gate_of(&state.on_fs_write(&json!(11), &write_params("/w/a.txt"), false));
    let effects = state.gate_result(
        &native,
        GateVerdict::Deny(client_policy::PLANNING.to_owned()),
        3,
    );
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::FsWrite { .. })));
    let sent = writes(&effects);
    assert_eq!(sent[0]["id"], 11);
    assert_eq!(sent[0]["error"]["message"], client_policy::PLANNING);

    let (native, _) = gate_of(&state.on_fs_write(&json!(12), &write_params("/w/b.txt"), false));
    let out = outputs(state.gate_result(&native, GateVerdict::Ask, 4));
    let request = items(&out)
        .into_iter()
        .find(|item| item.kind() == "approval_request")
        .and_then(|item| item.body.request_id().cloned())
        .unwrap();
    let effects = state
        .answer(
            &request,
            RequestAnswer::Approval(ApprovalDecision::DenyWithNote("Not there".into())),
            "ana",
            5,
        )
        .unwrap();
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::FsWrite { .. })));
    let sent = writes(&effects);
    assert_eq!(sent[0]["id"], 12);
    assert!(sent[0]["error"]["message"]
        .as_str()
        .unwrap()
        .contains("Not there"));
}

#[test]
fn a_write_the_person_just_allowed_or_granted_passes_and_full_access_writes_at_once() {
    let mut state = state(AcpFlavor::Generic);
    let edit = json!({
        "sessionId": "main",
        "options": [
            { "optionId": "once", "name": "Yes", "kind": "allow_once" },
            { "optionId": "no", "name": "No", "kind": "reject_once" },
        ],
        "toolCall": {
            "toolCallId": "call-2",
            "kind": "edit",
            "title": "Write notes.txt",
            "locations": [{ "path": "/w/notes.txt" }],
        },
    });
    let (native, _) =
        gate_of(&state.on_agent_request(&json!(5), "session/request_permission", &edit, 2));
    let allowed = writes(&state.gate_result(&native, GateVerdict::Allow, 3));
    assert_eq!(allowed[0]["result"]["outcome"]["optionId"], "once");
    let write = state.on_fs_write(&json!(6), &write_params("/w/notes.txt"), false);
    assert!(matches!(write[..], [Effect::FsWrite { .. }]));
    let second = state.on_fs_write(&json!(7), &write_params("/w/notes.txt"), false);
    let (native, _) = gate_of(&second);
    let out = outputs(state.gate_result(&native, GateVerdict::Ask, 4));
    let request = items(&out)
        .into_iter()
        .find(|item| item.kind() == "approval_request")
        .and_then(|item| item.body.request_id().cloned())
        .unwrap();
    state
        .answer(
            &request,
            RequestAnswer::Approval(ApprovalDecision::AllowThread),
            "ana",
            5,
        )
        .unwrap();
    let granted = state.on_fs_write(&json!(8), &write_params("/w/notes.txt"), false);
    assert!(matches!(granted[..], [Effect::FsWrite { .. }]));
    let elsewhere = state.on_fs_write(&json!(9), &write_params("/w/other.txt"), false);
    assert!(matches!(elsewhere[..], [Effect::Gate { .. }]));
    let full = state.on_fs_write(&json!(10), &write_params("/w/other.txt"), true);
    assert!(matches!(full[..], [Effect::FsWrite { .. }]));
}

#[test]
fn a_permission_ask_with_no_turn_is_answered_cancelled() {
    let mut state = State::new(
        EngineKind::Acp(AcpFlavor::Generic),
        Flavor(AcpFlavor::Generic),
        ThreadId::from("th"),
        None,
    );
    let sent = writes(&state.on_agent_request(
        &json!(3),
        "session/request_permission",
        &permission("ls"),
        1,
    ));
    assert_eq!(sent[0]["id"], 3);
    assert_eq!(sent[0]["result"]["outcome"]["outcome"], "cancelled");
}

#[test]
fn an_approved_grok_plan_marks_later_asks_as_after_the_plan() {
    let mut state = state(AcpFlavor::Grok);
    let (native, ask) = gate_of(&state.on_agent_request(
        &json!(2),
        "session/request_permission",
        &permission("ls"),
        2,
    ));
    assert!(!ask.plan_approved);
    state.gate_result(&native, GateVerdict::Allow, 3);
    let out = outputs(state.on_agent_request(
        &json!(4),
        "_x.ai/exit_plan_mode",
        &json!({ "sessionId": "main", "toolCallId": "p1", "planContent": "# Plan\n\nDo it." }),
        4,
    ));
    let request = items(&out)
        .into_iter()
        .find(|item| item.kind() == "proposed_plan")
        .and_then(|item| match item.body {
            ItemBody::ProposedPlan {
                review: PlanReviewState::Waiting { request_id },
                ..
            } => Some(request_id),
            _ => None,
        })
        .unwrap();
    state
        .answer(
            &request,
            RequestAnswer::Plan(PlanDecision::Approve),
            "ana",
            5,
        )
        .unwrap();
    let (_, ask) = gate_of(&state.on_agent_request(
        &json!(6),
        "session/request_permission",
        &permission("make build"),
        6,
    ));
    assert!(ask.plan_approved);
    let (_, ask) = gate_of(&state.on_fs_write(&json!(7), &write_params("/w/x.txt"), false));
    assert!(ask.plan_approved);
}

#[test]
fn approval_options_include_only_bounded_provider_warning_text() {
    let mut state = state(AcpFlavor::Generic);
    let mut params = permission("make build");
    params["options"][0]["_meta"] = json!({
        "agy.security.warning": {"message":"  Untrusted files could re-run this action without asking. ", "title": "ignored"},
        "private": "not for display"
    });
    let (native, _) =
        gate_of(&state.on_agent_request(&json!(9), "session/request_permission", &params, 2));
    let out = outputs(state.gate_result(&native, GateVerdict::Ask, 3));
    let item = items(&out)
        .into_iter()
        .find(|item| item.kind() == "approval_request")
        .unwrap();
    let ItemBody::ApprovalRequest { options, .. } = item.body else {
        panic!()
    };
    assert_eq!(
        options[0].warning.as_deref(),
        Some("Untrusted files could re-run this action without asking.")
    );
    assert!(options[1].warning.is_none());
    assert!(!serde_json::to_string(&options)
        .unwrap()
        .contains("not for display"));
    params["options"][0]["_meta"]["agy.security.warning"] =
        json!({"message":" ", "title":"🌍".repeat(320)});
    let bounded = options_of(&params)[0].warning.clone().unwrap();
    assert!(bounded.ends_with("...") && bounded.encode_utf16().count() <= 512);
    params["options"][0]["_meta"]["agy.security.warning"] = json!({"title":42});
    assert!(options_of(&params)[0].warning.is_none());
}

#[test]
fn permission_without_an_unambiguous_once_choice_cannot_record_a_grant() {
    for options in [
        json!([{"kind":"allow_always","optionId":"allow"}]),
        json!([{"kind":"allow_once","optionId":" "}]),
        json!([{"kind":"allow_once","optionId":"x"},{"kind":"allow_always","optionId":"x"}]),
    ] {
        let mut state = state(AcpFlavor::Generic);
        let mut params = permission("make build");
        params["options"] = options;
        let effects = state.on_agent_request(&json!(20), "session/request_permission", &params, 3);
        assert_eq!(effects.len(), 1);
        assert_eq!(
            writes(&effects)[0]["result"]["outcome"]["outcome"],
            "cancelled"
        );
    }
}
