//! OpenCode and the agents built on it. Their helpers have sessions of their own, which Misty asks to hear about.

pub mod config;

use std::collections::HashSet;

use serde_json::{json, Value};

use crate::engine::capabilities::{named_acp, with_helpers, Capabilities};
use crate::engine::harness::Trust;
use crate::engine::items::ItemStatus;
use crate::engine::modes::{self, MistyMode, NativeMode};
use crate::engine::output::{Failure, FailureClass, Retry};
use crate::engine::providers::acp::agent::{Agent, Env};
use crate::engine::providers::acp::dialect::{
    has_ended, is_tool, shown, told, Dialect, Goal, Tasks,
};

use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::dialect::{text, Helper, Told};

const CHILD_UPDATE: &str = "opencode/session/child_update";
const RETRY: &str = "opencode/retry";
const COMPACTION: &str = "opencode/compaction";
const GOAL: &str = "opencode/goal";

pub fn capabilities() -> Value {
    json!({ "opencode/child-session-updates": true })
}

fn child_update(params: &Value) -> Vec<Told> {
    let Some(session) = text(params, "childSessionId").map(str::to_owned) else {
        return Vec::new();
    };
    if params["_meta"]["isReplay"] == true {
        return Vec::new();
    }
    let title = text(params, "title").map(str::to_owned);
    let mut told = vec![Told::Child {
        session: session.clone(),
        title: title.clone(),
    }];
    if params["type"] == "update" {
        let mut update = params["update"].clone();
        let named = title
            .zip(text(&update, "title"))
            .and_then(|(helper, said)| {
                let own = said.strip_prefix(&helper)?.strip_prefix(": ")?;
                Some(own.to_owned())
            });
        if let Some(named) = named {
            update["title"] = json!(named);
        }
        told.push(Told::Update {
            session: Some(session),
            routed: false,
            update,
        });
        return told;
    }
    let status = match params["status"].as_str() {
        Some("completed") => ItemStatus::Completed,
        Some("failed") => ItemStatus::Failed,
        Some("interrupted" | "cancelled" | "aborted") => ItemStatus::Interrupted,
        _ => return told,
    };
    told.push(Told::Ended {
        session,
        status,
        answer: text(&params["error"], "message").map(str::to_owned),
    });
    told
}

/// What it tells about itself beside the ordinary updates.
fn markers(update: &Value) -> Vec<Told> {
    let mut told = Vec::new();
    if update["sessionUpdate"] != "session_info_update" {
        return told;
    }
    let meta = &update["_meta"];
    match meta.get(RETRY) {
        None => {}
        Some(Value::Null) => told.push(Told::RetryOver),
        Some(retry) => {
            let error = &retry["error"];
            let class = if error["type"] == "provider.rate-limit" {
                FailureClass::UsageLimit
            } else {
                FailureClass::ProviderError
            };
            let message = text(error, "message").unwrap_or("The model didn\u{2019}t answer.");
            let mut failure = Failure::new(class, message);
            failure.retryable = Some(true);
            told.push(Told::Retry {
                failure,
                retry: Retry {
                    attempt: retry["attempt"]
                        .as_u64()
                        .and_then(|attempt| u32::try_from(attempt).ok())
                        .unwrap_or(1),
                    max_attempts: None,
                    at_ms: retry["nextRetryAt"].as_i64(),
                },
            });
        }
    }
    let compaction = &meta[COMPACTION];
    if let Some(status) = compaction["status"].as_str() {
        let error = &compaction["error"];
        let stopped = matches!(
            error["type"].as_str(),
            Some("aborted" | "compaction.interrupted")
        );
        // A message over several lines holds the whole prompt.
        let why = text(error, "message").filter(|why| !stopped && !why.contains('\n'));
        told.push(Told::Update {
            session: None,
            routed: false,
            update: json!({
                "sessionUpdate": "compaction_update",
                "compactionId": compaction["messageId"],
                "status": match status {
                    "completed" => "completed",
                    "failed" if stopped => "cancelled",
                    "failed" => "failed",
                    _ => "in_progress",
                },
                "error": why.map(|why| json!({ "message": why })),
            }),
        });
    }
    told
}

