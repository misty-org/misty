use super::*;

fn server(name: &str, on: bool, entry: Value) -> Server {
    Server {
        id: format!("claude:{name}"),
        name: name.to_owned(),
        place: "Claude Code",
        on,
        kind: Kind::Theirs(entry),
    }
}

#[test]
fn a_server_is_found_by_its_name_and_the_one_that_is_on_first() {
    let all = || {
        vec![
            server("GitHub", false, json!({ "command": "old" })),
            server("github", true, json!({ "command": "new" })),
        ]
    };
    assert_eq!(pick(all(), "GITHUB").ok().unwrap().runs().1, "new");
    assert_eq!(pick(all(), "claude:GitHub").ok().unwrap().runs().1, "old");
    let why = pick(all(), "linear").err().unwrap();
    assert!(why.contains("GitHub, github"), "{why}");
}

#[test]
fn what_runs_a_server_is_said_without_what_could_be_a_key() {
    for (entry, said) in [
        (
            json!({ "command": "/opt/bin/npx", "args": ["-y", "x", "--token", "abc"] }),
            ("program", "npx"),
        ),
        (
            json!({ "url": "https://me:pw@tools.example.com/s3cret/mcp?key=1" }),
            ("site", "tools.example.com"),
        ),
    ] {
        let (kind, runs) = server("x", true, entry).runs();
        assert_eq!((kind, runs.as_str()), said);
    }
}

#[test]
fn a_servers_keys_are_hidden_and_its_plain_settings_are_not() {
    let target = their_target(&json!({
        "command": "npx",
        "args": ["tool", "--api-key", "abcdef123"],
        "env": { "API_TOKEN": "tok-123456", "MODE": "production", "PORT": 9000 },
    }));
    let hidden: Vec<&str> = target.hidden.iter().map(|key| key.as_str()).collect();
    assert_eq!(hidden, ["tok-123456", "abcdef123"]);
    let target = their_target(&json!({
        "type": "sse", "url": "https://x.example.com/sse", "headers": { "Authorization": "Bearer abc.def" },
    }));
    assert!(target.hidden.iter().any(|key| key.as_str() == "abc.def"));
    assert!(matches!(target.how, How::Address { stream: true, .. }));
}

#[test]
fn a_new_server_is_read_and_never_holds_a_key() {
    let name = |args: Value| read_new(&args).map(|new| new.name);
    assert!(
        name(json!({ "server": "files", "argv": ["npx", "-y", "files-server", "/tmp"] })).is_ok()
    );
    assert!(name(json!({ "server": "web", "url": "https://x.example.com/mcp", "secretNames": ["Authorization"] })).is_ok());
    for wrong in [
        json!({ "server": "misty", "argv": ["npx"] }),
        json!({ "server": "a b", "argv": ["npx"] }),
        json!({ "server": "a" }),
        json!({ "server": "a", "argv": ["npx"], "url": "https://x.example.com" }),
        json!({ "server": "a", "url": "http://x.example.com/mcp" }),
        json!({ "server": "a", "url": "https://me:pw@x.example.com/mcp" }),
        json!({ "server": "a", "url": "https://x.example.com/mcp?api_key=abc" }),
        json!({ "server": "a", "argv": ["x", "--token", "abc"] }),
        json!({ "server": "a", "argv": ["x", "--api-key=abc"] }),
        json!({ "server": "a", "argv": ["x\nrm -rf /"] }),
        json!({ "server": "a", "argv": ["x"], "secretNames": ["sk-abcdef0123456789"] }),
    ] {
        assert!(name(wrong.clone()).is_err(), "{wrong}");
    }
}

#[test]
fn the_owner_sees_exactly_what_would_run() {
    let ask = json!({ "server": "files", "argv": ["npx", "-y", "my server", ""], "secretNames": ["API_KEY"] });
    let question = before_adding(&ask).unwrap();
    assert!(question.contains(r#"npx -y "my server" """#), "{question}");
    assert!(question.contains("API_KEY"));
    assert_eq!(before_adding(&json!({ "server": "files" })), None);
}

#[test]
fn a_key_is_kept_under_the_servers_own_name() {
    let name = vault_name("srv_0a1b2c3d4e5f60718293", "X-Api-Key");
    assert_eq!(name, "MCP_0a1b2c3d4e5f_X_Api_Key");
}

#[test]
fn an_answer_is_cut_and_says_what_is_missing() {
    let parts = [
        json!({ "type": "text", "text": "a".repeat(MOST_TEXT + 5) }),
        json!({ "type": "image", "mimeType": "image/png", "data": "aGk=" }),
        json!({ "type": "resource", "resource": { "uri": "x://1", "mimeType": "audio/wav", "blob": "aGkh" } }),
    ];
    let output = told("x", &parts, None);
    assert_eq!(output.images.len(), 1);
    assert_eq!(output.data["text"].as_str().unwrap().len(), MOST_TEXT);
    let note = output.data["note"].as_str().unwrap();
    assert!(
        note.contains("audio/wav of 3 bytes") && note.contains("100005 characters"),
        "{note}"
    );

    // The same thing twice is said once.
    let parts = [json!({ "type": "text", "text": "{\"n\": 1}" })];
    let output = told("x", &parts, Some(&json!({ "n": 1 })));
    assert_eq!(output.data, json!({ "server": "x", "data": { "n": 1 } }));
}

#[test]
fn values_come_from_the_environment_where_a_file_says_so() {
    assert_eq!(filled("a${MISTY_NOT_SET_ANYWHERE:-b}c"), "abc");
    assert_eq!(filled("a${MISTY_NOT_SET_ANYWHERE}c"), "ac");
    assert_eq!(filled("a${open"), "a${open");
}

#[tokio::test]
async fn a_connection_outlives_its_chat_only_for_a_while() {
    let lines = Arc::new(Lines::default());
    drop(lines.line("chat", "x 1"));
    lines.rest("chat");
    assert!(!lines.sweep());
    let long_ago = Instant::now().checked_sub(IDLE_AFTER);
    if let (Some(long_ago), Some(line)) = (long_ago, lock(&lines.open).values().next()) {
        *lock(&line.used) = long_ago;
    }
    assert!(lines.sweep());
}
