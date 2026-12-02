// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong), src-tauri/src/engine/qoder_session.rs.
use super::*;

#[test]
fn parses_response_notification_and_agent_request() {
    let response = json!({"jsonrpc":"2.0","id":1,"result":{"ok":true}});
    match parse_acp_line(&response) {
        AcpLine::Response { id, result, error } => {
            assert_eq!(id, json!(1));
            assert_eq!(result, Some(json!({"ok":true})));
            assert!(error.is_none());
        }
        _ => panic!("expected response"),
    }
    let notification = json!({
        "jsonrpc":"2.0",
        "method":"session/update",
        "params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"hi"}}}
    });
    match parse_acp_line(&notification) {
        AcpLine::Notification { method, .. } => assert_eq!(method, "session/update"),
        _ => panic!("expected notification"),
    }
    let request = json!({"jsonrpc":"2.0","id":9,"method":"session/request_permission","params":{}});
    match parse_acp_line(&request) {
        AcpLine::AgentRequest { id, method, .. } => {
            assert_eq!(id, json!(9));
            assert_eq!(method, "session/request_permission");
        }
        _ => panic!("expected agent request"),
    }
    assert_eq!(jsonrpc_id_key(&json!("req-1")).as_deref(), Some("req-1"));
    assert_eq!(jsonrpc_id_key(&json!(7)).as_deref(), Some("7"));
    assert!(matches!(
        parse_acp_line(&json!({"hello":"world"})),
        AcpLine::Other
    ));
    assert!(matches!(
        parse_acp_line(&json!({"jsonrpc":"2.0"})),
        AcpLine::Other
    ));
    let error = json!({"jsonrpc":"2.0","id":2,"error":{"code":-32601,"message":"no such method"}});
    match parse_acp_line(&error) {
        AcpLine::Response {
            error: Some(error), ..
        } => {
            assert_eq!(error.code, -32601);
            assert_eq!(error.message, "no such method");
        }
        _ => panic!("expected error response"),
    }
}

#[test]
fn maps_session_update_kinds() {
    let text =
        json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"hello"}});
    assert_eq!(
        map_session_update(&text),
        AcpUpdate::AgentMessageChunk {
            text: "hello".to_string()
        }
    );
    let thought = json!({"sessionUpdate":"agent_thought_chunk","content":{"type":"thinking","thinking":"hmm"}});
    assert_eq!(
        map_session_update(&thought),
        AcpUpdate::AgentThoughtChunk {
            text: "hmm".to_string()
        }
    );
    let tool = json!({"sessionUpdate":"tool_call","toolCallId":"call-1","title":"read","status":"pending","rawInput":{"path":"a.rs"}});
    assert_eq!(
        map_session_update(&tool),
        AcpUpdate::ToolStarted {
            tool_id: "call-1".to_string(),
            tool_name: "read".to_string(),
            input: Some(json!({"path":"a.rs"})),
        }
    );
    let done = json!({"sessionUpdate":"tool_call","toolCallId":"call-1","title":"read","status":"completed","rawOutput":"ok"});
    assert_eq!(
        map_session_update(&done),
        AcpUpdate::ToolCompleted {
            tool_id: "call-1".to_string(),
            tool_name: Some("read".to_string()),
            output: Some(json!("ok")),
            error: None,
        }
    );
    let failed = json!({"sessionUpdate":"tool_call_update","toolCallId":"call-2","status":"failed","content":[{"type":"content","content":{"type":"text","text":"boom"}}]});
    assert_eq!(
        map_session_update(&failed),
        AcpUpdate::ToolCompleted {
            tool_id: "call-2".to_string(),
            tool_name: None,
            output: Some(json!([{"type":"content","content":{"type":"text","text":"boom"}}])),
            error: Some("boom".to_string()),
        }
    );
    assert_eq!(
        map_session_update(&json!({"sessionUpdate":"tool_call","status":"pending"})),
        AcpUpdate::Ignore
    );
    let plan = json!({"sessionUpdate":"plan","entries":[
        {"content":"Read the code","priority":"high","status":"completed"},
        {"content":"Fix it","priority":"medium","status":"in_progress"},
        {"content":"  ","status":"pending"},
        {"content":"Ship","status":"pending"},
    ]});
    let AcpUpdate::Plan { items } = map_session_update(&plan) else {
        panic!("a plan update is a task list");
    };
    let shown: Vec<(&str, &str)> = items
        .iter()
        .map(|item| (item.content.as_str(), item.status.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Read the code", "complete"),
            ("Fix it", "active"),
            ("Ship", "pending")
        ]
    );
    assert_eq!(
        map_session_update(&json!({"sessionUpdate":"agent_message_chunk","content":{}})),
        AcpUpdate::Ignore
    );
    let wrapped =
        json!({"update":{"sessionUpdate":"agent_message_chunk","content":{"text":"wrapped"}}});
    assert_eq!(
        session_update_from_notification(&wrapped),
        AcpUpdate::AgentMessageChunk {
            text: "wrapped".to_string()
        }
    );
}

