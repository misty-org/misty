use serde_json::Value;

use super::{
    extra_dirs, extract_absolute_path, folder_sandbox_settings, keep_out,
    looks_like_permission_denial, record_background_tasks, record_task_update, stage_private_text,
    SendRequest,
};

pub(crate) struct CoreLaunch {
    pub(crate) args: Vec<std::ffi::OsString>,
    pub(crate) env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    pub(crate) extra_dirs: Vec<std::path::PathBuf>,
    pub(crate) cleanup: Vec<std::path::PathBuf>,
}

/// The MCP servers are not in here: they carry a token, and `engine` hands them over in a file.
pub(crate) fn core_launch(req: &SendRequest, launch: &str) -> Result<CoreLaunch, String> {
    let mut args: Vec<std::ffi::OsString> = Vec::new();
    let mut cleanup = Vec::new();
    let extra_dirs = extra_dirs(req);
    let mut settings = if launch == "bypass" {
        folder_sandbox_settings(&extra_dirs)
    } else {
        serde_json::json!({})
    };
    keep_out(&mut settings, req)?;
    if let Some(app) = crate::engines::runs::app() {
        let db = tauri::Manager::state::<crate::app::runtime::MistyRuntime>(&app)
            .environment
            .store();
        let denied = crate::engines::mcp_manage::claude_disallowed_mcp_tools(&db);
        if !denied.is_empty() {
            args.push("--disallowedTools".into());
            args.push(denied.join(",").into());
        }
    }
    args.push("--settings".into());
    args.push(settings.to_string().into());
    let staging = crate::engines::support::paths::app_home().join("claude-staging");
    if launch == "auto" {
        args.push("--allowedTools".into());
        args.push("WebSearch".into());
        args.push("WebFetch".into());
    }
    if let Some(system) = req.system.as_deref() {
        let path = stage_private_text(&staging, "system", system)?;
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
