use super::*;
use crate::engines::fake_acp::{core, Collect};
use serde_json::json;

fn emitted(core: &TurnCore, collect: &Collect) -> Vec<Value> {
    core.sink.flush();
    collect.events()
}

fn kinds(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .map(|event| event["kind"].as_str().unwrap_or("").to_string())
        .collect()
}

fn prefs(warm: bool) -> FollowupPrefs {
    FollowupPrefs {
        model: None,
        effort: None,
        permission: None,
        provider_id: None,
        allowed_tools: None,
        launch: Vec::new(),
        dirs: Vec::new(),
        warm,
    }
}

#[tokio::test]
async fn each_engine_event_reaches_the_window_in_order_with_its_session() {
    let (core, registry, collect) = core("claude", "run-1");
    let mut state = TurnState::new(None);
    let events = vec![
        EngineEvent::SessionId("s-9".into()),
        EngineEvent::SessionId("s-9".into()),
        EngineEvent::Model("opus".into()),
        EngineEvent::Effort("high".into()),
        EngineEvent::Served {
            model: Some("opus-5".into()),
            effort: None,
        },
        EngineEvent::SessionTitle("Fix login".into()),
        EngineEvent::SessionMode("plan".into()),
        EngineEvent::SessionChoice {
            model: None,
            effort: Some("low".into()),
        },
        EngineEvent::Launch {
            comparison_model: Some(None),
            model: Some("opus".into()),
            effort: None,
            reports_served: true,
        },
        EngineEvent::Scope {
            parent: Some("tool-1".into()),
        },
        EngineEvent::Compaction {
            active: true,
            reason: Some("auto".into()),
        },
        EngineEvent::Warn("slow network".into()),
        EngineEvent::Retry {
            attempt: 2,
            max: 5,
            message: "overloaded".into(),
        },
        EngineEvent::PermissionDenied {
            tool: Some("Write".into()),
            path: Some("/etc/hosts".into()),
            message: "outside the sandbox".into(),
            tool_use_id: Some("tu-1".into()),
        },
        EngineEvent::BackgroundTasks { pending: 0 },
        EngineEvent::PlanDraft {
            plan_id: "p-1".into(),
            text: "1. read".into(),
            replace: false,
        },
        EngineEvent::Message {
            role: "tool".into(),
            text: "Edit".into(),
            path: Some("src/main.rs".into()),
            todos: None,
            args: Some(json!({"old": "a", "new": "b"})),
            result: Some(json!("ok")),
            patch: true,
            tool_call_id: Some("call-7".into()),
        },
    ];
    for event in events {
        core.dispatch_event(&mut state, event);
    }
    let out = emitted(&core, &collect);
    assert_eq!(
        kinds(&out),
        [
            "session",
            "model",
            "effort",
            "served",
            "session_title",
            "session_mode",
            "session_choice",
            "launch",
            "scope",
            "compaction",
            "warn",
            "retry",
            "permission_denied",
            "background_tasks",
            "plan_draft",
            "message",
        ]
    );
    let seqs: Vec<u64> = out.iter().map(|e| e["seq"].as_u64().unwrap()).collect();
    assert_eq!(seqs, (1..=16).collect::<Vec<_>>());
    assert!(out.iter().all(|e| e["sessionId"] == "s-9"));
    assert!(out
        .iter()
        .all(|e| e["runId"] == "run-1" && e["engine"] == "claude"));
    assert_eq!(out[3]["data"], json!({"model": "opus-5"}));
    assert_eq!(out[6]["data"], json!({"effort": "low"}));
    assert_eq!(
        out[7]["data"],
        json!({"model": "opus", "comparisonModel": null, "reportsServed": true})
    );
    assert_eq!(
        out[11]["data"],
        json!({"attempt": 2, "max": 5, "message": "overloaded"})
    );
    assert_eq!(out[12]["data"]["toolUseId"], "tu-1");
    assert_eq!(
        out[15]["data"],
        json!({"role": "tool", "text": "Edit", "path": "src/main.rs", "args": {"old": "a", "new": "b"},
               "result": "ok", "toolCallId": "call-7", "patch": true})
    );
    assert_eq!(registry.get("s-9").unwrap().run_id, "run-1");
}

