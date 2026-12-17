// Gemini launch contract adapted from Orca 298e0587, src/main/gemini/gemini-acp-launch-spec.ts.
// MIT, Lovecast Inc. Only Misty's local supervised channel is available.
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
            .args(engine::AcpFlavor::Gemini.default_args())
            .env("GEMINI_CLI_HOME", home)
            .env("NO_BROWSER", "true")
            .env("GIT_TERMINAL_PROMPT", "0");
        Ok(BuiltCommand {
            command,
            stdin_payload: None,
            keep_stdin_open: true,
            cleanup_files: Vec::new(),
            preassigned_session_id: None,
        })
    }
}

// Older Gemini versions continue replaying history after session/load returns.
// Reject ambiguous version output and prereleases at the boundary.
fn supported(version: &str) -> bool {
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

pub(super) fn verify_run(
    limits: super::run_limits::RunLimits,
    servers: Option<&serde_json::Value>,
) -> Result<(), String> {
    if limits.hosted || limits.web_off {
        return Err("This run needs restrictions Gemini CLI cannot enforce here.".into());
    }
    if !super::mcp::token_in(servers).is_some_and(|token| !token.is_empty()) {
        return Err("Gemini CLI needs the local Misty tools connection. Try again.".into());
    }
    Ok(())
}

pub(crate) async fn preflight(bin: &str, workspace: &Path) -> Result<(), String> {
    let program = super::support::settings::validate_bin_override(bin)?;
    let workspace =
        ::files::fs::canonicalize(workspace).map_err(|_| "The Gemini workspace is unavailable.")?;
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
    crate::config::channels::resolve_provider("gemini", None)?;
    Ok(())
}

pub(super) fn context_id(req: &SendRequest) -> String {
    let bytes = serde_json::to_vec(&(&req.system, &req.mcp_servers))
        .expect("strings and connector JSON are serializable");
    blake3::hash(&bytes).to_hex().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn gemini_rejects_pre_replay_fix_and_ambiguous_versions() {
        for version in ["0.68.0", "v0.72.0", "1.0.0"] {
            assert!(supported(version), "{version}");
        }
        for version in [
            "",
            "0.67.99",
            "0.68",
            "0.68.0-preview",
            "v0.72.0.5",
            "1.0.0; run",
            "unknown",
        ] {
            assert!(!supported(version), "{version}");
        }
    }

    #[test]
    fn gemini_offers_supervision_only_and_uses_fixed_invocation() {
        let engine = super::super::engine_by_id("gemini").unwrap();
        assert_eq!(engine.supported_permissions(), ["manual"]);
        assert!(!engine.supports_effort());
        assert!(engine.supports_mcp());
        let mut req = SendRequest::for_test("/tmp", "do not put in arguments");
        req.permission = Some("manual".into());
        let built = engine.host_command(&req, "gemini").unwrap();
        let argv: Vec<_> = built.command.as_std().get_args().collect();
        assert_eq!(argv, ["--acp", "--approval-mode", "default"]);
        assert!(built
            .command
            .as_std()
            .get_envs()
            .any(|(k, v)| k == "NO_BROWSER" && v == Some("true".as_ref())));
        req.model = Some("auto".into());
        assert!(engine.host_command(&req, "gemini").is_err());
        req.model = None;
        req.effort = Some("high".into());
        assert!(engine.host_command(&req, "gemini").is_err());
        req.effort = None;
        req.permission = Some("bypass".into());
        assert!(engine.host_command(&req, "gemini").is_err());
    }

    #[test]
    fn gemini_requires_scoped_tools_and_refuses_inherited_teammate_constraints() {
        use super::super::run_limits::RunLimits;
        let connector = json!({"misty":{"headers":{"Authorization":"Bearer fixture"}}});
        let local = RunLimits::default();
        assert!(verify_run(local, Some(&connector)).is_ok());
        for missing in [
            None,
            Some(&json!({})),
            Some(&json!({"misty":{"headers":{"Authorization":"Bearer "}}})),
        ] {
            assert!(verify_run(local, missing).is_err());
        }
        let hosted = json!({"hosted":true});
        let hub = json!({"hub":{"skills":[]}});
        for limits in [
            RunLimits::of(&hosted, None),
            RunLimits::of(&json!({}), Some(&hosted)),
            RunLimits::of(&hub, None),
        ] {
            assert!(verify_run(limits, Some(&connector)).is_err());
        }
    }

    #[test]
    fn gemini_live_context_changes_on_new_instructions_or_grant() {
        let mut req = SendRequest::for_test("/tmp", "turn one");
        let original = context_id(&req);
        req.prompt = "turn two".into();
        assert_eq!(original, context_id(&req));
        req.system = Some("new rules".into());
        let changed = context_id(&req);
        assert_ne!(original, changed);
        req.mcp_servers = Some(json!({"misty":{"token":"test token"}}));
        assert_ne!(changed, context_id(&req));
        assert!(!context_id(&req).contains("test token"));
    }
}
