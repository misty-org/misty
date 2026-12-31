//! What Grok tells with messages of its own: its helpers, its commands in the background, how full its context is, its
//! goal and why a turn failed.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use crate::engine::items::ItemStatus;
use crate::engine::output::Failure;
use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::dialect::{
    has_ended, is_tool, notice, text, told, Dialect, Goal, Helper, Tasks, Told,
};
use crate::engine::providers::acp::failures;

use super::{spawns_subagent, subagent_in_background};

const HOOK_STOPPED: &str = "A hook on this computer stopped this message";
const KILL: &str = "kill_command_or_subagent";
const STARTED: &str = "BackgroundTaskStarted";
/// What Grok adds to a helper's answer for the agent alone.
const MACHINE_PARTS: [&str; 2] = ["subagent_meta", "subagent_result"];

/// Grok's own name for the tool. The title soon says what the call is about instead.
pub fn tool_name(update: &Value) -> Option<&str> {
    text(&update["_meta"]["x.ai/tool"], "name")
}

pub fn runs_on(call: &Call) -> bool {
    call.get("rawOutput")["type"] == STARTED
}

fn without_machine_parts(answer: &str) -> String {
    let mut answer = answer.to_owned();
    for tag in MACHINE_PARTS {
        let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
        while let Some(from) = answer.find(&open) {
            let Some(length) = answer[from..].find(&close) else {
                break;
            };
            answer.replace_range(from..from + length + close.len(), "");
        }
    }
    answer.trim().to_owned()
}

/// The end of a helper or a command, by the word Grok uses for it.
fn ending(status: &str) -> Option<&'static str> {
    match status {
        "completed" | "success" | "succeeded" => Some("completed"),
        "failed" | "error" => Some("failed"),
        "cancelled" | "killed" | "stopped" => Some("cancelled"),
        _ => None,
    }
}

fn exit_of(task: &Value) -> Option<i64> {
    task["exit_code"].as_i64().filter(|code| *code >= 0)
}

/// How a command that is over ended.
fn outcome(task: &Value) -> &'static str {
    if task["explicitly_killed"] == true {
        "cancelled"
    } else if !task["signal"].is_null()
        || text(task, "error").is_some()
        || exit_of(task).is_some_and(|code| code != 0)
    {
        "failed"
    } else {
        "completed"
    }
}

/// How a command or a helper ended, as a look at it tells. Nothing while it still runs.
fn seen(task: &Value) -> Option<&'static str> {
    if task["explicitly_killed"] == true {
        return Some("cancelled");
    }
    match task["status"].as_str() {
        Some("pending" | "running") => None,
        Some(status) => match ending(status) {
            Some("completed") => Some(outcome(task)),
            known => known,
        },
        None => exit_of(task).map(|_| outcome(task)),
    }
}

/// Puts what a call answered where it is always read.
pub fn tidy(update: &mut Value) {
    if let Some(name) = tool_name(update).map(str::to_owned) {
        update["name"] = json!(name);
    }
    let ended = has_ended(update);
    let Some(output) = update.get_mut("rawOutput") else {
        return;
    };
    match output["type"].as_str() {
        // It says 0 while the command runs, and less when there was no exit code at all.
        Some("Bash") if !ended || output["exit_code"].as_i64().is_some_and(|code| code < 0) => {
            if let Some(fields) = output.as_object_mut() {
                fields.remove("exit_code");
            }
        }
        Some("TaskOutput") => {
            if let Some(told) = output["Result"]["output"]
                .as_str()
                .map(without_machine_parts)
            {
                output["Result"]["output"] = json!(told);
            }
        }
        _ => {}
    }
}

pub fn helper(call: &Call) -> Option<Helper> {
    let named = call.get("name").as_str().or_else(|| call.title());
    if !spawns_subagent(named.unwrap_or("tool")) {
        return None;
    }
    let (input, output) = (call.input(), call.get("rawOutput"));
    let started = text(output, "text").and_then(|said| {
        said.lines()
            .find_map(|line| line.trim().strip_prefix("subagent_id:"))
            .map(|id| id.trim().to_owned())
            .filter(|id| !id.is_empty())
    });
    let title = text(input, "description").map(str::to_owned);
    Some(Helper {
        prompt: text(input, "prompt")
            .map(str::to_owned)
            .or_else(|| title.clone()),
        title,
        background: subagent_in_background(input, call.get("_meta")),
        // Until it is done, the call only answers that it began.
        answer: call
            .answer()
            .filter(|_| started.is_none())
            .map(|answer| without_machine_parts(&answer))
            .filter(|answer| !answer.is_empty()),
        child: text(output, "subagent_id").map(str::to_owned).or(started),
        failed: false,
    })
}

