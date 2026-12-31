//! Devin tells its helpers' steps in its own session, and keeps the names Misty needs in `_meta`.

use misty_core::clock::now_ms;
use serde_json::{json, Value};

use crate::engine::capabilities::{named_acp, with_helpers, Capabilities};
use crate::engine::items::ItemStatus;
use crate::engine::output::Failure;
use crate::engine::providers::acp::agent::{form_extension, open_form_extension, Agent, Extension};
use crate::engine::providers::acp::consent::Setting;
use crate::engine::providers::acp::dialect::{told, Dialect};
use crate::engine::providers::acp::failures;
use crate::engine::providers::acp::rpc::RpcError;

use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::dialect::{is_tool, text, Helper, Told};

const CONTEXT: &str = "cognition.ai/subagent_context";
const STARTED: &str = "cognition.ai/subagent_started";
const COMPLETED: &str = "cognition.ai/subagent_completed";
const MESSAGE: &str = "cognition.ai/streamingMessageId";
const TOOL: &str = "cognition.ai/inferenceToolName";

/// An answer to a plan that turns every later question off. Misty never gives it.
const PLAN_BYPASS: &str = "plan_bypass";

/// A form that sets up a computer of Devin's own can ask for secrets, which must not end up in a chat.
const SETUP: &str = "cognition.ai/cloudSetup";
const OWN_ANSWER: &str = "cognition.ai/allowOther";
const DAY_MS: i64 = 86_400_000;
const MINUTE_MS: i64 = 60_000;

/// The next time it is this late, as in "at 21:05 UTC".
fn reset_at(words: &str, now: i64) -> Option<i64> {
    let time = words.split(" UTC").next().filter(|time| *time != words)?;
    let (hour, minute) = time.rsplit("at ").next()?.trim().split_once(':')?;
    let (hour, minute): (i64, i64) = (hour.parse().ok()?, minute.parse().ok()?);
    if !(0..24).contains(&hour) || !(0..60).contains(&minute) {
        return None;
    }
    // The end of that minute, because the seconds are left out.
    let today = now - now.rem_euclid(DAY_MS) + (hour * 60 + minute + 1) * MINUTE_MS;
    Some(if today > now { today } else { today + DAY_MS })
}

fn limit(words: &str, now: i64) -> Option<Failure> {
    let lower = words.to_ascii_lowercase();
    let spent = [
        "reached free model rate limit",
        "usage quota has been exhausted",
    ]
    .iter()
    .any(|told| lower.contains(told));
    spent.then(|| {
        let mut failure = failures::limit(words);
        failure.reset_at_ms = failure.reset_at_ms.or_else(|| reset_at(words, now));
        failure
    })
}

pub fn capabilities() -> Value {
    json!({ "cognition.ai/subagentSupport": true, "cognition.ai/messageGrouping": true })
}

/// The helper an update is about, and a helper it says is over.
fn read(update: &mut Value) -> (Option<String>, Option<Told>) {
    let meta = update["_meta"].clone();
    if update["messageId"].is_null() {
        if let Some(message) = text(&meta, MESSAGE) {
            update["messageId"] = json!(message);
        }
    }
    if is_tool(update) {
        let named = match update.get("title") {
            None => update["sessionUpdate"] != "tool_call",
            Some(title) => !matches!(title.as_str().map(str::trim), None | Some("" | "Tool")),
        };
        if let (false, Some(tool)) = (named, text(&meta, TOOL)) {
            update["title"] = json!(tool);
        }
    }
    let child = text(&meta[CONTEXT], "parentAgentId")
        .filter(|agent| *agent != "root")
        .map(str::to_owned);
    let over = &meta[COMPLETED];
    let ended = text(over, "agentId").map(|agent| Told::Ended {
        session: agent.to_owned(),
        status: if over["success"] == false {
            ItemStatus::Failed
        } else {
            ItemStatus::Completed
        },
        answer: text(over, "summary").map(str::to_owned),
    });
    (child, ended)
}

pub fn helper(call: &Call) -> Option<Helper> {
    let started = &call.get("_meta")[STARTED];
    let agent = text(started, "agentId")?;
    Some(Helper {
        title: text(started, "title").map(str::to_owned),
        prompt: text(started, "task").map(str::to_owned),
        child: Some(agent.to_owned()),
        background: true,
        ..Helper::default()
    })
}

#[derive(Default)]
struct Notes;

impl Dialect for Notes {
    fn read(&mut self, method: &str, params: &Value) -> Vec<Told> {
        let Some((session, mut update)) = told(method, params) else {
            return Vec::new();
        };
        let (child, ended) = read(&mut update);
        let one = Told::Update {
            routed: child.is_some(),
            session: child.or(session),
            update,
        };
        std::iter::once(one).chain(ended).collect()
    }
}

pub struct Devin;

impl Agent for Devin {
    fn id(&self) -> &'static str {
        "devin"
    }
    fn name(&self) -> &'static str {
        "Devin"
    }
    fn args(&self) -> &'static [&'static str] {
        // A shared background process would keep the environment of whoever started it.
        &["acp", "--process-model", "in-process"]
    }
    fn capabilities(&self) -> Capabilities {
        let mut caps = with_helpers(named_acp(false, false));
        caps.turns.supports_active_steering = true;
        caps.turns.active_steering_interrupts_tools = false;
        caps.turns.active_steering_accepts_attachments = false;
        caps
    }
    // It can't ask before an edit. Its `ask` changes nothing at all.
    fn setting(&self) -> Option<Setting> {
        Some(Setting {
            edits: Some("accept-edits"),
            ..Setting::mode("ask", Some("smart"), "bypass")
        })
    }
    fn meta(&self) -> Value {
        capabilities()
    }
    fn prefers_native_steer_rpc(&self) -> bool {
        true
    }
    fn dialect(&self) -> Box<dyn Dialect> {
        Box::<Notes>::default()
    }
    fn extension(&self, method: &str, params: &Value) -> Extension {
        let meta = &params["_meta"];
        let sets_up = meta
            .as_object()
            .is_some_and(|meta| meta.keys().any(|key| key.starts_with(SETUP)));
        if sets_up && method == "elicitation/create" {
            return Extension::Answer(json!({ "action": "decline" }));
        }
        if meta[OWN_ANSWER] == true {
            return open_form_extension(method, params, self.asks());
        }
        form_extension(method, params, self.asks())
    }
    fn failure(&self, error: &RpcError) -> Option<Failure> {
        let more = error.data.as_str().or_else(|| {
            ["message", "details"]
                .iter()
                .find_map(|key| text(&error.data, key))
        });
        let words = more.map_or_else(
            || error.message.clone(),
            |more| format!("{}\n{more}", error.message),
        );
        limit(&words, now_ms()).map(|failure| failure.with_code(error.code.to_string()))
    }
    fn may_offer(&self, option: &str) -> bool {
        option.trim() != PLAN_BYPASS
    }
    fn helper(&self, _native: &str, call: &Call) -> Option<Helper> {
        helper(call)
    }
    fn tells_helpers_end(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spent_quota_says_when_it_is_back() {
        let noon = 20_000 * DAY_MS + 12 * 60 * MINUTE_MS;
        let words = "Your weekly usage quota has been exhausted. It resets at 11:30 UTC.";
        let back = limit(words, noon).unwrap().reset_at_ms;
        assert_eq!(back, Some(20_001 * DAY_MS + (11 * 60 + 31) * MINUTE_MS));
        assert!(limit("The connection was lost.", noon).is_none());
    }
}
