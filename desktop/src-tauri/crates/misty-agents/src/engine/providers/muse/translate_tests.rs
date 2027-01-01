use std::ffi::OsString;
use std::path::PathBuf;

use serde_json::{json, Value};

use super::*;
use crate::engine::approvals::ApprovalDecision;
use crate::engine::harness::{OpenSession, RequestAnswer, RuntimePolicy, Selection};
use crate::engine::ids::TurnId;
use crate::engine::items::{Attachment, SearchKind, TodoStatus};
use crate::engine::modes::MistyMode;
use crate::engine::output::{FailureClass, TerminalOutcome, TurnStatus};
use crate::engine::providers::muse::{launch, models};

fn open_state() -> State {
    let mut state = State::new(ThreadId::new("thread-1"), None);
    let _ = state.opened("sess-1", Some("muse-v1"), true);
    state
}

fn turn_input(turn: &str, text: &str) -> TurnInput {
    TurnInput {
        turn: TurnId::new(turn),
        text: text.to_owned(),
        attachments: Vec::new(),
        sender: "alice".to_owned(),
        intent: InputIntent::TurnStart,
    }
}

fn msg(method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

fn outputs(effects: Vec<Effect>) -> Vec<EngineOutput> {
    effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Out(out) => Some(out),
            _ => None,
        })
        .collect()
}

#[test]
fn turn_lifecycle_streams_reasoning_text_usage_cost_and_completes() {
    let mut state = open_state();
    let started = state.begin_turn(&turn_input("t1", "Hello"), Some("nt-1".into()), 100);
    assert!(started
        .iter()
        .any(|o| matches!(o, EngineOutput::TurnUpdated(r) if r.status == TurnStatus::Running)));
    let _ = state.on_message(
        &msg(
            "turn/started",
            json!({ "sessionId": "sess-1", "turnId": "nt-1" }),
        ),
        105,
    );
    assert!(state.accepted());

    // Begin reasoning item, stream two summary sections, complete.
    let _ = state.on_message(
        &msg(
            "item/started",
            json!({
                "sessionId": "sess-1",
                "item": { "itemId": "r1", "turnId": "nt-1", "kind": "reasoning", "status": "inProgress", "revision": 1 }
            }),
        ),
        110,
    );
    let d1 = outputs(state.on_message(
        &msg(
            "item/delta",
            json!({ "sessionId": "sess-1", "itemId": "r1", "field": "summary.0", "delta": "First thought" }),
        ),
        115,
    ));
    assert!(d1.iter().any(|o| matches!(
        o,
        EngineOutput::ItemDelta(d) if d.field == DeltaField::Reasoning && d.chunk == "First thought"
    )));
    let d2 = outputs(state.on_message(
        &msg(
            "item/delta",
            json!({ "sessionId": "sess-1", "itemId": "r1", "field": "summary.1", "delta": "Second thought" }),
        ),
        120,
    ));
    assert!(d2
        .iter()
        .any(|o| matches!(o, EngineOutput::ItemDelta(d) if d.chunk == "\n\nSecond thought")));

    // Assistant message streams and finishes.
    let _ = state.on_message(
        &msg(
            "item/started",
            json!({
                "sessionId": "sess-1",
                "item": { "itemId": "m1", "turnId": "nt-1", "kind": "agentMessage", "status": "inProgress", "revision": 1 }
            }),
        ),
        130,
    );
    let _ = state.on_message(
        &msg(
            "item/delta",
            json!({ "sessionId": "sess-1", "itemId": "m1", "field": "text", "delta": "Done!" }),
        ),
        135,
    );
    let _ = state.on_message(
        &msg(
            "item/completed",
            json!({
                "sessionId": "sess-1",
                "item": {
                    "itemId": "m1",
                    "turnId": "nt-1",
                    "kind": "agentMessage",
                    "status": "completed",
                    "revision": 2,
                    "text": "Done!"
                }
            }),
        ),
        140,
    );

    // Usage, context, and usage limits.
    let usage = outputs(state.on_message(
        &msg(
            "session/tokenUsage",
            json!({
                "sessionId": "sess-1",
                "turnId": "nt-1",
                "usage": { "inputTokens": 100, "cacheReadTokens": 20, "outputTokens": 50, "reasoningTokens": 10 },
                "cumulative": { "cost": { "usd": 0.05 } }
            }),
        ),
        145,
    ));
    assert!(usage.iter().any(|o| matches!(
        o,
        EngineOutput::UsageUpdated(u) if u.input_uncached == 80 && u.input_cached == 20 && u.output == 50 && u.cost_usd == Some(0.05)
    )));

    let ctx = outputs(state.on_message(
        &msg(
            "session/contextUsage",
            json!({ "sessionId": "sess-1", "usedTokens": 1200, "windowTokens": 200_000 }),
        ),
        146,
    ));
    assert!(ctx.iter().any(|o| matches!(
        o,
        EngineOutput::UsageUpdated(u) if u.context_used == Some(1200) && u.context_window == Some(200_000)
    )));

    let lim = outputs(state.on_message(
        &msg(
            "usage/changed",
            json!({
                "window": { "usedPercent": 45.0, "windowDurationMins": 300, "resetsAtMs": 5_000_000 },
                "weekly": { "usedPercent": 12.5, "resetsAtMs": 9_000_000 }
            }),
        ),
        147,
    ));
    assert!(lim.iter().any(|o| matches!(
        o,
        EngineOutput::LimitsUpdated(l) if l.len() == 2 && l[0].resets_at == Some(5000)
    )));

    // Turn finishes cleanly.
    let ended = outputs(state.on_message(
        &msg(
            "turn/completed",
            json!({ "sessionId": "sess-1", "turnId": "nt-1", "terminal": "completed" }),
        ),
        150,
    ));
    assert!(ended.iter().any(|o| matches!(
        o,
        EngineOutput::Terminal(t) if t.outcome == TerminalOutcome::Completed
    )));
    assert!(state.book.turn_open().is_none());
}

