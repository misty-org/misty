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
    let err = confine_path_to_workspace(&root, "/etc/passwd").expect_err("escape");
    assert!(err.contains("escapes workspace root"), "{err}");
    let nested = confine_path_to_workspace(&root, "sub/file.txt").unwrap();
    assert!(nested.starts_with(std::fs::canonicalize(&root).unwrap()));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_missing_folder_cannot_hide_a_step_out_of_the_workspace() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("ws");
    std::fs::create_dir_all(&root).unwrap();
    for sneaky in [
        format!("{}/missing/../../escape.txt", root.display()),
        "missing/../../escape.txt".to_string(),
        "missing/deeper/../../../escape.txt".to_string(),
    ] {
        let err = confine_path_to_workspace(&root, &sneaky).expect_err(&sneaky);
        assert!(err.contains("escapes workspace root"), "{err}");
    }
    let params = json!({ "path": format!("{}/missing/../../escape.txt", root.display()),
                         "content": "out" });
    assert!(handle_fs_write(&root, &params).is_err());
    assert!(!parent.path().join("escape.txt").exists());
    assert!(!root.join("missing").exists());
    assert!(handle_fs_write(&root, &json!({ "path": "kept/in.txt", "content": "in" })).is_ok());
    assert_eq!(
        std::fs::read_to_string(root.join("kept/in.txt")).unwrap(),
        "in"
    );
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_workspace_is_outside_it() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("ws");
    let away = parent.path().join("away");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&away).unwrap();
    std::os::unix::fs::symlink(&away, root.join("door")).unwrap();
    assert!(confine_path_to_workspace(&root, "door/new.txt").is_err());
    assert!(handle_fs_write(&root, &json!({ "path": "door/new.txt", "content": "x" })).is_err());
    assert!(!away.join("new.txt").exists());
}

#[test]
fn a_permission_out_of_a_turn_is_declined() {
    let asked = json!({
        "options": [
            { "optionId": "yes", "kind": "allow_once", "name": "Allow" },
            { "optionId": "no", "kind": "reject_once", "name": "Reject" },
        ]
    });
    assert_eq!(
        permission_declined(&asked),
        json!({ "outcome": { "outcome": "selected", "optionId": "no" } })
    );
    assert_eq!(
        permission_declined(&json!({})),
        json!({ "outcome": { "outcome": "cancelled" } })
    );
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
            None::<Duration>,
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
                None::<Duration>,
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
