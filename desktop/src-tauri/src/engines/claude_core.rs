//! What Claude Code needs beyond the shared session in `live_runs`.

use std::path::PathBuf;

use misty_agents::engine::gate::{GateAsk, GateVerdict};
use misty_agents::engine::hosted::HostedSpec;
use misty_agents::engine::items::Attachment;
use serde_json::Value;

use crate::agents::run_control::tool_policy::RunFacts;

use super::gate_policy;
use super::live_runs::{writable_roots, Launch, Prepared};
use super::modes::ModeKind;

const FRAMES: [&str; 4] = [
    "rate_limit_event",
    "system/init",
    "system/background_tasks_changed",
    "system/task_updated",
];

pub(super) fn touches(ask: &GateAsk) -> (gate_policy::RequestKind, gate_policy::Touches) {
    let request = gate_policy::claude_request(&ask.tool, &ask.input);
    (request.kind, request.touches)
}

fn claude_verdict(mode: ModeKind, planning: bool, ask: &GateAsk, roots: &[PathBuf]) -> GateVerdict {
    let after_plan = planning && ask.plan_approved;
    let mut request = match ask.kind {
        misty_agents::engine::approvals::RequestKind::McpElicitation => {
            gate_policy::Request::elicitation(
                &ask.tool,
                ask.input["message"].as_str().unwrap_or(""),
                ask.input["consentOnly"].as_bool().unwrap_or(false),
            )
        }
        _ => gate_policy::claude_request(&ask.tool, &ask.input),
    };
    let mode = if after_plan { ModeKind::Edits } else { mode };
    if after_plan
        && request.kind == gate_policy::RequestKind::FileChange
        && matches!(request.touches, gate_policy::Touches::Paths(_))
    {
        request.engine_decided = false;
        request.roots = roots.to_vec();
    }
    match gate_policy::verdict(mode, &request) {
        gate_policy::Verdict::Allow => GateVerdict::Allow,
        gate_policy::Verdict::Deny(message) => GateVerdict::Deny(message.into()),
        gate_policy::Verdict::Ask => GateVerdict::Ask,
    }
}

pub(crate) fn is_misty_wire_name(wire: &str) -> bool {
    matches!(wire, "tool_search" | "tool_call")
        || misty_agents::tools::catalog()
            .iter()
            .any(|spec| format!("{}_{}", spec.domain, spec.action) == wire)
}

pub(crate) fn names_misty_tool(tool: &str) -> bool {
    let prefix = format!("mcp__{}__", crate::config::mcp::MISTY_SERVER_NAME);
    if let Some(wire) = tool.strip_prefix(&prefix) {
        return is_misty_wire_name(wire);
    }
    let single = format!("mcp_{}_", crate::config::mcp::MISTY_SERVER_NAME);
    if let Some(wire) = tool.strip_prefix(&single) {
        return is_misty_wire_name(wire);
    }
    false
}

pub(super) fn decide(ask: &GateAsk, facts: &RunFacts, chat: &str) -> GateVerdict {
    // Misty's own MCP server enforces Plan mode (omitting writes and rejecting non-reads)
    // and every permission/approval rule, so the CLI gate must not block or double-prompt it.
    if names_misty_tool(&ask.tool) {
        return GateVerdict::Allow;
    }
    let roots = if facts.planning && ask.plan_approved {
        writable_roots(chat, None)
    } else {
        Vec::new()
    };
    claude_verdict(facts.mode_kind(), facts.planning, ask, &roots)
}

fn attachments(prompt: &str, images: &[String], folder: &str) -> Result<Vec<Attachment>, String> {
    if images.is_empty() {
        return Ok(Vec::new());
    }
    let line = super::images::claude_stdin_message(prompt, images, std::path::Path::new(folder))?;
    let message: Value = serde_json::from_str(&line).map_err(|error| error.to_string())?;
    Ok(message["message"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"].as_str() == Some("image"))
        .enumerate()
        .map(|(at, block)| Attachment {
            name: images.get(at).cloned().unwrap_or_default(),
            mime: block["source"]["media_type"].as_str().map(str::to_owned),
            path: images.get(at).cloned(),
            data: block["source"]["data"].as_str().map(str::to_owned),
        })
        .collect())
}

pub(super) fn prepare(prepared: &mut Prepared, launch: &Launch) -> Result<(), String> {
    prepared.attachments = attachments(&prepared.req.prompt, &prepared.req.images, &launch.folder)?;
    let core = super::claude::core_launch(&prepared.req, &launch.permission)?;
    super::cleanup_staged_files(&prepared.cleanup);
    prepared.cleanup = core.cleanup;
    prepared.args = core.args;
    prepared.env.extend(core.env);
    prepared.extra_dirs = core.extra_dirs;
    Ok(())
}

pub(super) fn tune(spec: &mut HostedSpec, launch: &Launch, prepared: &Prepared) {
    let servers = super::claude::mcp_servers(&prepared.req);
    if !servers.is_empty() {
        spec.mcp = Value::Object(servers);
    }
    spec.budget_usd = launch.runner.caps.turn_cost_usd;
    spec.reported_modes = super::modes::reported("claude").unwrap_or_default();
    spec.observe = FRAMES.iter().map(|frame| (*frame).to_owned()).collect();
}

#[cfg(test)]
#[path = "claude_core_tests.rs"]
mod tests;
