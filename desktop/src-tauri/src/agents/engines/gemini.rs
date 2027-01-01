// Only Misty's local supervised channel is available.
#[cfg(test)]
pub(crate) use misty_agents::starts::gemini::*;

// Older Gemini versions continue replaying history after session/load returns.
// Reject ambiguous version output and prereleases at the boundary.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::SendRequest;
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
        let connector = json!({"misty":{"headers":{"Authorization":"Bearer fixture"}}});
        assert!(verify_run(Some(&connector)).is_ok());
        for missing in [
            None,
            Some(&json!({})),
            Some(&json!({"misty":{"headers":{"Authorization":"Bearer "}}})),
        ] {
            assert!(verify_run(missing).is_err());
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
