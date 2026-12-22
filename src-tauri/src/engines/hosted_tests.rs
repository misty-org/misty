use std::sync::atomic::{AtomicUsize, Ordering};

use engine::gate::AskEverything;
use engine::output::{Disposition, TerminalOutcome, TurnTerminal};
use engine::usage::TokenUsage;
use engine::ThreadId;

use super::*;

fn hosted(seen: Arc<AtomicUsize>, closed: Arc<AtomicUsize>) -> Arc<Hosted> {
    Hosted::new(
        host_key("acct\nconv", "run-1"),
        Hooks {
            out: Arc::new(move |_| {
                seen.fetch_add(1, Ordering::SeqCst);
            }),
            gate: Arc::new(AskEverything),
            frames: None,
            closed: Arc::new(move || {
                closed.fetch_add(1, Ordering::SeqCst);
            }),
        },
        None,
    )
}

fn raw(output: &EngineOutput) -> String {
    serde_json::to_string(output).unwrap()
}

#[test]
fn a_host_session_is_named_by_its_live_key_and_its_first_run() {
    let key = host_key("acct\nconv", "run-1");
    assert_eq!(key, "acct\nconv\nrun-1");
    assert_eq!(live_key_of(&key), "acct\nconv");
    assert_eq!(live_key_of("run-only"), "run-only");
}

#[test]
fn a_hosted_run_gets_mistys_environment_with_its_own_changes_and_the_search_path_last() {
    let env = run_env(
        &[
            (OsString::from("MISTY_HOSTED_TEST"), OsString::from("yes")),
            (OsString::from("PATH"), OsString::from("/nowhere")),
        ],
        OsString::from("/usr/bin:/bin"),
    );
    let value = |name: &str| {
        env.iter()
            .find(|(have, _)| have == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(value("MISTY_HOSTED_TEST"), Some("yes"));
    assert_eq!(value("PATH"), Some("/usr/bin:/bin"));
    assert_eq!(env.iter().filter(|(name, _)| name == "PATH").count(), 1);
}

#[test]
fn build_run_env_strips_blocked_inherited_vars_but_preserves_allowed_and_explicit_overrides() {
    let inherited = [
        ("CLAUDECODE", "1"),
        ("CLAUDE_CODE_ENTRYPOINT", "claude-desktop"),
        ("CLAUDE_PID", "77789"),
        ("CARGO_MANIFEST_DIR", "/tmp/build"),
        ("TAURI_ENV_DEBUG", "true"),
        ("MISTY_DEV_MODE", "1"),
        ("SENTRY_DSN", "https://example"),
        ("HTTP_PROXY", "http://127.0.0.1:8888"),
        ("CLAUDE_CONFIG_DIR", "/Users/me/.claude"),
        ("CARGO_HOME", "/Users/me/.cargo"),
    ]
    .into_iter()
    .map(|(k, v)| (OsString::from(k), OsString::from(v)));
    let env = build_run_env(
        inherited,
        &[(OsString::from("CLAUDE_CODE_EFFORT_LEVEL"), OsString::from("low"))],
        OsString::from("/usr/bin:/bin"),
    );
    let value = |name: &str| {
        env.iter()
            .find(|(have, _)| have == name)
            .map(|(_, value)| value.as_str())
    };
    for blocked in [
        "CLAUDECODE",
        "CLAUDE_CODE_ENTRYPOINT",
        "CLAUDE_PID",
        "CARGO_MANIFEST_DIR",
        "TAURI_ENV_DEBUG",
        "MISTY_DEV_MODE",
        "SENTRY_DSN",
    ] {
        assert_eq!(value(blocked), None, "expected {blocked} to be stripped");
    }
    assert_eq!(value("HTTP_PROXY"), Some("http://127.0.0.1:8888"));
    assert_eq!(value("CLAUDE_CONFIG_DIR"), Some("/Users/me/.claude"));
    assert_eq!(value("CARGO_HOME"), Some("/Users/me/.cargo"));
    assert_eq!(value("CLAUDE_CODE_EFFORT_LEVEL"), Some("low"));
    assert_eq!(value("PATH"), Some("/usr/bin:/bin"));
}

#[test]
fn outputs_arrive_once_in_order_and_keep_the_open_turn() {
    let seen = Arc::new(AtomicUsize::new(0));
    let closed = Arc::new(AtomicUsize::new(0));
    let hosted = hosted(Arc::clone(&seen), Arc::clone(&closed));
    held(&hosted.tracked).open_turn = Some(TurnId::from("run-1"));
    let usage = raw(&EngineOutput::UsageUpdated(TokenUsage::default()));
    hosted.deliver(1, &usage);
    hosted.deliver(1, &usage);
    hosted.deliver(2, &usage);
    assert_eq!(seen.load(Ordering::SeqCst), 2);
    assert_eq!(hosted.open_turn(), Some(TurnId::from("run-1")));
    let ended = raw(&EngineOutput::Terminal(TurnTerminal {
        thread_id: ThreadId::from("conv"),
        turn_id: TurnId::from("run-1"),
        outcome: TerminalOutcome::Completed,
        disposition: Disposition::Reusable,
        prompt_dropped: false,
    }));
    hosted.deliver(3, &ended);
    assert_eq!(hosted.open_turn(), None);
    assert!(!hosted.has_request(&RequestId::from("request:run-1:x")));
    hosted.ended();
    hosted.ended();
    assert_eq!(closed.load(Ordering::SeqCst), 1);
    hosted.deliver(4, &usage);
    assert_eq!(seen.load(Ordering::SeqCst), 3);
}

#[test]
fn a_tool_token_the_host_kept_works_again_after_misty_restarts() {
    let token = "0123456789abcdef0123456789abcdef";
    crate::engines::mcp::adopt_token(token, "run-kept");
    assert_eq!(
        crate::engines::mcp::run_of(token).as_deref(),
        Some("run-kept")
    );
    assert!(crate::engines::mcp::tokens_of("run-kept").contains(&token.to_owned()));
    crate::engines::mcp::adopt_token("short", "run-kept");
    assert!(crate::engines::mcp::run_of("short").is_none());
    crate::engines::mcp::forget("run-kept");
}
