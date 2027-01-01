use super::{command_for_binary, BuiltCommand, Engine, SendRequest};
use serde_json::Value;

pub struct GrokEngine;

pub fn isolate_channel(
    built: &mut BuiltCommand,
    provider: &Value,
    req: &SendRequest,
) -> Result<(), String> {
    stage_channel(
        built,
        provider,
        req.model.as_deref(),
        &super::engine_home(Some("GROK_HOME"), ".grok"),
        &crate::starts::config::engine_support::paths::app_home().join("grok-staging"),
    )
}

pub fn stage_channel(
    built: &mut BuiltCommand,
    provider: &Value,
    model: Option<&str>,
    native_home: &std::path::Path,
    directory: &std::path::Path,
) -> Result<(), String> {
    let config = native_home.join("config.toml");
    let base = match read_native_config(&config) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("read {}: {e}", config.display())),
    };
    let env = crate::starts::config::engine_support::provider_files::channel_env("grok", provider)?;
    let content =
        crate::starts::config::engine_support::provider_files::render_grok(&base, provider)?;
    let mut doc: toml::Value = toml::from_str(&content).map_err(|_| "Invalid Grok config TOML")?;
    let model = model
        .or_else(|| env.get("GROK_MODEL").map(String::as_str))
        .or_else(|| doc.get("models")?.get("default")?.as_str())
        .map(str::to_owned);
    if let Some(model) = model {
        let root = doc.as_table_mut().ok_or("Grok config must be a table")?;
        root.entry("models")
            .or_insert_with(|| toml::Value::Table(Default::default()))
            .as_table_mut()
            .ok_or("Grok models must be a table")?
            .insert("default".into(), toml::Value::String(model.clone()));
        let table = root
            .entry("model")
            .or_insert_with(|| toml::Value::Table(Default::default()))
            .as_table_mut()
            .ok_or("Grok model must be a table")?
            .entry(model.clone())
            .or_insert_with(|| toml::Value::Table(Default::default()))
            .as_table_mut()
            .ok_or("Grok model entry must be a table")?;
        table.insert("model".into(), toml::Value::String(model));
        if let Some(base) = env.get("GROK_MODELS_BASE_URL") {
            table.insert("base_url".into(), toml::Value::String(base.clone()));
        }
        if let Some(key) = env
            .get("XAI_API_KEY")
            .or_else(|| env.get("GROK_CODE_XAI_API_KEY"))
        {
            table.remove("env_key");
            table.insert("api_key".into(), toml::Value::String(key.clone()));
        }
    }
    let content = toml::to_string(&doc).map_err(|_| "Cannot serialize Grok channel config")?;
    misty_core::files::fs::create_dir_all(directory)
        .map_err(|e| format!("create grok staging dir: {e}"))?;
    let directory = directory.join(format!("grok-channel-{}", uuid::Uuid::new_v4()));
    #[allow(unused_mut)]
    let mut builder = misty_core::files::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        builder.mode(0o700);
    }
    builder
        .create(&directory)
        .map_err(|e| format!("create private grok home: {e}"))?;
    built.cleanup_files.push(directory.clone());
    copy_native_home(native_home, &directory)?;
    misty_core::files::fs::write(directory.join("config.toml"), content)
        .map_err(|e| format!("write grok channel config: {e}"))?;
    let sessions = native_home.join("sessions");
    create_native_sessions(&sessions).map_err(|e| format!("create grok sessions dir: {e}"))?;
    link_sessions(&sessions, &directory.join("sessions"))
        .map_err(|e| format!("link grok session history: {e}"))?;
    built.command.env("GROK_HOME", directory);
    built.command.env_remove("GROK_CONFIG");
    built.command.env_remove("GROK_CONFIG_PATH");
    Ok(())
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads Grok's own config in place, which may sit outside the engine folders the gate grants"
)]
pub fn read_native_config(config: &std::path::Path) -> std::io::Result<String> {
    std::fs::read_to_string(config)
}

#[allow(
    clippy::disallowed_methods,
    reason = "makes Grok's own session folder in its home, which may sit outside the engine folders the gate grants"
)]
pub fn create_native_sessions(sessions: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(sessions)
}

#[allow(
    clippy::disallowed_methods,
    reason = "lists Grok's own home in place, which may sit outside the engine folders the gate grants"
)]
pub fn copy_native_home(
    native_home: &std::path::Path,
    directory: &std::path::Path,
) -> Result<(), String> {
    if !native_home.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(native_home).map_err(|e| format!("read grok home: {e}"))? {
        let entry = entry.map_err(|e| format!("read grok home entry: {e}"))?;
        let file_type = entry
            .file_type()
            .map_err(|e| format!("read grok home entry type: {e}"))?;
        if file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name_text = name.to_string_lossy();
        if (file_type.is_file() && !name_text.ends_with(".lock"))
            || ["skills", "agents", "rules", "hooks", "plugins", "memory"]
                .contains(&name_text.as_ref())
        {
            copy_config_input(&entry.path(), &directory.join(name), &mut Vec::new())
                .map_err(|e| format!("copy grok configuration input: {e}"))?;
        }
    }
    Ok(())
}

