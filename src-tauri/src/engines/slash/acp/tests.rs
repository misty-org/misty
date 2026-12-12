use super::grok::grok_info_rows;
use super::out_of_turn::has_session_call;
use super::*;

#[test]
fn session_calls_follow_each_engines_handshake() {
    let grok = json!({"protocolVersion": 1, "agentCapabilities": {"loadSession": true,
        "sessionCapabilities": {"list": {}, "resume": {}, "close": {}}}});
    let forks = json!({"protocolVersion": 1, "agentCapabilities": {"loadSession": true,
        "sessionCapabilities": {"fork": {}, "list": {}, "resume": {}}}});
    assert!(has_session_call(&forks, "fork"));
    assert!(has_session_call(&forks, "resume"));
    assert!(!has_session_call(&grok, "fork"));
    assert!(has_session_call(&grok, "resume"));
    assert!(!has_session_call(&json!({}), "resume"));
}

#[test]
fn grok_session_calls_read_its_answers() {
    let forked = json!({"newSessionId": "01a1d856-29df-7f81-a279-92fac4df77db",
        "chatMessagesCopied": 0, "updatesCopied": 0, "planStateCopied": false,
        "newCwd": "/w", "parentSessionId": "01a1d855-85dd-70d2-821a-681dc231020f"});
    assert_eq!(
        text(unwrapped(&forked), "newSessionId").as_deref(),
        Some("01a1d856-29df-7f81-a279-92fac4df77db")
    );
    let info = json!({"result": {"sessionId": "01a1d856", "cwd": "/w",
        "agentName": "grok-build-plan", "model": "grok-4.6", "modelDisplayName": "Grok 4.6",
        "resolvedModelId": null, "apiBackend": "Responses", "turns": 1, "turnIndex": 0,
        "context": {"used": 2907, "total": 500000, "systemPromptTokens": 1350,
            "toolDefinitionsCount": 25, "compactionCount": 0, "turnCount": 0, "toolCallCount": 0,
            "messageCount": 2, "freeTokens": 497093, "usagePct": 1,
            "autoCompactThresholdPercent": 80}}});
    let rows: Vec<(String, String)> = grok_info_rows(unwrapped(&info))
        .into_iter()
        .map(|row| (row.label, row.value))
        .collect();
    let expect = [
        ("Model", "Grok 4.6"),
        ("Agent", "grok-build-plan"),
        ("Turns", "1"),
        ("Context", "2907 of 500000 tokens (1%)"),
        ("Compacts at", "80%"),
        ("Compactions", "0"),
        ("Messages", "2"),
        ("Tool calls", "0"),
        ("Session", "01a1d856"),
        ("Folder", "/w"),
    ];
    assert_eq!(
        rows,
        expect.map(|(label, value)| (label.to_string(), value.to_string()))
    );
    assert!(grok_info_rows(unwrapped(&json!({"result": {}}))).is_empty());
}

#[test]
fn withheld_commands_never_reach_the_menu() {
    crate::engines::reported::acp_update(
        "grok",
        &json!({"sessionUpdate": "available_commands_update", "availableCommands": [
            {"name": "compact", "description": "Compress conversation history to save context window", "input": null},
            {"name": "always-approve", "description": "Toggle always-approve mode (skip all permission prompts)", "input": {"hint": "on|off"}},
            {"name": "session-info", "description": "Show session details (model, turns, context usage)", "input": null}
        ]}),
    );
    let names: Vec<String> = crate::engines::reported::report_of("grok")
        .commands
        .unwrap()
        .into_iter()
        .map(|named| named.name)
        .collect();
    assert_eq!(names, ["compact", "session-info"]);
    crate::engines::reported::forget("grok");
}
