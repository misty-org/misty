pub(crate) fn is_blocked_inherited_env(key: &str) -> bool {
    if matches!(key, "CARGO_HOME" | "RUSTUP_HOME") {
        return false;
    }
    matches!(
        key,
        "CLAUDECODE"
            | "CLAUDE_PID"
            | "CLAUDE_EFFORT"
            | "AI_AGENT"
            | "CARGO"
            | "RUSTC"
            | "RUSTDOC"
            | "OUT_DIR"
            | "BAGGAGE"
    ) || key.starts_with("CLAUDE_CODE_")
        || key.starts_with("CLAUDE_PREVIEW_")
        || key.starts_with("CARGO_")
        || key.starts_with("RUSTC_")
        || key.starts_with("TAURI_")
        || key.starts_with("MISTY_DESKTOP_DEV_")
        || key.starts_with("MISTY_DEV_")
        || key.starts_with("SENTRY_")
}

pub fn account_of(body: &serde_json::Value) -> String {
    body["account"]
        .as_str()
        .filter(|id| id.len() <= 128)
        .unwrap_or_default()
        .to_owned()
}

pub fn grants_of(
    folder: Option<std::path::PathBuf>,
    lent: Vec<crate::agents::file_grants::Grant>,
) -> Vec<(std::path::PathBuf, bool)> {
    folder
        .into_iter()
        .map(|folder| (folder, true))
        .chain(
            lent.into_iter()
                .filter(|grant| grant.live())
                .map(|grant| (grant.root, grant.caps.writes())),
        )
        .collect()
}

#[cfg(test)]
pub(crate) fn run_grants(
    _run_id: &str,
    _body: Option<&serde_json::Value>,
) -> Vec<(std::path::PathBuf, bool)> {
    Vec::new()
}

#[cfg(not(test))]
pub(crate) fn run_grants(
    run_id: &str,
    body: Option<&serde_json::Value>,
) -> Vec<(std::path::PathBuf, bool)> {
    let lent = body
        .and_then(|body| body["agent_id"].as_str())
        .filter(|agent| !agent.is_empty())
        .and_then(|agent| {
            let app = crate::engines::runs::app()?;
            crate::agents::file_grants::live_for(&app, agent).ok()
        })
        .unwrap_or_default();
    grants_of(crate::engines::runs::folder_of(run_id), lent)
}

pub fn notes_of(body: &serde_json::Value) -> Vec<protocol::RunNote> {
    let mut notes = Vec::new();
    if let Some(engine) = body["engine"]["id"].as_str().filter(|id| !id.is_empty()) {
        notes.push(protocol::RunNote::Engine(engine.to_owned()));
    }
    if let Some(agent) = body["agent"]["name"]
        .as_str()
        .filter(|name| !name.trim().is_empty())
    {
        notes.push(protocol::RunNote::Agent(
            agent.trim().chars().take(80).collect(),
        ));
    }
    notes.push(protocol::RunNote::Request(body.to_string()));
    notes
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn a_run_may_reach_its_own_folder_and_the_folders_lent_to_its_agent() {
        use crate::agents::file_grants::{Caps, Grant};
        let grant = |root: &str, caps, revoked_at| Grant {
            id: root.into(),
            agent_id: "agent-1".into(),
            root: root.into(),
            caps,
            label: String::new(),
            created_at: 0,
            revoked_at,
        };
        let grants = grants_of(
            Some("/chats/t1".into()),
            vec![
                grant("/Users/me/site", Caps::ReadWrite, None),
                grant("/Users/me/notes", Caps::Read, None),
                grant("/Users/me/old", Caps::ReadWrite, Some(5)),
            ],
        );
        assert_eq!(
            grants,
            [
                ("/chats/t1".into(), true),
                ("/Users/me/site".into(), true),
                ("/Users/me/notes".into(), false),
            ]
        );
        assert!(grants_of(None, Vec::new()).is_empty());
    }

    #[test]
    fn inherited_env_filter_strips_nested_session_and_dev_vars() {
        for blocked in [
            "CLAUDECODE",
            "CLAUDE_CODE_ENTRYPOINT",
            "CLAUDE_PID",
            "CARGO_MANIFEST_DIR",
            "TAURI_ENV_DEBUG",
            "MISTY_DEV_MODE",
            "SENTRY_DSN",
        ] {
            assert!(
                is_blocked_inherited_env(blocked),
                "expected {blocked} to be blocked"
            );
        }
        for allowed in [
            "CARGO_HOME",
            "RUSTUP_HOME",
            "CLAUDE_CONFIG_DIR",
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ANTHROPIC_API_KEY",
        ] {
            assert!(
                !is_blocked_inherited_env(allowed),
                "expected {allowed} to be allowed"
            );
        }
    }

    #[test]
    fn a_runs_account_and_notes_come_from_its_request() {
        let body = serde_json::json!({
            "account": "acct",
            "conversation_id": "thread-1",
            "agent": { "name": " Scout " },
            "engine": { "id": "claude" },
        });
        assert_eq!(account_of(&body), "acct");
        let notes = notes_of(&body);
        assert_eq!(notes[0], protocol::RunNote::Engine("claude".into()));
        assert_eq!(notes[1], protocol::RunNote::Agent("Scout".into()));
        assert!(matches!(&notes[2], protocol::RunNote::Request(raw) if raw.contains("thread-1")));
    }
}
