use super::*;
use crate::engines::fake_acp::{core, FakeAcp};

fn chunk(kind: &str, text: &str) -> Value {
    json!({"sessionId": "q-1", "update": {"sessionUpdate": kind, "content": {"type": "text", "text": text}}})
}

fn ready_plan(prompt: Value) -> Value {
    json!({
        "initialize": {"result": {"protocolVersion": 1}},
        "session/new": {"result": {
            "sessionId": "q-1",
            "modes": {"currentModeId": "default"},
            "models": {"currentModelId": "qoder-pro"},
        }},
        "session/prompt": prompt,
    })
}

async fn run(fake: &FakeAcp, req: SendRequest) -> Vec<Value> {
    let (core, _registry, emitter) = core("qoder", "qoder-run");
    run_acp_turn(
        core,
        req,
        fake.bin.clone(),
        Arc::new(AtomicBool::new(false)),
        4_000_000_123,
    )
    .await;
    emitter.events()
}

fn kinds(events: &[Value]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| event.get("kind").and_then(Value::as_str))
        .map(str::to_string)
        .collect()
}

fn text_of(events: &[Value], kind: &str) -> String {
    events
        .iter()
        .filter(|event| event.get("kind").and_then(Value::as_str) == Some(kind))
        .filter_map(|event| event.get("data").and_then(Value::as_str))
        .collect()
}

#[tokio::test]
async fn a_turn_sets_up_the_session_and_streams_its_updates() {
    let Some(fake) = FakeAcp::new(ready_plan(json!({
        "updates": [
            chunk("agent_thought_chunk", "Thinking it over"),
            chunk("agent_message_chunk", "Hello "),
            chunk("agent_message_chunk", "there"),
            {"sessionId": "q-1", "update": {"sessionUpdate": "tool_call", "toolCallId": "t1",
                "title": "Read", "status": "pending", "rawInput": {"path": "a.txt"}}},
            {"sessionId": "q-1", "update": {"sessionUpdate": "tool_call_update", "toolCallId": "t1",
                "status": "completed", "rawOutput": {"text": "file body"}}},
            {"sessionId": "q-1", "update": {"sessionUpdate": "usage_update", "used": 1200, "size": 200000}},
            {"sessionId": "q-1", "update": {"sessionUpdate": "current_mode_update", "currentModeId": "acceptEdits"}},
            {"sessionId": "q-1", "update": {"sessionUpdate": "plan", "entries": [
                {"content": "Read the file", "status": "completed", "priority": "high"}]}},
        ],
        "result": {"stopReason": "end_turn", "usage": {"input_tokens": 10, "context_window": "128000"}},
    }))) else {
        return;
    };
    let mut req = SendRequest::for_test(fake.workspace(), "Say hello");
    req.model = Some(" qoder-max ".into());
    req.effort = Some("high".into());
    let events = run(&fake, req.clone()).await;

    let methods = fake.methods();
    let set_up: Vec<&str> = methods
        .iter()
        .map(String::as_str)
        .filter(|method| *method != "session/set_mode")
        .collect();
    assert_eq!(
        set_up,
        [
            "initialize",
            "session/new",
            "session/set_model",
            "session/set_config_option",
            "session/prompt"
        ]
    );
    assert_eq!(
        fake.request("session/set_model").unwrap()["params"],
        json!({"sessionId": "q-1", "modelId": "qoder-max"})
    );
    assert_eq!(
        fake.request("session/set_config_option").unwrap()["params"]["value"],
        "high"
    );
    let prompt = fake.request("session/prompt").unwrap();
    assert_eq!(prompt["params"]["sessionId"], "q-1");
    assert_eq!(prompt["params"]["prompt"][0]["text"], "Say hello");
    let new = fake.request("session/new").unwrap();
    assert_eq!(
        new["params"]["cwd"],
        fake.workspace().to_string_lossy().as_ref()
    );
    assert_eq!(new["params"]["mcpServers"], json!([]));
    let argv = fake.argv();
    assert_eq!(argv[0], "--acp");
    match launch_level(&req) {
        "bypass" => assert_eq!(argv, ACP_LAUNCH_ARGS),
        "auto" => assert_eq!(argv, ["--acp", "--permission-mode", "accept_edits"]),
        _ => assert_eq!(argv, ["--acp"]),
    }

    let all = serde_json::to_string(&events).unwrap();
    assert_eq!(text_of(&events, "delta"), "Hello there", "{all}");
    assert!(all.contains("Thinking it over"), "{all}");
    assert!(all.contains("a.txt") && all.contains("file body"), "{all}");
    assert!(all.contains("\"q-1\""), "{all}");
    assert!(all.contains("128000"), "{all}");
    assert!(all.contains("Read the file"), "{all}");
    assert!(all.contains("accept_edits"), "{all}");
    assert!(!all.contains("acceptEdits"), "{all}");
    assert_eq!(kinds(&events).last().map(String::as_str), Some("done"));
}

