use super::*;
use serde_json::json;

fn output(stdout: &str, stderr: &str) -> ProcOutput {
    ProcOutput {
        status: None,
        stdout: stdout.into(),
        stderr: stderr.into(),
        timed_out: false,
    }
}

#[test]
fn only_engines_with_a_marketplace_are_accepted() {
    for engine in ENGINES {
        assert_eq!(checked_engine(&format!(" {engine} ")).unwrap(), *engine);
    }
    assert_eq!(
        checked_engine("kimi").unwrap_err(),
        "kimi has no plugin marketplace Misty can read."
    );
}

#[test]
fn engines_are_named_as_people_know_them() {
    assert_eq!(engine_label("claude"), "Claude Code");
    assert_eq!(engine_label("codex"), "Codex");
    assert_eq!(engine_label("qoder"), "Qoder");
    assert_eq!(engine_label("minimax"), "MiniMax Code");
    assert_eq!(engine_label("gemini"), "Gemini CLI");
    assert_eq!(engine_label("qwen"), "Qwen Code");
    assert_eq!(engine_label("other"), "The engine");
    assert_eq!(plugin_word("qoder"), "plugins");
    assert_eq!(plugin_word("minimax"), "plugin");
    assert_eq!(
        no_sources("gemini"),
        "Gemini CLI doesn't take marketplaces from Misty."
    );
}

#[test]
fn a_failure_says_sign_in_or_the_engines_own_words() {
    assert_eq!(
        failure_text("claude", &output("", "Error: AUTH_REQUIRED")),
        "Sign in to Claude Code first."
    );
    assert_eq!(
        failure_text(
            "claude",
            &output(
                "progress\n{\"ok\":false,\"error\":\"Plugin not found\"}\n",
                ""
            )
        ),
        "Plugin not found"
    );
    assert_eq!(
        failure_text(
            "codex",
            &output("{\"message\":\"No such marketplace\"}", "")
        ),
        "No such marketplace"
    );
    assert_eq!(
        failure_text("codex", &output("", "warning\nnetwork unreachable\n\n")),
        "network unreachable"
    );
    assert_eq!(
        failure_text("qoder", &output("", "")),
        "Qoder couldn't do this."
    );
}

#[test]
fn json_is_found_after_any_chatter_before_it() {
    let value = parse_json(
        "claude",
        "Updating marketplaces...\n[warn] slow\n{\n  \"installed\": []\n}\n",
    )
    .unwrap();
    assert_eq!(value["installed"], json!([]));
    let list = parse_json("codex", "[1, 2]").unwrap();
    assert_eq!(list, json!([1, 2]));
    assert_eq!(
        parse_json("codex", "no json here").unwrap_err(),
        "Codex answered in a form Misty can't read."
    );
    assert!(parse_json("codex", "{ broken").is_err());
}

#[test]
fn a_plugins_manifest_is_read_when_small_enough() {
    let dir = tempfile::Builder::new().prefix("misty-").tempdir().unwrap();
    assert!(read_manifest(dir.path()).is_none());
    std::fs::write(dir.path().join("plugin.json"), r#"{"name":"film"}"#).unwrap();
    assert_eq!(read_manifest(dir.path()).unwrap()["name"], "film");
    std::fs::write(dir.path().join("plugin.json"), "nope").unwrap();
    assert!(read_manifest(dir.path()).is_none());
    let big = format!(
        r#"{{"name":"film","pad":"{}"}}"#,
        "x".repeat(MANIFEST_LIMIT as usize)
    );
    std::fs::write(dir.path().join("plugin.json"), big).unwrap();
    assert!(read_manifest(dir.path()).is_none());
}

#[tokio::test]
async fn nothing_unsafe_reaches_an_engines_command_line() {
    for id in ["--force", "name", "a b@c", "../x@y", "-x@y"] {
        assert_eq!(
            install("claude", id, None).await.unwrap_err(),
            "That isn't a plugin Misty can install."
        );
        assert_eq!(
            remove("codex", id).await.unwrap_err(),
            "That isn't a plugin Misty can remove."
        );
    }
    assert!(install("gemini", "slack@official", None).await.is_err());
    assert!(install("gemini", "https://gitlab.com/a/b", None)
        .await
        .is_err());
    assert!(remove("qwen", "https://github.com/a/b").await.is_err());
    for source in ["", "-rf", "a b", "just-a-word", "a/b/c"] {
        assert_eq!(
            add_source("claude", source).await.unwrap_err(),
            "Use a GitHub owner/repo, an https:// address or a folder."
        );
    }
    assert_eq!(
        remove_source("claude", "--all").await.unwrap_err(),
        "That isn't a marketplace Misty can remove."
    );
}

#[tokio::test]
async fn engines_without_sources_refuse_them_before_running() {
    for engine in ["minimax", "gemini", "qwen"] {
        assert_eq!(
            add_source(engine, "owner/repo").await.unwrap_err(),
            no_sources(engine)
        );
        assert_eq!(
            remove_source(engine, "official").await.unwrap_err(),
            no_sources(engine)
        );
    }
}
