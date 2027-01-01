#[path = "claude_core_launch.rs"]
pub mod core_launch;
#[path = "claude_sandbox.rs"]
pub mod sandbox;
pub use core_launch::core_launch;

use super::{command_for_binary, BuiltCommand, Engine, SendRequest};
pub use sandbox::{extra_dirs, folder_sandbox_runs, folder_sandbox_settings, keep_out};
use serde_json::Value;

#[derive(Default)]
pub struct ClaudeEngine;

impl ClaudeEngine {
    pub fn new() -> Self {
        Self
    }
}

pub const MISTY_TOOL_TIMEOUT_MS: u64 = 600_000;

pub const CLAUDE_MODES: &[super::modes::EngineMode] = {
    use super::modes::{mode, ModeKind::*};
    &[
        mode("default", "Supervised", Asks, "manual"),
        mode("acceptEdits", "Accept edits", Edits, "auto"),
        mode("plan", "Plan", Plans, "plan"),
        mode("bypassPermissions", "Full access", NoAsking, "bypass"),
    ]
};

pub fn manual_mode_value() -> &'static str {
    match super::modes::reported("claude") {
        Some(listed) if listed.iter().any(|id| id == "manual") => "manual",
        _ => "default",
    }
}

impl Engine for ClaudeEngine {
    fn id(&self) -> &'static str {
        "claude"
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
        let mut settings_passed = false;
        match self.resolve_permission(req.permission.as_deref()) {
            "bypass" => {
                cmd.arg("--dangerously-skip-permissions");
                let mut settings = folder_sandbox_settings(&extra_dirs);
                keep_out(&mut settings, req)?;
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
        if !settings_passed {
            let mut settings = serde_json::json!({});
            keep_out(&mut settings, req)?;
            cmd.arg("--settings");
            cmd.arg(settings.to_string());
        }
        let mut cleanup_files = Vec::new();
        let servers = mcp_servers(req);
        if !servers.is_empty() {
            // They carry a token, and every program can read another one's arguments.
            let path = stage_private_json(
                &crate::starts::config::engine_support::paths::app_home().join("claude-staging"),
                "mcp",
                &serde_json::json!({ "mcpServers": servers }),
            )?;
            cmd.arg("--mcp-config");
            cmd.arg(&path);
            cleanup_files.push(path);
        }
        if !preapproved.is_empty() {
            cmd.arg("--allowedTools");
            for tool in preapproved {
                cmd.arg(tool);
            }
        }
        if let Some(system) = req.system.as_deref() {
            let path = stage_private_text(
                &crate::starts::config::engine_support::paths::app_home().join("claude-staging"),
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
        if let Some(session_id) = req.session_id.as_deref() {
            if !saved_session(session_id) {
                cmd.arg("--session-id");
            } else {
                cmd.arg("--resume");
            }
            cmd.arg(session_id);
        }
        Ok(BuiltCommand {
            command: cmd,
            cleanup_files,
        })
    }
}

/// The run's MCP servers, with enough time for a person to answer what Misty's tools ask.
pub fn mcp_servers(req: &SendRequest) -> serde_json::Map<String, Value> {
    let mut servers = req
        .mcp_servers
        .as_ref()
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(misty) = servers.get_mut("misty").and_then(Value::as_object_mut) {
        misty
            .entry("timeout")
            .or_insert(serde_json::json!(MISTY_TOOL_TIMEOUT_MS));
    }
    servers
}

pub fn stage_private_json(
    directory: &std::path::Path,
    prefix: &str,
    value: &Value,
) -> Result<std::path::PathBuf, String> {
    stage_private_json_with_writer(directory, prefix, value, |file, content| {
        use std::io::Write;
        file.write_all(content)
    })
}

pub fn stage_private_json_with_writer(
    directory: &std::path::Path,
    prefix: &str,
    value: &Value,
    write: impl FnOnce(&mut misty_core::files::fs::File, &[u8]) -> std::io::Result<()>,
) -> Result<std::path::PathBuf, String> {
    let content = serde_json::to_vec(value)
        .map_err(|_| format!("Cannot serialize Claude Code {prefix} settings"))?;
    let name = format!("{prefix}-{}.json", uuid::Uuid::new_v4());
    stage_private_bytes(directory, &name, &content, write)
}

pub fn stage_private_text(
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

pub fn stage_private_bytes(
    directory: &std::path::Path,
    name: &str,
    content: &[u8],
    write: impl FnOnce(&mut misty_core::files::fs::File, &[u8]) -> std::io::Result<()>,
) -> Result<std::path::PathBuf, String> {
    misty_core::files::fs::create_dir_all(directory)
        .map_err(|e| format!("create Claude Code staging directory: {e}"))?;
    let path = directory.join(name);
    let mut options = misty_core::files::fs::OpenOptions::new();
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
        let _ = misty_core::files::fs::remove_file(&path);
        return Err(format!("write private Claude Code settings: {error}"));
    }
    Ok(path)
}

#[allow(clippy::disallowed_methods)]
pub fn saved_session(session: &str) -> bool {
    let file = format!("{session}.jsonl");
    let Ok(projects) =
        std::fs::read_dir(crate::starts::config::support::claude_home().join("projects"))
    else {
        return true;
    };
    projects
        .flatten()
        .any(|project| project.path().join(&file).is_file())
}

#[cfg(test)]
#[path = "claude_tests.rs"]
mod tests;
