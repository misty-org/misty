//! Copilot tells its helpers' words and steps in its own session. Its raw events, which Misty asks for, say whose
//! they are, what a tool really is and when the work is over.

use std::collections::HashMap;

use serde_json::{json, Value};

use crate::engine::capabilities::{named_acp, with_helpers, Capabilities};
use crate::engine::harness::AdapterError;
use crate::engine::items::ItemStatus;
use crate::engine::providers::acp::agent::{open_form_extension, Agent, Env, Extension};
use crate::engine::providers::acp::consent::{self, unset, Setting};
use crate::engine::providers::acp::dialect::{parts_mut, told, Dialect};
use crate::engine::providers::acp::Shared;
use futures_util::future::BoxFuture;
use std::sync::Arc;

use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::dialect::{has_ended, text, Helper, Told};

pub const EVENT: &str = "github.com/copilot/sessionEvent";
const META: &str = "github.com/copilot";
const AGENT_MODE: &str = "https://agentclientprotocol.com/protocol/session-modes#agent";

pub fn capabilities() -> Value {
    json!({ META: { "events": [
        "subagent.started",
        "subagent.completed",
        "subagent.failed",
        "assistant.message_delta",
        "assistant.reasoning_delta",
        "session.compaction_complete",
        "assistant.turn_start",
        "assistant.idle",
        "tool.execution_start",
    ] } })
}

fn child_of(call: &str) -> String {
    format!("copilot-task:{call}")
}

#[derive(Debug)]
enum Tool {
    Mcp { server: String, tool: String },
    Search,
}

/// A piece of text an event told just before the piece itself comes.
#[derive(Debug)]
struct Delta {
    kind: &'static str,
    text: String,
    task: Option<String>,
}

#[derive(Debug, Default)]
pub struct Events {
    delta: Option<Delta>,
    /// The call that started each helper, by the helper's ID.
    tasks: HashMap<String, String>,
    tools: HashMap<String, Tool>,
    compactions: u32,
}

impl Events {
    pub fn event(&mut self, params: &Value) -> Vec<Told> {
        let data = &params["data"];
        let agent = params["agentId"].as_str();
        let call = data["toolCallId"].as_str();
        let kind = params["type"].as_str().unwrap_or("");
        match kind {
            "assistant.message_delta" | "assistant.reasoning_delta" => {
                if let Some(said) = data["deltaContent"].as_str() {
                    let task = data["parentToolCallId"]
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| self.tasks.get(agent?).cloned());
                    self.delta = Some(Delta {
                        kind: if kind == "assistant.message_delta" {
                            "agent_message_chunk"
                        } else {
                            "agent_thought_chunk"
                        },
                        text: said.to_owned(),
                        task,
                    });
                }
            }
            "subagent.started" => {
                if let (Some(agent), Some(call)) = (agent, call) {
                    self.tasks.insert(agent.to_owned(), call.to_owned());
                }
            }
            "tool.execution_start" => {
                let mcp = text(data, "mcpServerName").zip(text(data, "mcpToolName"));
                let tool = match (mcp, data["toolName"].as_str()) {
                    (Some((server, tool)), _) => Some(Tool::Mcp {
                        server: server.to_owned(),
                        tool: tool.to_owned(),
                    }),
                    (None, Some("glob" | "grep" | "rg")) => Some(Tool::Search),
                    _ => None,
                };
                if let (Some(call), Some(tool)) = (call, tool) {
                    self.tools.insert(call.to_owned(), tool);
                }
            }
            "subagent.completed" | "subagent.failed" => {
                if let Some(agent) = agent {
                    self.tasks.remove(agent);
                }
                return call
                    .map(|call| Told::Ended {
                        session: child_of(call),
                        status: if kind == "subagent.failed" {
                            ItemStatus::Failed
                        } else {
                            ItemStatus::Completed
                        },
                        answer: text(data, "error").map(str::to_owned),
                    })
                    .into_iter()
                    .collect();
            }
            "session.compaction_complete" => {
                // Older versions leave the outcome out. One with an agent is a helper's own.
                let applied = data["outcome"].is_null() || data["outcome"] == "applied";
                if agent.is_none() && data["success"] == true && applied {
                    self.compactions += 1;
                    return vec![Told::Update {
                        session: None,
                        routed: false,
                        update: json!({
                            "sessionUpdate": "compaction_update",
                            "compactionId": format!("copilot-{}", self.compactions),
                            "status": "completed",
                        }),
                    }];
                }
            }
            "assistant.turn_start" if agent.is_none() => return vec![Told::Working],
            // Copilot keeps the prompt open while a shell it started still runs.
            "assistant.idle" if agent.is_none() && data["aborted"] != true => {
                return vec![Told::Idle]
            }
            _ => {}
        }
        Vec::new()
    }

    /// Whose this update is, by the helper's session. Adds what a tool really is.
    pub fn route(&mut self, update: &mut Value) -> Option<String> {
        let kind = update["sessionUpdate"].as_str().unwrap_or("");
        if matches!(kind, "agent_message_chunk" | "agent_thought_chunk") {
            let delta = self.delta.take()?;
            let same = delta.kind == kind && update["content"]["text"] == delta.text.as_str();
            return delta.task.filter(|_| same).as_deref().map(child_of);
        }
        if !matches!(kind, "tool_call" | "tool_call_update") {
            return None;
        }
        let agent = update["_meta"][META]["agentId"].as_str();
        let task = agent.and_then(|agent| self.tasks.get(agent)).cloned();
        let call = update["toolCallId"].as_str().unwrap_or("").to_owned();
        match self.tools.get(&call) {
            Some(Tool::Search) => update["kind"] = json!("search"),
            Some(Tool::Mcp { server, tool }) => {
                if !update["_meta"].is_object() {
                    update["_meta"] = json!({});
                }
                update["_meta"]["serverId"] = json!(server);
                update["_meta"]["toolName"] = json!(tool);
            }
            None => {}
        }
        if has_ended(update) {
            self.tools.remove(&call);
        }
        task.as_deref().map(child_of)
    }
}

