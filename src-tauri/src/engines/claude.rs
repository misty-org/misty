// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong), src-tauri/src/engine/claude.rs.
use super::{command_for_binary, images, BuiltCommand, Engine, SendRequest};
use serde_json::Value;

#[path = "claude_denials.rs"]
mod denials;

use denials::{extract_absolute_path, looks_like_permission_denial};

#[derive(Default)]
pub struct ClaudeEngine;

impl ClaudeEngine {
    pub fn new() -> Self {
        Self
    }
}

#[path = "claude_sandbox.rs"]
mod sandbox;

#[path = "claude_control.rs"]
pub(crate) mod control;

#[path = "claude_tasks.rs"]
mod tasks;
pub(crate) use tasks::{background_tasks, forget_background_tasks, BackgroundTask};
use tasks::{record_background_tasks, record_task_update};

use sandbox::{extra_dirs, folder_sandbox_runs, folder_sandbox_settings, hide_chat_transcripts};

const MISTY_TOOL_TIMEOUT_MS: u64 = 300_000;

const CLAUDE_MODES: &[super::modes::EngineMode] = {
    use super::modes::{mode, ModeKind::*};
    &[
        mode("default", "Supervised", Asks, "manual"),
        mode("acceptEdits", "Accept edits", Edits, "auto"),
        mode("plan", "Plan", Plans, "plan"),
        mode("bypassPermissions", "Full access", NoAsking, "bypass"),
    ]
};

fn manual_mode_value() -> &'static str {
    match super::modes::reported("claude") {
        Some(listed) if listed.iter().any(|id| id == "manual") => "manual",
        _ => "default",
    }
}

