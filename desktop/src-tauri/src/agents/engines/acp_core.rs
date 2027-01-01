//! What the engines on the Agent Client Protocol need beyond what `ticket_start` makes for all.

#[cfg(test)]
pub(crate) use misty_agents::starts::acp_core::*;
use std::path::PathBuf;

use misty_agents::engine::providers::acp::client_policy;
use misty_agents::engine::gate::{GateAsk, GateVerdict};
use serde_json::Value;

use super::gate_policy;

fn is_misty_mcp_ask(ask: &GateAsk) -> bool {
    // Never exempt shell commands even if their title mentions a Misty tool name.
    if ask
        .input
        .pointer("/rawInput/command")
        .and_then(Value::as_str)
        .is_some_and(|cmd| !cmd.trim().is_empty())
    {
        return false;
    }
    let candidates = [
        Some(ask.tool.as_str()),
        ask.input.get("title").and_then(Value::as_str),
        ask.input.pointer("/_meta/toolName").and_then(Value::as_str),
        ask.input.pointer("/_meta/name").and_then(Value::as_str),
    ];
    if candidates
        .into_iter()
        .flatten()
        .any(super::claude_core::names_misty_tool)
    {
        return true;
    }
    // Some ACP clients pass serverName separately from the bare wire tool name.
    let server = ask
        .input
        .pointer("/_meta/serverName")
        .or_else(|| ask.input.pointer("/_meta/mcpServer"))
        .and_then(Value::as_str);
    if server == Some(crate::config::mcp::MISTY_SERVER_NAME) {
        return candidates
            .into_iter()
            .flatten()
            .any(super::claude_core::is_misty_wire_name);
    }
    false
}

pub(super) fn verdict(ask: &GateAsk, roots: &[PathBuf], planning: bool) -> GateVerdict {
    // Misty's host MCP server enforces every permission rule, Plan-mode read-only limit,
    // and owner approval itself; skip duplicate unsigned ACP prompts and Plan denials.
    if is_misty_mcp_ask(ask) {
        return GateVerdict::Allow;
    }
    client_policy::verdict(&ask.input, roots, planning && !ask.plan_approved)
}

pub(super) fn touches(ask: &GateAsk) -> (gate_policy::RequestKind, gate_policy::Touches) {
    let kind = match client_policy::request_kind(&ask.input) {
        misty_agents::engine::approvals::RequestKind::FileRead => {
            gate_policy::RequestKind::FileRead
        }
        _ => gate_policy::RequestKind::FileChange,
    };
    let touches = match client_policy::touches(&ask.input) {
        client_policy::Touches::Paths(paths) => gate_policy::Touches::Paths(paths),
        client_policy::Touches::Unknown => gate_policy::Touches::Unknown,
    };
    (kind, touches)
}

#[cfg(test)]
#[path = "acp_core_tests.rs"]
mod tests;
