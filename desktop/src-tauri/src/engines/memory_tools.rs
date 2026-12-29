//! What a chat starts with from memory. The background program looks further when its agent asks.

use std::time::Duration;

use misty_agents::engine::memory_brief;
use reqwest::Method;
use serde_json::{json, Value};
use tauri::AppHandle;

use crate::agents::run_control::{tool_gate, tool_policy::RunFacts};
use crate::server_api;

/// A chat never waits long for its memory. Without it, it starts as it is.
const START_WAIT: Duration = Duration::from_secs(3);

/// The few lines a new chat starts with and where they came from, or nothing when there is nothing to remember or the
/// server can't be reached.
pub(super) async fn start(
    app: &AppHandle,
    facts: &RunFacts,
    asked: &str,
) -> Option<(String, Value)> {
    let body = json!({ "session_id": facts.conversation_id, "asked": asked });
    let brief = tokio::time::timeout(START_WAIT, brief(body)).await.ok()??;
    let text = memory_brief::render(&brief)?;
    let from = memory_brief::origin(&brief);
    if from["private"] == true {
        tool_gate::note_memory(app, facts).await;
    }
    Some((text, from))
}

async fn brief(body: Value) -> Option<Value> {
    let answer = server_api::active()
        .ok()?
        .request(Method::POST, "/me/memory-brief", Some(body))
        .await
        .ok()?;
    (200..300)
        .contains(&answer.status)
        .then(|| serde_json::from_slice(&answer.body).ok())
        .flatten()
}
