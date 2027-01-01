//! What Codex needs beyond what `ticket_start` makes for all.

#[cfg(test)]
pub(crate) use misty_agents::starts::codex_core::*;
use std::path::PathBuf;

use misty_agents::engine::approvals::RequestKind;
use misty_agents::engine::gate::{GateAsk, GateVerdict};
use serde_json::Value;

use super::gate_policy;
use super::modes::ModeKind;

pub(super) fn note_frame(frame: &Value) {
    match frame["method"].as_str() {
        Some("account/rateLimits/updated") => {
            crate::config::usage_limits::record_codex_rate_limits(&frame["params"]);
        }
        Some("item/autoApprovalReview/completed") => {
            let params = &frame["params"];
            if let (Some(thread), Some(event)) = (
                params["threadId"].as_str(),
                super::codex_app::denials::core_event(params),
            ) {
                super::codex_app::denials::keep(thread, event);
            }
        }
        _ => {}
    }
}

fn request_for(ask: &GateAsk, roots: &[PathBuf]) -> gate_policy::Request {
    use gate_policy::{Request, RequestKind as Kind, Touches};
    match ask.kind {
        RequestKind::FileChange => {
            let changes = ask.input["changes"].as_array().cloned().unwrap_or_default();
            let mut paths: Vec<String> = Vec::new();
            for change in &changes {
                paths.extend(change["path"].as_str().map(str::to_owned));
                paths.extend(change["moveTo"].as_str().map(str::to_owned));
            }
            Request {
                kind: Kind::FileChange,
                tool: ask.tool.clone(),
                input: ask.input.clone(),
                touches: if changes.is_empty() {
                    Touches::Unknown
                } else {
                    Touches::Paths(paths)
                },
                removes: changes
                    .iter()
                    .any(|change| change["kind"].as_str() == Some("delete")),
                consent_only: false,
                engine_decided: !ask.input["grantRoot"].is_null() || changes.is_empty(),
                roots: roots.to_vec(),
            }
        }
        RequestKind::McpElicitation => Request::elicitation(
            &ask.tool,
            ask.input["message"].as_str().unwrap_or(""),
            ask.input["consentOnly"].as_bool().unwrap_or(false),
        ),
        RequestKind::Permission => Request::decided(Kind::Permission, &ask.tool, ask.input.clone()),
        RequestKind::FileRead => Request::decided(Kind::FileRead, &ask.tool, ask.input.clone()),
        RequestKind::Command => Request::decided(Kind::Command, &ask.tool, ask.input.clone()),
    }
}

pub(super) fn touches(ask: &GateAsk) -> (gate_policy::RequestKind, gate_policy::Touches) {
    let request = request_for(ask, &[]);
    (request.kind, request.touches)
}

pub(super) fn verdict(
    mode: ModeKind,
    planning: bool,
    ask: &GateAsk,
    roots: &[PathBuf],
) -> GateVerdict {
    let mode = if planning && ask.plan_approved {
        ModeKind::Edits
    } else {
        mode
    };
    match gate_policy::verdict(mode, &request_for(ask, roots)) {
        gate_policy::Verdict::Allow => GateVerdict::Allow,
        gate_policy::Verdict::Deny(message) => GateVerdict::Deny(message.into()),
        gate_policy::Verdict::Ask => GateVerdict::Ask,
    }
}

#[cfg(test)]
#[path = "codex_core_tests.rs"]
mod tests;