#[test]
fn tools_translate_commands_diffs_searches_reads_mcp_and_hidden_items() {
    let mut state = open_state();
    let _ = state.begin_turn(&turn_input("t1", "Work"), Some("nt-1".into()), 100);
    state.turn_accepted();

    // Hidden items (write_todos when not failed) emit nothing.
    let hidden = state.on_message(
        &msg(
            "item/completed",
            json!({
                "sessionId": "sess-1",
                "item": { "itemId": "h1", "turnId": "nt-1", "kind": "toolCall", "tool": "write_todos", "status": "completed", "revision": 1 }
            }),
        ),
        105,
    );
    assert!(hidden.is_empty());

    // Shell command with JSON visibleOutput and non-zero exit code -> Failed Command.
    let cmd = outputs(state.on_message(
        &msg(
            "item/completed",
            json!({
                "sessionId": "sess-1",
                "item": {
                    "itemId": "c1",
                    "turnId": "nt-1",
                    "kind": "toolCall",
                    "tool": "shell",
                    "status": "completed",
                    "revision": 1,
                    "args": "{\"command\":\"cargo check\"}",
                    "visibleOutput": "{\"output\":\"err\",\"exit_code\":1,\"truncated\":false}"
                }
            }),
        ),
        110,
    ));
    assert!(cmd.iter().any(|o| matches!(
        o,
        EngineOutput::ItemUpserted(item)
            if item.status == ItemStatus::Failed
                && matches!(&item.body, ItemBody::Command { exit_code: Some(1), failed_output: true, .. })
    )));

    // File edit builds unified patch.
    let edit = outputs(state.on_message(
        &msg(
            "item/completed",
            json!({
                "sessionId": "sess-1",
                "item": {
                    "itemId": "e1",
                    "turnId": "nt-1",
                    "kind": "toolCall",
                    "tool": "edit_file",
                    "status": "completed",
                    "revision": 1,
                    "args": "{\"path\":\"/repo/a.rs\",\"old_string\":\"old\",\"new_string\":\"new\"}"
                }
            }),
        ),
        115,
    ));
    assert!(edit.iter().any(|o| matches!(
        o,
        EngineOutput::ItemUpserted(item)
            if matches!(&item.body, ItemBody::FileChange { additions: Some(1), deletions: Some(1), diff: Some(d), .. } if d.contains("+new"))
    )));

    // Web search, file read, and MCP tool.
    let web = outputs(state.on_message(
        &msg(
            "item/completed",
            json!({
                "sessionId": "sess-1",
                "item": {
                    "itemId": "w1",
                    "turnId": "nt-1",
                    "kind": "toolCall",
                    "tool": "web_search",
                    "status": "completed",
                    "revision": 1,
                    "args": "{\"query\":\"rust\"}",
                    "visibleOutput": "{\"results\":[{\"title\":\"Rust\",\"url\":\"https://rust-lang.org\"}]}"
                }
            }),
        ),
        120,
    ));
    assert!(web.iter().any(|o| matches!(
        o,
        EngineOutput::ItemUpserted(item)
            if matches!(&item.body, ItemBody::Search { kind: SearchKind::Web, results, .. } if results.len() == 1)
    )));

    let read = outputs(state.on_message(
        &msg(
            "item/completed",
            json!({
                "sessionId": "sess-1",
                "item": {
                    "itemId": "fr1",
                    "turnId": "nt-1",
                    "kind": "toolCall",
                    "tool": "read_file",
                    "status": "completed",
                    "revision": 1,
                    "args": "{\"file_path\":\"/repo/lib.rs\"}"
                }
            }),
        ),
        125,
    ));
    assert!(read.iter().any(|o| matches!(
        o,
        EngineOutput::ItemUpserted(item)
            if matches!(&item.body, ItemBody::FileRead { path, .. } if path == "/repo/lib.rs")
    )));

    let mcp = outputs(state.on_message(
        &msg(
            "item/completed",
            json!({
                "sessionId": "sess-1",
                "item": {
                    "itemId": "mcp1",
                    "turnId": "nt-1",
                    "kind": "toolCall",
                    "tool": "mcp__github__list_prs",
                    "status": "completed",
                    "revision": 1,
                    "args": "{}"
                }
            }),
        ),
        130,
    ));
    assert!(mcp.iter().any(|o| matches!(
        o,
        EngineOutput::ItemUpserted(item)
            if matches!(&item.body, ItemBody::Tool { server: Some(s), name, .. } if s == "github" && name == "list_prs")
    )));

    // Todos update skips cancelled items.
    let todos = outputs(state.on_message(
        &msg(
            "session/todoListChanged",
            json!({
                "sessionId": "sess-1",
                "items": [
                    { "text": "Step 1", "status": "completed" },
                    { "text": "Step 2", "status": "inProgress" },
                    { "text": "Dropped", "status": "cancelled" }
                ]
            }),
        ),
        135,
    ));
    assert!(todos.iter().any(|o| matches!(
        o,
        EngineOutput::ItemUpserted(item)
            if matches!(&item.body, ItemBody::TodoList { steps, .. } if steps.len() == 2 && steps[0].status == TodoStatus::Completed && steps[1].status == TodoStatus::Running)
    )));
}

