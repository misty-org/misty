//! An agent's memory in a chat: what the chat starts with, and the four things an agent can do with the rest. The
//! server keeps it and decides what may be read. Notes the agent's own program keeps on this computer, and this
//! chat's earlier messages, are searched here.

use std::time::Duration;

use engine::memory_brief;
use reqwest::Method;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use super::domain_router::action_of;
use crate::agents::run_control::{tool_gate, tool_policy::RunFacts};
use crate::server_api::{self, ServerError};

/// A chat never waits long for its memory. Without it, it starts as it is.
const START_WAIT: Duration = Duration::from_secs(3);
const HITS: usize = 8;

/// The few lines a new chat starts with, or nothing when there is nothing to remember or the server can't be reached.
pub(super) async fn start(app: &AppHandle, facts: &RunFacts, asked: &str) -> Option<String> {
    let body = json!({ "session_id": facts.conversation_id, "asked": asked });
    let brief = tokio::time::timeout(START_WAIT, ask(Method::POST, "/me/memory-brief", Some(body)))
        .await
        .ok()?
        .ok()?;
    let text = memory_brief::render(&brief)?;
    tool_gate::note_memory(app, facts, false).await;
    Some(text)
}

async fn ask(method: Method, path: &str, body: Option<Value>) -> Result<Value, String> {
    let told = |error: ServerError| match error.code.as_str() {
        "not_found" => "That memory is gone, or it isn't the person's.".to_owned(),
        "memory_secret_detected" => {
            "That holds a password or key, so Misty doesn't keep it.".to_owned()
        }
        "invalid_request" => "Misty couldn't keep that. A fact is one sentence of up to 400 characters.".to_owned(),
        _ => error.message,
    };
    let answer = server_api::active()?
        .request(method, path, body)
        .await
        .map_err(told)?;
    if !(200..300).contains(&answer.status) {
        return Err(told(ServerError::of_answer(answer.status, &answer.body)));
    }
    if answer.body.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&answer.body)
        .map_err(|_| "The server sent an answer Misty can't read.".to_owned())
}

pub(super) async fn call(app: &AppHandle, facts: &RunFacts, args: &Value) -> Result<Value, String> {
    let word = |key: &str| args[key].as_str().map_or("", str::trim).to_owned();
    match action_of(args) {
        "recall" => {
            let limit = args["limit"].as_u64().unwrap_or(0) as usize;
            recall(app, facts, word("query"), limit).await
        }
        "open" => {
            let read = ask(Method::GET, &memory_brief::place(&word("id"))?, None).await?;
            if memory_brief::from_others(&read) {
                tool_gate::note_memory(app, facts, true).await;
            }
            Ok(read)
        }
        "remember" => {
            let outside = tool_gate::read_from_outside(app, facts).await;
            let (path, body) = memory_brief::kept(args, &facts.conversation_id, outside)?;
            let kept = ask(Method::POST, path, Some(body)).await?;
            Ok(match kept["id"].as_str() {
                Some(id) => json!({ "remembered": kept["statement"], "id": id }),
                None => json!({ "offered": "Misty asks the person whether to keep this how-to." }),
            })
        }
        "forget" => {
            let id = word("id");
            let place = memory_brief::place(&id)?;
            if id.starts_with("mf_") {
                let file = ask(Method::GET, &place, None).await?;
                let body = json!({ "expected_version": file["version"] });
                ask(Method::POST, &format!("{place}/trash"), Some(body)).await?;
            } else {
                ask(Method::DELETE, &place, None).await?;
            }
            Ok(json!({ "forgotten": id }))
        }
        other => Err(format!("There is no memory action named {other}.")),
    }
}

async fn recall(
    app: &AppHandle,
    facts: &RunFacts,
    query: String,
    limit: usize,
) -> Result<Value, String> {
    if query.is_empty() {
        return Err("Say what to look for.".into());
    }
    let limit = if limit == 0 { HITS } else { limit.min(HITS) };
    let body = json!({ "session_id": facts.conversation_id, "asked": query, "limit": limit });
    let kept = ask(Method::POST, "/me/memory-recall", Some(body)).await;
    let store = app
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let run = facts.clone();
    let here = tokio::task::spawn_blocking(move || {
        let body = super::runs::request_of(&run.run_id).unwrap_or_default();
        super::recall::search(
            &store,
            &run.account,
            &run.agent_id,
            body["engine"]["id"].as_str().unwrap_or(""),
            super::runs::folder_of(&run.run_id).as_deref(),
            &query,
            limit.min(4),
        )
    })
    .await
    .unwrap_or(Ok(None));
    let mut found = Vec::new();
    match kept {
        Ok(kept) => {
            if memory_brief::from_others(&kept) {
                tool_gate::note_memory(app, facts, true).await;
            }
            found.extend(memory_brief::render_hits(&kept));
        }
        Err(why) => found.push(format!("Misty's own memory couldn't be searched: {why}")),
    }
    found.extend(here.ok().flatten());
    Ok(json!({ "found": if found.is_empty() {
        "Nothing in memory matches that.".to_owned()
    } else {
        found.join("\n\n")
    } }))
}
