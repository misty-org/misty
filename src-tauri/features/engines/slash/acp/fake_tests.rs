use super::*;
use crate::engines::fake_acp::FakeAcp;

fn context(fake: &FakeAcp, engine: &str, args: &str) -> Context {
    Context {
        engine: engine.into(),
        account: "ana".into(),
        conversation: "chat".into(),
        folder: Some(fake.workspace().to_path_buf()),
        session: Some("s-1".into()),
        args: args.into(),
        db: database::store::Store::at(fake.workspace().join("data/misty.db")),
    }
}

fn shown(output: &Output) -> Value {
    serde_json::to_value(output).unwrap()
}

const CAN_FORK: &str =
    r#"{"result": {"agentCapabilities": {"sessionCapabilities": {"fork": {}, "resume": {}}}}}"#;

fn handshake(extra: Value) -> Value {
    let mut plan: Value = json!({ "initialize": serde_json::from_str::<Value>(CAN_FORK).unwrap() });
    for (key, value) in extra.as_object().unwrap() {
        plan[key] = value.clone();
    }
    plan
}

#[tokio::test]
async fn a_fork_resumes_the_session_then_forks_it() {
    let Some(fake) = FakeAcp::new(handshake(json!({
        "session/fork": {"result": {"sessionId": " forked-1 "}},
    }))) else {
        return;
    };
    let _path = fake.on_path("kimi");
    let output = run(context(&fake, "kimi", "Branch A"), "fork")
        .await
        .unwrap();
    assert_eq!(
        shown(&output),
        shown(&Output::Fork {
            session: "forked-1".into(),
            title: Some("Branch A".into()),
            prompt: None
        })
    );
    let methods = fake.methods();
    assert_eq!(methods, ["initialize", "session/resume", "session/fork"]);
    let resume = fake.request("session/resume").unwrap();
    assert_eq!(resume["params"]["sessionId"], "s-1");
}

#[tokio::test]
async fn an_engine_that_cannot_fork_says_so() {
    let Some(fake) = FakeAcp::new(json!({"initialize": {"result": {"agentCapabilities": {}}}}))
    else {
        return;
    };
    let _path = fake.on_path("hermes");
    let error = run(context(&fake, "hermes", "do this"), "bg")
        .await
        .unwrap_err();
    assert_eq!(error, "This version of the engine can't fork a session.");
    assert!(!fake.methods().iter().any(|method| method == "session/fork"));
}

#[tokio::test]
async fn a_minimax_fork_before_a_reply_ends_is_explained() {
    let Some(fake) = FakeAcp::new(handshake(json!({
        "session/fork": {"error": {"code": -32000, "message": "message-boundary-not-found"}},
    }))) else {
        return;
    };
    let _path = fake.on_path("mcode");
    let error = run(context(&fake, "minimax", ""), "fork")
        .await
        .unwrap_err();
    assert_eq!(
        error,
        "MiniMax Code forks a session only after a reply has finished."
    );
}

#[tokio::test]
async fn a_hermes_background_prompt_forks_with_the_prompt() {
    let Some(fake) = FakeAcp::new(handshake(json!({
        "session/fork": {"result": {"sessionId": "bg-1"}},
    }))) else {
        return;
    };
    let _path = fake.on_path("hermes");
    let output = run(context(&fake, "hermes", "tidy the docs"), "bg")
        .await
        .unwrap();
    assert_eq!(
        shown(&output),
        shown(&Output::Fork {
            session: "bg-1".into(),
            title: None,
            prompt: Some("tidy the docs".into())
        })
    );
}

