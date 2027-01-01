use super::modes::{mode, EngineMode, ModeKind};
use super::{command_for_binary, BuiltCommand, Engine, SendRequest};
use std::path::Path;

pub struct GeminiEngine;

impl Engine for GeminiEngine {
    fn id(&self) -> &'static str {
        "gemini"
    }
    fn drives_own_transport(&self) -> bool {
        true
    }
    fn supports_images(&self) -> bool {
        true
    }
    fn supports_mcp(&self) -> bool {
        true
    }
    fn modes(&self) -> &'static [EngineMode] {
        const MODES: &[EngineMode] = &[mode("default", "Supervised", ModeKind::Asks, "manual")];
        MODES
    }

    fn host_command(&self, req: &SendRequest, bin: &str) -> Result<BuiltCommand, String> {
        if req.permission.as_deref() != Some("manual")
            || req.effort.is_some()
            || req.model.is_some()
            || req.service_tier.is_some()
        {
            return Err("Choose supervised mode and the Gemini CLI default model.".into());
        }
        let home = super::fallback_home();
        if !home.is_absolute() || home.parent().is_none() {
            return Err("Gemini CLI needs a local home directory.".into());
        }
        let mut command = command_for_binary(bin);
        command
            .args(crate::engine::AcpFlavor::Gemini.default_args())
            .env("GEMINI_CLI_HOME", home)
            .env("NO_BROWSER", "true")
            .env("GIT_TERMINAL_PROMPT", "0");
        Ok(BuiltCommand {
            command,
            cleanup_files: Vec::new(),
        })
    }
}

pub fn supported(version: &str) -> bool {
    let version = version.trim().strip_prefix('v').unwrap_or(version.trim());
    let mut numbers = version.split('.');
    let mut next = || {
        numbers
            .next()
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse::<u32>().ok())
    };
    match (next(), next(), next()) {
        (Some(a), Some(b), Some(c)) => numbers.next().is_none() && (a, b, c) >= (0, 68, 0),
        _ => false,
    }
}

pub fn verify_run(servers: Option<&serde_json::Value>) -> Result<(), String> {
    let has_token = servers
        .and_then(|s| s["misty"]["headers"]["Authorization"].as_str())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|token| !token.is_empty());
    if !has_token {
        return Err("Gemini CLI needs the local Misty tools connection. Try again.".into());
    }
    Ok(())
}

pub async fn preflight(bin: &str, workspace: &Path) -> Result<(), String> {
    let program = crate::starts::config::engine_support::settings::validate_bin_override(bin)?;
    let workspace = misty_core::files::fs::canonicalize(workspace)
        .map_err(|_| "The Gemini workspace is unavailable.")?;
    if Path::new(bin).starts_with(&workspace) || program.starts_with(&workspace) {
        return Err("Install Gemini CLI outside this workspace.".into());
    }
    let mark = super::binary_mark(bin);
    let version = match super::probed(bin, mark) {
        Some(Some(version)) => Some(version),
        _ => super::resolve::version_of(bin).await,
    };
    if !version.as_deref().is_some_and(supported)
        || mark.is_none()
        || super::binary_mark(bin) != mark
    {
        return Err("Update Gemini CLI to version 0.68.0 or later on this computer.".into());
    }
    // Resolve once more after the asynchronous version probe in case the channel changed.
    crate::starts::config::channels::resolve_provider("gemini", None)?;
    Ok(())
}

pub fn context_id(req: &SendRequest) -> String {
    let bytes = serde_json::to_vec(&(&req.system, &req.mcp_servers))
        .expect("strings and connector JSON are serializable");
    blake3::hash(&bytes).to_hex().to_string()
}

#[cfg(test)]
#[path = "gemini_tests.rs"]
mod tests;