#[derive(Debug, Default)]
pub struct Events {
    helpers: HashSet<String>,
    tasks: Tasks,
    /// What each call that stops something was asked to stop.
    stops: HashMap<String, Vec<String>>,
    windows: Vec<(String, u64)>,
    model: Option<String>,
    used: Option<u64>,
    goal: Goal,
}

impl Events {
    fn window(&self) -> Option<u64> {
        let model = self.model.as_deref();
        self.windows
            .iter()
            .find(|(id, _)| Some(id.as_str()) == model)
            .or_else(|| self.windows.first())
            .map(|(_, size)| *size)
    }

    fn models(&mut self, params: &Value) {
        if let Some(model) = text(params, "currentModelId") {
            self.model = Some(model.to_owned());
        }
        let windows: Vec<(String, u64)> = params["availableModels"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|model| {
                let size = model["_meta"]["totalContextTokens"].as_u64()?;
                Some((text(model, "modelId")?.to_owned(), size))
            })
            .collect();
        if !windows.is_empty() {
            self.windows = windows;
        }
    }

    /// How full the context is, which Grok writes on each message.
    fn context(&mut self, params: &Value) -> Option<Told> {
        let used = params["_meta"]["totalTokens"]
            .as_u64()
            .filter(|used| *used > 0)?;
        if self.used.replace(used) == Some(used) {
            return None;
        }
        Some(Told::Update {
            session: None,
            routed: false,
            update: json!({
                "sessionUpdate": "usage_update",
                "used": used,
                "size": self.window(),
            }),
        })
    }

    fn helper_over(session: &str, status: &str, answer: Option<&str>) -> Option<Told> {
        let status = match ending(status)? {
            "completed" => ItemStatus::Completed,
            "failed" => ItemStatus::Failed,
            _ => ItemStatus::Interrupted,
        };
        Some(Told::Ended {
            session: session.to_owned(),
            status,
            answer: answer
                .map(without_machine_parts)
                .filter(|answer| !answer.is_empty()),
        })
    }

    /// Something it started is over.
    fn over(&mut self, task: &Value, status: &str) -> Option<Told> {
        let id = text(task, "task_id")?;
        let output = task["output"].as_str();
        let helper = task["command"]
            .as_str()
            .is_some_and(|command| command.starts_with("[subagent"));
        if helper || self.helpers.contains(id) {
            return Self::helper_over(id, status, output);
        }
        let output = text(task, "error").or(output);
        self.tasks.ended(id, status, output, exit_of(task))
    }