#[test]
fn approvals_enforce_once_scope_person_only_and_same_thing_stages() {
    let mut state = open_state();
    let _ = state.begin_turn(&turn_input("t1", "Run"), Some("nt-1".into()), 100);
    state.turn_accepted();

    // Multi-stage approval with protectedWrite=true must ask the person directly (never auto-gated).
    let effects = state.on_message(
        &msg(
            "approval/requested",
            json!({
                "sessionId": "sess-1",
                "approvalId": "ap-1",
                "turnId": "nt-1",
                "itemId": "cmd-1",
                "toolName": "shell",
                "rawArgs": "{\"command\":\"rm -rf build\"}",
                "protectedWrite": true,
                "currentRequirementId": { "sourceIndex": 0 },
                "subject": { "kind": "shell", "command": "rm -rf build", "stages": ["first"] },
                "availableChoices": [
                    { "choiceId": "allow_once", "decision": "approved", "scope": "once" },
                    { "choiceId": "allow_always", "decision": "approved", "scope": "session" },
                    { "choiceId": "deny_once", "decision": "denied", "scope": "once" }
                ]
            }),
        ),
        110,
    );
    let held = effects
        .iter()
        .find_map(|e| match e {
            Effect::Gate { native, .. } => Some(native.clone()),
            _ => None,
        })
        .expect("expected the gate to look first");
    let effects = state.gate_result(&held, GateVerdict::Ask, 112);
    let req_id = effects
        .iter()
        .find_map(|e| match e {
            Effect::Out(EngineOutput::ItemUpserted(item)) => match &item.body {
                ItemBody::ApprovalRequest { request_id, .. } => Some(request_id.clone()),
                _ => None,
            },
            _ => None,
        })
        .expect("expected person approval request");

    // Answering AllowThread must STILL send `allow_once` to Muse (never Muse's own session rule).
    let answered = state
        .answer(
            &req_id,
            RequestAnswer::Approval(ApprovalDecision::AllowThread),
            "alice",
            120,
        )
        .expect("answer succeeds");
    assert!(answered.iter().any(|e| matches!(
        e,
        Effect::Tell { method: "approval/decide", params }
            if params["approvalId"] == "ap-1" && params["choiceId"] == "allow_once"
    )));

    // Second stage of the SAME approval (same subject ignoring stages) auto-approves using remembered answer.
    let auto = state.on_message(
        &msg(
            "approval/updated",
            json!({
                "sessionId": "sess-1",
                "approvalId": "ap-1",
                "protectedWrite": true,
                "currentRequirementId": { "sourceIndex": 1 },
                "subject": { "kind": "shell", "command": "rm -rf build", "stages": ["second"] },
                "availableChoices": [
                    { "choiceId": "allow_once", "decision": "approved", "scope": "once" },
                    { "choiceId": "deny_once", "decision": "denied", "scope": "once" }
                ]
            }),
        ),
        125,
    );
    assert!(auto.iter().any(|e| matches!(
        e,
        Effect::Tell { method: "approval/decide", params } if params["choiceId"] == "allow_once"
    )));

    // A yes is refused when Muse offers no way to allow it only once.
    let asked = state.on_message(
        &msg(
            "approval/requested",
            json!({
                "sessionId": "sess-1",
                "approvalId": "ap-2",
                "turnId": "nt-1",
                "itemId": "cmd-2",
                "toolName": "shell",
                "rawArgs": "{\"command\":\"ls\"}",
                "protectedWrite": true,
                "currentRequirementId": { "sourceIndex": 0 },
                "subject": { "kind": "shell", "command": "ls" },
                "availableChoices": [
                    { "choiceId": "always", "decision": "approved", "scope": "session" },
                    { "choiceId": "deny", "decision": "denied", "scope": "once" }
                ]
            }),
        ),
        130,
    );
    let Some(Effect::Gate { native, .. }) = asked.first() else {
        panic!("expected the gate to look first");
    };
    let refused = state.gate_result(native, GateVerdict::Allow, 131);
    assert!(refused.iter().any(|e| matches!(
        e,
        Effect::Tell { method: "approval/decide", params } if params["choiceId"] == "deny"
    )));
}

