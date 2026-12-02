use super::*;

fn run_id(tag: &str) -> String {
    format!("bridge-route-{tag}-{}", uuid::Uuid::new_v4().simple())
}

fn event(run: &str, kind: &str, data: Value) -> Value {
    json!({ "runId": run, "kind": kind, "data": data })
}

fn view<T>(run: &str, read: impl FnOnce(&RunView) -> T) -> Option<T> {
    runs().get(run).map(read)
}

fn open_tools(run: &str) -> Vec<String> {
    view(run, |view| {
        view.tools.iter().map(|tool| tool.name.clone()).collect()
    })
    .unwrap_or_default()
}

#[test]
fn the_answer_gathers_deltas_and_separates_whole_messages() {
    let run = run_id("answer");
    open(&run, false);
    route(&event(&run, "delta", json!("Hello")));
    route(&event(&run, "delta", json!("")));
    route(&event(&run, "delta", json!(" there.")));
    route(&event(
        &run,
        "message",
        json!({ "role": "assistant", "text": "Second part." }),
    ));
    route(&event(
        &run,
        "message",
        json!({ "role": "assistant", "text": "   " }),
    ));
    route(&event(
        &run,
        "message",
        json!({ "role": "user", "text": "ignored" }),
    ));
    assert_eq!(
        view(&run, |view| view.answer.clone()).unwrap(),
        "Hello there.\n\nSecond part."
    );
    assert_eq!(view(&run, |view| view.sent).unwrap(), 4);
    route(&event(&run, "done", json!({})));
    assert!(view(&run, |_| ()).is_none());
}

#[test]
fn thinking_announces_itself_once_until_the_answer_resumes() {
    let run = run_id("thinking");
    open(&run, false);
    route(&event(&run, "thinking", json!("hmm")));
    route(&event(&run, "thinking", json!(" more")));
    assert!(view(&run, |view| view.thinking).unwrap());
    assert_eq!(view(&run, |view| view.sent).unwrap(), 4);
    route(&event(&run, "delta", json!("Answer")));
    assert!(!view(&run, |view| view.thinking).unwrap());
    route(&event(&run, "thinking", json!("again")));
    assert_eq!(view(&run, |view| view.sent).unwrap(), 7);
    cancel(&run);
}

#[test]
fn a_session_model_and_scope_are_kept_for_the_run() {
    let run = run_id("session");
    open(&run, false);
    route(&json!({ "runId": run, "kind": "delta", "data": "x", "sessionId": "s-1" }));
    route(&event(&run, "session", json!("s-1")));
    assert_eq!(
        view(&run, |view| view.session.clone()).unwrap().as_deref(),
        Some("s-1")
    );
    route(&event(&run, "session", json!("s-2")));
    assert_eq!(
        view(&run, |view| view.session.clone()).unwrap().as_deref(),
        Some("s-2")
    );
    route(&event(&run, "model", json!("opus")));
    assert_eq!(
        view(&run, |view| view.model.clone()).unwrap().as_deref(),
        Some("opus")
    );
    route(&event(
        &run,
        "usage",
        json!({ "used": 1200, "window": 200000, "model": "sonnet", "input_tokens": 1000, "cached_input_tokens": 400, "cost_usd": 0.01, "reasoning_output_tokens": 5 }),
    ));
    assert!(view(&run, |view| view.sized).unwrap());
    assert_eq!(
        view(&run, |view| view.model.clone()).unwrap().as_deref(),
        Some("sonnet")
    );
    route(&event(&run, "scope", json!({ "parent": "tool-9" })));
    assert_eq!(
        view(&run, |view| view.parent.clone()).unwrap().as_deref(),
        Some("tool-9")
    );
    for (kind, data) in [
        ("warn", json!("slow")),
        (
            "retry",
            json!({ "attempt": 2, "max": 5, "message": "overloaded" }),
        ),
        ("compaction", json!({ "active": true })),
        (
            "question",
            json!({ "requestId": "q", "input": { "questions": [] } }),
        ),
        ("question_settled", json!({ "requestId": "q" })),
        ("plan_draft", json!({ "planId": "p", "text": "1. do" })),
        ("plan_review", json!({ "planId": "p" })),
        (
            "plan_review_settled",
            json!({ "planId": "p", "status": "approved" }),
        ),
        ("effort", json!("high")),
        ("served", json!({ "model": "m" })),
        ("launch", json!({ "model": "m" })),
        ("session_title", json!("Fix the parser")),
        ("session_mode", json!("plan")),
        ("session_choice", json!({ "model": "m" })),
        ("todos", json!({ "items": [], "explanation": "why" })),
        (
            "helper",
            json!({ "id": "h", "title": "Sub", "summary": "done" }),
        ),
        ("turn_resumed", json!({})),
        ("something_new", json!({})),
    ] {
        route(&event(&run, kind, data));
    }
    let sent = view(&run, |view| view.sent).unwrap();
    assert!(sent >= 22, "sent {sent}");
    fail(&run, "boom");
    assert!(view(&run, |_| ()).is_none());
}