#[tokio::test]
async fn a_side_question_runs_in_a_throwaway_fork() {
    let Some(fake) = FakeAcp::new(handshake(json!({
        "session/fork": {"result": {"sessionId": "side-1"}},
        "session/prompt": {
            "updates": [
                {"sessionId": "side-1", "update": {"sessionUpdate": "agent_message_chunk",
                    "content": {"type": "text", "text": "draft"}}},
                {"sessionId": "side-1", "update": {"sessionUpdate": "tool_call", "toolCallId": "x"}},
                {"sessionId": "side-1", "update": {"sessionUpdate": "agent_message_chunk",
                    "content": {"type": "text", "text": " We chose Postgres. "}}},
                {"sessionId": "other", "update": {"sessionUpdate": "agent_message_chunk",
                    "content": {"type": "text", "text": "not this"}}},
            ],
            "asks": [
                {"method": "session/request_permission", "params": {}},
                {"method": "elicitation/create", "params": {}},
                {"method": "terminal/create", "params": {}},
            ],
            "result": {"stopReason": "end_turn"},
        },
        "cli": {"sessions delete": {"stdout": "deleted\n"}},
    }))) else {
        return;
    };
    let _path = fake.on_path("hermes");
    let output = run(context(&fake, "hermes", "what did we pick?"), "btw")
        .await
        .unwrap();
    let shown = shown(&output).to_string();
    assert!(shown.contains("We chose Postgres."), "{shown}");
    assert!(
        !shown.contains("draft") && !shown.contains("not this"),
        "{shown}"
    );
    assert!(shown.contains("what did we pick?"), "{shown}");
    let set_mode = fake.request("session/set_mode").unwrap();
    assert_eq!(
        set_mode["params"],
        json!({"sessionId": "side-1", "modeId": "default"})
    );
    let prompt = fake.request("session/prompt").unwrap();
    assert_eq!(prompt["params"]["sessionId"], "side-1");
    assert!(prompt["params"]["prompt"][0]["text"]
        .as_str()
        .unwrap()
        .ends_with("what did we pick?"));
    let replies = fake.replies();
    let outcome = |id: u64| {
        replies
            .iter()
            .find(|reply| reply["id"] == id)
            .cloned()
            .unwrap()
    };
    assert_eq!(outcome(9000)["result"]["outcome"]["outcome"], "cancelled");
    assert_eq!(outcome(9001)["result"]["action"], "decline");
    assert!(outcome(9002)["error"].is_object());
    assert!(fake
        .argv()
        .windows(4)
        .any(|args| args == ["sessions", "delete", "side-1", "--yes"]));
}

#[tokio::test]
async fn a_refused_side_question_says_why() {
    let Some(fake) = FakeAcp::new(handshake(json!({
        "session/fork": {"result": {"sessionId": "side-2"}},
        "session/prompt": {"result": {"stopReason": "refusal"}},
    }))) else {
        return;
    };
    let path = fake.on_path("hermes");
    let error = run(context(&fake, "hermes", "why?"), "btw")
        .await
        .unwrap_err();
    assert_eq!(error, "The engine refused to answer.");
    drop(path);

    let Some(fake) = FakeAcp::new(handshake(json!({
        "session/fork": {"result": {"sessionId": "s-1"}},
    }))) else {
        return;
    };
    let _path2 = fake.on_path("hermes");
    let error = run(context(&fake, "hermes", "why?"), "btw")
        .await
        .unwrap_err();
    assert_eq!(error, "Hermes forked no session.");
}

#[tokio::test]
async fn a_handshake_failure_reports_the_engines_words() {
    let Some(fake) = FakeAcp::new(json!({
        "initialize": {"error": {"code": -32000, "message": "Not logged in"}},
    })) else {
        return;
    };
    let _path = fake.on_path("kimi");
    let error = run(context(&fake, "kimi", ""), "fork").await.unwrap_err();
    assert_eq!(error, "Not logged in");
}

#[tokio::test]
async fn grok_forks_renames_and_reports_on_its_sessions() {
    let Some(fake) = FakeAcp::new(json!({
        "_x.ai/session/fork": {"result": {"result": {"newSessionId": "g-2"}}},
        "_x.ai/session/rename": {"result": {}},
        "_x.ai/session/info": {"result": {"modelDisplayName": "Grok 4.6", "turns": 3,
            "context": {"used": 50, "total": 100}, "sessionId": "s-1"}},
    })) else {
        return;
    };
    let _path = fake.on_path("grok");
    let forked = run(context(&fake, "grok", "Try B"), "fork").await.unwrap();
    assert_eq!(
        shown(&forked),
        shown(&Output::Fork {
            session: "g-2".into(),
            title: Some("Try B".into()),
            prompt: None
        })
    );
    let fork = fake.request("_x.ai/session/fork").unwrap();
    assert_eq!(fork["params"]["sourceSessionId"], "s-1");
    assert!(run(context(&fake, "grok", ""), "rename").await.is_err());
    let renamed = run(context(&fake, "grok", "New name"), "rename")
        .await
        .unwrap();
    assert_eq!(
        shown(&renamed),
        shown(&Output::Rename {
            title: "New name".into()
        })
    );
    let status = shown(&run(context(&fake, "grok", ""), "status").await.unwrap()).to_string();
    assert!(
        status.contains("Grok 4.6") && status.contains("50 of 100 tokens (50%)"),
        "{status}"
    );
    assert!(fake.methods().iter().any(|method| method == "session/load"));
}

