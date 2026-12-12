use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde_json::{json, Value};

use super::{misty, row, turn, Command, Context, Output, Section};
use crate::engines::acp_session::{
    answer_agent_request, initialize_params, jsonrpc_error_response, jsonrpc_result_response,
    spawn_piped_acp, teardown, AcpLine, SpawnedAcp, JSONRPC_METHOD_NOT_FOUND,
    RPC_HANDSHAKE_TIMEOUT, SESSION_NEW_TIMEOUT, SESSION_RESUME_TIMEOUT,
};
use crate::engines::{BuiltCommand, SendRequest};

mod grok;
mod out_of_turn;
use grok::{grok_fork, grok_rename, grok_status};
use out_of_turn::OutOfTurn;

const GROK: &[Command] = &[
    turn(
        "compact",
        "Compress conversation history to save context window",
    ),
    turn("context", "Show context window usage and session stats"),
    turn(
        "session-info",
        "Show session details (model, turns, context usage)",
    ),
    misty(
        "status",
        "Show session details (model, turns, context usage)",
    ),
    misty("fork", "Branch the current session into a new chat").hint("[title]"),
    misty("rename", "Rename the current session").hint("<title>"),
];

pub fn withheld(engine: &str) -> &'static [&'static str] {
    match engine {
        "grok" => &["always-approve"],
        _ => &[],
    }
}

pub fn commands(engine: &str) -> &'static [Command] {
    match engine {
        "grok" => GROK,
        _ => &[],
    }
}

pub async fn run(context: Context, name: &str) -> Result<Output, String> {
    let folder = context
        .folder
        .clone()
        .ok_or("Link this chat to a folder first.")?;
    let session = context
        .session
        .clone()
        .ok_or("This chat has no session yet. Send a message first.")?;
    match (context.engine.as_str(), name) {
        ("grok", "fork") => grok_fork(&context, &folder, &session).await,
        ("grok", "rename") => grok_rename(&context, &folder, &session).await,
        ("grok", "status") => grok_status(&context, &folder, &session).await,
        _ => Err(format!("Misty doesn't run /{name} for this engine.")),
    }
}

fn fork_title(context: &Context) -> Option<String> {
    Some(context.args.clone()).filter(|title| !title.is_empty())
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn unwrapped(value: &Value) -> &Value {
    value
        .get("result")
        .filter(|result| result.is_object())
        .unwrap_or(value)
}

#[cfg(test)]
mod tests;

#[cfg(all(test, unix))]
#[path = "live_tests.rs"]
mod live;

#[cfg(all(test, unix))]
#[path = "fake_tests.rs"]
mod fake;
