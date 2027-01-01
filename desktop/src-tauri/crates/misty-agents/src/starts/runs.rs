//! What a run's request says, for its start.

use crate::starts::run_control::tool_policy::RunFacts;
use serde_json::{json, Value};
use std::path::PathBuf;

/// Shortest and longest wait for a usage limit to reset.
pub const MIN_LIMIT_WAIT_MS: u64 = 60 * 1000;

pub const MAX_LIMIT_WAIT_MS: u64 = 7 * 24 * 60 * 60 * 1000;

pub fn wants(body: &Value) -> bool {
    body["engine"]["id"].as_str().is_some_and(super::is_engine)
}

pub fn word<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().map(str::trim).unwrap_or("")
}

pub fn is_fresh(body: &Value) -> bool {
    body["engine"]["fresh"].as_bool() == Some(true) || body["fresh"].as_bool() == Some(true)
}

/// The paths of the files that came with a message, the pictures apart.
pub fn attached(body: &Value) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut images, mut files) = (Vec::new(), Vec::new());
    for file in body["attachments"].as_array().into_iter().flatten() {
        let Some(path) = file["path"].as_str() else {
            continue;
        };
        if word(file, "mime_type").starts_with("image/") {
            images.push(PathBuf::from(path));
        } else {
            files.push(PathBuf::from(path));
        }
    }
    (images, files)
}

pub fn after_limit(started_by: &str, body: &Value) -> Option<Value> {
    let engine = &body["engine"];
    // One that goes on after a limit doesn't do so a second time.
    if engine["resume_after_limit"].as_bool() != Some(true) || started_by == "limit_reset" {
        return None;
    }
    let wait = engine["max_resume_wait_ms"]
        .as_u64()
        .filter(|wait| *wait > 0)
        .map_or(MAX_LIMIT_WAIT_MS, |wait| {
            wait.clamp(MIN_LIMIT_WAIT_MS, MAX_LIMIT_WAIT_MS)
        });
    Some(json!({
        "longestWaitMs": wait,
        "text": word(engine, "resume_after_limit_prompt"),
    }))
}

/// The servers of the person's own that the agent may use. Misty's own tools come from the host.
pub async fn own_servers(
    db: &misty_core::storage::store::Store,
    facts: &RunFacts,
    engine: &str,
    extensions: Option<&[String]>,
) -> Option<Value> {
    let mut servers: Option<Value> = None;
    if !facts.is_bot {
        let of_extensions: serde_json::Map<String, Value> =
            super::extension_repos::resolve_enabled_repo_mcps(
                db,
                &facts.account,
                engine,
                extensions,
            )
            .into_iter()
            .filter(|(name, _)| name != "misty")
            .collect();
        if !of_extensions.is_empty() {
            servers = Some(Value::Object(of_extensions));
        }
        super::mcp_manage::apply_run_mcp_config(db, &facts.account, engine, &mut servers).await;
    }
    super::skills_secrets::resolve_servers_secrets(&mut servers).await;
    servers
}
