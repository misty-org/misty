//! Messages sent while it works. Newer versions read another prompt into the running turn. They answer the first prompt
//! as soon as that reply is done and go on with the message, so the answer to the last one ends the turn.

use std::sync::Arc;

use misty_core::clock::now_ms;
use serde_json::{json, Value};
use tokio::sync::oneshot;

use crate::engine::providers::acp::{lock, rpc, Shared};

const SINCE: [u32; 3] = [1, 5, 0];

fn version(told: &str) -> Option<[u32; 3]> {
    let told = told
        .strip_prefix("agy_acp_server_")
        .or_else(|| told.strip_prefix('v'))
        .unwrap_or(told);
    let mut parts = told.splitn(3, '.').map(|part| {
        let end = part
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(part.len());
        part[..end].parse().ok()
    });
    Some([parts.next()??, parts.next()??, parts.next()??])
}

fn takes_prompts(agent: &Value) -> bool {
    agent["agentInfo"]["version"]
        .as_str()
        .and_then(version)
        .is_some_and(|version| version >= SINCE)
}

pub async fn steer(shared: &Shared, session: &str, blocks: &[Value]) -> bool {
    if !takes_prompts(&lock(&shared.agent)) || lock(&shared.prompt).is_none() {
        return false;
    }
    let number = shared.next_id();
    let id = number.to_string();
    let params = json!({ "sessionId": session, "prompt": blocks });
    // Until the first prompt has its answer, this one is only waited for.
    let (answer, _) = oneshot::channel();
    lock(&shared.waiters).insert(id.clone(), answer);
    let before = lock(&shared.steer_prompt).replace((id.clone(), Value::Null));
    let line = rpc::request(number, "session/prompt", params);
    let sent = shared.lines.send(line).await.is_ok();
    if !sent {
        lock(&shared.waiters).remove(&id);
        *lock(&shared.steer_prompt) = before;
    }
    sent
}

/// Whether the turn goes on with a message, now that the prompt before it has its answer.
pub fn goes_on(shared: &Arc<Shared>, key: &str, result: &Result<Value, rpc::RpcError>) -> bool {
    let Some((last, _)) = lock(&shared.steer_prompt).take() else {
        return false;
    };
    let done = matches!(result, Ok(value) if matches!(value["stopReason"].as_str(), None | Some("end_turn")));
    let stopped = shared.state(|state| state.stop().is_some());
    // With an answer of its own it was read into the reply that just ended.
    let open = lock(&shared.waiters).remove(&last).is_some();
    if last == key || !done || stopped || !open {
        return false;
    }
    *lock(&shared.prompt) = Some(last);
    let outputs = shared.state(|state| state.pause_for_steer(result, now_ms()));
    shared.emit(outputs);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_versions_that_say_so_take_a_second_prompt() {
        let takes = |version: &str| takes_prompts(&json!({ "agentInfo": { "version": version } }));
        assert!(takes("1.5.0"));
        assert!(takes("v1.12.3-beta"));
        assert!(takes("agy_acp_server_2.0.1"));
        assert!(!takes("1.4.9"));
        assert!(!takes("nightly"));
        assert!(!takes_prompts(&json!({})));
    }
}
