use super::*;
use crate::engines::fake_acp::{core, FakeAcp};

fn built(fake: &FakeAcp) -> BuiltCommand {
    let mut command = tokio::process::Command::new(&fake.bin);
    command.arg("acp");
    BuiltCommand {
        command,
        stdin_payload: None,
        keep_stdin_open: false,
        cleanup_files: Vec::new(),
        preassigned_session_id: None,
    }
}

async fn run(fake: &FakeAcp, req: SendRequest) -> Vec<Value> {
    let (core, _registry, emitter) = core("minimax", "minimax-run");
    run_acp_turn(
        core,
        req,
        built(fake),
        Arc::new(AtomicBool::new(false)),
        4_000_000_123,
    )
    .await;
    emitter.events()
}

fn kinds(events: &[Value]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|event| event["kind"].as_str())
        .collect()
}

fn session(id: &str) -> Value {
    let mut result = model_session_result();
    result["sessionId"] = json!(id);
    result
}

fn say(text: &str) -> Value {
    json!({"sessionId": "mvs_a", "update": {"sessionUpdate": "agent_message_chunk",
        "content": {"type": "text", "text": text}}})
}

#[tokio::test]
async fn a_turn_picks_the_engines_own_model_value_and_permission() {
    let Some(fake) = FakeAcp::new(json!({
        "session/new": {"result": session("mvs_a")},
        "session/prompt": {
            "updates": [
                say("All "),
                say("set"),
                {"sessionId": "mvs_a", "update": {"sessionUpdate": "agent_thought_chunk",
                    "content": {"type": "text", "text": "pondering"}}},
                {"sessionId": "mvs_a", "update": {"sessionUpdate": "tool_call", "toolCallId": "t",
                    "title": "Edit", "status": "in_progress", "rawInput": {"file": "x.rs"}}},
                {"sessionId": "mvs_a", "update": {"sessionUpdate": "tool_call_update", "toolCallId": "t",
                    "status": "failed", "content": [{"type": "content", "content": {"type": "text", "text": "no access"}}]}},
                {"sessionId": "mvs_a", "update": {"sessionUpdate": "usage_update", "used": 900, "size": 204800}},
                {"sessionId": "mvs_a", "update": {"sessionUpdate": "plan", "entries": [
                    {"content": "Edit x.rs", "status": "pending", "priority": "medium"}]}},
            ],
            "asks": [{"method": "elicitation/create", "params": {}}],
            "result": {"stopReason": "end_turn", "usage": {"inputTokens": 30, "outputTokens": 12,
                "cachedReadTokens": 4}},
        },
    })) else {
        return;
    };
    let mut req = SendRequest::for_test(fake.workspace(), "Fix it");
    req.model = Some("minimax/MiniMax-M3".into());
    req.permission = Some("auto".into());
    req.additional_dirs = vec![
        fake.workspace().to_string_lossy().into_owned(),
        "/not/here".into(),
    ];
    let events = run(&fake, req).await;
    let all = serde_json::to_string(&events).unwrap();

    assert_eq!(
        fake.methods(),
        [
            "initialize",
            "session/new",
            "session/set_config_option",
            "session/set_config_option",
            "session/prompt"
        ]
    );
    let options: Vec<Value> = fake
        .lines()
        .into_iter()
        .filter(|line| line["method"] == "session/set_config_option")
        .map(|line| line["params"].clone())
        .collect();
    assert_eq!(options[0]["configId"], "permissionMode");
    assert_eq!(options[0]["value"], "auto");
    assert_eq!(options[1]["configId"], "model");
    assert_eq!(options[1]["value"], "m:minimax:MiniMax-M3:v:thinking");
    assert_eq!(
        fake.request("session/new").unwrap()["params"]["additionalDirectories"],
        json!([fake.workspace().to_string_lossy()])
    );
    let deltas: String = events
        .iter()
        .filter(|event| event["kind"] == "delta")
        .filter_map(|event| event["data"].as_str())
        .collect();
    assert_eq!(deltas, "All set");
    assert!(
        all.contains("pondering") && all.contains("no access") && all.contains("Edit x.rs"),
        "{all}"
    );
    let declined = fake
        .replies()
        .into_iter()
        .find(|reply| reply["id"] == 9000)
        .unwrap();
    assert_eq!(declined["result"]["action"], "decline");
    assert_eq!(kinds(&events).last(), Some(&"done"));
    let done = events.last().unwrap().to_string();
    assert!(
        done.contains("\"totalTokens\":42") && done.contains("cachedReadTokens"),
        "{done}"
    );
}

