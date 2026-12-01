use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};

use crate::engines::codex_rpc::{self, RpcError, Session};

const FORK_TIMEOUT: Duration = Duration::from_secs(60);

async fn on_thread(
    rpc: &mut Session,
    thread: &str,
    method: &str,
    params: Value,
) -> Result<Value, RpcError> {
    match rpc.call(method, params.clone()).await {
        Err(error) if error.thread_not_loaded() => {
            rpc.call(
                "thread/resume",
                json!({ "threadId": thread, "excludeTurns": true }),
            )
            .await?;
            rpc.call(method, params).await
        }
        result => result,
    }
}

fn turn_ids(read: &Value) -> Vec<String> {
    read.pointer("/thread/turns")
        .or_else(|| read.get("turns"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|turn| turn.get("id").and_then(Value::as_str))
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .collect()
}

async fn fork(rpc: &mut Session, thread: &str, kept: usize) -> Result<String, String> {
    let read = on_thread(
        rpc,
        thread,
        "thread/read",
        json!({ "threadId": thread, "includeTurns": true }),
    )
    .await
    .map_err(|error| error.to_string())?;
    let turns = turn_ids(&read);
    if kept == 0 || kept > turns.len() {
        return Err("Codex doesn't have that turn.".into());
    }
    let mut params = json!({ "threadId": thread, "excludeTurns": true });
    if let Some(next) = turns.get(kept) {
        params["beforeTurnId"] = json!(next);
    }
    let forked = on_thread(rpc, thread, "thread/fork", params)
        .await
        .map_err(|error| error.to_string())?;
    forked
        .pointer("/thread/id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "Codex made no thread for the branch.".to_string())
}

pub(crate) async fn fork_at_turn(
    folder: &Path,
    thread: &str,
    kept: usize,
) -> Result<String, String> {
    let command = codex_rpc::chat_command(Some(folder))
        .await
        .map_err(|error| error.to_string())?;
    let mut rpc = Session::start(command, true, FORK_TIMEOUT)
        .await
        .map_err(|error| error.to_string())?;
    let forked = fork(&mut rpc, thread, kept).await;
    rpc.stop().await;
    forked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_turn_ids_from_either_shape() {
        let nested =
            json!({ "thread": { "turns": [{ "id": "t1" }, { "id": "" }, { "id": "t2" }] } });
        assert_eq!(turn_ids(&nested), ["t1", "t2"]);
        let flat = json!({ "turns": [{ "id": "t3" }] });
        assert_eq!(turn_ids(&flat), ["t3"]);
        assert!(turn_ids(&json!({})).is_empty());
    }
}

#[cfg(all(test, unix))]
#[path = "codex_fork_tests.rs"]
mod fake_tests;