#[allow(
    clippy::disallowed_methods,
    reason = "copies Grok's own config inputs out of its home, which may sit outside the engine folders the gate grants, into a private staging home"
)]
pub fn copy_config_input(
    source: &std::path::Path,
    target: &std::path::Path,
    ancestors: &mut Vec<std::path::PathBuf>,
) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(source)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.is_dir() {
        let canonical = source.canonicalize()?;
        if ancestors.contains(&canonical) {
            return Err(std::io::Error::other(
                "cycle in Grok configuration directories",
            ));
        }
        ancestors.push(canonical);
        std::fs::create_dir(target)?;
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            copy_config_input(&entry.path(), &target.join(entry.file_name()), ancestors)?;
        }
        ancestors.pop();
    } else {
        std::fs::copy(source, target)?;
    }
    Ok(())
}

pub fn link_sessions(source: &std::path::Path, target: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        misty_core::files::fs::symlink(source, target)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command",
                "$ErrorActionPreference='Stop'; New-Item -ItemType Junction -Path $env:MISTY_GROK_LINK -Target $env:MISTY_GROK_SESSIONS | Out-Null"])
            .env("MISTY_GROK_LINK", target)
            .env("MISTY_GROK_SESSIONS", dunce::canonicalize(source)?)
            .creation_flags(0x0800_0000)
            .output()?;
        if output.status.success() {
            Ok(())
        } else {
            Err(std::io::Error::other(
                String::from_utf8_lossy(&output.stderr).into_owned(),
            ))
        }
    }
}

impl Engine for GrokEngine {
    fn id(&self) -> &'static str {
        "grok"
    }

    fn drives_own_transport(&self) -> bool {
        true
    }

    fn host_command(&self, req: &SendRequest, bin: &str) -> Result<BuiltCommand, String> {
        let mut cmd = command_for_binary(bin);
        let absolute = |path: &std::path::Path| path.to_string_lossy().replace('\\', "/");
        for rule in super::folder_answers::rules_for(req, absolute)? {
            cmd.arg("--deny");
            cmd.arg(rule);
        }
        cmd.arg("agent");
        cmd.arg("--no-leader");
        if self.resolve_permission(req.permission.as_deref()) == "bypass" {
            cmd.arg("--always-approve");
            cmd.env("GROK_SANDBOX", "workspace");
        }
        if let Some(model) = req.model.as_deref() {
            cmd.arg("-m");
            cmd.arg(model);
        }
        if let Some(effort) = req
            .effort
            .as_deref()
            .map(str::trim)
            .filter(|e| !e.is_empty())
        {
            cmd.arg("--effort");
            cmd.arg(effort);
        }
        cmd.arg("stdio");
        cmd.env("GROK_DISABLE_AUTOUPDATER", "1");
        cmd.env("GROK_MEMORY", "0");
        Ok(BuiltCommand {
            command: cmd,
            cleanup_files: Vec::new(),
        })
    }

    fn supports_images(&self) -> bool {
        true
    }
    fn supports_effort(&self) -> bool {
        true
    }
    fn modes(&self) -> &'static [super::modes::EngineMode] {
        use super::modes::{mode, ModeKind::*};
        const MODES: &[super::modes::EngineMode] = &[
            mode("default", "Supervised", Asks, "manual"),
            mode("plan", "Plan", Plans, "plan"),
            mode("always-approve", "Full access", NoAsking, "bypass"),
        ];
        MODES
    }
    fn folder_sandbox(&self) -> bool {
        cfg!(target_os = "macos")
    }
    fn supports_mcp(&self) -> bool {
        true
    }
    fn supports_web_search(&self) -> bool {
        true
    }

    fn plan_approval(&self) -> super::plan_review::PlanApproval {
        super::plan_review::PlanApproval::Typed {
            review_kind: super::plan_review::PlanReviewKind::NativeRequest,
            evidence: "1.0.77 binary: the x.ai/toggle_plan_mode notification takes only sessionId; x.ai/exit_plan_mode asks with sessionId, toolCallId and planContent and reads back outcome (approved, abandoned, anything else revises) and an optional feedback; each session keeps its state in plan_mode.json",
            limitations: "the review answers the parked exit_plan_mode request, so it holds only while that turn's process is alive",
        }
    }
}

#[cfg(test)]
#[path = "grok_tests.rs"]
mod tests;
