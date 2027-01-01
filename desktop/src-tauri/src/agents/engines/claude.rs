#[cfg(test)]
pub(crate) use misty_agents::starts::claude::*;

#[path = "claude_denials.rs"]
mod denials;

use denials::{extract_absolute_path, looks_like_permission_denial};

#[path = "claude_sandbox.rs"]
mod sandbox;

#[path = "claude_control.rs"]
pub(crate) mod control;

#[path = "claude_tasks.rs"]
mod tasks;

use tasks::{record_background_tasks, record_task_update};

#[path = "claude_core_launch.rs"]
mod core_launch;
pub(crate) use core_launch::{denial, note_frame};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::Engine;
    use crate::engines::SendRequest;

    #[test]
    fn extract_absolute_path_handles_windows_and_posix() {
        assert_eq!(
            extract_absolute_path("read from C:\\dev\\proj, but"),
            Some(r"C:\dev\proj".to_string())
        );
        assert_eq!(
            extract_absolute_path("write to \"/etc/hosts\"."),
            Some("/etc/hosts".to_string())
        );
        assert_eq!(extract_absolute_path("no path here"), None);
    }

    #[test]
    fn misty_context_goes_to_the_system_prompt_and_the_turn_stays_as_typed() {
        let _home = crate::engines::support::paths::HOME_ENV_LOCK.lock();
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
}
