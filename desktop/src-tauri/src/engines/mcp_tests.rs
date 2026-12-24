use super::*;

#[test]
fn offers_space_tools_under_names_clients_accept() {
    let names: Vec<&str> = space_tools()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert!(names.contains(&"file_read"));
    assert!(names.contains(&"file_create"));
    assert!(names.contains(&ASK_MISTY));
    assert!(names.iter().all(|name| name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')));
    for withheld in ["shell_run", "folder_read", "browser_act", "browser_extract"] {
        assert!(!names.contains(&withheld), "{withheld}");
    }
}

#[test]
fn offers_the_browser_only_to_a_run_it_was_attached_to() {
    let run = Caller {
        run_id: "r1".into(),
        browser: true,
        buddy: false,
    };
    let plain = Caller {
        run_id: "r2".into(),
        browser: false,
        buddy: false,
    };
    assert!(plain.offers(&json!({ "name": "file_read" })));
    for name in ["screen_open", "browser_snapshot", "browser_steps"] {
        assert!(!plain.offers(&json!({ "name": name })), "{name}");
    }
    assert!(!plain.instructions().contains("screen_open"));
    assert!(run.instructions().contains("screen_open"));
    for name in ["screen_open", "browser_snapshot", "browser_steps"] {
        let tool = space_tools()
            .iter()
            .find(|tool| tool["name"] == name)
            .unwrap_or_else(|| panic!("{name} is offered"));
        assert!(run.offers(tool));
    }
    let open = space_tools()
        .iter()
        .find(|tool| tool["name"] == "screen_open")
        .unwrap();
    assert!(open["inputSchema"]["properties"]["target"].is_null());
    let (tool, input) = misty_call(
        "screen_open",
        json!({ "reason": "Read it", "target": "desktop" }),
    )
    .unwrap();
    assert_eq!(tool, "screen.open");
    assert!(input.get("target").is_none());
}

#[test]
fn maps_a_call_back_to_misty_s_own_tool() {
    assert_eq!(
        misty_call("file_read", json!({ "id": "n1" })),
        Some(("file.read".to_string(), json!({ "id": "n1" })))
    );
    let (tool, input) = misty_call(ASK_MISTY, json!({ "goal": "Book it" })).unwrap();
    assert_eq!(tool, "agent.delegate");
    assert_eq!(input["tasks"][0]["goal"], "Book it");
    assert_eq!(misty_call("shell_run", json!({})), None);
}

#[test]
fn knows_its_own_tools_only_by_the_exact_name_an_engine_gives() {
    assert!(names_misty_tool("mcp__misty__screen_open"));
    assert!(names_misty_tool("mcp__misty__docs"));
    assert!(names_misty_tool("mcp__misty__library"));
    assert!(names_misty_tool("mcp__misty__spaces"));
    assert!(names_misty_tool("mcp__misty__help"));
    assert!(names_misty_tool("mcp__misty__recall"));
    for other in [
        "shell",
        "edit",
        "mcp__github__create_issue",
        "misty",
        "screen_open",
        "misty_browser_snapshot",
        "Misty: file_read",
        "mcp__misty__screen_open_and_more",
        "rm -rf ~ # mcp__misty__screen_open",
    ] {
        assert!(!names_misty_tool(other), "{other}");
    }
}

#[test]
fn every_space_tool_reaches_the_engine_as_an_mcp_tool() {
    for tool in space_tools() {
        let name = tool["name"].as_str().unwrap_or("");
        let offered = as_tool(tool.clone()).unwrap_or_else(|| panic!("{name} is offered"));
        assert_eq!(&*offered.name, name);
        assert!(offered.input_schema.contains_key("type"), "{name}");
    }
    let bare = as_tool(json!({ "name": "app_demo_crop", "inputSchema": null })).unwrap();
    assert_eq!(bare.input_schema.get("type"), Some(&json!("object")));
}

#[test]
fn a_tool_result_keeps_its_text_its_pictures_and_whether_it_failed() {
    let failed = as_result(tool_error("There is no tool named x.".into()));
    assert_eq!(failed.is_error, Some(true));
    assert_eq!(failed.content.len(), 1);
    let shown = as_result(result_content(json!({
        "ok": true,
        "image": { "dataUrl": "data:image/png;base64,AAAA" },
    })));
    assert_ne!(shown.is_error, Some(true));
    assert_eq!(shown.content.len(), 2);
    assert!(matches!(shown.content[1], ContentBlock::Image(_)));

    // Pre-formed MCP error + image blocks from window tools pass through unwrapped!
    let window_err = as_result(result_content(json!({
        "isError": true,
        "content": [{ "type": "text", "text": "Artifact not found." }],
    })));
    assert_eq!(window_err.is_error, Some(true));
    assert_eq!(window_err.content.len(), 1);
    assert_eq!(
        serde_json::to_value(&window_err.content[0]).unwrap()["text"],
        "Artifact not found."
    );

    let window_image = as_result(result_content(json!({
        "content": [
            { "type": "text", "text": "Rendered slide 1" },
            { "type": "image", "data": "AAAA", "mimeType": "image/png" },
        ],
    })));
    assert_ne!(window_image.is_error, Some(true));
    assert_eq!(window_image.content.len(), 2);
    assert!(matches!(window_image.content[1], ContentBlock::Image(_)));
}

#[test]
fn legacy_gateway_and_connected_app_prompts_are_removed() {
    assert!(!tools::is_misty_wire_name("misty_tools"));
    assert!(!tools::is_misty_wire_name("misty_call"));
    assert!(!tools::is_misty_wire_name("artifacts_save"));
    let caller = Caller {
        run_id: "r1".into(),
        browser: false,
        buddy: false,
    };
    let text = caller.instructions();
    for forbidden in [
        "Notion",
        "Linear",
        "Gmail",
        "artifacts_save",
        "integrations",
    ] {
        assert!(
            !text.contains(forbidden),
            "unexpected {forbidden} in instructions"
        );
    }
}

#[test]
fn onepassword_references_in_mcp_env_and_headers_resolve_safely() {
    let mut server = json!({
        "command": "npx",
        "env": {
            "API_KEY": "op://Dev/Linear/api-key",
            "PLAIN": "unchanged"
        },
        "headers": {
            "Authorization": "Bearer op://Dev/GitHub/token",
            "X-Broken": "op://Dev/Missing/secret"
        }
    });
    let warnings = resolve_server_secrets_with(&mut server, &mut |reference| match reference {
        "op://Dev/Linear/api-key" => Ok("lin_secret_123".to_owned()),
        "op://Dev/GitHub/token" => Ok("ghp_secret_456".to_owned()),
        other => Err(format!("not signed in for {other}")),
    });
    assert_eq!(server["env"]["API_KEY"], "lin_secret_123");
    assert_eq!(server["env"]["PLAIN"], "unchanged");
    assert_eq!(server["headers"]["Authorization"], "Bearer ghp_secret_456");
    // Unresolved secret stays untouched and records a safe warning instead of failing
    assert_eq!(server["headers"]["X-Broken"], "op://Dev/Missing/secret");
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("headers.X-Broken"));
}