#[tokio::test]
async fn a_saved_session_is_resumed_and_bypass_turns_set_the_mode() {
    let mut plan = ready_plan(json!({"result": {}}));
    plan["session/resume"] = json!({"result": {"modes": {"currentModeId": "default"}}});
    let Some(fake) = FakeAcp::new(plan) else {
        return;
    };
    let mut req = SendRequest::for_test(fake.workspace(), "Again");
    req.session_id = Some("saved-1".into());
    req.permission = Some("bypass".into());
    req.additional_dirs = vec![
        fake.workspace().to_string_lossy().into_owned(),
        "/no/such/folder".into(),
    ];
    let bypass = launch_level(&req) == "bypass";
    let events = run(&fake, req).await;

    let resume = fake.request("session/resume").unwrap();
    assert_eq!(resume["params"]["sessionId"], "saved-1");
    assert_eq!(
        resume["params"]["additionalDirectories"],
        json!([fake.workspace().to_string_lossy()])
    );
    assert!(fake.request("session/new").is_none());
    if bypass {
        assert_eq!(
            fake.request("session/set_mode").unwrap()["params"]["modeId"],
            "bypassPermissions"
        );
    }
    assert_eq!(
        fake.request("session/prompt").unwrap()["params"]["sessionId"],
        "saved-1"
    );
    assert_eq!(kinds(&events).last().map(String::as_str), Some("done"));
}

#[tokio::test]
async fn a_failed_handshake_reports_the_engines_own_words() {
    let Some(fake) = FakeAcp::new(json!({
        "initialize": {"result": {}},
        "session/new": {"error": {"code": -32000, "message": "Authentication required"}},
    })) else {
        return;
    };
    let events = run(&fake, SendRequest::for_test(fake.workspace(), "hi")).await;
    let all = serde_json::to_string(&events).unwrap();
    assert!(all.contains("Authentication required"), "{all}");
    assert!(!all.contains("rpc:"), "{all}");
    assert!(kinds(&events).iter().any(|kind| kind == "error"), "{all}");
    assert!(fake.request("session/prompt").is_none());
}

#[tokio::test]
async fn a_session_without_an_id_is_refused() {
    let Some(fake) = FakeAcp::new(json!({
        "initialize": {"result": {}},
        "session/new": {"result": {"modes": {}}},
    })) else {
        return;
    };
    let events = run(&fake, SendRequest::for_test(fake.workspace(), "hi")).await;
    let all = serde_json::to_string(&events).unwrap();
    assert!(all.contains("returned no sessionId"), "{all}");
}

#[tokio::test]
async fn an_error_the_engine_wrote_as_text_is_the_turns_error() {
    let Some(fake) = FakeAcp::new(ready_plan(json!({
        "updates": [chunk("agent_message_chunk", "[Error] quota exceeded")],
        "error": {"code": -32603, "message": "Internal error"},
    }))) else {
        return;
    };
    let events = run(&fake, SendRequest::for_test(fake.workspace(), "hi")).await;
    let all = serde_json::to_string(&events).unwrap();
    assert!(all.contains("[Error] quota exceeded"), "{all}");
    assert!(!all.contains("Internal error"), "{all}");
}

#[tokio::test]
async fn a_model_the_engine_refuses_names_the_setting() {
    let mut plan = ready_plan(json!({"result": {}}));
    plan["session/set_model"] = json!({"error": {"code": -32602, "message": "unknown model"}});
    let Some(fake) = FakeAcp::new(plan) else {
        return;
    };
    let mut req = SendRequest::for_test(fake.workspace(), "hi");
    req.model = Some("nope".into());
    let events = run(&fake, req).await;
    let all = serde_json::to_string(&events).unwrap();
    assert!(all.contains("Qoder model `nope` setup failed"), "{all}");
}

#[tokio::test]
async fn the_ide_launcher_is_never_run_as_the_cli() {
    let (core, _registry, emitter) = core("qoder", "qoder-launcher");
    let dir = tempfile::tempdir().unwrap();
    run_acp_turn(
        core,
        SendRequest::for_test(dir.path(), "hi"),
        "/Applications/Qoder.app/bin/qoder".into(),
        Arc::new(AtomicBool::new(false)),
        4_000_000_124,
    )
    .await;
    assert!(emitter.text().contains("not the Qoder IDE launcher"));
    assert!(probe_models("/x/qoder").await.is_err());
    assert!(fork_session("/x/qoder", dir.path(), "s", &HashMap::new())
        .await
        .is_err());
}

#[tokio::test]
async fn the_model_probe_reads_what_session_new_lists() {
    let Some(fake) = FakeAcp::new(json!({
        "initialize": {"result": {}},
        "session/new": {"result": {"sessionId": "p", "models": {
            "current_model_id": "b",
            "available_models": [{"id": "a", "displayName": "Model A"}, {"id": "b", "name": "b"}, {"id": "  "}]
        }}},
    })) else {
        return;
    };
    let (models, raw) = probe_models(&fake.bin).await.unwrap();
    assert_eq!(raw["sessionId"], "p");
    let listed: Vec<(&str, Option<&str>, bool)> = models
        .iter()
        .map(|model| (model.id.as_str(), model.name.as_deref(), model.is_default))
        .collect();
    assert_eq!(listed, [("a", Some("Model A"), false), ("b", None, true)]);
    assert_eq!(fake.argv(), ["--acp"]);
    assert_eq!(
        fake.request("session/new").unwrap()["params"]["mcpServers"],
        json!([])
    );
}

