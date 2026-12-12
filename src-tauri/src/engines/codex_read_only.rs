// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong), src-tauri/src/engine/codex_read_only.rs.
use super::{BuiltCommand, SendRequest};
use serde_json::json;
use std::path::{Path, PathBuf};

pub(super) const PERMISSION: &str = "plugin-read-only";
const DISABLED_FEATURES: &[&str] = &[
    "apps",
    "plugins",
    "remote_plugin",
    "hooks",
    "code_mode",
    "code_mode_only",
    "code_mode_host",
    "code_mode_prewarm",
    "multi_agent",
    "multi_agent_v2",
    "guardianv2",
    "guardian_ext",
    "shell_snapshot",
    "shell_snapshot_v2",
    "shell_zsh_fork",
    "unified_exec_zsh_fork",
    "browser_use",
    "computer_use",
    "in_app_browser",
    "in_app_local_automation",
    "memories",
    "skill_mcp_dependency_install",
    "tool_suggest",
    "recommended_plugins",
    "workspace_dependencies",
    "image_generation",
    "artifact",
    "remote_control",
    "standalone_web_search",
];

pub(super) fn requested(req: &SendRequest) -> bool {
    req.permission.as_deref() == Some(PERMISSION)
}

pub(super) fn stage(
    req: &SendRequest,
    built: &mut BuiltCommand,
    native_home: &Path,
    staging_root: &Path,
) -> Result<(), String> {
    if !cfg!(target_os = "macos") || req.session_id.is_some() {
        return Err(
            "Codex read-only planning currently requires a fresh local macOS session".into(),
        );
    }
    let workspace = resolve_workspace(&req.workspace)?;
    let native_config = match read_native_config(native_home) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return Err("Cannot read native Codex provider configuration".into()),
    };
    let config: toml::Table = toml::from_str(&native_config)
        .map_err(|_| "Invalid native Codex provider configuration")?;
    if config
        .get("cli_auth_credentials_store")
        .and_then(toml::Value::as_str)
        == Some("keyring")
    {
        return Err(
            "Isolated Codex read-only planning does not support keyring-only authentication".into(),
        );
    }
    super::codex::apply_channel(
        &mut built.command,
        &json!({"settingsConfig":{"config":native_config}}),
        &Default::default(),
        req,
    )?;
    ::files::fs::create_dir_all(staging_root)
        .map_err(|_| "Cannot create Codex planning staging root")?;
    if ::files::fs::symlink_metadata(staging_root)
        .map_err(|_| "Cannot inspect Codex staging root")?
        .file_type()
        .is_symlink()
    {
        return Err("Codex planning staging root must not be a symlink".into());
    }
    let directory = staging_root.join(uuid::Uuid::new_v4().simple().to_string());
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = ::files::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        builder.mode(0o700);
    }
    builder
        .create(&directory)
        .map_err(|_| "Cannot create private Codex planning home")?;
    let result = (|| {
        ::files::fs::write(
            directory.join("config.toml"),
            "cli_auth_credentials_store = \"file\"\n",
        )
        .map_err(|_| "Cannot initialize private Codex planning home")?;
        #[cfg(unix)]
        if let Some(auth) = native_auth_file(native_home)? {
            ::files::fs::symlink(auth, directory.join("auth.json"))
                .map_err(|_| "Cannot reference Codex authentication in private planning home")?;
        }
        built.command.env("CODEX_HOME", &directory);
        for name in DISABLED_FEATURES {
            built
                .command
                .args(["-c", &format!("features.{name}=false")]);
        }
        for value in [
            "notify=[]",
            "allow_login_shell=false",
            "sandbox_mode=\"read-only\"",
            "approval_policy=\"never\"",
            "web_search=\"disabled\"",
            "project_root_markers=[]",
        ] {
            built.command.args(["-c", value]);
        }
        let workspace_key = toml::Value::String(workspace.to_string_lossy().into_owned());
        built.command.args([
            "-c",
            &format!("projects.{workspace_key}.trust_level=\"untrusted\""),
        ]);
        Ok(())
    })();
    if result.is_err() {
        super::cleanup_staged_files(&[directory]);
    } else {
        built.cleanup_files.push(directory);
    }
    result
}

#[allow(
    clippy::disallowed_methods,
    reason = "resolves the person's project folder for the run, which may not be linked"
)]
fn resolve_workspace(workspace: &Path) -> Result<PathBuf, String> {
    let workspace = std::fs::canonicalize(workspace)
        .map_err(|_| "Codex read-only workspace must be an existing local directory")?;
    if !workspace.is_dir() {
        return Err("Codex read-only workspace must be a directory".into());
    }
    Ok(workspace)
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads Codex's own config in place, which may sit outside the engine folders the gate grants"
)]
fn read_native_config(native_home: &Path) -> std::io::Result<String> {
    std::fs::read_to_string(native_home.join("config.toml"))
}

#[cfg(unix)]
#[allow(
    clippy::disallowed_methods,
    reason = "finds Codex's own sign-in file in place, which may sit outside the engine folders the gate grants"
)]
fn native_auth_file(native_home: &Path) -> Result<Option<PathBuf>, &'static str> {
    let auth = native_home.join("auth.json");
    if !auth.is_file() {
        return Ok(None);
    }
    std::fs::canonicalize(auth)
        .map(Some)
        .map_err(|_| "Cannot resolve Codex auth file")
}
