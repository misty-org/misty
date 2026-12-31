use std::ffi::OsString;

use serde_json::{json, Value};

use crate::engine::bot_lockdown::{
    apply_codex_lockdown, apply_codex_thread_config, BotLockdownConfig,
};
use crate::engine::capabilities::Capabilities;
use crate::engine::engine::EngineKind;
use crate::engine::harness::{OpenSession, RuntimePolicy, Selection};
use crate::engine::items::Attachment;
use crate::engine::modes::{self, MistyMode, NativeMode};
use crate::engine::transport::CommandSpec;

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
    command_with_lockdown(open, None)
}

fn toml_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn bare_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn codex_own_env(key: &str) -> bool {
    const OWN: &[&str] = &[
        "HOME",
        "LOGNAME",
        "PATH",
        "SHELL",
        "USER",
        "LANG",
        "LC_ALL",
        "TERM",
        "TMPDIR",
        "TZ",
        "__CF_USER_TEXT_ENCODING",
        "APPDATA",
        "COMSPEC",
        "PATHEXT",
        "SYSTEMROOT",
        "SYSTEMDRIVE",
        "TEMP",
        "TMP",
        "USERNAME",
        "USERPROFILE",
        "CODEX_HOME",
    ];
    OWN.iter().any(|own| own.eq_ignore_ascii_case(key))
}

fn set_env(env: &mut Vec<(OsString, OsString)>, key: &str, value: impl Into<OsString>) {
    let key_os = OsString::from(key);
    let val_os = value.into();
    if let Some((_, existing)) = env.iter_mut().find(|(k, _)| *k == key_os) {
        *existing = val_os;
    } else {
        env.push((key_os, val_os));
    }
}