#[test]
fn error_prefixed_chunks_are_detected() {
    assert!(is_error_prefixed_text("[Error] Network attempt failed"));
    assert!(is_error_prefixed_text("  [Error] boom"));
    assert!(!is_error_prefixed_text("hello [Error] later"));
}

#[test]
fn permission_auto_answer_selects_first_allow_kind() {
    let params = json!({
        "options": [
            {"kind":"reject_once","optionId":"no"},
            {"kind":"allow_always","optionId":"yes"},
        ]
    });
    let answer = permission_auto_answer(&params).unwrap();
    assert_eq!(answer["outcome"]["optionId"], json!("yes"));
    assert!(permission_auto_answer(&json!({"options":[]})).is_err());
}

#[test]
fn rpc_internal_error_retains_safe_details_instead_of_hiding_the_cause() {
    let response = json!({"jsonrpc":"2.0", "id":4, "error": {
        "code":-32603, "message":"Internal error", "data": {
            "details":"Unknown model alias: missing-model; api_key=sk-private\nprivate stack trace",
            "request": {"prompt":"private conversation"}
        }
    }});
    let AcpLine::Response {
        error: Some(error), ..
    } = parse_acp_line(&response)
    else {
        panic!("expected RPC error");
    };
    assert!(error.message.contains("Unknown model alias: missing-model"));
    assert!(!error.message.contains("sk-private"));
    assert!(!error.message.contains("private stack"));
    assert!(!error.message.contains("private conversation"));
}

