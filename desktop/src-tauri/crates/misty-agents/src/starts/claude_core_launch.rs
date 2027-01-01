use super::{extra_dirs, folder_sandbox_settings, keep_out, stage_private_text, SendRequest};

pub struct CoreLaunch {
    pub args: Vec<std::ffi::OsString>,
    pub env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    pub extra_dirs: Vec<std::path::PathBuf>,
    pub cleanup: Vec<std::path::PathBuf>,
}

/// The MCP servers are not in here: they carry a token, and `engine` hands them over in a file.
pub fn core_launch(req: &SendRequest, launch: &str) -> Result<CoreLaunch, String> {
    let mut args: Vec<std::ffi::OsString> = Vec::new();
    let mut cleanup = Vec::new();
    let extra_dirs = extra_dirs(req);
    let mut settings = if launch == "bypass" {
        folder_sandbox_settings(&extra_dirs)
    } else {
        serde_json::json!({})
    };
    keep_out(&mut settings, req)?;
    if let Some(db) = crate::starts::kept::store() {
        let denied = crate::starts::mcp_manage::claude_disallowed_mcp_tools(&db);
        if !denied.is_empty() {
            args.push("--disallowedTools".into());
            args.push(denied.join(",").into());
        }
    }
    args.push("--settings".into());
    args.push(settings.to_string().into());
    let staging = crate::starts::config::engine_support::paths::app_home().join("claude-staging");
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
        && crate::starts::models::claude_fast_offered(req.model.as_deref())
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