#[tokio::test]
async fn a_fork_returns_the_new_session_or_the_engines_reason() {
    let Some(fake) = FakeAcp::new(json!({
        "initialize": {"result": {}},
        "session/fork": {"result": {"sessionId": "forked-2"}},
    })) else {
        return;
    };
    let env = HashMap::from([("QODER_TEST".to_string(), "1".to_string())]);
    let forked = fork_session(&fake.bin, fake.workspace(), "s-1", &env)
        .await
        .unwrap();
    assert_eq!(forked, "forked-2");
    assert_eq!(
        fake.request("session/fork").unwrap()["params"]["sessionId"],
        "s-1"
    );
    assert_eq!(fake.argv(), ["--acp"]);
    let Some(refused) = FakeAcp::new(json!({
        "session/fork": {"error": {"code": -32000, "message": "Session not found"}},
    })) else {
        return;
    };
    let error = fork_session(&refused.bin, refused.workspace(), "s-1", &env)
        .await
        .unwrap_err();
    assert_eq!(error, "Session not found");
    let Some(blank) = FakeAcp::new(json!({"session/fork": {"result": {}}})) else {
        return;
    };
    let error = fork_session(&blank.bin, blank.workspace(), "s-1", &env)
        .await
        .unwrap_err();
    assert!(error.contains("no sessionId"), "{error}");
}

#[test]
fn usage_gains_the_context_window_the_engine_named() {
    assert_eq!(
        attach_context_window(json!({"contextWindow": 5000}))["model_context_window"],
        5000
    );
    assert_eq!(
        attach_context_window(json!({"context_window": "64000"}))["model_context_window"],
        64000
    );
    let kept = attach_context_window(json!({"model_context_window": 7}));
    assert_eq!(kept["model_context_window"], 7);
    let none = attach_context_window(json!({"context_window": 0}));
    assert!(none.get("model_context_window").is_none());
    assert!(attach_context_window(json!({"context_window": "x"}))
        .get("model_context_window")
        .is_none());
}

#[test]
fn modes_take_mistys_names() {
    assert_eq!(misty_mode_id("acceptEdits"), "accept_edits");
    assert_eq!(misty_mode_id("dontAsk"), "dont_ask");
    assert_eq!(misty_mode_id("yolo"), "bypass_permissions");
    assert_eq!(misty_mode_id("bypassPermissions"), "bypass_permissions");
    assert_eq!(misty_mode_id("plan"), "plan");
}

#[test]
fn the_handshake_state_prefers_what_was_asked() {
    let result = json!({
        "configOptions": [{"id": "reasoning_effort", "currentValue": "low"}],
        "modes": {"currentModeId": "acceptEdits"},
        "models": {"currentModelId": "engine-model"},
    });
    let req = SendRequest::for_test("/tmp", "x");
    let state = handshake_state(&result, &req, false);
    assert_eq!(state.mode.as_deref(), Some("accept_edits"));
    assert_eq!(state.model.as_deref(), Some("engine-model"));
    assert_eq!(state.effort.as_deref(), Some("low"));
    let mut asked = SendRequest::for_test("/tmp", "x");
    asked.model = Some("mine".into());
    asked.effort = Some(" ".into());
    let state = handshake_state(&result, &asked, true);
    assert_eq!(state.model.as_deref(), Some("mine"));
    assert_eq!(state.effort.as_deref(), Some("low"));
    assert_eq!(state.mode.as_deref(), Some("bypass_permissions"));
}

#[test]
fn a_failure_with_no_words_falls_back_to_stderr() {
    let view = TurnView::default();
    let stderr = Arc::new(Mutex::new("  token expired \n".to_string()));
    assert_eq!(
        terminal_message(" ".into(), &view, &stderr),
        "token expired"
    );
    let empty = Arc::new(Mutex::new(String::new()));
    assert_eq!(terminal_message(" ".into(), &view, &empty), " ");
    assert_eq!(
        terminal_message("rpc:-1:boom".into(), &view, &stderr),
        "boom"
    );
    let chunks = TurnView {
        pending_error_chunks: vec!["[Error] a".into(), "[Error] b".into()],
        ..Default::default()
    };
    assert_eq!(
        terminal_message("x".into(), &chunks, &stderr),
        "[Error] a\n[Error] b"
    );
    assert_eq!(
        session_setting_error("model", "m", "bad".into()),
        "Qoder model `m` setup failed: bad"
    );
}

#[test]
fn prompt_blocks_carry_the_text_then_each_picture() {
    let dir = tempfile::tempdir().unwrap();
    let blocks = assemble_prompt_blocks("hi", &[], dir.path()).unwrap();
    assert_eq!(blocks, vec![json!({"type": "text", "text": "hi"})]);
    assert!(assemble_prompt_blocks("hi", &["missing.png".into()], dir.path()).is_err());
}
