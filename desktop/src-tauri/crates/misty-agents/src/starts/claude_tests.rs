use super::*;
use crate::starts::Engine;
use crate::starts::SendRequest;

#[test]
fn misty_context_goes_to_the_system_prompt_and_the_turn_stays_as_typed() {
    let _home = crate::starts::config::support::HOME_ENV_LOCK.lock();
    let engine = ClaudeEngine::new();
    let request = SendRequest {
        system: Some("# Who you are\nYou are Juno.".into()),
        ..SendRequest::for_test("/tmp", "/compact")
    };
    let built = engine.build_command(&request, "claude").unwrap();
    let args: Vec<String> = built
        .command
        .as_std()
        .get_args()
        .map(|a| a.to_string_lossy().to_string())
        .collect();
    let at = args
        .iter()
        .position(|a| a == "--append-system-prompt-file")
        .expect("the system text is appended");
    let file = std::path::PathBuf::from(&args[at + 1]);
    assert_eq!(
        misty_core::files::fs::read(&file).unwrap(),
        b"# Who you are\nYou are Juno."
    );
    assert!(built.cleanup_files.contains(&file));
    let _ = misty_core::files::fs::remove_file(&file);

    let plain = engine
        .build_command(&SendRequest::for_test("/tmp", "hi"), "claude")
        .unwrap();
    assert!(!plain
        .command
        .as_std()
        .get_args()
        .any(|a| a.to_string_lossy().starts_with("--append-system-prompt")));
}

#[test]
fn build_command_passes_effort_flag() {
    let engine = ClaudeEngine::new();
    let mut request = SendRequest {
        effort: Some("xhigh".into()),
        ..SendRequest::for_test("/tmp", "hi")
    };
    let built = engine.build_command(&request, "claude").unwrap();
    let args: Vec<String> = built
        .command
        .as_std()
        .get_args()
        .map(|a| a.to_string_lossy().to_string())
        .collect();
    assert!(args.windows(2).any(|w| w == ["--effort", "xhigh"]));

    request.effort = Some("ultra".into());
    let built = engine.build_command(&request, "claude").unwrap();
    let args: Vec<String> = built
        .command
        .as_std()
        .get_args()
        .map(|a| a.to_string_lossy().to_string())
        .collect();
    assert!(args.windows(2).any(|w| w == ["--effort", "ultra"]));
    assert_eq!(
        built
            .command
            .as_std()
            .get_envs()
            .find(|(k, _)| *k == "CLAUDE_CODE_EFFORT_LEVEL")
            .and_then(|(_, v)| v),
        Some(std::ffi::OsStr::new("ultra"))
    );
}

#[test]
fn failed_private_json_write_removes_the_partial_file() {
    let dir = std::env::temp_dir().join(format!(
        "misty-claude-write-failure-{}",
        uuid::Uuid::new_v4()
    ));
    let result = stage_private_json_with_writer(
        &dir,
        "mcp",
        &serde_json::json!({"mcpServers":{"other":{"headers":{"Authorization":"Bearer t"}}}}),
        |file, content| {
            use std::io::Write;
            file.write_all(&content[..content.len() / 2])?;
            Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "injected write failure",
            ))
        },
    );
    assert!(result.unwrap_err().contains("injected write failure"));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    std::fs::remove_dir(dir).unwrap();
}