#[test]
fn a_usage_report_with_only_a_turn_total_does_not_resize_a_sized_context() {
    let run = run_id("usage");
    open(&run, false);
    route(&event(&run, "usage", json!({})));
    assert_eq!(view(&run, |view| view.sent).unwrap(), 1);
    route(&event(&run, "usage", json!({ "used": 10, "window": 100 })));
    assert_eq!(view(&run, |view| view.sent).unwrap(), 2);
    assert!(view(&run, |view| view.sized).unwrap());
    cancel(&run);
}

#[test]
fn tools_open_and_close_by_their_wire_id() {
    let run = run_id("tools");
    open(&run, false);
    route(&event(&run, "delta", json!("before a tool")));
    route(&event(
        &run,
        "message",
        json!({ "role": "tool", "text": "Read", "toolCallId": "w1", "args": { "file_path": "/a.rs" } }),
    ));
    route(&event(
        &run,
        "message",
        json!({ "role": "tool", "text": "Bash", "toolCallId": "w2" }),
    ));
    assert_eq!(open_tools(&run), ["Read", "Bash"]);
    assert_eq!(view(&run, |view| view.answer.clone()).unwrap(), "");
    route(&event(
        &run,
        "message",
        json!({ "role": "tool", "text": "Read", "toolCallId": "w1", "patch": true, "args": { "file_path": "/b.rs" } }),
    ));
    assert_eq!(open_tools(&run), ["Read", "Bash"]);
    route(&event(
        &run,
        "message",
        json!({ "role": "tool", "text": "Read", "toolCallId": "w1", "patch": true, "result": "file text" }),
    ));
    assert_eq!(open_tools(&run), ["Bash"]);
    route(&event(
        &run,
        "permission_denied",
        json!({ "tool": "Bash", "toolUseId": "w2", "message": "" }),
    ));
    assert!(open_tools(&run).is_empty());
    route(&event(
        &run,
        "message",
        json!({ "role": "tool", "text": "Grep", "toolCallId": "late", "patch": true, "result": { "isError": true } }),
    ));
    assert!(open_tools(&run).is_empty());
    route(&event(
        &run,
        "message",
        json!({ "role": "tool", "text": "Write", "toolCallId": "w3" }),
    ));
    assert_eq!(open_tools(&run), ["Write"]);
    route(&event(&run, "done", json!({})));
    assert!(view(&run, |_| ()).is_none());
}

#[test]
fn a_finished_run_ignores_events_and_a_closed_process_ends_it() {
    let run = run_id("closed");
    open(&run, false);
    route(&event(&run, "process_closed", json!(null)));
    assert!(view(&run, |_| ()).is_none());
    route(&event(&run, "delta", json!("late")));
    assert!(view(&run, |_| ()).is_none());
    route(&json!({ "kind": "delta", "data": "no run" }));
    route(&event(&run, "process_closed", json!(null)));
}

