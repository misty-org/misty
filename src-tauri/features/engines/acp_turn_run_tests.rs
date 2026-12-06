use super::*;
use crate::engines::fake_acp::{core, FakeAcp};

fn built(fake: &FakeAcp, args: &[&str]) -> BuiltCommand {
    let mut command = Command::new(&fake.bin);
    command.args(args);
    BuiltCommand {
        command,
        stdin_payload: None,
        keep_stdin_open: false,
        cleanup_files: Vec::new(),
        preassigned_session_id: None,
    }
}

async fn run(fake: &FakeAcp, engine: &str, req: SendRequest) -> Vec<Value> {
    let (core, _registry, emitter) = core(engine, "acp-run");
    run_acp_turn(
        core,
        req,
        built(fake, &["acp"]),
        Arc::new(AtomicBool::new(false)),
        4_000_000_123,
    )
    .await;
    emitter.events()
}

fn of_kind<'a>(events: &'a [Value], kind: &str) -> Vec<&'a Value> {
    events
        .iter()
        .filter(|event| event["kind"] == kind)
        .collect()
}

fn update(session: &str, body: Value) -> Value {
    json!({"sessionId": session, "update": body})
}

fn say(session: &str, text: &str) -> Value {
    update(
        session,
        json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}}),
    )
}