#[test]
fn questions_validate_answers_and_answer_cleanly() {
    let mut state = open_state();
    let _ = state.begin_turn(&turn_input("t1", "Ask"), Some("nt-1".into()), 100);
    state.turn_accepted();

    let effects = state.on_message(
        &msg(
            "userInput/requested",
            json!({
                "sessionId": "sess-1",
                "userInputId": "ui-1",
                "questions": [
                    {
                        "id": "q1",
                        "header": "Target",
                        "question": "Pick languages",
                        "selection": { "mode": "multiple", "minSelections": 1, "maxSelections": 2 },
                        "options": [{ "label": "Rust" }, { "label": "TS" }]
                    }
                ]
            }),
        ),
        110,
    );
    let req_id = effects
        .iter()
        .find_map(|e| match e {
            Effect::Out(EngineOutput::ItemUpserted(item)) => match &item.body {
                ItemBody::InputRequest { request_id, .. } => Some(request_id.clone()),
                _ => None,
            },
            _ => None,
        })
        .expect("expected question card");

    // Over 500-char free text is rejected.
    let too_long = "x".repeat(501);
    assert!(state
        .answer(
            &req_id,
            RequestAnswer::Input(json!({ "Pick languages": too_long })),
            "alice",
            115,
        )
        .is_err());

    // Valid multiple selection + note succeeds.
    let ok = state
        .answer(
            &req_id,
            RequestAnswer::Input(json!({ "Pick languages": ["Rust", "extra note"] })),
            "alice",
            120,
        )
        .expect("valid answer");
    assert!(ok.iter().any(|e| matches!(
        e,
        Effect::Tell { method: "userInput/answer", params }
            if params["userInputId"] == "ui-1"
                && params["answers"][0]["selectedLabels"] == json!(["Rust"])
                && params["answers"][0]["note"] == "extra note"
    )));
}

#[test]
fn quota_failure_uses_latest_full_window_reset_and_view_gap_closes_process() {
    let mut state = open_state();
    let _ = state.begin_turn(&turn_input("t1", "Go"), Some("nt-1".into()), 1_000);
    state.turn_accepted();

    // Full weekly limit resets later than error quota resetsAtMs.
    let _ = state.on_message(
        &msg(
            "usage/changed",
            json!({
                "window": { "usedPercent": 100.0, "resetsAtMs": 50_000 },
                "weekly": { "usedPercent": 100.0, "resetsAtMs": 90_000 }
            }),
        ),
        1_010,
    );
    let failed = outputs(state.on_message(
        &msg(
            "turn/completed",
            json!({
                "sessionId": "sess-1",
                "turnId": "nt-1",
                "terminal": "failed",
                "error": {
                    "kind": "quota_exceeded",
                    "message": "Usage limit reached",
                    "quota": { "resetsAtMs": 60_000 }
                }
            }),
        ),
        1_020,
    ));
    assert!(failed.iter().any(|o| matches!(
        o,
        EngineOutput::Terminal(t)
            if matches!(
                &t.outcome,
                TerminalOutcome::Failed { failure }
                    if failure.class == FailureClass::UsageLimit && failure.reset_at_ms == Some(90_000)
            )
    )));

    // view/gap triggers Effect::Close so process restarts cleanly.
    let gap = state.on_message(&msg("view/gap", json!({ "sessionId": "sess-1" })), 1_030);
    assert!(gap.iter().any(|e| matches!(e, Effect::Close)));
}