impl Engine for ClaudeEngine {
    fn id(&self) -> &'static str {
        "claude"
    }

    fn reports_served(&self) -> bool {
        true
    }

    fn supports_images(&self) -> bool {
        true
    }
    fn supports_mcp(&self) -> bool {
        true
    }

    fn supports_web_search(&self) -> bool {
        true
    }
    fn supports_effort(&self) -> bool {
        true
    }
    fn modes_help_flag(&self) -> Option<&'static str> {
        Some("--permission-mode")
    }
    fn mode_values(&self, id: &'static str) -> Vec<&'static str> {
        if id == "default" {
            vec!["manual", "default"]
        } else {
            vec![id]
        }
    }
    fn modes(&self) -> &'static [super::modes::EngineMode] {
        CLAUDE_MODES
    }
    fn folder_sandbox(&self) -> bool {
        folder_sandbox_runs()
    }

    fn plan_approval(&self) -> super::plan_review::PlanApproval {
        super::plan_review::PlanApproval::Typed {
            review_kind: super::plan_review::PlanReviewKind::NativeRequest,
            evidence: "2.1.332 stream-json: plan mode asks can_use_tool for ExitPlanMode with the plan in its input",
            limitations: "the review answers the parked ExitPlanMode request, so it holds only while that turn's process is alive",
        }
    }

    fn supports_tool_constraints(&self) -> bool {
        true
    }

    fn build_command(&self, req: &SendRequest, bin: &str) -> Result<BuiltCommand, String> {
        let mut cmd = command_for_binary(bin);
        cmd.arg("-p");
        cmd.arg("--input-format");
        cmd.arg("stream-json");
        cmd.arg("--output-format");
        cmd.arg("stream-json");
        cmd.arg("--verbose");
        cmd.arg("--include-partial-messages");
        cmd.arg("--permission-prompt-tool");
        cmd.arg("stdio");
        cmd.env("CLAUDE_CODE_ENABLE_TODO_TOOLS", "1");
        let mut preapproved: Vec<&str> = Vec::new();
        let extra_dirs = extra_dirs(req);
        let memory_dir = super::agent_memory::claude_memory_dir(req);
        let mut memory_settings = memory_dir
            .as_ref()
            .map(|dir| serde_json::json!({ "autoMemoryDirectory": dir }));
        let mut settings_passed = false;
        if let Some(tools) = req.allowed_tools.as_deref() {
            cmd.arg("--permission-mode");
            cmd.arg("plan");
            cmd.arg("--allowedTools");
            for tool in tools {
                cmd.arg(tool);
            }
            cmd.arg("--disallowedTools");
            for tool in ["Bash", "Edit", "Write", "NotebookEdit", "Task"] {
                if !tools.iter().any(|allowed| allowed == tool) {
                    cmd.arg(tool);
                }
            }
        } else {
            match self.resolve_permission(req.permission.as_deref()) {
                "bypass" => {
                    cmd.arg("--dangerously-skip-permissions");
                    let mut settings = folder_sandbox_settings(&extra_dirs);
                    if let Some(dir) = memory_settings.take() {
                        settings["autoMemoryDirectory"] = dir["autoMemoryDirectory"].clone();
                    }
                    hide_chat_transcripts(&mut settings);
                    cmd.arg("--settings");
                    cmd.arg(settings.to_string());
                    settings_passed = true;
                }
                mode => {
                    cmd.arg("--permission-mode");
                    cmd.arg(match mode {
                        "manual" => manual_mode_value(),
                        "plan" => "plan",
                        _ => "acceptEdits",
                    });
                    if mode == "auto" {
                        preapproved.extend(["WebSearch", "WebFetch"]);
                    }
                }
            }
        }
        if !settings_passed {
            let mut settings = memory_settings
                .filter(|_| req.provider_id.is_none())
                .unwrap_or_else(|| serde_json::json!({}));
            hide_chat_transcripts(&mut settings);
            cmd.arg("--settings");
            cmd.arg(settings.to_string());
        }
        let mut mcp_servers = req
            .mcp_servers
            .as_ref()
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if let Some(misty) = mcp_servers.get_mut("misty").and_then(Value::as_object_mut) {
            misty
                .entry("timeout")
                .or_insert(serde_json::json!(MISTY_TOOL_TIMEOUT_MS));
        }
        let mut cleanup_files = Vec::new();
        if !mcp_servers.is_empty() {
            let config = serde_json::json!({ "mcpServers": mcp_servers });
            cmd.arg("--mcp-config");
            if mcp_servers.keys().any(|name| name != "misty") {
                let path = stage_private_json(
                    &crate::engines::support::paths::app_home().join("claude-staging"),
                    "mcp",
                    &config,
                )?;
                cmd.arg(&path);
                cleanup_files.push(path);
            } else {
                cmd.arg(config.to_string());
            }
        }
        if !preapproved.is_empty() {
            cmd.arg("--allowedTools");
            for tool in preapproved {
                cmd.arg(tool);
            }
        }
        if let Some(system) = req.system.as_deref() {
            let path = stage_private_text(
                &crate::engines::support::paths::app_home().join("claude-staging"),
                "system",
                system,
            )?;
            cmd.arg("--append-system-prompt-file");
            cmd.arg(&path);
            cleanup_files.push(path);
        }
        if let Some(model) = req.model.as_deref() {
            cmd.arg("--model");
            cmd.arg(model);
        }
        if let Some(effort) = req.effort.as_deref() {
            cmd.arg("--effort");
            cmd.arg(effort);
            cmd.env("CLAUDE_CODE_EFFORT_LEVEL", effort);
        }
        if req.service_tier.as_deref() == Some("fast")
            && super::models::claude_fast_offered(req.model.as_deref())
        {
            cmd.arg("--fast-mode");
            cmd.arg("on");
        }
        for dir in &extra_dirs {
            cmd.arg("--add-dir");
            cmd.arg(dir);
        }
        let mut preassigned = None;
        if let Some(session_id) = req.session_id.as_deref() {
            if !saved_session(session_id) {
                cmd.arg("--session-id");
                preassigned = Some(session_id.to_string());
            } else {
                cmd.arg("--resume");
            }
            cmd.arg(session_id);
        }
        let stdin_payload = Some(images::claude_stdin_message(
            &req.prompt,
            &req.images,
            &req.workspace,
        )?);
        Ok(BuiltCommand {
            command: cmd,
            stdin_payload,
            keep_stdin_open: true,
            cleanup_files,
            preassigned_session_id: preassigned,
        })
    }
}