#[tokio::test]
async fn a_plan_turn_sets_the_plan_mode_and_an_unknown_model_only_warns() {
    let mut result = loaded_in_plan();
    result["sessionId"] = json!("p1");
    let Some(fake) = FakeAcp::new(json!({
        "session/load": {"result": result},
    })) else {
        return;
    };
    let mut req = SendRequest::for_test(fake.workspace(), "Plan it");
    req.session_id = Some("p1".into());
    req.permission = Some("plan".into());
    req.model = Some("other/model".into());
    let events = run(&fake, req).await;
    let all = serde_json::to_string(&events).unwrap();
    assert_eq!(
        fake.methods(),
        [
            "initialize",
            "session/load",
            "session/set_mode",
            "session/prompt"
        ]
    );
    assert_eq!(
        fake.request("session/set_mode").unwrap()["params"]["modeId"],
        "plan"
    );
    assert!(all.contains("model list has no other/model"), "{all}");
    assert_eq!(kinds(&events).last(), Some(&"done"));
}

#[tokio::test]
async fn a_session_left_in_plan_is_taken_out_before_an_ordinary_turn() {
    let mut result = loaded_in_plan();
    result["sessionId"] = json!("p2");
    let Some(fake) = FakeAcp::new(json!({"session/new": {"result": result}})) else {
        return;
    };
    let mut req = SendRequest::for_test(fake.workspace(), "Go");
    req.permission = Some("manual".into());
    run(&fake, req).await;
    assert_eq!(
        fake.request("session/set_mode").unwrap()["params"]["modeId"],
        "default"
    );
    assert_eq!(
        fake.request("session/set_config_option").unwrap()["params"]["value"],
        "default"
    );
}

#[tokio::test]
async fn a_plan_turn_on_an_engine_without_plan_mode_warns() {
    let Some(fake) = FakeAcp::new(json!({"session/new": {"result": {"sessionId": "n"}}})) else {
        return;
    };
    let mut req = SendRequest::for_test(fake.workspace(), "Plan");
    req.permission = Some("plan".into());
    let events = run(&fake, req).await;
    let all = serde_json::to_string(&events).unwrap();
    assert!(all.contains("offers no plan session mode"), "{all}");
    assert!(fake.request("session/set_mode").is_none());
}

#[tokio::test]
async fn setup_failures_end_the_turn_with_the_engines_reason() {
    let Some(fake) = FakeAcp::new(json!({
        "session/new": {"result": session("mvs_a")},
        "session/set_config_option": {"error": {"code": -32000, "message": "model unavailable"}},
    })) else {
        return;
    };
    let mut req = SendRequest::for_test(fake.workspace(), "x");
    req.permission = Some("auto".into());
    let events = run(&fake, req).await;
    let all = serde_json::to_string(&events).unwrap();
    assert!(
        all.contains("MiniMax permission mode `auto` setup failed"),
        "{all}"
    );
    assert!(all.contains("model unavailable"), "{all}");
    assert!(fake.request("session/prompt").is_none());

    let Some(fake) = FakeAcp::new(json!({"session/new": {"result": {"modes": {}}}})) else {
        return;
    };
    let events = run(&fake, SendRequest::for_test(fake.workspace(), "x")).await;
    assert!(serde_json::to_string(&events)
        .unwrap()
        .contains("returned no sessionId"));
}

#[tokio::test]
async fn the_probe_lists_each_model_once_with_the_current_first() {
    let mut result = model_session_result();
    result["configOptions"][1]["currentValue"] = json!("m:minimax:MiniMax-M2.7:v:thinking");
    let Some(fake) = FakeAcp::new(json!({"session/new": {"result": result}})) else {
        return;
    };
    let models = probe_models(&fake.bin).await.unwrap();
    let ids: Vec<&str> = models.iter().map(|model| model.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "minimax/MiniMax-M2.7",
            "minimax/MiniMax-M3",
            "minimax/MiniMax-M2.7-highspeed"
        ]
    );
    assert!(models[0].is_default);
    assert_eq!(fake.argv(), ["acp"]);
    assert_eq!(
        fake.request("session/new").unwrap()["params"]["mcpServers"],
        json!([])
    );
}

#[test]
fn a_prompt_with_pictures_names_their_paths() {
    let dir = tempfile::tempdir().unwrap();
    let blocks = prompt_blocks("Look", &["shot.png".into()], dir.path());
    assert_eq!(blocks.len(), 1);
    let text = blocks[0]["text"].as_str().unwrap();
    assert!(text.starts_with("Look"));
    assert!(text.contains("shot.png"), "{text}");
    assert_eq!(prompt_blocks("Plain", &[], dir.path())[0]["text"], "Plain");
}

#[test]
fn a_failure_with_no_words_falls_back_to_stderr() {
    let stderr = Arc::new(Mutex::new(" not signed in ".to_string()));
    assert_eq!(terminal_message("dead".into(), &stderr), "not signed in");
    let empty = Arc::new(Mutex::new(String::new()));
    assert_eq!(terminal_message("dead".into(), &empty), "dead");
    assert_eq!(
        prompt_usage(&json!({"_meta": {"totalTokens": 5}})).unwrap()["totalTokens"],
        5
    );
    assert!(prompt_usage(&json!({"usage": {"inputTokens": 1}})).is_none());
}
