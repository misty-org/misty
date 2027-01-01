//! What the app tells the host about an agent's run, and the news that isn't a ticket's: questions, the agents of a
//! thread and what they say to each other.

use crate::starts::run_control::tool_policy::RunFacts;
use misty_core::protocol::agent_runs::AgentRun;
use serde_json::Value;

pub const MOST_TITLE: usize = 80;

pub fn title_of(body: &Value) -> String {
    let named = |name: &str| body[name].as_str().map(str::trim).filter(|s| !s.is_empty());
    let first = named("title")
        .or_else(|| named("prompt"))
        .and_then(|text| text.lines().find(|line| !line.trim().is_empty()))
        .unwrap_or("");
    crate::engine::redact::clip(
        &crate::engine::redact::redact_secrets(first.trim()),
        MOST_TITLE,
    )
}

/// Where the memory a chat starts with came from, kept with its request.
pub const MEMORY_FROM: &str = "memory_from";

/// The run as the host keeps it: with what its agent is started with, so a turn that begins by itself is the same agent.
pub fn run_of(
    facts: &RunFacts,
    body: &Value,
    folder: Option<std::path::PathBuf>,
    instructions: String,
) -> AgentRun {
    let engine = |name: &str| body["engine"][name].as_str().unwrap_or("").to_owned();
    let parent = [&body["parent_run_id"], &body["delegated_from"]]
        .into_iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|id| !id.is_empty())
        .unwrap_or("");
    AgentRun {
        run_id: facts.run_id.clone(),
        account: facts.account.clone(),
        session_id: facts.conversation_id.clone(),
        title: title_of(body),
        engine: engine("id"),
        mode: if facts.planning {
            "ask"
        } else if facts.bypass {
            "bypass"
        } else if facts.accepts_edits {
            "approved_ahead"
        } else {
            "ask"
        }
        .to_owned(),
        folder: folder.filter(|folder| !folder.as_os_str().is_empty()),
        parent_run_id: parent.to_owned(),
        space_ids: Vec::new(),
        model: engine("model"),
        effort: engine("effort"),
        instructions,
        buddy: facts.buddy,
        planning: facts.planning,
        browser: body["browser"].as_bool() == Some(true),
        space_id: space_of(body).unwrap_or_default(),
        memory: body[MEMORY_FROM].clone(),
    }
}

/// The Space a run is for, when it has one.
pub fn space_of(body: &Value) -> Option<String> {
    [&body["engine"]["space"], &body["space_id"]]
        .into_iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|space| !space.is_empty())
        .map(str::to_owned)
}
