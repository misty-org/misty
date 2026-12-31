//! fx tells of a helper only with the call that runs it, and of a stopped tool only in its answer.

use std::sync::Arc;

use serde_json::{json, Value};

use crate::engine::capabilities::{named_acp, with_helpers, Capabilities};
use crate::engine::harness::Trust;
use crate::engine::modes::{MistyMode, NativeMode};
use crate::engine::providers::acp::agent::Agent;
use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::dialect::{text, Helper};
use crate::engine::providers::acp::{lock, rpc, Shared};
use futures_util::future::BoxFuture;

/// Newer versions take another prompt while one runs, marked as steering. That one's answer then ends the turn.
pub async fn steer(shared: &Shared, session: &str, blocks: &[Value]) -> bool {
    if lock(&shared.agent)["agentCapabilities"]["_meta"]["fx"]["steering"] != true {
        return false;
    }
    let id = shared.next_id();
    let before = {
        let mut prompt = lock(&shared.prompt);
        if prompt.is_none() {
            return false;
        }
        prompt.replace(id.to_string())
    };
    let plain = json!({ "sessionId": session, "prompt": blocks });
    let mut params = plain.clone();
    params["_meta"] = json!({ "fx": { "steer": true } });
    *lock(&shared.steer_prompt) = Some((id.to_string(), plain));
    let line = rpc::request(id, "session/prompt", params);
    let sent = shared.write_line(line).await.is_ok();
    if !sent {
        *lock(&shared.prompt) = before;
    }
    sent
}

/// fx refuses a steering prompt once the turn it was meant for is over. It then goes out as an ordinary one.
pub fn sent_again(shared: &Arc<Shared>, key: &str, result: &Result<Value, rpc::RpcError>) -> bool {
    let steer = lock(&shared.steer_prompt).take_if(|(id, _)| id.as_str() == key);
    let refused = matches!(result, Err(error) if error.code == rpc::INVALID_REQUEST);
    let Some((_, params)) = steer.filter(|_| refused) else {
        return false;
    };
    let id = shared.next_id();
    *lock(&shared.prompt) = Some(id.to_string());
    let shared = Arc::clone(shared);
    tokio::spawn(async move {
        let _ = shared
            .write_line(rpc::request(id, "session/prompt", params))
            .await;
    });
    true
}

fn first_text(call: &Call) -> Option<&str> {
    call.get("content")[0]["content"]["text"].as_str()
}

/// How a helper ended. fx cuts long answers short, in the middle of the JSON they are in.
fn outcome(answer: &str) -> Option<(bool, Option<String>)> {
    if let Ok(whole) = serde_json::from_str::<Value>(answer) {
        let said = whole["result"].as_str().map(str::to_owned);
        return Some((whole["ok"].as_bool()?, said));
    }
    let (ok, rest) = answer
        .strip_prefix("{\"ok\":")?
        .split_once(",\"result\":\"")?;
    // A sign cut in two can't be read, so the end is left out until the rest can.
    let said = (0..=6).find_map(|cut| {
        let kept = rest.get(..rest.len().checked_sub(cut)?)?;
        serde_json::from_str::<String>(&format!("\"{kept}\"")).ok()
    });
    Some((ok == "true", said.map(|said| format!("{said}\u{2026}"))))
}

fn error(answer: &str) -> Option<String> {
    let error = &serde_json::from_str::<Value>(answer).ok()?["error"];
    text(&error["details"], "error")
        .or_else(|| text(error, "message"))
        .or_else(|| text(error, "code"))
        .map(str::to_owned)
}

pub fn helper(call: &Call) -> Option<Helper> {
    if call.name() != "subagent" {
        return None;
    }
    let input = match &call.input()["request"] {
        request if request.is_object() => request,
        _ => call.input(),
    };
    let (title, prompt) = match input["action"].as_str() {
        Some("run") => (None, text(input, "task")?),
        Some("message") => (text(input, "agent"), text(input, "message")?),
        _ => return None,
    };
    let said = first_text(call);
    let outcome = said.and_then(outcome);
    let failed = matches!(outcome, Some((false, _)));
    Some(Helper {
        title: title.map(str::to_owned),
        prompt: Some(prompt.to_owned()),
        answer: outcome
            .and_then(|(_, said)| said)
            .or_else(|| said.and_then(error))
            .or_else(|| said.map(str::to_owned)),
        failed,
        ..Helper::default()
    })
}

pub fn stopped(call: &Call) -> bool {
    let said = first_text(call).unwrap_or("");
    let cancelled =
        |error: &Value| error["details"]["error"] == "Cancelled" || error["code"] == "Cancelled";
    if matches!(said, "Cancelled" | "Cancelled.")
        || serde_json::from_str::<Value>(said).is_ok_and(|told| cancelled(&told["error"]))
    {
        return true;
    }
    let result = call.get("command_result");
    result.is_object()
        && result["exit_code"].is_null()
        && result["signal"].is_null()
        && result["timed_out"] == false
        && result["termination_indeterminate"] == true
        // A real failure looks the same here, and has its error in the answer.
        && !said.trim_start().starts_with("{\"error\"")
}

/// It names its automatic review `auto`, and `code` in older versions.
fn auto_id(listed: &[String]) -> &'static str {
    let has = |wanted: &str| listed.iter().any(|id| id == wanted);
    if has("code") && !has("auto") {
        "code"
    } else {
        "auto"
    }
}

pub struct Fx;

impl Agent for Fx {
    fn id(&self) -> &'static str {
        "fx"
    }
    fn name(&self) -> &'static str {
        "fx"
    }
    fn capabilities(&self) -> Capabilities {
        with_helpers(named_acp(false, false))
    }
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust::EVERY
    }
    fn native_mode(&self, mode: MistyMode, listed: &[String]) -> Option<NativeMode> {
        let id = match mode {
            MistyMode::Supervised | MistyMode::AcceptEdits | MistyMode::Plan => "ask",
            MistyMode::Auto => auto_id(listed),
            MistyMode::FullAccess => "full-access",
        };
        Some(NativeMode::Acp {
            mode_id: Some(id.to_owned()),
        })
    }
    fn model_option(&self) -> Option<&'static str> {
        Some("model")
    }
    /// It follows its own saved mode, whatever it reports, until it is told one.
    fn mode_missing(&self, mode: &str) -> Option<String> {
        Some(format!(
            "this version of fx has no \u{201c}{mode}\u{201d} mode, so Misty can't be sure it asks first. Update fx and try again."
        ))
    }
    fn steer<'a>(
        &'a self,
        shared: &'a Shared,
        session: &'a str,
        _text: &'a str,
        blocks: &'a [Value],
    ) -> BoxFuture<'a, bool> {
        Box::pin(steer(shared, session, blocks))
    }
    fn goes_again(
        &self,
        shared: &Arc<Shared>,
        key: &str,
        result: &Result<Value, rpc::RpcError>,
    ) -> bool {
        sent_again(shared, key, result)
    }
    fn helper(&self, _native: &str, call: &Call) -> Option<Helper> {
        helper(call)
    }
    fn stopped(&self, call: &Call) -> bool {
        stopped(call)
    }
}
