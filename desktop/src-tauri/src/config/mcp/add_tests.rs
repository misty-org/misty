use super::*;

#[test]
fn plugin_import_refuses_existing_reserved_and_unverifiable_names() {
    assert!(check_new_server("alpha", false, ["beta"].into_iter()).is_ok());
    assert!(check_new_server("Alpha", false, ["alpha"].into_iter()).is_err());
    assert!(check_new_server("MISTY", false, [].into_iter()).is_err());
    assert!(check_new_server("beta", true, [].into_iter()).is_err());
}

#[test]
fn only_reviewed_imports_request_create_only_behavior() {
    let plain = request("codex", "demo", stdio("runner", &["a b", "--allow"]));
    assert!(!plain.if_absent);
    let reviewed: McpAddRequest = serde_json::from_value(serde_json::json!({
        "engine":"codex", "name":"demo", "ifAbsent": true, "target": stdio("runner", &["a b", "--allow"])
    })).unwrap();
    assert!(reviewed.if_absent);
    assert_eq!(
        add_command(&plain).unwrap(),
        add_command(&reviewed).unwrap()
    );
}

fn request(engine: &str, name: &str, target: serde_json::Value) -> McpAddRequest {
    serde_json::from_value(serde_json::json!({
        "engine": engine,
        "name": name,
        "target": target,
    }))
    .unwrap()
}

fn stdio(command: &str, args: &[&str]) -> serde_json::Value {
    serde_json::json!({ "transport": "stdio", "command": command, "args": args })
}

fn http(url: &str) -> serde_json::Value {
    serde_json::json!({ "transport": "http", "url": url })
}

fn refused(request: &McpAddRequest) -> String {
    let error = add_command(request).unwrap_err();
    assert_eq!(error.code, "invalid_input");
    error.message
}

#[test]
fn claude_gets_a_user_scoped_stdio_server_with_its_env() {
    let mut adding = request(
        " claude ",
        " github ",
        stdio(" npx ", &["-y", "@modelcontextprotocol/server-github"]),
    );
    adding.env = vec![("GITHUB_TOKEN".into(), "abc".into())];
    let (engine, args) = add_command(&adding).unwrap();
    assert_eq!(engine, "claude");
    assert_eq!(
        args,
        [
            "mcp",
            "add",
            "--scope",
            "user",
            "--env",
            "GITHUB_TOKEN=abc",
            "--transport",
            "stdio",
            "github",
            "--",
            "npx",
            "-y",
            "@modelcontextprotocol/server-github",
        ]
    );
}

#[test]
fn claude_gets_a_local_http_server_with_its_headers() {
    let mut adding = request("claude", "linear", http("https://mcp.linear.app/sse"));
    adding.scope = Some("local".into());
    adding.headers = vec![("Authorization".into(), "Bearer x".into())];
    let (_, args) = add_command(&adding).unwrap();
    assert_eq!(
        args,
        [
            "mcp",
            "add",
            "--scope",
            "local",
            "--header",
            "Authorization: Bearer x",
            "--transport",
            "http",
            "linear",
            "https://mcp.linear.app/sse",
        ]
    );
    adding.scope = Some("project".into());
    assert_eq!(add_command(&adding).unwrap().1[3], "user");
}

#[test]
fn codex_puts_the_name_first_and_takes_no_headers() {
    let mut adding = request("codex", "files", stdio("node", &["server.js"]));
    adding.env = vec![("ROOT".into(), "/work".into())];
    let (engine, args) = add_command(&adding).unwrap();
    assert_eq!(engine, "codex");
    assert_eq!(
        args,
        [
            "mcp",
            "add",
            "files",
            "--env",
            "ROOT=/work",
            "--",
            "node",
            "server.js"
        ]
    );

    let remote = request("codex", "docs", http("http://localhost:9000/mcp"));
    assert_eq!(
        add_command(&remote).unwrap().1,
        ["mcp", "add", "docs", "--url", "http://localhost:9000/mcp"]
    );

    let mut headed = request("codex", "docs", http("https://docs.test/mcp"));
    headed.headers = vec![("X-Key".into(), "1".into())];
    assert_eq!(
        refused(&headed),
        "Codex takes no headers here; use its config."
    );
}

#[test]
fn a_bad_name_engine_command_address_or_key_is_refused() {
    assert_eq!(
        refused(&request("unknown-engine", "x", stdio("a", &[]))),
        "This engine can't add servers from Misty."
    );
    for name in ["", "-x", "has space", "dot.name", &"a".repeat(65)] {
        assert_eq!(
            refused(&request("claude", name, stdio("a", &[]))),
            "Use letters, numbers, - and _ for the name, up to 64."
        );
    }
    assert_eq!(
        refused(&request("claude", MISTY_SERVER_NAME, stdio("a", &[]))),
        "Misty's own server is managed by Misty."
    );
    for engine in ["claude", "codex"] {
        assert_eq!(
            refused(&request(engine, "x", stdio("  ", &[]))),
            "The server needs a command."
        );
        assert_eq!(
            refused(&request(engine, "x", http("ftp://x"))),
            "The address must start with https://."
        );
    }
    let mut env = request("claude", "x", stdio("a", &[]));
    env.env = vec![("BAD KEY".into(), "v".into())];
    assert_eq!(
        refused(&env),
        "A variable or header name has characters it can't use."
    );
    let mut header = request("claude", "x", http("https://x"));
    header.headers = vec![("-H".into(), "v".into())];
    assert!(refused(&header).contains("header name"));
}

#[test]
fn removing_names_the_scope_claude_needs() {
    assert_eq!(
        remove_command("claude", " github ").unwrap(),
        ("claude", vec!["mcp", "remove", "--scope", "user", "github"])
    );
    assert_eq!(
        remove_command("codex", "files").unwrap(),
        ("codex", vec!["mcp", "remove", "files"])
    );
    assert_eq!(
        remove_command("unknown-engine", "x").unwrap_err().message,
        "This engine can't remove servers from Misty."
    );
    assert_eq!(
        remove_command("claude", "a/b").unwrap_err().message,
        "That isn't a server Misty added."
    );
    assert_eq!(
        remove_command("codex", MISTY_SERVER_NAME)
            .unwrap_err()
            .message,
        "Misty's own server is managed by Misty."
    );
}

#[test]
fn grok_and_antigravity_add_through_their_own_mcp_add() {
    let mut local = request("grok", "files", stdio("npx", &["-y", "pkg"]));
    local.env = vec![("KEY".into(), "1".into())];
    assert_eq!(
        add_command(&local).unwrap().1,
        ["mcp", "add", "--scope", "user", "--env", "KEY=1", "files", "--", "npx", "-y", "pkg"]
    );
    let mut remote = request("agy", "docs", http("https://docs.test/mcp"));
    remote.headers = vec![("Authorization".into(), "Bearer x".into())];
    assert_eq!(
        add_command(&remote).unwrap().1,
        [
            "mcp",
            "add",
            "--header",
            "Authorization: Bearer x",
            "--type",
            "http",
            "docs",
            "https://docs.test/mcp"
        ]
    );
    assert_eq!(
        remove_command("grok", "files").unwrap(),
        ("grok", vec!["mcp", "remove", "--scope", "user", "files"])
    );
    assert_eq!(
        remove_command("agy", "docs").unwrap(),
        ("agy", vec!["mcp", "remove", "docs"])
    );
}

#[test]
fn names_and_keys_are_plain_words() {
    assert!(valid_name("my_server-2"));
    assert!(!valid_name("-a"));
    assert!(valid_key("API_KEY"));
    assert!(!valid_key(""));
    assert!(!valid_key("A=B"));
}
