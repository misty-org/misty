use std::ffi::OsString;

use serde_json::{json, Value};

use crate::adapter::{OpenSession, RuntimePolicy, Selection};
use crate::capabilities::Capabilities;
use crate::engine::EngineKind;
use crate::items::Attachment;
use crate::modes::{self, MistyMode, NativeMode};
use crate::transport::CommandSpec;

use super::protocol as wire;

pub const APP_SERVER: &str = "app-server";
pub const CLIENT_NAME: &str = "misty";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodexMode {
    pub mode: MistyMode,
    pub approval: String,
    pub sandbox: String,
    pub plan: bool,
}

pub fn native_mode(policy: &RuntimePolicy) -> CodexMode {
    let support = modes::support(
        EngineKind::Codex,
        &Capabilities::for_engine(EngineKind::Codex),
        policy.sandboxed,
        &[],
    );
    let wanted = support.resolve(Some(policy.mode()));
    let native = modes::native(EngineKind::Codex, wanted, &support, &[], &[])
        .or_else(|| modes::native(EngineKind::Codex, MistyMode::Supervised, &support, &[], &[]));
    match native {
        Some(NativeMode::Codex {
            approval_policy,
            sandbox,
            plan,
        }) => CodexMode {
            mode: wanted,
            approval: approval_policy,
            sandbox,
            plan,
        },
        _ => CodexMode {
            mode: MistyMode::Supervised,
            approval: "untrusted".into(),
            sandbox: "read-only".into(),
            plan: false,
        },
    }
}

pub fn command(open: &OpenSession) -> CommandSpec {
    let mut args: Vec<OsString> = open.args.clone();
    if !args.iter().any(|arg| arg == APP_SERVER) {
        args.push(APP_SERVER.into());
    }
    CommandSpec {
        program: open.binary.clone(),
        args,
        env: open.env.clone(),
        cwd: open.folder.clone(),
    }
}

pub fn initialize(version: &str) -> wire::InitializeParams {
    wire::InitializeParams {
        client_info: wire::ClientInfo {
            name: CLIENT_NAME.into(),
            title: Some("Misty".into()),
            version: version.into(),
        },
        capabilities: Some(wire::InitializeCapabilities {
            experimental_api: Some(true),
            ..Default::default()
        }),
    }
}

fn approval(name: &str) -> wire::AskForApproval {
    wire::AskForApproval::Named(match name {
        "never" => wire::AskForApprovalName::Never,
        "on-request" => wire::AskForApprovalName::OnRequest,
        _ => wire::AskForApprovalName::Untrusted,
    })
}

fn sandbox(name: &str) -> wire::SandboxMode {
    match name {
        "workspace-write" => wire::SandboxMode::WorkspaceWrite,
        "danger-full-access" => wire::SandboxMode::DangerFullAccess,
        _ => wire::SandboxMode::ReadOnly,
    }
}

pub fn thread_config(open: &OpenSession, extra: &Value, mode: &CodexMode) -> (Option<Value>, bool) {
    let mut config = extra.as_object().cloned().unwrap_or_default();
    let profiled = config.contains_key("default_permissions");
    if mode.sandbox == "workspace-write" && !profiled {
        let folder = open.folder.to_string_lossy().into_owned();
        let mut roots: Vec<String> = Vec::new();
        for dir in &open.extra_dirs {
            let dir = dir.to_string_lossy().into_owned();
            if !dir.trim().is_empty() && dir != folder && !roots.contains(&dir) {
                roots.push(dir);
            }
        }
        if !roots.is_empty() {
            config.insert(
                "sandbox_workspace_write.writable_roots".into(),
                json!(roots),
            );
        }
    }
    let keep_sandbox = !(profiled && mode.sandbox == "workspace-write");
    if config.is_empty() {
        (None, keep_sandbox)
    } else {
        (Some(Value::Object(config)), keep_sandbox)
    }
}