pub fn helper(native: &str, call: &Call) -> Option<Helper> {
    let input = call.input();
    let prompt = input["prompt"].as_str()?;
    input["agent_type"].as_str()?;
    Some(Helper {
        title: text(input, "description").map(str::to_owned),
        prompt: Some(prompt.to_owned()),
        child: Some(child_of(native)),
        background: input["mode"] == "background",
        answer: text(call.get("rawOutput"), "content").map(str::to_owned),
        failed: false,
    })
}

impl Dialect for Events {
    fn read(&mut self, method: &str, params: &Value) -> Vec<Told> {
        if method == EVENT {
            return self.event(params);
        }
        let read = told(method, params).map(|(session, mut update)| {
            let child = self.route(&mut update);
            Told::Update {
                routed: child.is_some(),
                session: child.or(session),
                update,
            }
        });
        read.into_iter().collect()
    }
}

/// Copilot's answer is the output with a note about the shell, and the exit code apart from it.
fn tidy(update: &mut Value) {
    let Some(said) = update["rawOutput"]["content"].as_str().map(str::to_owned) else {
        return;
    };
    let output = &mut update["rawOutput"];
    let exit = output["contents"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|part| part["type"] == "shell_exit")
        .and_then(|part| part["exitCode"].as_i64());
    let mut words = said.as_str();
    if let Some(code) = exit {
        let end = format!(" completed with exit code {code}>");
        let note = words
            .trim_end()
            .strip_suffix(&end)
            .and_then(|before| before.rfind("<shellId: "));
        if let Some(at) = note {
            words = words[..at].trim_end_matches('\n');
        }
        output["exitCode"] = json!(code);
    }
    output["content"] = json!(words);
    // It repeats the same as the text of the call.
    if let Some(parts) = parts_mut(update) {
        parts.retain(|part| part["content"]["text"] != said.as_str());
    }
}

pub struct Copilot;

impl Agent for Copilot {
    fn id(&self) -> &'static str {
        "copilot"
    }
    fn name(&self) -> &'static str {
        "GitHub Copilot"
    }
    fn args(&self) -> &'static [&'static str] {
        &["--acp"]
    }
    fn capabilities(&self) -> Capabilities {
        with_helpers(named_acp(false, false))
    }
    fn setting(&self) -> Option<Setting> {
        Some(Setting {
            id: "allow_all",
            optional: true,
            ..Setting::mode("off", Some("auto"), "on")
        })
    }
    fn asking_env(&self, _asks: bool, env: &mut Env) {
        unset(env, "COPILOT_ALLOW_ALL");
        unset(env, "COPILOT_ASSISTED_APPROVAL");
    }
    /// It also has a mode that keeps going by itself, which a resumed session can still be in.
    fn made_to_ask<'a>(
        &'a self,
        shared: &'a Arc<Shared>,
        session: &'a str,
    ) -> BoxFuture<'a, Result<(), AdapterError>> {
        Box::pin(consent::choose_if_offered(
            shared, session, "mode", AGENT_MODE,
        ))
    }
    fn tidy(&self, update: &mut Value) {
        tidy(update);
    }
    /// It tells the model that the person can always write an answer of their own.
    fn extension(&self, method: &str, params: &Value) -> Extension {
        open_form_extension(method, params, self.asks())
    }
    fn meta(&self) -> Value {
        capabilities()
    }
    fn dialect(&self) -> Box<dyn Dialect> {
        Box::<Events>::default()
    }
    fn helper(&self, native: &str, call: &Call) -> Option<Helper> {
        helper(native, call)
    }
    fn tells_helpers_end(&self) -> bool {
        true
    }
    fn speaks_by_itself(&self) -> bool {
        true
    }
    fn stop_ends_background(&self) -> bool {
        true
    }
    fn waits_to_steer(&self) -> bool {
        true
    }
    fn goes_on(&self, _call: &Call, held: bool) -> bool {
        held
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_shown_without_the_note_about_its_shell() {
        let said = "no\n<shellId: 0 completed with exit code 2>";
        let mut update = json!({
            "content": [{ "type": "content", "content": { "type": "text", "text": said } }],
            "rawOutput": {
                "content": said,
                "contents": [{ "type": "shell_exit", "exitCode": 2 }],
            },
        });
        tidy(&mut update);
        assert_eq!(update["rawOutput"]["content"], "no");
        assert_eq!(update["rawOutput"]["exitCode"], 2);
        assert_eq!(update["content"], json!([]));
    }
}
