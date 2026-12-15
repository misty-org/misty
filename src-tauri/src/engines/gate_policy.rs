// Adapted from T3 Code (MIT, Copyright (c) 2026 T3 Tools Inc.), packages/provider-acp/src/server/clientPolicy.ts and apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts. Changed by Misty.
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::modes::ModeKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestKind {
    Command,
    FileRead,
    FileChange,
    McpElicitation,
    Permission,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Touches {
    Paths(Vec<String>),
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Allow,
    Ask,
    Deny(&'static str),
}

pub(crate) const PLANNING: &str =
    "This chat is planning, so nothing is changed yet. Finish the plan instead.";

pub(crate) const UNANSWERABLE: &str =
    "This asks for answers Misty can't give yet, so it was declined.";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Request {
    pub(crate) kind: RequestKind,
    pub(crate) tool: String,
    pub(crate) input: Value,
    pub(crate) touches: Touches,
    pub(crate) removes: bool,
    pub(crate) consent_only: bool,
    pub(crate) engine_decided: bool,
    pub(crate) roots: Vec<PathBuf>,
}

impl Request {
    pub(crate) fn decided(kind: RequestKind, tool: &str, input: Value) -> Self {
        Self {
            kind,
            tool: tool.to_owned(),
            input,
            touches: Touches::Unknown,
            removes: false,
            consent_only: false,
            engine_decided: true,
            roots: Vec::new(),
        }
    }

    pub(crate) fn elicitation(server: &str, message: &str, consent_only: bool) -> Self {
        Self {
            consent_only,
            ..Self::decided(
                RequestKind::McpElicitation,
                server,
                serde_json::json!({ "message": message }),
            )
        }
    }
}

pub(crate) fn verdict(mode: ModeKind, request: &Request) -> Verdict {
    if mode == ModeKind::Plans {
        return Verdict::Deny(PLANNING);
    }
    let no_asking = mode == ModeKind::NoAsking;
    let is_auto = mode == ModeKind::Auto;
    let ours = !request.engine_decided;
    let allow_if = |pass: bool| if pass { Verdict::Allow } else { Verdict::Ask };
    match request.kind {
        RequestKind::Command => {
            if no_asking {
                return Verdict::Allow;
            }
            if is_auto && ours {
                let cmd = request.input["command"]
                    .as_str()
                    .or_else(|| request.input["cmd"].as_str())
                    .unwrap_or("");
                if engine::acp::client_policy::is_git_push_command(cmd)
                    || engine::acp::client_policy::is_git_push_hook_prompt(cmd)
                {
                    return Verdict::Ask;
                }
                return Verdict::Allow;
            }
            Verdict::Ask
        }
        RequestKind::FileRead => {
            allow_if(no_asking || (ours && all_inside(&request.touches, &request.roots, true)))
        }
        RequestKind::FileChange => allow_if(
            no_asking
                || (matches!(mode, ModeKind::Edits | ModeKind::Auto)
                    && ours
                    && !request.removes
                    && all_inside(&request.touches, &request.roots, false)),
        ),
        RequestKind::McpElicitation if request.consent_only => Verdict::Ask,
        RequestKind::McpElicitation => Verdict::Deny(UNANSWERABLE),
        RequestKind::Permission => Verdict::Ask,
    }
}

fn normalized(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn claude_kind(tool_name: &str) -> RequestKind {
    match normalized(tool_name).as_str() {
        "edit" | "multiedit" | "notebookedit" | "write" => RequestKind::FileChange,
        "glob" | "grep" | "ls" | "read" => RequestKind::FileRead,
        _ => RequestKind::Command,
    }
}

pub(crate) fn claude_request(tool_name: &str, input: &Value) -> Request {
    let path = ["file_path", "notebook_path", "path"]
        .iter()
        .find_map(|key| input.get(*key)?.as_str())
        .filter(|path| !path.trim().is_empty());
    Request {
        touches: path.map_or(Touches::Unknown, |path| {
            Touches::Paths(vec![path.to_owned()])
        }),
        ..Request::decided(claude_kind(tool_name), tool_name, input.clone())
    }
}

fn has_scheme(text: &str) -> bool {
    let mut chars = text.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    for c in chars {
        if c == ':' {
            return true;
        }
        if !(c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')) {
            return false;
        }
    }
    false
}

fn plain(text: &str) -> Option<&str> {
    if text.trim().is_empty() || text.contains('\0') {
        return None;
    }
    if Path::new(text).is_absolute() {
        return Some(text);
    }
    if text.starts_with('~') || has_scheme(text) || (cfg!(unix) && text.contains('\\')) {
        return None;
    }
    Some(text)
}

#[allow(
    clippy::disallowed_methods,
    reason = "decides where a path really lands before anything is read or written there; nothing is opened"
)]
pub(crate) fn real_path(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let parts: Vec<Component<'_>> = path.components().collect();
    let mut cut = parts.len();
    while cut > 0 {
        let prefix: PathBuf = parts[..cut].iter().collect();
        match std::fs::canonicalize(&prefix) {
            Ok(real) => {
                let mut real = crate::agents::shared_folders::plain_path(&real);
                for part in &parts[cut..] {
                    match part {
                        Component::Normal(name) => real.push(name),
                        _ => return None,
                    }
                }
                return Some(real);
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(_) => return None,
        }
        if std::fs::symlink_metadata(&prefix).is_ok() {
            return None;
        }
        cut -= 1;
    }
    None
}

pub(crate) fn inside_roots(path: &str, roots: &[PathBuf], base: &Path) -> bool {
    let Some(path) = plain(path) else {
        return false;
    };
    let candidate = Path::new(path);
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base.join(candidate)
    };
    let Some(real) = real_path(&joined) else {
        return false;
    };
    roots.iter().any(|root| {
        let root = if root.is_absolute() {
            root.clone()
        } else {
            base.join(root)
        };
        real_path(&root).is_some_and(|root| crate::files::agent_authorize::inside(&real, &root))
    })
}

pub(crate) fn all_inside(touches: &Touches, roots: &[PathBuf], allow_empty: bool) -> bool {
    let Touches::Paths(paths) = touches else {
        return false;
    };
    let Some(base) = roots.first() else {
        return false;
    };
    if paths.is_empty() {
        return allow_empty;
    }
    paths.iter().all(|path| inside_roots(path, roots, base))
}

#[cfg(test)]
#[path = "gate_policy_tests.rs"]
mod tests;