fn stage_private_json(
    directory: &std::path::Path,
    prefix: &str,
    value: &serde_json::Value,
) -> Result<std::path::PathBuf, String> {
    stage_private_json_with_writer(directory, prefix, value, |file, content| {
        use std::io::Write;
        file.write_all(content)
    })
}

fn stage_private_json_with_writer(
    directory: &std::path::Path,
    prefix: &str,
    value: &serde_json::Value,
    write: impl FnOnce(&mut ::files::fs::File, &[u8]) -> std::io::Result<()>,
) -> Result<std::path::PathBuf, String> {
    let content = serde_json::to_vec(value)
        .map_err(|_| format!("Cannot serialize Claude Code {prefix} settings"))?;
    let name = format!("{prefix}-{}.json", uuid::Uuid::new_v4());
    stage_private_bytes(directory, &name, &content, write)
}

fn stage_private_text(
    directory: &std::path::Path,
    prefix: &str,
    text: &str,
) -> Result<std::path::PathBuf, String> {
    stage_private_bytes(
        directory,
        &format!("{prefix}-{}.md", uuid::Uuid::new_v4()),
        text.as_bytes(),
        |file, content| {
            use std::io::Write;
            file.write_all(content)
        },
    )
}

fn stage_private_bytes(
    directory: &std::path::Path,
    name: &str,
    content: &[u8],
    write: impl FnOnce(&mut ::files::fs::File, &[u8]) -> std::io::Result<()>,
) -> Result<std::path::PathBuf, String> {
    ::files::fs::create_dir_all(directory)
        .map_err(|e| format!("create Claude Code staging directory: {e}"))?;
    let path = directory.join(name);
    let mut options = ::files::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        options.mode(0o600);
    }
    let mut file = options
        .open(&path)
        .map_err(|e| format!("create private Claude Code settings: {e}"))?;
    if let Err(error) = write(&mut file, content) {
        drop(file);
        let _ = ::files::fs::remove_file(&path);
        return Err(format!("write private Claude Code settings: {error}"));
    }
    Ok(path)
}

#[allow(clippy::disallowed_methods)]
fn saved_session(session: &str) -> bool {
    let file = format!("{session}.jsonl");
    let Ok(projects) =
        std::fs::read_dir(crate::config::support::claude_home().join("projects"))
    else {
        return true;
    };
    projects
        .flatten()
        .any(|project| project.path().join(&file).is_file())
}

#[path = "claude_core_launch.rs"]
mod core_launch;
pub(crate) use core_launch::{core_launch, denial, note_frame, plan_record};

#[cfg(test)]
mod tests {
    use super::*;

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
            ::files::fs::read(&file).unwrap(),
            b"# Who you are\nYou are Juno."
        );
        assert!(built.cleanup_files.contains(&file));
        let payload = built.stdin_payload.unwrap();
        let line: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(line["message"]["content"][0]["text"], "/compact");
        assert!(!payload.contains("Juno"));
        let _ = ::files::fs::remove_file(&file);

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
    fn read_only_tool_constraints_force_plan_mode_and_whitelist() {
        let engine = ClaudeEngine::new();
        assert!(engine.supports_tool_constraints());
        let request = SendRequest {
            permission: Some("auto".into()),
            allowed_tools: Some(vec!["Read".into(), "Grep".into()]),
            ..SendRequest::for_test("/tmp", "hi")
        };
        let built = engine.build_command(&request, "claude").unwrap();
        let args: Vec<String> = built
            .command
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().to_string())
            .collect();
        assert!(args.windows(2).any(|w| w == ["--permission-mode", "plan"]));
        assert!(args.windows(2).any(|w| w == ["--allowedTools", "Read"]));
        let deny_at = args
            .iter()
            .position(|a| a == "--disallowedTools")
            .expect("deny list");
        for tool in ["Bash", "Edit", "Write", "NotebookEdit", "Task"] {
            assert!(
                args[deny_at + 1..].iter().any(|a| a == tool),
                "{tool} must be explicitly denied"
            );
        }
        assert!(!args
            .windows(2)
            .any(|w| w == ["--permission-mode", "acceptEdits"]));
    }

    #[test]
    fn failed_private_json_write_removes_the_partial_file() {
        let dir = std::env::temp_dir().join(format!(
            "ccgui-claude-write-failure-{}",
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
