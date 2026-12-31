use std::ffi::OsString;
use std::path::Path;

use crate::engine::bot_lockdown::{apply_claude_lockdown, BotLockdownConfig};
use crate::engine::capabilities::Capabilities;
use crate::engine::engine::EngineKind;
use crate::engine::harness::{OpenSession, RuntimePolicy};
use crate::engine::modes::{self, MistyMode, NativeMode};
use crate::engine::transport::CommandSpec;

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
    build_with_lockdown(open, resume, reported, None, None)
}

/// `mcp_config` is the file with the MCP servers: they carry a token, which must never be an argument.
pub fn build_with_lockdown(
    open: &OpenSession,
    resume: Option<&Resume>,
    reported: &[String],
    mcp_config: Option<&Path>,
    lockdown: Option<&BotLockdownConfig>,
) -> CommandSpec {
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
    if skip && lockdown.is_none() {
        spec.arg("--dangerously-skip-permissions");
    } else if skip && lockdown.is_some_and(|lockdown| lockdown.chat) {
        // Misty's tool server decides about every call, and nothing else is left to allow.
        spec.arg("--permission-mode").arg("default");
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
    if let Some(path) = mcp_config {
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
    if let Some(lockdown) = lockdown {
        apply_claude_lockdown(&mut spec, lockdown);
    }
    spec
}
