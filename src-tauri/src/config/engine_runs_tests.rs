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