#[test]
fn compaction_sets_compacted_flag_and_steered_keeps_attachments() {
    let mut state = open_state();
    let _ = state.begin_turn(&turn_input("t1", "/compact"), None, 100);
    assert!(state.compacting());
    let done = outputs(state.on_message(
        &msg(
            "item/completed",
            json!({
                "sessionId": "sess-1",
                "item": {
                    "itemId": "cmp-1",
                    "kind": "compaction",
                    "status": "completed",
                    "outcome": "compacted",
                    "revision": 1,
                    "text": "Summary"
                }
            }),
        ),
        120,
    ));
    assert!(done.iter().any(|o| matches!(
        o,
        EngineOutput::Terminal(t) if t.outcome == TerminalOutcome::Completed
    )));
    assert!(state.take_compacted());
    assert!(!state.take_compacted());

    // Steered message preserves attachments and client_message_id.
    let _ = state.begin_turn(&turn_input("t2", "Start"), Some("nt-2".into()), 200);
    let att = Attachment {
        name: "pic.png".into(),
        mime: Some("image/png".into()),
        path: None,
        data: Some("AAAA".into()),
    };
    let steered = state.steered("Pivot", &[att], "alice", "cm-1", 210);
    assert!(steered.iter().any(|o| matches!(
        o,
        EngineOutput::ItemUpserted(item)
            if matches!(&item.body, ItemBody::UserMessage { text, attachments, intent: InputIntent::Steer, .. } if text == "Pivot" && attachments.len() == 1)
    )));
}

#[test]
fn launch_env_full_access_sandbox_and_model_parsing() {
    // own_env strips META_API_KEY and MUSE_API_KEY, promotes MUSE_API_KEY -> META_API_KEY, sets MUSE_NO_AUTO_UPDATE=1.
    let env = launch::own_env(&[
        (OsString::from("META_API_KEY"), OsString::from("old")),
        (OsString::from("MUSE_API_KEY"), OsString::from("user-key")),
        (OsString::from("PATH"), OsString::from("/usr/bin")),
    ]);
    assert!(env
        .iter()
        .any(|(k, v)| k == "META_API_KEY" && v == "user-key"));
    assert!(!env.iter().any(|(k, _)| k == "MUSE_API_KEY"));
    assert!(env
        .iter()
        .any(|(k, v)| k == "MUSE_NO_AUTO_UPDATE" && v == "1"));

    // FullAccess inside sandbox passes --disable-sandbox; Supervised does not.
    let open = OpenSession {
        thread: ThreadId::new("t"),
        folder: PathBuf::from("/tmp"),
        extra_dirs: Vec::new(),
        binary: PathBuf::from("muse"),
        env: Vec::new(),
        resume: None,
        selection: Selection::default(),
        policy: RuntimePolicy::of(MistyMode::FullAccess, true),
        mcp: Value::Null,
        system: None,
        budget_usd: None,
        args: Vec::new(),
    };
    let full_cmd = launch::command(&open);
    assert!(full_cmd.args.iter().any(|a| a == "--disable-sandbox"));

    let supervised_cmd = launch::command(&OpenSession {
        policy: RuntimePolicy::of(MistyMode::Supervised, false),
        ..open
    });
    assert!(!supervised_cmd.args.iter().any(|a| a == "--disable-sandbox"));

    // models::read filters mismatched top-level providerId and picks fallback default_effort.
    assert!(models::read(&json!({
        "providerId": "other",
        "models": [{ "modelId": "muse-1" }]
    }))
    .is_empty());

    let parsed = models::read(&json!({
        "providerId": "meta",
        "models": [
            {
                "modelId": "muse-alpha",
                "displayLabel": "muse-alpha",
                "isDefault": true,
                "variants": ["low", "medium"],
                "defaultReasoningEffort": "high"
            },
            {
                "modelId": "other-model",
                "providerId": "other"
            }
        ]
    }));
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].name, "Muse Alpha");
    assert_eq!(parsed[0].default_effort.as_deref(), Some("low"));
}
