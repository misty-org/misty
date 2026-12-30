//! What Codex needs beyond what `ticket_start` makes for all.

use std::ffi::OsString;
use std::path::PathBuf;

use misty_agents::engine::adapter::{RuntimePolicy, Selection};
use misty_agents::engine::approvals::RequestKind;
use misty_agents::engine::gate::{GateAsk, GateVerdict};
use misty_agents::engine::hosted::HostedSpec;
use misty_agents::engine::items::Attachment;
use serde_json::{json, Value};

use super::gate_policy;
use super::modes::ModeKind;
use super::ticket_start::{mode_of, Launch, Prepared};

const FRAMES: [&str; 2] = [
    "account/rateLimits/updated",
    "item/autoApprovalReview/completed",
];

pub(super) fn skills_for(text: &str, folder: &str) -> Vec<(String, String)> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    super::catalog::codex_skills_named(text, &home, Some(std::path::Path::new(folder)))
        .into_iter()
        .map(|(name, path)| (name, path.to_string_lossy().into_owned()))
        .collect()
}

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

fn attachments(images: &[String], folder: &str) -> Vec<Attachment> {
    images
        .iter()
        .filter_map(|raw| {
            let path = super::images::absolutize_image_path(raw, std::path::Path::new(folder))?;
            Some(Attachment {
                name: raw.clone(),
                mime: None,
                path: Some(path.to_string_lossy().into_owned()),
                data: None,
            })
        })
        .collect()
}

pub(super) fn prepare(prepared: &mut Prepared, launch: &Launch, command: &std::process::Command) {
    prepared.bin = PathBuf::from(command.get_program());
    prepared.args = command.get_args().map(OsString::from).collect();
    prepared.config =
        super::codex_app::sandbox::permission_profile(&prepared.req).unwrap_or(Value::Null);
    prepared.identity = json!({ "args": prepared.args, "config": prepared.config });
    prepared.attachments = attachments(&prepared.req.images, &launch.folder);
}

pub(super) fn tune(spec: &mut HostedSpec, launch: &Launch, prepared: &Prepared) {
    spec.selection = Selection::new(
        prepared.req.model.clone(),
        prepared.req.effort.clone(),
        prepared.req.service_tier.clone(),
    );
    spec.policy = RuntimePolicy::of(mode_of(&launch.permission), true);
    spec.system = prepared.req.system.clone();
    let mut config = prepared.config.clone();
    if let Some(before_turn) = launch.rollback_before_turn.as_ref() {
        if !config.is_object() {
            config = json!({});
        }
        if let Some(obj) = config.as_object_mut() {
            obj.insert("misty_rollback_before_turn".to_owned(), json!(before_turn));
        }
    }
    spec.thread_config = config;
    spec.observe = FRAMES.iter().map(|frame| (*frame).to_owned()).collect();
}

#[cfg(test)]
#[path = "codex_core_tests.rs"]
mod tests;
