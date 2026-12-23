use serde_json::Value;

use super::{
    close_folders, extra_dirs, extract_absolute_path, folder_sandbox_settings,
    hide_chat_transcripts, looks_like_permission_denial, record_background_tasks,
    record_task_update, stage_private_json, stage_private_text, SendRequest, MISTY_TOOL_TIMEOUT_MS,
};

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
    let mut settings = if launch == "bypass" {
        folder_sandbox_settings(&extra_dirs)
    } else {
        serde_json::json!({})
    };
    hide_chat_transcripts(&mut settings);
    close_folders(&mut settings, &req.closed_folders);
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
    if launch == "auto" {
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
        Some("rate_limit_event") => crate::config::usage_limits::record_claude_rate_limit(value),
        Some("system") => match value["subtype"].as_str() {
            Some("init") => crate::engines::reported::claude_init("claude", value),
            Some("background_tasks_changed") => record_background_tasks(value),
            Some("task_updated") => record_task_update(value),
            _ => {}
        },
        _ => {}
    }
}

pub(crate) fn denial(text: &str) -> Option<Option<String>> {
    looks_like_permission_denial(text).then(|| extract_absolute_path(text))
}