#[test]
fn fs_sandbox_rejects_escape() {
    let root = std::env::temp_dir().join(format!("acp-fs-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let err = confine_path_to_workspace(&root, "/etc/passwd", false).expect_err("escape");
    assert!(err.contains("escapes workspace root"), "{err}");
    let nested = confine_path_to_workspace(&root, "sub/file.txt", true).unwrap();
    assert!(nested.starts_with(std::fs::canonicalize(&root).unwrap()));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn unknown_agent_request_returns_method_not_found() {
    let root = std::env::temp_dir();
    let response = answer_agent_request(&root, &json!(3), "totally/unknown", &json!({}));
    assert_eq!(response["error"]["code"], json!(JSONRPC_METHOD_NOT_FOUND));
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_prompt_silent_past_thirty_minutes_runs_to_its_own_response() {
    let directory =
        std::env::temp_dir().join(format!("ccgui-acp-long-prompt-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory).unwrap();
    let received = directory.join("received");
    let release = directory.join("release");
    let response = json!({ "jsonrpc": "2.0", "id": 1, "result": { "stopReason": "end_turn" } });
    let mut command = Command::new("sh");
    command.args([
        "-c",
        &format!(
            "read request; : > '{}'; while [ ! -e '{}' ]; do sleep 0.05; done; echo '{response}'; exec sleep 30",
            received.display(),
            release.display(),
        ),
    ]);
    let mut spawned = spawn_piped_acp(&mut command, "sh", &directory).unwrap();
    let killed = AtomicBool::new(false);
    let mut router = |_: &AcpLine| None::<Value>;
    let (result, silent_for) = tokio::join!(
        spawned.acp.routed(
            "session/prompt",
            json!({ "sessionId": "s-1", "prompt": [] }),
            PROMPT_TIMEOUT,
            &killed,
            Some("s-1"),
            &mut router,
        ),
        async {
            while !received.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            let quiet_since = Instant::now();
            tokio::time::sleep(Duration::from_secs(31 * 60)).await;
            std::fs::write(&release, b"").unwrap();
            quiet_since.elapsed()
        },
    );
    teardown(&mut spawned.child).await;
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(result.unwrap(), json!({ "stopReason": "end_turn" }));
    assert!(silent_for >= Duration::from_secs(31 * 60), "{silent_for:?}");
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn stopping_a_hung_prompt_gives_up_after_the_settle_window() {
    let directory =
        std::env::temp_dir().join(format!("ccgui-acp-hung-prompt-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory).unwrap();
    let received = directory.join("received");
    let mut command = Command::new("sh");
    command.args([
        "-c",
        &format!("cat > '{}'; exec sleep 30", received.display()),
    ]);
    let mut spawned = spawn_piped_acp(&mut command, "sh", &directory).unwrap();
    let killed = AtomicBool::new(false);
    let mut router = |_: &AcpLine| None::<Value>;
    let (result, stopped_at) = timeout(Duration::from_secs(40 * 60), async {
        tokio::join!(
            spawned.acp.routed(
                "session/prompt",
                json!({ "sessionId": "s-1", "prompt": [] }),
                PROMPT_TIMEOUT,
                &killed,
                Some("s-1"),
                &mut router,
            ),
            async {
                tokio::time::sleep(Duration::from_secs(31 * 60)).await;
                killed.store(true, Ordering::SeqCst);
                Instant::now()
            },
        )
    })
    .await
    .expect("Stop must end a hung prompt");
    let settled_in = stopped_at.elapsed();
    let sent = recorded(&received, "\"session/cancel\"");
    teardown(&mut spawned.child).await;
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(result.unwrap_err(), CANCELLED);
    assert!(
        settled_in <= CANCEL_SETTLE_TIMEOUT + KILL_POLL * 2,
        "{settled_in:?}"
    );
    assert!(sent.contains("\"session/cancel\""), "{sent}");
}

#[cfg(unix)]
fn recorded(path: &Path, needle: &str) -> String {
    for _ in 0..300 {
        let sent = std::fs::read_to_string(path).unwrap_or_default();
        if sent.contains(needle) {
            return sent;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn session_state_follows_only_what_changed() {
    let config = |model: &str, effort: &str| {
        json!({"update": {"sessionUpdate": "config_option_update", "configOptions": [
            {"type": "select", "id": "mode", "category": "mode", "currentValue": "default", "options": []},
            {"type": "select", "id": "model", "category": "model", "currentValue": model, "options": []},
            {"type": "select", "id": "reasoning_effort", "category": "thought_level", "currentValue": effort, "options": []}
        ]}})
    };
    let mut known = AcpSessionState {
        mode: Some("default".into()),
        model: Some("auto".into()),
        effort: Some("medium".into()),
        ..Default::default()
    };
    let same = session_state_update(&config("auto", "medium")).unwrap();
    assert!(known.follow(same).is_empty());
    let switched = session_state_update(&config("ultimate", "medium")).unwrap();
    match &known.follow(switched)[..] {
        [EngineEvent::SessionChoice {
            model: Some(model),
            effort: None,
        }] => {
            assert_eq!(model, "ultimate")
        }
        other => panic!("expected a model change, got {other:?}"),
    }
    let mode =
        json!({"update": {"sessionUpdate": "current_mode_update", "currentModeId": "acceptEdits"}});
    let reported = session_state_update(&mode).unwrap();
    assert_eq!(reported.mode.as_deref(), Some("acceptEdits"));
    let title =
        json!({"update": {"sessionUpdate": "session_info_update", "title": " Fix the build "}});
    match &AcpSessionState::default().follow(session_state_update(&title).unwrap())[..] {
        [EngineEvent::SessionTitle(title)] => assert_eq!(title, "Fix the build"),
        other => panic!("expected a title, got {other:?}"),
    }
    let chunk = json!({"update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "hi"}}});
    assert!(session_state_update(&chunk).is_none());
}

#[test]
fn session_id_is_read_from_the_first_field_present() {
    let fields = ["/sessionId", "/session_id", "/id", "/_meta/sessionId"];
    assert_eq!(
        extract_session_id(&json!({ "sessionId": "s-new", "models": {} }), &fields),
        Some("s-new".to_string())
    );
    assert_eq!(
        extract_session_id(&json!({ "_meta": { "sessionId": "s-loaded" } }), &fields),
        Some("s-loaded".to_string())
    );
    assert_eq!(
        extract_session_id(&json!({ "id": "s-id" }), &fields[..2]),
        None
    );
    assert_eq!(
        extract_session_id(&json!({ "session_id": " " }), &fields),
        None
    );
}

#[test]
fn usage_preserves_context_occupancy_and_window() {
    assert_eq!(
        usage_update(
            &json!({"update": {"sessionUpdate": "usage_update", "used": 29000, "size": 262144}})
        ),
        Some(json!({"input_tokens": 29000, "used": 29000, "model_context_window": 262144}))
    );
    assert!(usage_update(&json!({"update": {"sessionUpdate": "agent_message_chunk"}})).is_none());
    let empty =
        usage_update(&json!({"update": {"sessionUpdate": "usage_update", "used": 0, "size": 1}}))
            .unwrap();
    assert_eq!(
        crate::engines::bridge::context_usage(&empty),
        (None, Some(1))
    );
}
