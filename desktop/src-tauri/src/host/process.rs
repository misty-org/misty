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
}
