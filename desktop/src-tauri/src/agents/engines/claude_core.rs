//! What Claude Code needs beyond what `ticket_start` makes for all.

#[cfg(test)]
pub(crate) use misty_agents::starts::claude_core::*;
use std::path::PathBuf;

use misty_agents::engine::gate::{GateAsk, GateVerdict};

use crate::agents::run_control::tool_policy::RunFacts;

use super::gate_policy;
use super::modes::ModeKind;
use super::ticket_start::roots_of_run;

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
        roots_of_run(chat, None)
    } else {
        Vec::new()
    };
    claude_verdict(facts.mode_kind(), facts.planning, ask, &roots)
}

#[cfg(test)]
#[path = "claude_core_tests.rs"]
mod tests;
