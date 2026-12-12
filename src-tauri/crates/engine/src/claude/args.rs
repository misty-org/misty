// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong), src-tauri/src/engine/claude.rs, and T3 Code (MIT, Copyright (c) 2026 T3 Tools Inc.), apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts. Changed by Misty.
use std::ffi::OsString;

use serde_json::Value;

use crate::adapter::{OpenSession, RuntimePolicy};
use crate::capabilities::Capabilities;
use crate::engine::EngineKind;
use crate::modes::{self, MistyMode, NativeMode};
use crate::transport::CommandSpec;

pub const PROTOCOL_ARGS: [&str; 9] = [
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--include-partial-messages",
    "--permission-prompt-tool",
    "stdio",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resume {
    pub session: String,
    pub at: Option<String>,
    pub fork: bool,
}

pub fn native_mode(policy: &RuntimePolicy, reported: &[String]) -> (MistyMode, String, bool) {
    let caps = Capabilities::for_engine(EngineKind::Claude);
    let support = modes::support(EngineKind::Claude, &caps, policy.sandboxed, &[]);
    let mode = support.resolve(Some(policy.mode()));
    match modes::native(EngineKind::Claude, mode, &support, &[], reported) {
        Some(NativeMode::Claude {
            permission_mode,
            skip_permissions,
        }) => (mode, permission_mode, skip_permissions),
        _ => (
            MistyMode::Supervised,
            modes::claude_supervised_value(reported).to_owned(),
            false,
        ),
    }
}

pub fn build(open: &OpenSession, resume: Option<&Resume>, reported: &[String]) -> CommandSpec {
    let mut spec = CommandSpec {
        program: open.binary.clone(),
        args: Vec::new(),
        env: open.env.clone(),
        cwd: open.folder.clone(),
    };
    for arg in PROTOCOL_ARGS {
        spec.arg(arg);
    }
    let (_, permission_mode, skip) = native_mode(&open.policy, reported);
    if skip {
        spec.arg("--dangerously-skip-permissions");
    } else {
        spec.arg("--permission-mode").arg(permission_mode);
    }
    if let Some(model) = open.selection.model.as_deref() {
        spec.arg("--model").arg(model);
    }
    if let Some(effort) = open.selection.effort.as_deref() {
        spec.arg("--effort").arg(effort);
        spec.env.push((
            OsString::from("CLAUDE_CODE_EFFORT_LEVEL"),
            OsString::from(effort),
        ));
    }
    if let Some(budget) = open
        .budget_usd
        .filter(|budget| budget.is_finite() && *budget > 0.0)
    {
        spec.arg("--max-budget-usd").arg(format!("{budget}"));
    }
    if let Some(system) = open
        .system
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        spec.arg("--append-system-prompt").arg(system);
    }
    if open
        .mcp
        .as_object()
        .is_some_and(|servers| !servers.is_empty())
    {
        let config = serde_json::json!({ "mcpServers": open.mcp });
        spec.arg("--mcp-config").arg(config.to_string());
    } else if let Value::String(path) = &open.mcp {
        spec.arg("--mcp-config").arg(path);
    }
    for dir in &open.extra_dirs {
        spec.arg("--add-dir").arg(dir.as_os_str().to_owned());
    }
    if let Some(resume) = resume.filter(|resume| !resume.session.is_empty()) {
        spec.arg("--resume").arg(&resume.session);
        if resume.fork {
            spec.arg("--fork-session");
        }
        if let Some(at) = resume.at.as_deref().filter(|at| !at.is_empty()) {
            spec.arg("--resume-session-at").arg(at);
        }
    }
    spec.args.extend(open.args.iter().cloned());
    spec
}