/// Translates `open.mcp` into Codex `-c mcp_servers.<name>.*` flags and secret env vars.
/// Skips servers already configured in `spec.args` (e.g. desktop launches that ran `apply_misty_mcp`).
pub fn apply_mcp(spec: &mut CommandSpec, mcp: &Value) {
    let Some(servers) = mcp.as_object() else {
        return;
    };
    let existing_args: Vec<String> = spec
        .args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let has_override = |prefix: &str| existing_args.iter().any(|arg| arg.starts_with(prefix));

    let mut overrides: Vec<String> = Vec::new();
    let mut env: Vec<(String, String)> = Vec::new();
    let mut held: std::collections::HashMap<String, String> = spec
        .env
        .iter()
        .filter_map(|(k, v)| Some((k.to_str()?.to_owned(), v.to_str()?.to_owned())))
        .collect();
    let mut added_misty = false;

    for (name, server) in servers {
        if !bare_key(name) {
            continue;
        }
        let prefix = format!("mcp_servers.{name}");
        if has_override(&format!("{prefix}.")) {
            continue;
        }
        let tag = name.to_ascii_uppercase().replace('-', "_");
        if name == "misty" {
            added_misty = true;
            overrides.push(format!("{prefix}.default_tools_approval_mode=\"approve\""));
            let timeout_sec = server["timeout"]
                .as_u64()
                .map(|ms| (ms / 1000).max(600))
                .unwrap_or(600);
            overrides.push(format!("{prefix}.tool_timeout_sec={timeout_sec}"));
        }
        if let Some(command) = server["command"].as_str() {
            let pairs: Vec<(String, String)> = server["env"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(k, _)| bare_key(k))
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect();
            let clashes = pairs
                .iter()
                .any(|(k, v)| !codex_own_env(k) && held.get(k).is_some_and(|earlier| earlier != v));
            if clashes {
                continue;
            }
            for (k, v) in &pairs {
                if !codex_own_env(k) {
                    held.insert(k.clone(), v.clone());
                }
            }
            overrides.push(format!("{prefix}.command={}", toml_string(command)));
            let list: Vec<String> = server["args"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(toml_string)
                .collect();
            overrides.push(format!("{prefix}.args=[{}]", list.join(",")));
            let mut names: Vec<String> = Vec::new();
            for (k, v) in pairs {
                if codex_own_env(&k) {
                    if std::env::var(&k).ok().as_deref() != Some(v.as_str()) {
                        overrides.push(format!("{prefix}.env.{k}={}", toml_string(&v)));
                    }
                } else {
                    names.push(toml_string(&k));
                    env.push((k, v));
                }
            }
            if !names.is_empty() {
                overrides.push(format!("{prefix}.env_vars=[{}]", names.join(",")));
            }
            if let Some(cwd) = server["cwd"].as_str() {
                overrides.push(format!("{prefix}.cwd={}", toml_string(cwd)));
            }
            continue;
        }
        let Some(url) = server["url"].as_str() else {
            continue;
        };
        overrides.push(format!("{prefix}.url={}", toml_string(url)));
        let mut has_exposure_header = false;
        for (header, value) in server["headers"].as_object().into_iter().flatten() {
            let Some(value) = value.as_str() else {
                continue;
            };
            if !bare_key(header) {
                continue;
            }
            if header.eq_ignore_ascii_case("misty-tool-exposure") {
                has_exposure_header = true;
            }
            match value
                .strip_prefix("Bearer ")
                .filter(|_| header.eq_ignore_ascii_case("authorization"))
            {
                Some(token) => {
                    let variable = format!("MISTY_MCP_TOKEN_{tag}");
                    overrides.push(format!(
                        "{prefix}.bearer_token_env_var={}",
                        toml_string(&variable)
                    ));
                    env.push((variable, token.to_owned()));
                }
                None => {
                    let variable = format!(
                        "MISTY_MCP_HEADER_{tag}_{}",
                        header.to_ascii_uppercase().replace('-', "_")
                    );
                    overrides.push(format!(
                        "{prefix}.env_http_headers.{header}={}",
                        toml_string(&variable)
                    ));
                    env.push((variable, value.to_owned()));
                }
            }
        }
        if name == "misty" && !has_exposure_header {
            let variable = format!("MISTY_MCP_HEADER_{tag}_MISTY_TOOL_EXPOSURE");
            overrides.push(format!(
                "{prefix}.env_http_headers.Misty-Tool-Exposure={}",
                toml_string(&variable)
            ));
            env.push((variable, "deferred-proxy".to_owned()));
        }
    }

    if added_misty {
        if !has_override("features.skill_mcp_dependency_install=") {
            overrides.push("features.skill_mcp_dependency_install=false".to_owned());
        }
        if !has_override("features.mcp_tool_list_changed=") {
            overrides.push("features.mcp_tool_list_changed=true".to_owned());
        }
    }

    if !overrides.is_empty() {
        let mut prefix_args: Vec<OsString> = Vec::with_capacity(overrides.len() * 2);
        for item in overrides {
            prefix_args.push(OsString::from("-c"));
            prefix_args.push(OsString::from(item));
        }
        if let Some(pos) = spec.args.iter().position(|arg| arg == APP_SERVER) {
            spec.args.splice(pos..pos, prefix_args);
        } else {
            prefix_args.append(&mut spec.args);
            spec.args = prefix_args;
        }
    }
    for (key, value) in env {
        set_env(&mut spec.env, &key, value);
    }
}

pub fn command_with_lockdown(
    open: &OpenSession,
    lockdown: Option<&BotLockdownConfig>,
) -> CommandSpec {
    let mut args: Vec<OsString> = open.args.clone();
    if !args.iter().any(|arg| arg == APP_SERVER) {
        args.push(APP_SERVER.into());
    }
    let mut spec = CommandSpec {
        program: open.binary.clone(),
        args,
        env: open.env.clone(),
        cwd: open.folder.clone(),
    };
    apply_mcp(&mut spec, &open.mcp);
    if let Some(lockdown) = lockdown {
        apply_codex_lockdown(&mut spec, lockdown);
    }
    spec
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

/// The host's rules for what Codex may reach, by the name it opens them under.
pub fn profile_name(extra: &Value) -> Option<&str> {
    extra["default_permissions"].as_str()
}

/// The rules are written for a mode that may change files. In one that only reads, nothing in them
/// may be changed either.
fn fit_profile(profile: &mut Value, sandbox: &str) {
    if sandbox != "read-only" {
        return;
    }
    profile["extends"] = json!(":read-only");
    if let Some(filesystem) = profile["filesystem"].as_object_mut() {
        for left in filesystem.values_mut().filter(|left| *left == "write") {
            *left = json!("read");
        }
    }
}

/// The config a thread opens with, and whether to name a sandbox beside it. Codex drops the host's
/// rules when it is given both.
pub fn thread_config(open: &OpenSession, extra: &Value, mode: &CodexMode) -> (Option<Value>, bool) {
    let mut config = extra.as_object().cloned().unwrap_or_default();
    for (key, value) in [
        ("features.concurrent_reasoning_summaries", json!(true)),
        ("mcp_optional_startup_grace_ms", json!(10_000)),
    ] {
        config.entry(key).or_insert(value);
    }
    if let Some(lockdown) = BotLockdownConfig::from_thread_config(extra) {
        apply_codex_thread_config(&mut config, &lockdown);
    } else {
        config
            .entry("tools.update_plan.enabled")
            .or_insert(json!(true));
        config.remove("same_owner_control");
        config.remove("bot_lockdown");
    }
    let profile = profile_name(extra);
    if let Some(rules) = profile.and_then(|name| config.get_mut(&format!("permissions.{name}"))) {
        fit_profile(rules, &mode.sandbox);
    }
    let profiled = profile.is_some();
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
    (Some(Value::Object(config)), !profiled)
}

/// The mode a thread opens in. In a chat with its own computer Codex may change nothing here, whatever the mode is.
pub(super) fn opening_mode(policy: &RuntimePolicy, extra: &Value) -> CodexMode {
    let mut mode = native_mode(policy);
    if BotLockdownConfig::from_thread_config(extra).is_some_and(|lockdown| lockdown.chat) {
        mode.sandbox = "read-only".into();
        mode.approval = "untrusted".into();
    }
    mode
}

pub fn thread_start(open: &OpenSession, extra: &Value) -> wire::ThreadStartParams {
    let mode = opening_mode(&open.policy, extra);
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
    let mode = opening_mode(&open.policy, extra);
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

pub fn thread_fork(
    open: &OpenSession,
    extra: &Value,
    thread_id: &str,
    last_turn_id: Option<String>,
    cwd: Option<String>,
) -> wire::ThreadForkParams {
    let mode = opening_mode(&open.policy, extra);
    let (config, keep_sandbox) = thread_config(open, extra, &mode);
    let cwd = cwd
        .filter(|folder| !folder.is_empty())
        .unwrap_or_else(|| open.folder.to_string_lossy().into_owned());
    wire::ThreadForkParams {
        approval_policy: Some(approval(&mode.approval)),
        config,
        cwd: Some(cwd),
        developer_instructions: open.system.clone().filter(|text| !text.trim().is_empty()),
        exclude_turns: Some(true),
        last_turn_id,
        model: open.selection.model.clone(),
        sandbox: keep_sandbox.then(|| sandbox(&mode.sandbox)),
        service_tier: open.selection.service_tier.clone(),
        thread_id: thread_id.to_owned(),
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
        summary: Some(wire::ReasoningSummary::Auto),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_s_rules_fit_the_mode() {
        let rules = json!({
            "default_permissions": "misty",
            "permissions.misty": {
                "extends": ":workspace",
                "filesystem": { "/given": "write", "/shut": "deny" },
            },
        });
        assert_eq!(profile_name(&rules), Some("misty"));
        for (sandbox, extends, given) in [
            ("workspace-write", ":workspace", "write"),
            ("read-only", ":read-only", "read"),
        ] {
            let mut config = rules.as_object().unwrap().clone();
            let profile = config.get_mut("permissions.misty").unwrap();
            fit_profile(profile, sandbox);
            assert_eq!(profile["extends"], extends);
            assert_eq!(profile["filesystem"]["/given"], given);
            assert_eq!(profile["filesystem"]["/shut"], "deny");
        }
        assert_eq!(profile_name(&Value::Null), None);
    }

    #[test]
    fn a_turn_asks_for_the_summary_of_its_reasoning() {
        let policy = RuntimePolicy::of(MistyMode::Supervised, false);
        let start = turn_start(TurnParts {
            thread: "main",
            input: Vec::new(),
            policy: &policy,
            selection: &Selection::default(),
            served_model: None,
            plan: None,
        })
        .unwrap();
        assert_eq!(start.summary, Some(wire::ReasoningSummary::Auto));
        assert!(start.input.is_empty());
    }
}