/// What a helper answered, without the tags around it.
fn unwrapped(answer: &str) -> &str {
    let mut answer = answer.trim();
    for tag in ["subagent", "task", "task_result"] {
        let inner = answer
            .find(&format!("<{tag}"))
            .and_then(|at| {
                let rest = &answer[at + 1 + tag.len()..];
                rest.starts_with([' ', '>']).then_some(rest)
            })
            .and_then(|rest| Some(&rest[rest.find('>')? + 1..]))
            .and_then(|rest| Some(rest[..rest.rfind(&format!("</{tag}>"))?].trim()));
        answer = inner.unwrap_or(answer);
    }
    answer
}

pub fn helper(call: &Call) -> Option<Helper> {
    let input = call.input();
    let named = [call.get("name").as_str(), call.title()]
        .iter()
        .any(|name| matches!(name, Some("task" | "subagent")));
    // The first version puts the description in the title once it is known.
    let asked = text(input, "prompt").is_some() && text(input, "subagent_type").is_some();
    if call.mcp().is_some() || !(named || asked) {
        return None;
    }
    let output = &call.get("rawOutput")["metadata"];
    let child = ["sessionID", "sessionId"]
        .iter()
        .find_map(|key| text(output, key))
        .or_else(|| text(input, "sessionID"))
        .or_else(|| text(input, "task_id"));
    Some(Helper {
        title: text(input, "description").map(str::to_owned),
        prompt: text(input, "prompt").map(str::to_owned),
        child: child.map(str::to_owned),
        background: input["background"] == true,
        answer: call
            .answer()
            .map(|answer| unwrapped(&answer).to_owned())
            .filter(|answer| !answer.is_empty()),
        failed: false,
    })
}

/// A tool that was stopped is told as one that failed.
pub fn stopped(call: &Call) -> bool {
    call.answer().is_some_and(|answer| {
        [
            "Tool execution aborted",
            "Tool execution interrupted",
            "Task cancelled",
        ]
        .iter()
        .any(|start| answer.trim_start().starts_with(start))
    })
}

/// It and the agents built on it say what a turn cost.
pub fn abilities(resumes: bool, plans: bool) -> Capabilities {
    let mut caps = with_helpers(named_acp(resumes, plans));
    caps.caps.reports_cost = true;
    caps
}

/// Whether a command goes on although its call is over, which only the second version does.
fn runs_on(output: &Value) -> bool {
    let about = &output["metadata"];
    about["status"] == "running" && text(about, "shellID").is_some()
}

pub fn goes_on(call: &Call) -> bool {
    runs_on(call.get("rawOutput"))
}

#[derive(Debug, Default)]
pub struct Sessions {
    shells: Tasks,
    /// The calls that stop commands.
    cancels: HashSet<String>,
    goal: Goal,
}

impl Sessions {
    /// What a call tells about commands in the background.
    fn call(&mut self, update: &mut Value) -> Vec<Told> {
        let Some(call) = text(update, "toolCallId").map(str::to_owned) else {
            return Vec::new();
        };
        if update["name"] == "cancel" || update["title"] == "cancel" {
            self.cancels.insert(call.clone());
        }
        if !has_ended(update) {
            return Vec::new();
        }
        if self.cancels.remove(&call) {
            let said = shown(update).unwrap_or_default();
            return said
                .lines()
                .filter_map(|line| line.strip_prefix("Cancelled ")?.strip_suffix('.'))
                .filter_map(|shell| self.shells.ended(shell, "cancelled", None, None))
                .collect();
        }
        let about = update["rawOutput"]["metadata"].clone();
        let Some(shell) = text(&about, "shellID") else {
            return Vec::new();
        };
        if runs_on(&update["rawOutput"]) {
            if update["status"] == "completed" {
                self.shells.started(shell, update);
            }
            return Vec::new();
        }
        let code = about["exit"].as_i64();
        let status = match about["status"].as_str() {
            _ if about["killed"] == true => "cancelled",
            Some("killed" | "cancelled") => "cancelled",
            Some("failed" | "timeout") => "failed",
            _ if code.is_some_and(|code| code != 0) => "failed",
            Some("completed" | "exited") => "completed",
            _ if code == Some(0) => "completed",
            _ => return Vec::new(),
        };
        self.shells
            .ended(shell, status, None, code)
            .into_iter()
            .collect()
    }