pub fn thread_start(open: &OpenSession, extra: &Value) -> wire::ThreadStartParams {
    let mode = native_mode(&open.policy);
    let (config, keep_sandbox) = thread_config(open, extra, &mode);
    wire::ThreadStartParams {
        approval_policy: Some(approval(&mode.approval)),
        config,
        cwd: Some(open.folder.to_string_lossy().into_owned()),
        developer_instructions: open.system.clone().filter(|text| !text.trim().is_empty()),
        model: open.selection.model.clone(),
        sandbox: keep_sandbox.then(|| sandbox(&mode.sandbox)),
        service_tier: open.selection.service_tier.clone(),
        ..Default::default()
    }
}

pub fn thread_resume(open: &OpenSession, extra: &Value, thread: &str) -> wire::ThreadResumeParams {
    let mode = native_mode(&open.policy);
    let (config, keep_sandbox) = thread_config(open, extra, &mode);
    wire::ThreadResumeParams {
        approval_policy: Some(approval(&mode.approval)),
        config,
        cwd: Some(open.folder.to_string_lossy().into_owned()),
        exclude_turns: Some(true),
        model: open.selection.model.clone(),
        sandbox: keep_sandbox.then(|| sandbox(&mode.sandbox)),
        service_tier: open.selection.service_tier.clone(),
        thread_id: thread.to_owned(),
        ..Default::default()
    }
}

pub fn user_input(
    text: &str,
    attachments: &[Attachment],
    skills: &[(String, String)],
) -> Vec<wire::UserInput> {
    let mut input = vec![wire::UserInput::Text {
        text: text.to_owned(),
        text_elements: None,
    }];
    for (name, path) in skills {
        input.push(wire::UserInput::Skill {
            name: name.clone(),
            path: path.clone(),
        });
    }
    for attachment in attachments {
        let image = attachment
            .mime
            .as_deref()
            .is_none_or(|mime| mime.starts_with("image/"));
        if let (true, Some(path)) = (image, attachment.path.as_deref()) {
            input.push(wire::UserInput::LocalImage {
                detail: None,
                path: path.to_owned(),
            });
        }
    }
    input
}

pub struct TurnParts<'a> {
    pub thread: &'a str,
    pub input: Vec<wire::UserInput>,
    pub policy: &'a RuntimePolicy,
    pub selection: &'a Selection,
    pub served_model: Option<&'a str>,
    pub plan: Option<bool>,
}

pub fn turn_start(parts: TurnParts<'_>) -> Result<wire::TurnStartParams, String> {
    let mode = native_mode(parts.policy);
    let plan = parts.plan.unwrap_or(mode.plan);
    let model = parts
        .selection
        .model
        .clone()
        .or_else(|| parts.served_model.map(str::to_owned))
        .filter(|model| !model.trim().is_empty());
    let collaboration = if plan || parts.plan.is_some() {
        let model = model.clone().ok_or_else(|| {
            "Codex needs to know its model to plan, and it hasn't said which it uses.".to_owned()
        })?;
        Some(wire::CollaborationMode {
            mode: if plan {
                wire::ModeKind::Plan
            } else {
                wire::ModeKind::Default
            },
            settings: wire::Settings {
                developer_instructions: None,
                model,
                reasoning_effort: parts.selection.effort.clone(),
            },
        })
    } else {
        None
    };
    Ok(wire::TurnStartParams {
        approval_policy: Some(approval(&mode.approval)),
        collaboration_mode: collaboration,
        effort: parts.selection.effort.clone(),
        input: parts.input,
        model: parts.selection.model.clone(),
        service_tier: parts.selection.service_tier.clone(),
        thread_id: parts.thread.to_owned(),
        ..Default::default()
    })
}

pub fn native_call(
    text: &str,
    thread: &str,
    has_attachments: bool,
) -> Option<(&'static str, Value)> {
    if has_attachments {
        return None;
    }
    let text = text.trim();
    if text == "/compact" {
        return Some((
            wire::client_request::THREAD_COMPACT_START,
            json!(wire::ThreadCompactStartParams {
                thread_id: thread.to_owned()
            }),
        ));
    }
    let rest = text.strip_prefix("/review")?;
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let instructions = rest.trim();
    let target = if instructions.is_empty() {
        json!({ "type": "uncommittedChanges" })
    } else {
        json!({ "type": "custom", "instructions": instructions })
    };
    Some((
        wire::client_request::REVIEW_START,
        json!({ "threadId": thread, "target": target, "delivery": "inline" }),
    ))
}
