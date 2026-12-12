// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
use super::*;

#[test]
fn sign_in_comes_from_the_cli_answer() {
    let output = |stdout: &str, code: i32| ProcOutput {
        status: Some(exit_status(code)),
        stdout: stdout.into(),
        stderr: String::new(),
        timed_out: false,
    };
    assert_eq!(
        parse_sign_in(&output(r#"{"loggedIn":true,"email":"a@example.com"}"#, 0)),
        (Some(true), Some("a@example.com".into()))
    );
    assert_eq!(
        parse_sign_in(&output(r#"{"loggedIn":false}"#, 1)).0,
        Some(false)
    );
    assert_eq!(
        parse_sign_in(&output("Logged in using ChatGPT", 0)).0,
        Some(true)
    );
    assert_eq!(parse_sign_in(&output("Not logged in", 0)).0, Some(false));
    assert_eq!(parse_sign_in(&output("", 1)).0, Some(false));
    assert_eq!(
        parse_sign_in(&output("Version: 1.1.89\nAccount: Not logged in", 0)),
        (Some(false), Some("Account: Not logged in".into()))
    );
    assert_eq!(
        parse_sign_in(&output(
            "You are not authenticated.\n\nDefault model: grok-4.6",
            0
        ))
        .0,
        Some(false)
    );
    assert!(sign_in_status_args("claude").is_some());
    assert!(sign_in_status_args("codex").is_some());
    assert!(sign_in_status_args("grok").is_some());
    assert!(sign_in_status_args("agy").is_none());
}

#[cfg(unix)]
fn exit_status(code: i32) -> std::process::ExitStatus {
    use std::os::unix::process::ExitStatusExt;
    std::process::ExitStatus::from_raw(code << 8)
}

#[cfg(windows)]
fn exit_status(code: i32) -> std::process::ExitStatus {
    use std::os::windows::process::ExitStatusExt;
    std::process::ExitStatus::from_raw(code as u32)
}
