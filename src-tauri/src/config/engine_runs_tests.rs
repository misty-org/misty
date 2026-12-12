use super::*;

fn output(stdout: &str, stderr: &str) -> ProcOutput {
    ProcOutput {
        status: None,
        stdout: stdout.into(),
        stderr: stderr.into(),
        timed_out: false,
    }
}

#[test]
fn engines_are_named_as_people_know_them() {
    assert_eq!(engine_label("claude"), "Claude Code");
    assert_eq!(engine_label("codex"), "Codex");
    assert_eq!(engine_label("other"), "The engine");
}

#[test]
fn a_failure_says_sign_in_or_the_engines_own_words() {
    assert_eq!(
        failure_text("claude", &output("", "Error: AUTH_REQUIRED")),
        "Sign in to Claude Code first."
    );
    assert_eq!(
        failure_text("codex", &output("PLUGIN_AUTH_REQUIRED\n", "")),
        "Sign in to Codex first."
    );
    assert_eq!(
        failure_text(
            "claude",
            &output("progress\n{\"ok\":false,\"error\":\"Not found\"}\n", "")
        ),
        "Not found"
    );
    assert_eq!(
        failure_text("codex", &output("{\"message\":\"No such server\"}", "")),
        "No such server"
    );
    assert_eq!(
        failure_text("codex", &output("", "warning\nnetwork unreachable\n\n")),
        "network unreachable"
    );
    assert_eq!(
        failure_text("codex", &output("", "")),
        "Codex couldn't do this."
    );
}

#[test]
fn claude_connectors_keep_names_and_states_but_never_addresses() {
    let output = "Checking MCP server health…\n\n\
        claude.ai Gmail: https://gmailmcp.googleapis.com/mcp/v1 - ✔ Connected\n\
        plugin:design:slack: https://mcp.slack.com/mcp (HTTP) - ! Needs authentication\n\
        plugin:design:gmail:  (HTTP) - - Not configured\n\
        local-db: npx db-server --token=abc - ✗ Failed to connect\n";
    let connectors = claude_connectors(output);
    assert_eq!(connectors.len(), 4);
    assert_eq!(
        (
            connectors[0].name.as_str(),
            connectors[0].origin.as_str(),
            connectors[0].state.as_str()
        ),
        ("Gmail", "account", "connected")
    );
    assert_eq!(
        (
            connectors[1].name.as_str(),
            connectors[1].origin.as_str(),
            connectors[1].state.as_str()
        ),
        ("Slack", "plugin", "needs_sign_in")
    );
    assert_eq!(connectors[2].state, "off");
    assert_eq!(
        (connectors[3].origin.as_str(), connectors[3].state.as_str()),
        ("config", "failed")
    );
    let serialized = serde_json::to_string(&connectors).unwrap();
    assert!(!serialized.contains("https://") && !serialized.contains("token"));
}
