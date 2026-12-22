//! Run-level Space/Project/Channel identity extracted from the active run request.
//!
//! Decoupled from `agent_memory` so mailbox, artifacts, and space claims never
//! depend on the legacy server-backed memory module.

use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunPlace {
    pub(crate) project: String,
    pub(crate) space: String,
    pub(crate) agent: String,
    pub(crate) conversation: String,
    pub(crate) account: String,
}

fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn first_non_empty<'a>(candidates: &[&'a Value]) -> &'a str {
    candidates
        .iter()
        .filter_map(|v| v.as_str())
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or("")
}

/// Resolves the Space ID associated with a run request body, checking canonical
/// `engine.space` / `space_id` fields before falling back to legacy `agent_memory.space_id`.
pub(crate) fn space_of(body: &Value) -> Option<String> {
    let space = first_non_empty(&[
        &body["engine"]["space"],
        &body["space_id"],
        &body["agent_memory"]["space_id"],
    ]);
    (!space.is_empty()).then(|| space.to_owned())
}

/// Returns true if the given live run belongs to a Space.
pub(crate) fn in_space(run_id: &str) -> bool {
    super::runs::request_of(run_id).is_some_and(|body| space_of(&body).is_some())
}

/// Resolves a `RunPlace` from a run request body without requiring `agent_memory`.
pub(crate) fn place_in(body: &Value) -> Option<RunPlace> {
    let agent = body["agent_id"].as_str().filter(|id| safe_id(id))?;
    let space = first_non_empty(&[
        &body["engine"]["space"],
        &body["space_id"],
        &body["agent_memory"]["space_id"],
    ]);
    let project = first_non_empty(&[
        &body["engine"]["project"],
        &body["project_id"],
        &body["agent_memory"]["project_id"],
    ]);
    let conversation = first_non_empty(&[
        &body["engine"]["channel"],
        &body["conversation_id"],
        &body["agent_memory"]["conversation_id"],
    ]);
    if space.is_empty() && project.is_empty() && !body["agent_memory"].is_object() {
        return None;
    }
    if !space.is_empty() && !safe_id(space) {
        return None;
    }
    if !project.is_empty() && !safe_id(project) {
        return None;
    }
    let conversation = if safe_id(conversation) {
        conversation.to_owned()
    } else {
        String::new()
    };
    Some(RunPlace {
        project: if project.is_empty() {
            "space".to_owned()
        } else {
            project.to_owned()
        },
        space: space.to_owned(),
        agent: agent.to_owned(),
        conversation,
        account: body["account"].as_str().unwrap_or("").to_owned(),
    })
}

/// Resolves a `RunPlace` for a live `run_id`.
pub(crate) fn place_of(run_id: &str) -> Option<RunPlace> {
    let body = super::runs::request_of(run_id)?;
    place_in(&body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn resolves_space_and_place_without_agent_memory() {
        let body = json!({
            "agent_id": "agt_1",
            "account": "usr_1",
            "conversation_id": "conv_1",
            "engine": { "space": "sp_1", "project": "proj_1" }
        });
        assert_eq!(space_of(&body).as_deref(), Some("sp_1"));
        let place = place_in(&body).expect("place");
        assert_eq!(place.space, "sp_1");
        assert_eq!(place.project, "proj_1");
        assert_eq!(place.agent, "agt_1");
        assert_eq!(place.conversation, "conv_1");
    }

    #[test]
    fn falls_back_to_legacy_agent_memory_fields() {
        let body = json!({
            "agent_id": "agt_2",
            "engine": { "space": "" },
            "agent_memory": { "space_id": "sp_legacy", "project_id": "proj_legacy", "conversation_id": "c_1" }
        });
        assert_eq!(space_of(&body).as_deref(), Some("sp_legacy"));
        let place = place_in(&body).expect("legacy place");
        assert_eq!(place.space, "sp_legacy");
        assert_eq!(place.project, "proj_legacy");
        assert_eq!(place.conversation, "c_1");
    }

    #[test]
    fn rejects_unsafe_project_id() {
        let body = json!({
            "agent_id": "agt_1",
            "engine": { "space": "sp_1", "project": "../escape" }
        });
        assert!(place_in(&body).is_none());
    }
}