#[test]
fn a_run_with_background_work_parks_and_resumes_on_its_next_turn() {
    let run = run_id("park");
    open(&run, true);
    route(&event(&run, "background_tasks", json!({ "pending": 2 })));
    assert_eq!(view(&run, |view| view.pending).unwrap(), 2);
    route(&event(&run, "done", json!({})));
    assert!(view(&run, |_| ()).is_none());
    assert_eq!(
        held(&PARKED)
            .get(&run)
            .map(|(chat, _, pending)| (chat.clone(), *pending)),
        Some((run.clone(), 2))
    );

    route(&event(&run, "turn_resumed", json!({})));
    assert_eq!(view(&run, |view| view.pending).unwrap(), 2);
    assert!(held(&PARKED).get(&run).is_none());

    route(&event(&run, "background_tasks", json!({ "pending": 0 })));
    route(&event(&run, "done", json!({})));
    assert!(held(&PARKED).get(&run).is_none());
    assert!(!held(&PARKABLE).contains(&run));
}

#[test]
fn a_warm_run_parks_but_a_stopped_or_failed_one_never_does() {
    let warm = run_id("warm");
    open(&warm, true);
    route(&event(&warm, "done", json!({ "warm": true })));
    assert!(held(&PARKED).contains_key(&warm));
    route(&event(&warm, "process_closed", json!(null)));
    assert!(!held(&PARKED).contains_key(&warm));

    let stopped = run_id("stopped");
    open(&stopped, true);
    route(&event(
        &stopped,
        "background_tasks",
        json!({ "pending": 1 }),
    ));
    cancel(&stopped);
    assert!(!held(&PARKED).contains_key(&stopped));

    let failed = run_id("failed");
    open(&failed, true);
    route(&event(&failed, "background_tasks", json!({ "pending": 1 })));
    route(&event(&failed, "error", json!("bad")));
    assert!(!held(&PARKED).contains_key(&failed));

    let unparkable = run_id("plain");
    open(&unparkable, false);
    route(&event(&unparkable, "done", json!({ "warm": true })));
    assert!(!held(&PARKED).contains_key(&unparkable));
}

#[test]
fn an_engine_run_can_speak_for_a_chat_run() {
    let engine = run_id("engine");
    let chat = run_id("chat");
    assert_eq!(chat_run_of(&engine), engine);
    open(&chat, false);
    redirect(&engine, &chat);
    assert_eq!(chat_run_of(&engine), chat);
    assert_eq!(engine_run_of(&chat), engine);
    route(&event(&engine, "delta", json!("via alias")));
    assert_eq!(
        view(&chat, |view| view.answer.clone()).unwrap(),
        "via alias"
    );
    unredirect(&engine);
    assert_eq!(chat_run_of(&engine), engine);
    assert_eq!(engine_run_of(&chat), chat);
    cancel(&chat);
}

#[test]
fn a_parked_engine_run_handed_to_a_new_chat_run_carries_its_pending_work() {
    let engine = run_id("handoff-engine");
    open(&engine, true);
    route(&event(&engine, "background_tasks", json!({ "pending": 3 })));
    route(&event(&engine, "done", json!({})));
    assert!(held(&PARKED).contains_key(&engine));

    let chat = run_id("handoff-chat");
    open(&chat, false);
    redirect(&engine, &chat);
    assert!(!held(&PARKED).contains_key(&engine));
    assert_eq!(view(&chat, |view| view.pending).unwrap(), 3);
    unredirect(&engine);
    cancel(&chat);
    assert!(!reopen(&engine, &chat));
}

#[test]
fn engine_events_arrive_as_a_batch() {
    let run = run_id("batch");
    open(&run, false);
    let batch = json!([
        { "runId": run, "kind": "delta", "data": "a" },
        { "runId": run, "kind": "delta", "data": "b" },
    ]);
    Bridge.emit_json(ENGINE_EVENT_NAME, &batch.to_string());
    Bridge.emit_json(ENGINE_EVENT_NAME, "not json");
    Bridge.emit_json("other-event", "{}");
    assert_eq!(view(&run, |view| view.answer.clone()).unwrap(), "ab");
    cancel(&run);
}