#[tokio::test]
async fn a_generic_turn_opens_a_session_and_reports_what_the_agent_did() {
    let workspace_file = "notes.txt";
    let Some(fake) = FakeAcp::new(json!({
        "initialize": {"result": {"agentCapabilities": {}}},
        "session/new": {"result": {"sessionId": "s-9"}},
        "session/prompt": {
            "updates": [
                say("s-9", "Done "),
                say("s-9", "now"),
                update("s-9", json!({"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "hmm"}})),
                update("s-9", json!({"sessionUpdate": "tool_call", "toolCallId": "t1", "title": "Bash",
                    "status": "pending", "rawInput": {"command": "ls"}})),
                update("s-9", json!({"sessionUpdate": "tool_call_update", "toolCallId": "t1",
                    "status": "failed", "content": [{"type": "content", "content": {"type": "text", "text": "denied"}}]})),
                update("s-9", json!({"sessionUpdate": "usage_update", "used": 50, "size": 1000})),
            ],
            "asks": [
                {"method": "fs/read_text_file", "params": {"sessionId": "s-9", "path": workspace_file}},
                {"method": "x/unknown", "params": {}},
            ],
            "result": {"stopReason": "end_turn", "usage": {"inputTokens": 120, "cachedReadTokens": 20,
                "outputTokens": 7, "thoughtTokens": 3}},
        },
    })) else {
        return;
    };
    std::fs::write(fake.workspace().join(workspace_file), "kept notes").unwrap();
    let events = run(
        &fake,
        "acp-test",
        SendRequest::for_test(fake.workspace(), "Look"),
    )
    .await;
    let all = serde_json::to_string(&events).unwrap();

    assert_eq!(
        fake.methods(),
        ["initialize", "session/new", "session/prompt"]
    );
    assert_eq!(fake.argv(), ["acp"]);
    assert_eq!(
        fake.request("initialize").unwrap()["params"],
        initialize_params()
    );
    let deltas: String = of_kind(&events, "delta")
        .iter()
        .filter_map(|event| event["data"].as_str())
        .collect();
    assert_eq!(deltas, "Done now", "{all}");
    assert!(
        all.contains("hmm") && all.contains("ls") && all.contains("denied"),
        "{all}"
    );
    assert!(all.contains("\"s-9\""), "{all}");
    let replies = fake.replies();
    let read = replies.iter().find(|reply| reply["id"] == 9000).unwrap();
    assert_eq!(read["result"]["content"], "kept notes", "{replies:?}");
    let unknown = replies.iter().find(|reply| reply["id"] == 9001).unwrap();
    assert!(unknown["error"]["message"].is_string(), "{replies:?}");
    let done = of_kind(&events, "done");
    assert_eq!(done.len(), 1, "{all}");
    let finished = done[0].to_string();
    assert!(
        finished.contains("\"inputTokens\":100") && finished.contains("\"cacheRead\":20"),
        "{finished}"
    );
}

#[tokio::test]
async fn a_saved_session_loads_and_a_refused_load_starts_a_new_one() {
    let Some(fake) = FakeAcp::new(json!({
        "session/load": {"result": {}},
        "session/prompt": {"result": {"_meta": {"inputTokens": 4, "outputTokens": 6, "cachedReadTokens": 1}}},
    })) else {
        return;
    };
    let mut req = SendRequest::for_test(fake.workspace(), "again");
    req.session_id = Some("old-1".into());
    let events = run(&fake, "acp-test", req.clone()).await;
    assert_eq!(
        fake.methods(),
        ["initialize", "session/load", "session/prompt"]
    );
    assert_eq!(
        fake.request("session/prompt").unwrap()["params"]["sessionId"],
        "old-1"
    );
    let done = of_kind(&events, "done")[0].to_string();
    assert!(done.contains("\"totalTokens\":10"), "{done}");

    let Some(refused) = FakeAcp::new(json!({
        "session/load": {"error": {"code": -32002, "message": "gone"}},
        "session/new": {"result": {"_meta": {"sessionId": "fresh-2"}}},
    })) else {
        return;
    };
    let mut req = SendRequest::for_test(refused.workspace(), "again");
    req.session_id = Some("old-1".into());
    run(&refused, "acp-test", req).await;
    assert_eq!(
        refused.methods(),
        [
            "initialize",
            "session/load",
            "session/new",
            "session/prompt"
        ]
    );
    assert_eq!(
        refused.request("session/prompt").unwrap()["params"]["sessionId"],
        "fresh-2"
    );
}

#[tokio::test]
async fn a_question_from_the_agent_is_parked_then_settled_when_the_turn_ends() {
    let Some(fake) = FakeAcp::new(json!({
        "session/new": {"result": {"sessionId": "q"}},
        "session/prompt": {
            "asks": [
                {"method": ASK_METHOD, "params": {"toolCallId": "call-7", "questions": [
                    {"question": "Which colour?", "options": [{"label": "Red"}, {"label": "Blue"}]}]}},
                {"method": ASK_METHOD, "params": {"questions": []}},
            ],
            "result": {},
        },
    })) else {
        return;
    };
    let events = run(
        &fake,
        "acp-test",
        SendRequest::for_test(fake.workspace(), "ask"),
    )
    .await;
    let all = serde_json::to_string(&events).unwrap();
    let asked = of_kind(&events, "question");
    assert_eq!(asked.len(), 1, "{all}");
    let asked = asked[0].to_string();
    assert!(
        asked.contains("Which colour?") && asked.contains("Q1"),
        "{asked}"
    );
    assert!(asked.contains("call-7"), "{asked}");
    let replies = fake.replies();
    let dismissed = replies.iter().find(|reply| reply["id"] == 9001).unwrap();
    assert_eq!(dismissed["result"]["outcome"], DISMISS_OUTCOME);
    assert!(
        replies.iter().all(|reply| reply["id"] != 9000),
        "{replies:?}"
    );
}

#[tokio::test]
async fn a_helper_the_agent_spawns_has_its_own_steps() {
    let Some(fake) = FakeAcp::new(json!({
        "session/new": {"result": {"sessionId": "parent"}},
        "session/prompt": {
            "updates": [
                update("parent", json!({"sessionUpdate": "tool_call", "toolCallId": "h1", "title": "spawn_subagent",
                    "status": "pending", "rawInput": {"description": "Check the tests", "run_in_background": false}})),
                update("child-1", json!({"sessionUpdate": "tool_call", "toolCallId": "c1", "title": "Grep",
                    "status": "pending", "rawInput": {"pattern": "fn"}})),
                update("child-1", json!({"sessionUpdate": "tool_call", "toolCallId": "c1", "title": "Grep",
                    "status": "completed", "rawOutput": "3 matches"})),
                say("child-1", "ignored child chatter"),
                update("parent", json!({"sessionUpdate": "tool_call_update", "toolCallId": "h1",
                    "status": "completed", "rawOutput": {"text": "all green"}})),
            ],
            "result": {},
        },
    })) else {
        return;
    };
    let events = run(
        &fake,
        "acp-test",
        SendRequest::for_test(fake.workspace(), "go"),
    )
    .await;
    let all = serde_json::to_string(&events).unwrap();
    assert!(all.contains("Check the tests"), "{all}");
    assert!(
        all.contains("3 matches") && all.contains("all green"),
        "{all}"
    );
    assert!(!all.contains("ignored child chatter"), "{all}");
    assert!(all.contains("\"h1\""), "{all}");
}

#[tokio::test]
async fn a_dead_handshake_reports_its_stderr_or_rpc_words() {
    let Some(fake) = FakeAcp::new(json!({
        "initialize": {"stderr": "login required", "exit": true, "silent": true},
    })) else {
        return;
    };
    let events = run(
        &fake,
        "acp-test",
        SendRequest::for_test(fake.workspace(), "hi"),
    )
    .await;
    let errors = of_kind(&events, "error");
    assert_eq!(errors.len(), 1, "{events:?}");
    assert!(errors[0]["data"]
        .as_str()
        .unwrap()
        .contains("login required"));

    let Some(fake) = FakeAcp::new(json!({
        "session/new": {"error": {"code": -32000, "message": "no credits left"}},
    })) else {
        return;
    };
    let events = run(
        &fake,
        "acp-test",
        SendRequest::for_test(fake.workspace(), "hi"),
    )
    .await;
    let said = of_kind(&events, "error")[0]["data"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(said.ends_with("no credits left"), "{said}");
    assert!(!said.starts_with("rpc:"), "{said}");
}

#[tokio::test]
async fn a_grok_plan_request_becomes_a_plan_review() {
    let Some(fake) = FakeAcp::new(json!({
        "session/new": {"result": {"sessionId": "g"}},
        "session/prompt": {
            "asks": [{"method": "_x.ai/exit_plan_mode", "params": {"planContent": "1. Do it", "toolCallId": "p1"}}],
            "result": {},
        },
    })) else {
        return;
    };
    let events = run(
        &fake,
        "grok",
        SendRequest::for_test(fake.workspace(), "plan"),
    )
    .await;
    let all = serde_json::to_string(&events).unwrap();
    assert!(all.contains("1. Do it"), "{all}");
}

#[tokio::test]
async fn grok_takes_mistys_context_as_session_rules_and_the_turn_as_typed() {
    for (engine, session) in [("grok", None), ("grok", Some("g")), ("acp-test", None)] {
        let Some(fake) = FakeAcp::new(json!({
            "session/new": {"result": {"sessionId": "g"}},
            "session/load": {"result": {}},
            "session/prompt": {"result": {"stopReason": "end_turn"}},
        })) else {
            return;
        };
        let req = SendRequest {
            session_id: session.map(str::to_string),
            system: Some("# Who you are\nYou are Juno.".into()),
            ..SendRequest::for_test(fake.workspace(), "/compact")
        };
        run(&fake, engine, req).await;
        let opened = fake.request("session/new");
        let rules = opened.as_ref().and_then(|line| {
            line["params"]["_meta"]["rules"]
                .as_str()
                .map(str::to_string)
        });
        match (engine, session) {
            ("grok", None) => {
                assert_eq!(rules.as_deref(), Some("# Who you are\nYou are Juno."))
            }
            ("grok", Some(_)) => assert!(opened.is_none(), "a loaded session keeps its rules"),
            _ => assert_eq!(rules, None),
        }
        let load = fake.request("session/load");
        assert!(load.is_none_or(|line| line["params"].get("_meta").is_none()));
        let prompt = fake.request("session/prompt").unwrap();
        assert_eq!(
            prompt["params"]["prompt"],
            json!([{"type": "text", "text": "/compact"}])
        );
    }
}

#[test]
fn usage_comes_from_the_result_or_its_meta() {
    assert_eq!(prompt_usage(&json!({})), None);
    assert_eq!(prompt_usage(&json!({"_meta": {"inputTokens": 3}})), None);
    assert_eq!(
        prompt_usage(&json!({"_meta": {"totalTokens": 9}})),
        Some(json!({"totalTokens": 9}))
    );
    assert_eq!(
        prompt_usage(&json!({"usage": {"inputTokens": 5, "cachedReadTokens": 9}})),
        Some(json!({"inputTokens": 0, "cacheRead": 9}))
    );
    assert_eq!(turn_usage(&json!({"usage": {}})), None);
}

#[test]
fn only_spawning_tools_start_helpers() {
    assert!(spawns_helper("spawn_subagent"));
    assert!(spawns_helper("Invoke Subagent"));
    assert!(spawns_helper("invoke-subagent"));
    assert!(!spawns_helper("Read"));
}

#[test]
fn answers_must_be_labels() {
    assert!(answer_outcome(Some(&json!(["x"]))).is_err());
    assert!(answer_outcome(Some(&json!({"q": 3}))).is_err());
    assert_eq!(
        answer_outcome(Some(&json!({"q": ["a", "b"]}))).unwrap()["outcome"],
        ACCEPTED_OUTCOME
    );
    assert!(answer_frame(&json!({}), None).is_err());
}
