use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::engines::events::{
    helper_title, result_failed, result_text, HelperEvent, HelperKind, HelperState,
};
use crate::engines::plan_review::{self, PlanReview, PlanReviewKind};
use crate::engines::EngineEvent;

#[derive(Default)]
pub(super) struct Helpers {
    background: Mutex<HashSet<String>>,
    tasks: Mutex<HashMap<String, String>>,
}

fn is_agent_tool(name: &str) -> bool {
    matches!(name, "Task" | "Agent")
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

impl Helpers {
    pub(super) fn follow_tools(&self, out: &mut Vec<EngineEvent>, from: usize) {
        let mut found = Vec::new();
        for (index, event) in out.iter().enumerate().skip(from) {
            let EngineEvent::Message {
                role,
                text: name,
                args,
                result,
                patch,
                tool_call_id: Some(id),
                ..
            } = event
            else {
                continue;
            };
            if role != "tool" || !is_agent_tool(name) {
                continue;
            }
            if let Some(args) = args {
                if args.get("run_in_background").and_then(Value::as_bool) == Some(true) {
                    if let Ok(mut held) = self.background.lock() {
                        held.insert(id.clone());
                    }
                }
            }
            let title = args.as_ref().and_then(helper_title);
            let helper = match (patch, result) {
                (false, _) => HelperEvent::started(id.clone(), HelperKind::Agent, title),
                (true, None) => {
                    if title.is_none() {
                        continue;
                    }
                    HelperEvent::updated(id.clone(), HelperKind::Agent, HelperState::Working, title)
                }
                (true, Some(result)) => {
                    let background = self
                        .background
                        .lock()
                        .map(|held| held.contains(id))
                        .unwrap_or(false);
                    if background {
                        HelperEvent::updated(
                            id.clone(),
                            HelperKind::Agent,
                            HelperState::Working,
                            None,
                        )
                    } else {
                        let state = if result_failed(result) {
                            HelperState::Failed
                        } else {
                            HelperState::Done
                        };
                        HelperEvent::ended(
                            id.clone(),
                            HelperKind::Agent,
                            state,
                            Some(result_text(result)),
                        )
                    }
                }
            };
            found.push((index + 1, helper));
        }
        for (at, helper) in found.into_iter().rev() {
            out.insert(at, helper);
        }
    }

    fn helper_of(&self, value: &Value) -> Option<String> {
        let task = text(value, "task_id");
        if let Some(tool) = text(value, "tool_use_id") {
            if let (Some(task), Ok(mut tasks)) = (task, self.tasks.lock()) {
                tasks.insert(task, tool.clone());
            }
            return Some(tool);
        }
        let task = task?;
        Some(
            self.tasks
                .lock()
                .ok()
                .and_then(|tasks| tasks.get(&task).cloned())
                .unwrap_or(task),
        )
    }

    pub(super) fn follow_task(&self, subtype: &str, value: &Value, out: &mut Vec<EngineEvent>) {
        let Some(id) = self.helper_of(value) else {
            return;
        };
        let kind = if text(value, "task_type").is_some_and(|kind| kind.contains("agent"))
            || text(value, "subagent_type").is_some()
            || value.get("tool_use_id").is_some()
        {
            HelperKind::Agent
        } else {
            HelperKind::Task
        };
        let title = text(value, "description").or_else(|| text(value, "prompt"));
        match subtype {
            "task_started" => out.push(HelperEvent::started(id, kind, title)),
            "task_progress" => {
                out.push(HelperEvent::updated(id, kind, HelperState::Working, title))
            }
            "task_notification" => {
                self.forget(&id);
                out.push(HelperEvent::ended(
                    id,
                    kind,
                    ended_state(value.get("status").and_then(Value::as_str)),
                    text(value, "summary"),
                ));
            }
            "task_updated" => {
                let status = value.pointer("/patch/status").and_then(Value::as_str);
                match status {
                    Some("completed" | "failed" | "killed" | "stopped" | "cancelled") => {
                        self.forget(&id);
                        out.push(HelperEvent::ended(id, kind, ended_state(status), None));
                    }
                    Some(_) => out.push(HelperEvent::updated(id, kind, HelperState::Working, None)),
                    None => {}
                }
            }
            _ => {}
        }
    }

    fn forget(&self, id: &str) {
        if let Ok(mut held) = self.background.lock() {
            held.remove(id);
        }
    }
}

fn ended_state(status: Option<&str>) -> HelperState {
    match status {
        Some("failed" | "error") => HelperState::Failed,
        Some("stopped" | "killed" | "cancelled") => HelperState::Stopped,
        _ => HelperState::Done,
    }
}

pub(super) fn plan_request(request_id: &str, input: &Value) -> Option<EngineEvent> {
    let plan = input.get("plan").and_then(Value::as_str)?.trim();
    if plan.is_empty() {
        return None;
    }
    let hash = plan_review::content_hash(plan);
    let respond = |response: Value| {
        json!({
            "type": "control_response",
            "response": { "subtype": "success", "request_id": request_id, "response": response },
        })
    };
    let approve = respond(json!({ "behavior": "allow", "updatedInput": input }));
    let changes = respond(json!({
        "behavior": "deny",
        "message": format!(
            "The person reviewed the plan and asked for changes: {}. Revise the plan and present it again.",
            crate::engines::PLAN_FEEDBACK_PLACEHOLDER
        ),
    }));
    let record = PlanReview {
        plan_id: format!("claude/{request_id}"),
        engine: "claude".to_string(),
        session_id: String::new(),
        workspace_path: String::new(),
        run_id: None,
        revision: 0,
        title: plan_title(plan),
        content: plan.to_string(),
        content_hash: hash.clone(),
        complete: true,
        review_kind: PlanReviewKind::NativeRequest,
        native_plan_id: Some(request_id.to_string()),
        exec_permission: "auto".to_string(),
        status: plan_review::PlanStatus::AwaitingReview,
        execution: plan_review::PlanExecution::NotStarted,
        decision: None,
        decision_intent_at: None,
        applied_at: None,
        created_at: 0,
        updated_at: 0,
        superseded_by: None,
    };
    Some(EngineEvent::PlanReviewReady {
        record: Box::new(record),
        context: json!({
            "route": "stdin",
            "contentHash": hash,
            "frames": { "approve": approve, "changes": changes },
        }),
    })
}

fn plan_title(plan: &str) -> String {
    plan.lines()
        .map(|line| line.trim_start_matches('#').trim())
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(80).collect())
        .unwrap_or_else(|| "Claude Code plan".to_string())
}

#[cfg(test)]
#[path = "claude_helpers_tests.rs"]
mod tests;