#[tokio::test]
async fn hermes_saves_a_conversation_in_each_format() {
    let Some(fake) = FakeAcp::new(json!({
        "cli": {
            "sessions export": {"stdout": "noise\n{\"id\": \"s-1\", \"messages\": []}\n", "file": "export",
                "body": "# Transcript\n"},
        },
    })) else {
        return;
    };
    let _path = fake.on_path("hermes");
    let saved = run(
        context(&fake, "hermes", "json out/chat.json redact"),
        "save",
    )
    .await
    .unwrap();
    let target = fake.workspace().join("out/chat.json");
    assert!(shown(&saved)
        .to_string()
        .contains("Saved the conversation as JSON"));
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&target).unwrap()).unwrap();
    assert_eq!(written["id"], "s-1");
    let argv = fake.argv();
    assert!(
        argv.windows(2).any(|pair| pair == ["--session-id", "s-1"]),
        "{argv:?}"
    );
    assert!(argv.iter().any(|arg| arg == "--redact"), "{argv:?}");

    let html = run(context(&fake, "hermes", "html page.html"), "save")
        .await
        .unwrap();
    assert!(shown(&html).to_string().contains("HTML"));
    assert!(fake.argv().iter().any(|arg| arg.ends_with("page.html")));

    let usage = run(context(&fake, "hermes", ""), "save").await.unwrap();
    assert!(shown(&usage).to_string().contains("/save <format>"));
    assert!(run(context(&fake, "hermes", "pdf"), "save").await.is_err());
}

#[tokio::test]
async fn a_failed_hermes_export_reports_its_last_line() {
    let Some(fake) = FakeAcp::new(json!({
        "cli": {"sessions export": {"stderr": "warming up\nsession s-1 not found\n", "code": 2}},
    })) else {
        return;
    };
    let path = fake.on_path("hermes");
    let error = run(context(&fake, "hermes", "json x.json"), "save")
        .await
        .unwrap_err();
    assert_eq!(error, "session s-1 not found");
    drop(path);
    let Some(empty) = FakeAcp::new(json!({"cli": {"sessions export": {"stdout": "nothing\n"}}}))
    else {
        return;
    };
    let _path2 = empty.on_path("hermes");
    let error = run(context(&empty, "hermes", "json x.json"), "save")
        .await
        .unwrap_err();
    assert_eq!(error, "Hermes exported nothing for this session.");
}

#[tokio::test]
async fn misty_answers_some_commands_without_the_engine() {
    let Some(fake) = FakeAcp::new(json!({})) else {
        return;
    };
    let rollback = run(context(&fake, "hermes", "2"), "rollback")
        .await
        .unwrap();
    assert!(shown(&rollback).to_string().contains("rewind the chat"));
    let list = run(context(&fake, "hermes", ""), "rollback").await.unwrap();
    assert!(shown(&list).to_string().contains("No checkpoints found"));
    assert_eq!(
        run(context(&fake, "hermes", ""), "btw").await.unwrap_err(),
        "Usage: /btw <question>"
    );
    assert_eq!(
        run(context(&fake, "hermes", ""), "bg").await.unwrap_err(),
        "Usage: /bg <prompt>"
    );
    let mut no_folder = context(&fake, "kimi", "");
    no_folder.folder = None;
    assert_eq!(
        run(no_folder, "fork").await.unwrap_err(),
        "Link this chat to a folder first."
    );
    let mut no_session = context(&fake, "kimi", "");
    no_session.session = None;
    assert!(run(no_session, "fork")
        .await
        .unwrap_err()
        .contains("no session yet"));
    assert!(run(context(&fake, "kimi", ""), "status").await.is_err());
}