#[tokio::test]
async fn a_question_is_held_on_the_run_until_it_settles() {
    let (core, registry, collect) = core("claude", "run-q");
    let mut state = TurnState::new(Some("s-q".into()));
    core.dispatch_event(
        &mut state,
        EngineEvent::Question {
            request_id: "req-1".into(),
            tool_use_id: None,
            input: json!({"question": "Which branch?"}),
        },
    );
    let held = registry.get("run-q").unwrap();
    assert_eq!(
        held.questions.lock().unwrap().get("req-1"),
        Some(&json!({"question": "Which branch?"}))
    );
    core.dispatch_event(
        &mut state,
        EngineEvent::QuestionSettled {
            request_id: "req-1".into(),
        },
    );
    assert!(held.questions.lock().unwrap().is_empty());
    let out = emitted(&core, &collect);
    assert_eq!(kinds(&out), ["question", "question_settled"]);
    assert_eq!(out[0]["data"]["requestId"], "req-1");
    assert_eq!(out[1]["data"], json!({"requestId": "req-1"}));
}

#[tokio::test]
async fn an_attempt_error_settles_the_turn_as_that_error_and_nothing_follows() {
    let (core, _registry, collect) = core("gemini", "run-e");
    let mut state = TurnState::new(None);
    core.dispatch_event(
        &mut state,
        EngineEvent::AttemptEnd {
            error: Some(r#"{"error":{"message":"Quota exceeded"}}"#.into()),
        },
    );
    core.dispatch_event(&mut state, EngineEvent::AgentSettled);
    core.dispatch_event(&mut state, EngineEvent::Delta("late".into()));
    core.dispatch_event(&mut state, EngineEvent::AgentSettled);
    core.dispatch_event(&mut state, EngineEvent::SessionId("s-late".into()));
    let out = emitted(&core, &collect);
    assert_eq!(kinds(&out), ["error", "session"]);
    assert_eq!(out[0]["data"], "Quota exceeded");
    assert!(state.saw_error);
}

#[tokio::test]
async fn a_clean_settle_is_done_and_measures_generation_only_once() {
    let (core, _registry, collect) = core("claude", "run-d");
    let mut state = TurnState::new(Some("s-d".into()));
    core.dispatch_event(&mut state, EngineEvent::Generation { active: true });
    std::thread::sleep(std::time::Duration::from_millis(5));
    core.dispatch_event(&mut state, EngineEvent::Generation { active: false });
    core.dispatch_event(&mut state, EngineEvent::Usage(json!({"input_tokens": 3})));
    core.dispatch_event(&mut state, EngineEvent::Usage(json!({"input_tokens": 4})));
    core.dispatch_event(&mut state, EngineEvent::AgentSettled);
    core.dispatch_event(&mut state, EngineEvent::Delta("after".into()));
    let out = emitted(&core, &collect);
    assert_eq!(kinds(&out), ["usage", "usage", "done"]);
    assert!(out[0]["genMs"].as_u64().unwrap() >= 5);
    assert!(out[1].get("genMs").is_none());
    assert_eq!(out[2]["data"], json!({"usage": null, "warm": false}));
    assert!(state.saw_done);
}

#[tokio::test]
async fn a_warm_session_parks_after_done_and_resumes_on_new_output() {
    let (mut core, registry, collect) = core("claude", "run-w");
    core.followup = Some(prefs(true));
    let mut state = TurnState::new(None);
    core.dispatch_event(
        &mut state,
        EngineEvent::Done {
            session_id: Some("s-w".into()),
            usage: Some(json!({"output_tokens": 9})),
        },
    );
    assert!(!state.saw_done);
    let out = emitted(&core, &collect);
    assert_eq!(kinds(&out), ["done"]);
    assert_eq!(
        out[0]["data"],
        json!({"usage": {"output_tokens": 9}, "warm": true})
    );
    assert_eq!(out[0]["sessionId"], "s-w");
    let parked = registry.take_awaiting_followup("s-w").unwrap();
    assert!(parked.idle_since.is_some());
    registry.restore_awaiting_followup("s-w", parked);

    core.dispatch_event(&mut state, EngineEvent::Delta("next turn".into()));
    let out = emitted(&core, &collect);
    assert_eq!(kinds(&out), ["done", "turn_resumed", "delta"]);
    assert!(registry.take_awaiting_followup("s-w").is_none());
}

#[tokio::test]
async fn pending_background_tasks_park_the_run_without_warming_it() {
    let (mut core, registry, collect) = core("claude", "run-b");
    core.followup = Some(prefs(false));
    let mut state = TurnState::new(Some("s-b".into()));
    core.dispatch_event(&mut state, EngineEvent::BackgroundTasks { pending: 2 });
    core.dispatch_event(
        &mut state,
        EngineEvent::Done {
            session_id: None,
            usage: None,
        },
    );
    let out = emitted(&core, &collect);
    assert_eq!(kinds(&out), ["background_tasks", "done"]);
    assert_eq!(out[1]["data"]["warm"], false);
    let parked = registry.take_awaiting_followup("s-b").unwrap();
    assert_eq!(parked.run_id, "run-b");
    assert!(parked.idle_since.is_none());
}

#[tokio::test]
async fn unsupported_control_requests_are_answered_on_the_runs_stdin() {
    let (core, registry, _collect) = core("claude", "run-c");
    let mut child = tokio::process::Command::new("cat")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    registry.set_stdin("run-c", Arc::new(TokioMutex::new(child.stdin.take())));
    let mut state = TurnState::new(None);
    core.dispatch_event(
        &mut state,
        EngineEvent::ElicitationDecline {
            request_id: "el-1".into(),
        },
    );
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    core.dispatch_event(
        &mut state,
        EngineEvent::ControlRequestError {
            request_id: "cr-2".into(),
            subtype: "rewind".into(),
        },
    );
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    registry.close_stdin("run-c");
    let output = tokio::time::timeout(std::time::Duration::from_secs(10), child.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    let lines: Vec<Value> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(
        lines[0]["response"],
        json!({"subtype": "success", "request_id": "el-1", "response": {"action": "decline"}})
    );
    assert_eq!(lines[1]["response"]["subtype"], "error");
    assert_eq!(lines[1]["response"]["request_id"], "cr-2");
    assert!(lines[1]["response"]["error"]
        .as_str()
        .unwrap()
        .contains("rewind"));
}

#[tokio::test]
async fn a_stdin_writer_sends_one_line_and_closes_unless_kept_open() {
    let mut once = tokio::process::Command::new("cat")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    assert!(spawn_stdin_writer(&mut once, Some("prompt".into()), false).is_none());
    let output = tokio::time::timeout(std::time::Duration::from_secs(10), once.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "prompt\n");

    let mut kept = tokio::process::Command::new("cat")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let stdin = spawn_stdin_writer(&mut kept, Some("first".into()), true).unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    {
        let mut guard = stdin.lock().await;
        guard
            .as_mut()
            .unwrap()
            .write_all(b"second\n")
            .await
            .unwrap();
        *guard = None;
    }
    let output = tokio::time::timeout(std::time::Duration::from_secs(10), kept.wait_with_output())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "first\nsecond\n");

    let mut silent = tokio::process::Command::new("cat")
        .stdin(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    assert!(spawn_stdin_writer(&mut silent, None, false).is_none());
    assert!(silent.stdin.is_some());
}

#[tokio::test]
async fn stdout_lines_are_read_whole_and_stderr_is_kept() {
    let mut child = tokio::process::Command::new("sh")
        .args([
            "-c",
            "printf 'one\\ntwo\\nlast'; printf 'oops\\nsk-secretvalue here\\n' >&2",
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = spawn_stderr_capture(child.stderr.take().unwrap());
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = Vec::new();
    let mut lines = Vec::new();
    loop {
        match read_line_capped(&mut reader, &mut line).await.unwrap() {
            LineRead::Line(bytes) => lines.push(String::from_utf8(bytes).unwrap()),
            LineRead::Eof => break,
            LineRead::TooLong => panic!("short lines"),
        }
    }
    assert_eq!(lines, ["one", "two", "last"]);
    child.wait().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let captured = stderr.lock().unwrap().clone();
    assert_eq!(captured, "oops\nsk-secretvalue here\n");
    assert_eq!(redact_secrets(&captured), "oops\n*** here\n");
    assert_eq!(
        redact_secrets("Authorization: Bearer abc.def api_key=xyz TOKEN: t0k"),
        "Authorization: *** *** ***"
    );
}

#[test]
fn staged_files_and_folders_are_removed_and_missing_ones_ignored() {
    let dir = tempfile::Builder::new()
        .prefix("misty-staging-test-")
        .tempdir()
        .unwrap();
    let file = dir.path().join("prompt.txt");
    let folder = dir.path().join("config");
    std::fs::write(&file, "x").unwrap();
    std::fs::create_dir_all(folder.join("nested")).unwrap();
    std::fs::write(folder.join("nested/settings.json"), "{}").unwrap();
    cleanup_staged_files(&[file.clone(), folder.clone(), dir.path().join("never")]);
    assert!(!file.exists());
    assert!(!folder.exists());
}
