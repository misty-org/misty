use serde_json::Value;

use super::{
    extra_dirs, extract_absolute_path, folder_sandbox_settings, hide_chat_transcripts,
    looks_like_permission_denial, record_background_tasks, record_task_update, stage_private_json,
    stage_private_text, SendRequest, MISTY_TOOL_TIMEOUT_MS,
};
use crate::engines::plan_review::{self, PlanReview, PlanReviewKind};

pub(crate) struct CoreLaunch {
    pub(crate) args: Vec<std::ffi::OsString>,
    pub(crate) env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    pub(crate) extra_dirs: Vec<std::path::PathBuf>,
    pub(crate) cleanup: Vec<std::path::PathBuf>,
}

pub(crate) fn core_launch(req: &SendRequest, launch: &str) -> Result<CoreLaunch, String> {
    let mut args: Vec<std::ffi::OsString> = Vec::new();
    let mut cleanup = Vec::new();
    let extra_dirs = extra_dirs(req);
    let memory = crate::engines::agent_memory::claude_memory_dir(req)
        .map(|dir| serde_json::json!({ "autoMemoryDirectory": dir }));
    let mut settings = if launch == "bypass" {
        let mut settings = folder_sandbox_settings(&extra_dirs);
        if let Some(memory) = memory {
            settings["autoMemoryDirectory"] = memory["autoMemoryDirectory"].clone();
        }
        settings
    } else {
        memory
            .filter(|_| req.provider_id.is_none())
            .unwrap_or_else(|| serde_json::json!({}))
    };
    hide_chat_transcripts(&mut settings);
    args.push("--settings".into());
    args.push(settings.to_string().into());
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
    let staging = crate::engines::support::paths::app_home().join("claude-staging");
    if !mcp_servers.is_empty() {
        let config = serde_json::json!({ "mcpServers": mcp_servers });
        args.push("--mcp-config".into());
        if mcp_servers.keys().any(|name| name != "misty") {
            let path = stage_private_json(&staging, "mcp", &config)?;
            args.push(path.clone().into());
            cleanup.push(path);
        } else {
            args.push(config.to_string().into());
        }
    }
    if let Some(tools) = req.allowed_tools.as_deref() {
        args.push("--allowedTools".into());
        args.extend(tools.iter().map(Into::into));
        args.push("--disallowedTools".into());
        for tool in ["Bash", "Edit", "Write", "NotebookEdit", "Task"] {
            if !tools.iter().any(|allowed| allowed == tool) {
                args.push(tool.into());
            }
        }
    } else if launch == "auto" {
        args.push("--allowedTools".into());
        args.push("WebSearch".into());
        args.push("WebFetch".into());
    }
    if let Some(system) = req.system.as_deref() {
        let path = match stage_private_text(&staging, "system", system) {
            Ok(path) => path,
            Err(error) => {
                crate::engines::cleanup_staged_files(&cleanup);
                return Err(error);
            }
        };
        args.push("--append-system-prompt-file".into());
        args.push(path.clone().into());
        cleanup.push(path);
    }
    if req.service_tier.as_deref() == Some("fast")
        && crate::engines::models::claude_fast_offered(req.model.as_deref())
    {
        args.push("--fast-mode".into());
        args.push("on".into());
    }
    Ok(CoreLaunch {
        args,
        env: vec![("CLAUDE_CODE_ENABLE_TODO_TOOLS".into(), "1".into())],
        extra_dirs: extra_dirs
            .into_iter()
            .map(std::path::PathBuf::from)
            .collect(),
        cleanup,
    })
}

pub(crate) fn note_frame(value: &Value) {
    match value["type"].as_str() {
        Some("rate_limit_event") => {
            crate::config::usage_limits::record_claude_rate_limit(value)
        }
        Some("system") => match value["subtype"].as_str() {
            Some("init") => crate::engines::reported::claude_init("claude", value),
            Some("background_tasks_changed") => record_background_tasks(value),
            Some("task_updated") => record_task_update(value),
            _ => {}
        },
        _ => {}
    }
}

pub(crate) fn plan_record(native: &str, input: &Value) -> Option<PlanReview> {
    let plan = input.get("plan").and_then(Value::as_str)?.trim();
    if plan.is_empty() {
        return None;
    }
    Some(PlanReview {
        plan_id: format!("claude/{native}"),
        engine: "claude".to_string(),
        session_id: String::new(),
        workspace_path: String::new(),
        run_id: None,
        revision: 0,
        title: plan
            .lines()
            .map(|line| line.trim_start_matches('#').trim())
            .find(|line| !line.is_empty())
            .map(|line| line.chars().take(80).collect())
            .unwrap_or_else(|| "Claude Code plan".to_string()),
        content: plan.to_string(),
        content_hash: plan_review::content_hash(plan),
        complete: true,
        review_kind: PlanReviewKind::NativeRequest,
        native_plan_id: Some(native.to_string()),
        exec_permission: "auto".to_string(),
        status: plan_review::PlanStatus::AwaitingReview,
        execution: plan_review::PlanExecution::NotStarted,
        decision: None,
        decision_intent_at: None,
        applied_at: None,
        created_at: 0,
        updated_at: 0,
        superseded_by: None,
    })
}

pub(crate) fn denial(text: &str) -> Option<Option<String>> {
    looks_like_permission_denial(text).then(|| extract_absolute_path(text))
}