    fn goal_told(&mut self, update: &Value) -> Option<Told> {
        let goal = update["_meta"].get(GOAL)?;
        if update["sessionUpdate"] != "session_info_update" {
            return None;
        }
        if goal.is_null() {
            return self.goal.cleared();
        }
        let status = goal["status"].as_str()?;
        self.goal
            .told(text(goal, "id")?, text(goal, "objective")?, status)
    }
}

impl Dialect for Sessions {
    fn read(&mut self, method: &str, params: &Value) -> Vec<Told> {
        if method == CHILD_UPDATE {
            return child_update(params);
        }
        let Some((session, mut update)) = told(method, params) else {
            return Vec::new();
        };
        let mut all = markers(&update);
        all.extend(self.goal_told(&update));
        let more = if is_tool(&update) {
            self.call(&mut update)
        } else {
            Vec::new()
        };
        all.push(Told::Update {
            session,
            routed: false,
            update,
        });
        all.extend(more);
        all
    }
}

/// What OpenCode and every agent built on it do the same way.
macro_rules! ways {
    () => {
        fn capabilities(&self) -> crate::engine::capabilities::Capabilities {
            crate::engine::providers::opencode::abilities(false, false)
        }
        $crate::engine::providers::opencode::helpers!();
    };
}
macro_rules! helpers {
    () => {
        fn meta(&self) -> serde_json::Value {
            crate::engine::providers::opencode::capabilities()
        }
        fn dialect(&self) -> Box<dyn crate::engine::providers::acp::dialect::Dialect> {
            Box::<crate::engine::providers::opencode::Sessions>::default()
        }
        fn helper(
            &self,
            _native: &str,
            call: &crate::engine::providers::acp::calls::Call,
        ) -> Option<crate::engine::providers::acp::dialect::Helper> {
            crate::engine::providers::opencode::helper(call)
        }
        fn stopped(&self, call: &crate::engine::providers::acp::calls::Call) -> bool {
            crate::engine::providers::opencode::stopped(call)
        }
        fn goes_on(&self, call: &crate::engine::providers::acp::calls::Call, _held: bool) -> bool {
            crate::engine::providers::opencode::goes_on(call)
        }
        fn guesses_children(&self) -> bool {
            true
        }
        fn tells_helpers_end(&self) -> bool {
            true
        }
    };
}
pub(crate) use {helpers, ways};

pub struct OpenCode;

impl Agent for OpenCode {
    fn id(&self) -> &'static str {
        "opencode"
    }
    fn name(&self) -> &'static str {
        "OpenCode"
    }
    fn capabilities(&self) -> Capabilities {
        abilities(true, true)
    }
    helpers!();
    fn trust(&self, _listed: &[String]) -> Trust {
        Trust::EVERY
    }
    fn native_mode(&self, mode: MistyMode, listed: &[String]) -> Option<NativeMode> {
        Some(modes::by_usual_name(mode, listed))
    }
    fn asking_env(&self, asks: bool, env: &mut Env) {
        config::ask(env, "OPENCODE", config::rules("build"), asks);
    }
    fn prefers_native_steer_rpc(&self) -> bool {
        true
    }
    fn speaks_by_itself(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_in_the_background_ends_when_it_is_cancelled() {
        let mut sessions = Sessions::default();
        let mut tell = |update: Value| {
            sessions.read(
                "session/update",
                &json!({ "sessionId": "main", "update": update }),
            )
        };
        let started = tell(
            json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1",
            "status": "completed",
            "rawOutput": { "metadata": { "status": "running", "shellID": "sh1" } } }),
        );
        let [Told::Update { update, .. }] = &started[..] else {
            panic!("{started:?}");
        };
        assert_eq!(update["status"], "in_progress");
        tell(json!({ "sessionUpdate": "tool_call", "toolCallId": "c2", "title": "cancel" }));
        let over = tell(
            json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c2",
            "status": "completed",
            "content": [{ "type": "content",
                "content": { "type": "text", "text": "Cancelled sh1." } }] }),
        );
        let [_, Told::Update { update, .. }] = &over[..] else {
            panic!("{over:?}");
        };
        assert_eq!(update["toolCallId"], "c1");
        assert_eq!(update["status"], "cancelled");
    }
}
