use serde_json::Value;

use super::SendRequest;

pub(super) fn extra_dirs(req: &SendRequest) -> Vec<String> {
    let workspace = req.workspace.to_string_lossy();
    let mut seen = std::collections::HashSet::new();
    req.additional_dirs
        .iter()
        .map(|dir| dir.trim())
        .filter(|dir| !dir.is_empty() && *dir != workspace && seen.insert(dir.to_string()))
        .map(str::to_string)
        .collect()
}

pub(super) fn folder_sandbox_runs() -> bool {
    cfg!(target_os = "macos")
}

pub(super) fn folder_sandbox_settings(extra_dirs: &[String]) -> Value {
    serde_json::json!({
        "sandbox": {
            "enabled": true,
            "failIfUnavailable": true,
            "allowUnsandboxedCommands": false,
            "autoAllowBashIfSandboxed": true,
            "filesystem": { "allowWrite": extra_dirs },
        },
        "permissions": { "blockWritesOutsideWorkingDirectories": true },
    })
}