    /// What a call tells about commands and helpers other than itself.
    fn call(&mut self, update: &mut Value) -> Vec<Told> {
        let Some(call) = text(update, "toolCallId").map(str::to_owned) else {
            return Vec::new();
        };
        let input = &update["rawInput"];
        let kills = tool_name(update).or_else(|| text(update, "title")) == Some(KILL);
        if kills || self.stops.contains_key(&call) {
            let many = input["task_ids"].as_array().into_iter().flatten();
            let ids: Vec<String> = many
                .chain([&input["task_id"]])
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect();
            let known = self.stops.entry(call.clone()).or_default();
            if !ids.is_empty() {
                *known = ids;
            }
        }
        if !has_ended(update) {
            return Vec::new();
        }
        let stopped = self.stops.remove(&call).unwrap_or_default();
        let done = update["status"] == "completed";
        let output = update["rawOutput"].clone();
        let many = output["MultiResult"]["results"].as_array();
        let results: Vec<&Value> = match many {
            Some(results) => results.iter().collect(),
            None => vec![&output["Result"]],
        };
        match output["type"].as_str() {
            Some(STARTED) if done => {
                if let Some(task) = text(&output, "task_id") {
                    self.tasks.started(task, update);
                }
                Vec::new()
            }
            Some("TaskOutput") => results
                .into_iter()
                .filter_map(|task| self.over(task, seen(task)?))
                .collect(),
            Some("KillTask") => results
                .into_iter()
                .filter(|task| done && task["outcome"] == "killed")
                .filter_map(|task| self.over(task, "cancelled"))
                .collect(),
            _ if done => stopped
                .iter()
                .filter_map(|task| self.over(&json!({ "task_id": task }), "cancelled"))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn failed(reason: &str, why: Option<&str>) -> Option<Told> {
        let failure: Failure = match (reason, why?) {
            ("rate_limit", why) => failures::limit(why),
            ("error", why) => failures::from_words(why),
            _ => return None,
        };
        Some(Told::Failed(failure))
    }

    fn update(&mut self, ordinary: bool, params: &Value) -> Vec<Told> {
        let update = &params["update"];
        let session = text(params, "sessionId");
        let helper = session.is_some_and(|session| self.helpers.contains(session));
        let one = |told: Option<Told>| told.into_iter().collect();
        match update["sessionUpdate"].as_str().unwrap_or("") {
            "subagent_spawned" => {
                let Some(id) = text(update, "subagent_id") else {
                    return Vec::new();
                };
                let child = text(update, "child_session_id").unwrap_or(id);
                self.helpers.extend([id.to_owned(), child.to_owned()]);
                vec![Told::Child {
                    session: child.to_owned(),
                    title: text(update, "description").map(str::to_owned),
                }]
            }
            "subagent_progress" | "response_completed" => Vec::new(),
            "subagent_finished" => {
                let child =
                    text(update, "child_session_id").or_else(|| text(update, "subagent_id"));
                one(child.and_then(|child| {
                    let status = update["status"].as_str().unwrap_or("");
                    Self::helper_over(child, status, update["output"].as_str())
                }))
            }
            "turn_completed" if !helper => {
                let reason = update["stop_reason"].as_str().unwrap_or("");
                let mut all: Vec<Told> = Self::failed(reason, text(update, "agent_result"))
                    .into_iter()
                    .collect();
                // Ends a turn Grok began by itself, such as the one about a command that is over.
                all.push(Told::Idle);
                all
            }
            "retry_state" if !helper && update["type"] == "failed" => {
                one(Self::failed("error", text(update, "message")))
            }
            "goal_updated" if !helper => {
                let (id, about) = (text(update, "goal_id"), text(update, "objective"));
                let status = update["status"].as_str().unwrap_or("");
                one(id.and_then(|id| self.goal.told(id, about.unwrap_or(""), status)))
            }
            "model_changed" if !helper => {
                self.model = text(update, "model_id").map(str::to_owned);
                Vec::new()
            }
            _ if !ordinary => Vec::new(),
            _ => {
                let mut all: Vec<Told> = Vec::new();
                if !helper {
                    all.extend(self.context(params));
                }
                let mut update = update.clone();
                let more = if is_tool(&update) {
                    self.call(&mut update)
                } else {
                    Vec::new()
                };
                all.push(Told::Update {
                    session: session.map(str::to_owned),
                    routed: false,
                    update,
                });
                all.extend(more);
                all
            }
        }
    }
}

impl Dialect for Events {
    fn read(&mut self, method: &str, params: &Value) -> Vec<Told> {
        match method {
            "session/update" if params["update"].is_object() => self.update(true, params),
            "x.ai/session_notification" | "x.ai/session/update" => self.update(false, params),
            "x.ai/models/update" => {
                self.models(params);
                Vec::new()
            }
            "x.ai/task_completed" => {
                let task = &params["update"]["task_snapshot"];
                self.over(task, outcome(task)).into_iter().collect()
            }
            "x.ai/session/prompt_complete" => {
                let helper =
                    text(params, "sessionId").is_some_and(|session| self.helpers.contains(session));
                if helper {
                    return Vec::new();
                }
                if params["cancellationCategory"] == "HookDenied" {
                    let why = text(&params["cancellationContext"], "reason");
                    return vec![notice("warning", HOOK_STOPPED, why)];
                }
                let reason = params["stopReason"].as_str().unwrap_or("");
                Self::failed(reason, text(params, "agentResult"))
                    .into_iter()
                    .collect()
            }
            _ => told(method, params)
                .map(|(session, update)| Told::Update {
                    session,
                    routed: false,
                    update,
                })
                .into_iter()
                .collect(),
        }
    }
}
