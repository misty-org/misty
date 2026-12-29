use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};

use crate::engine::approvals::RequestKind;
use crate::engine::gate::GateVerdict;

pub const PLANNING: &str =
    "This chat is planning, so nothing is changed yet. Finish the plan instead.";

const MAX_PATHS: usize = 256;

const PATH_KEYS: &[&str] = &[
    "path",
    "paths",
    "filepath",
    "filepaths",
    "file",
    "files",
    "filename",
    "targetfile",
    "absolutepath",
    "notebookpath",
    "dir",
    "dirpath",
    "directory",
    "folder",
    "root",
    "cwd",
    "searchpath",
    "targetdirectory",
];

fn looks_like_path(text: &str) -> bool {
    let text = text.trim();
    Path::new(text).is_absolute()
        || text.starts_with('~')
        || text.starts_with("./")
        || text.starts_with("../")
        || text.starts_with(".\\")
        || text.starts_with("..\\")
        || text == "."
        || text == ".."
        || Path::new(text)
            .components()
            .any(|part| matches!(part, Component::ParentDir))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Touches {
    Paths(Vec<String>),
    Unknown,
}

pub fn request_kind(call: &Value) -> RequestKind {
    match call["kind"].as_str().unwrap_or("") {
        "read" | "search" | "think" => RequestKind::FileRead,
        "edit" | "delete" | "move" => RequestKind::FileChange,
        "switch_mode" => RequestKind::Permission,
        _ => RequestKind::Command,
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

fn checkable(value: &Value) -> Option<String> {
    plain(value.as_str()?).map(str::to_owned)
}

struct Found {
    paths: Vec<String>,
    complete: bool,
    moves: usize,
}

impl Found {
    fn require(&mut self, value: &Value) {
        match checkable(value) {
            Some(path) if !self.paths.contains(&path) => self.paths.push(path),
            Some(_) => {}
            None => self.complete = false,
        }
    }

    fn diff(&mut self, entry: &Value) {
        match entry.get("changes") {
            None | Some(Value::Null) => self.require(&entry["path"]),
            Some(Value::Array(changes)) => {
                if !entry["path"].is_null() {
                    self.require(&entry["path"]);
                }
                for change in changes {
                    match change["operation"].as_str() {
                        Some("move") => {
                            if checkable(&change["oldPath"]).is_some()
                                && checkable(&change["path"]).is_some()
                            {
                                self.moves += 1;
                            }
                            self.require(&change["oldPath"]);
                            self.require(&change["path"]);
                        }
                        Some("add" | "delete" | "modify" | "copy") => self.require(&change["path"]),
                        _ => self.complete = false,
                    }
                }
            }
            Some(_) => self.complete = false,
        }
    }

    fn every_text(&mut self, value: &Value) {
        match value {
            Value::String(_) => self.require(value),
            Value::Array(items) => items.iter().for_each(|item| self.every_text(item)),
            Value::Object(fields) => fields.values().for_each(|field| self.every_text(field)),
            _ => {}
        }
    }

    fn named_path(&mut self, value: &Value) {
        match value {
            Value::Null => {}
            Value::String(_) => self.require(value),
            Value::Array(items) => items.iter().for_each(|item| self.named_path(item)),
            _ => self.complete = false,
        }
    }

    fn path_like(&mut self, value: &Value) {
        match value {
            Value::String(text) if looks_like_path(text) => self.require(value),
            Value::Array(items) => items.iter().for_each(|item| self.path_like(item)),
            Value::Object(fields) => fields.values().for_each(|field| self.path_like(field)),
            _ => {}
        }
    }
}

pub fn touches(call: &Value) -> Touches {
    let mut found = Found {
        paths: Vec::new(),
        complete: true,
        moves: 0,
    };
    match call.get("locations") {
        Some(Value::Array(locations)) => {
            for location in locations {
                found.require(location.get("path").unwrap_or(&Value::Null));
            }
        }
        None | Some(Value::Null) => {}
        Some(_) => found.complete = false,
    }
    match call.get("content") {
        Some(Value::Array(content)) => {
            for entry in content {
                match entry["type"].as_str() {
                    Some("content" | "terminal") => {}
                    Some("diff") => found.diff(entry),
                    _ => found.complete = false,
                }
            }
        }
        None | Some(Value::Null) => {}
        Some(_) => found.complete = false,
    }
    let moving = call["kind"].as_str() == Some("move");
    let reading = matches!(call["kind"].as_str(), Some("read" | "search"));
    if let Some(input) = call.get("rawInput").and_then(Value::as_object) {
        for (key, value) in input {
            let key = key.replace(['_', '-'], "").to_ascii_lowercase();
            if moving {
                found.every_text(value);
            } else if PATH_KEYS.contains(&key.as_str()) {
                found.named_path(value);
            } else if reading {
                found.path_like(value);
            }
        }
    }
    if moving && found.moves == 0 {
        return Touches::Unknown;
    }
    if found.complete && found.paths.len() <= MAX_PATHS {
        Touches::Paths(found.paths)
    } else {
        Touches::Unknown
    }
}

pub fn removes(call: &Value) -> bool {
    call["kind"].as_str() == Some("delete")
        || call["content"].as_array().is_some_and(|content| {
            content.iter().any(|entry| {
                entry["changes"].as_array().is_some_and(|changes| {
                    changes
                        .iter()
                        .any(|change| change["operation"].as_str() == Some("delete"))
                })
            })
        })
}

fn same_name(a: &OsStr, b: &OsStr) -> bool {
    if cfg!(any(target_os = "macos", windows)) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

pub fn inside(path: &Path, root: &Path) -> bool {
    let mut path = path.components();
    for part in root.components() {
        match path.next() {
            Some(next) if same_name(next.as_os_str(), part.as_os_str()) => {}
            _ => return false,
        }
    }
    true
}

fn plain_path(path: &Path) -> PathBuf {
    if !cfg!(windows) {
        return path.to_path_buf();
    }
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}").into(),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).into(),
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "decides where a path really lands before anything is read or written there; nothing is opened"
)]
pub fn real_path(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let parts: Vec<Component<'_>> = path.components().collect();
    let mut cut = parts.len();
    while cut > 0 {
        let prefix: PathBuf = parts[..cut].iter().collect();
        match std::fs::canonicalize(&prefix) {
            Ok(real) => {
                let mut real = plain_path(&real);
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

pub fn inside_roots(path: &str, roots: &[PathBuf], base: &Path) -> bool {
    resolve_inside(path, roots, base).is_some()
}

fn resolve_inside(path: &str, roots: &[PathBuf], base: &Path) -> Option<PathBuf> {
    let path = plain(path)?;
    let candidate = Path::new(path);
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base.join(candidate)
    };
    let real = real_path(&joined)?;
    roots
        .iter()
        .any(|root| {
            let root = if root.is_absolute() {
                root.clone()
            } else {
                base.join(root)
            };
            real_path(&root).is_some_and(|root| inside(&real, &root))
        })
        .then_some(real)
}

pub fn all_inside(touches: &Touches, roots: &[PathBuf], allow_empty: bool) -> bool {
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

pub fn confine(roots: &[PathBuf], requested: &str) -> Result<PathBuf, String> {
    let requested = requested.trim();
    if requested.is_empty() {
        return Err("empty path".to_owned());
    }
    let base = roots
        .first()
        .ok_or_else(|| "this run has no folder".to_owned())?;
    resolve_inside(requested, roots, base)
        .ok_or_else(|| format!("path '{requested}' is outside the folders this run may use"))
}

pub fn file_error(error: &std::io::Error) -> String {
    match error.kind() {
        ErrorKind::NotFound => "That file doesn't exist.".to_owned(),
        ErrorKind::PermissionDenied => "That file can't be opened here.".to_owned(),
        ErrorKind::IsADirectory => "That is a folder, not a file.".to_owned(),
        _ => "That file can't be read or written.".to_owned(),
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "serves the ACP agent's file reads inside the run's own folders, checked by confine first"
)]
pub fn fs_read(roots: &[PathBuf], params: &Value) -> Result<Value, String> {
    let path = params["path"]
        .as_str()
        .ok_or_else(|| "fs/read_text_file missing path".to_owned())?;
    let confined = confine(roots, path)?;
    let content = std::fs::read_to_string(&confined).map_err(|error| file_error(&error))?;
    let content = match (params["line"].as_u64(), params["limit"].as_u64()) {
        (None, None) => content,
        (line, limit) => {
            let skip = line.unwrap_or(1).saturating_sub(1) as usize;
            let take = limit.map_or(usize::MAX, |limit| limit as usize);
            content
                .split_inclusive('\n')
                .skip(skip)
                .take(take)
                .collect()
        }
    };
    Ok(json!({ "content": content }))
}

#[allow(
    clippy::disallowed_methods,
    reason = "serves the ACP agent's file writes inside the run's own folders, checked by confine first"
)]
pub fn fs_write(roots: &[PathBuf], params: &Value) -> Result<Value, String> {
    let path = params["path"]
        .as_str()
        .ok_or_else(|| "fs/write_text_file missing path".to_owned())?;
    let content = params["content"]
        .as_str()
        .ok_or_else(|| "fs/write_text_file missing content".to_owned())?;
    let confined = confine(roots, path)?;
    if let Some(parent) = confined.parent() {
        std::fs::create_dir_all(parent).map_err(|error| file_error(&error))?;
    }
    std::fs::write(&confined, content).map_err(|error| file_error(&error))?;
    Ok(json!({}))
}

pub fn rule_of(call: &Value) -> Option<String> {
    let kind = request_kind(call);
    match kind {
        RequestKind::Command => call["rawInput"]["command"]
            .as_str()
            .map(str::trim)
            .filter(|command| !command.is_empty())
            .map(|command| format!("execute:{command}")),
        RequestKind::FileChange | RequestKind::FileRead => match touches(call) {
            Touches::Paths(mut paths) if !paths.is_empty() => {
                paths.sort();
                let label = if kind == RequestKind::FileChange {
                    "edit"
                } else {
                    "read"
                };
                Some(format!("{label}:{}", paths.join("\n")))
            }
            _ => None,
        },
        _ => None,
    }
}

pub fn is_git_push_command(command: &str) -> bool {
    for segment in command.split([';', '|', '&', '\n']) {
        let tokens: Vec<&str> = segment.split_whitespace().collect();
        let Some(git_idx) = tokens.iter().position(|tok| {
            let base = Path::new(tok)
                .file_name()
                .and_then(OsStr::to_str)
                .unwrap_or(tok);
            base.eq_ignore_ascii_case("git")
        }) else {
            continue;
        };
        let mut idx = git_idx + 1;
        while idx < tokens.len() {
            let tok = tokens[idx];
            if tok == "push" {
                return true;
            }
            if tok == "-C" || tok == "-c" || tok == "--git-dir" || tok == "--work-tree" {
                idx += 2;
                continue;
            }
            if tok.starts_with('-') {
                idx += 1;
                continue;
            }
            break;
        }
    }
    false
}

pub fn is_git_push_hook_prompt(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    (lower.contains("pre-push") || lower.contains("push hook") || lower.contains("git push"))
        && (lower.contains("hook")
            || lower.contains("bypass")
            || lower.contains("--no-verify")
            || lower.contains("continue")
            || lower.contains("confirm")
            || lower.contains("push"))
}

pub fn verdict(call: &Value, roots: &[PathBuf], planning: bool) -> GateVerdict {
    let thinking = call["kind"].as_str() == Some("think");
    match request_kind(call) {
        RequestKind::FileRead if all_inside(&touches(call), roots, thinking) => GateVerdict::Allow,
        _ if planning => GateVerdict::Deny(PLANNING.to_owned()),
        _ => GateVerdict::Ask,
    }
}

pub fn verdict_for_mode(
    call: &Value,
    roots: &[PathBuf],
    mode: crate::engine::modes::MistyMode,
) -> GateVerdict {
    use crate::engine::modes::MistyMode;
    let thinking = call["kind"].as_str() == Some("think");
    let kind = request_kind(call);
    if mode == MistyMode::Plan {
        return match kind {
            RequestKind::FileRead if all_inside(&touches(call), roots, thinking) => {
                GateVerdict::Allow
            }
            _ => GateVerdict::Deny(PLANNING.to_owned()),
        };
    }
    if mode == MistyMode::FullAccess {
        return GateVerdict::Allow;
    }
    match kind {
        RequestKind::FileRead if all_inside(&touches(call), roots, thinking) => GateVerdict::Allow,
        RequestKind::FileChange
            if matches!(mode, MistyMode::AcceptEdits | MistyMode::Auto)
                && all_inside(&touches(call), roots, false) =>
        {
            GateVerdict::Allow
        }
        RequestKind::Command if mode == MistyMode::Auto => {
            let cmd = call["rawInput"]["command"].as_str().unwrap_or("");
            if is_git_push_command(cmd) || is_git_push_hook_prompt(cmd) {
                GateVerdict::Ask
            } else {
                GateVerdict::Allow
            }
        }
        _ => GateVerdict::Ask,
    }
}

/// What the chosen mode answers for a person who would otherwise be asked.
pub fn verdict_by_mode(
    call: &Value,
    roots: &[PathBuf],
    mode: crate::engine::modes::MistyMode,
) -> GateVerdict {
    use crate::engine::modes::MistyMode;
    let allowed = match mode {
        MistyMode::FullAccess => true,
        // An agent with its own Auto only asks about what it wasn't sure of.
        MistyMode::AcceptEdits | MistyMode::Auto => {
            request_kind(call) == RequestKind::FileChange
                && !removes(call)
                && all_inside(&touches(call), roots, false)
        }
        MistyMode::Supervised | MistyMode::Plan => false,
    };
    if allowed {
        GateVerdict::Allow
    } else {
        GateVerdict::Ask
    }
}

pub fn mcp_servers(config: &Value, initialize: &Value) -> Value {
    let can = |transport: &str| {
        initialize["agentCapabilities"]["mcpCapabilities"][transport]
            .as_bool()
            .unwrap_or(false)
    };
    let Some(servers) = config.as_object() else {
        return json!([]);
    };
    let pairs = |value: &Value| -> Vec<Value> {
        value
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, value)| json!({ "name": name, "value": value }))
            .collect()
    };
    let list: Vec<Value> = servers
        .iter()
        .filter_map(|(name, server)| {
            if let Some(command) = server["command"].as_str() {
                return Some(json!({
                    "name": name,
                    "command": command,
                    "args": server["args"].as_array().cloned().unwrap_or_default(),
                    "env": pairs(&server["env"]),
                }));
            }
            let transport = if server["type"] == "sse" {
                "sse"
            } else {
                "http"
            };
            if !can(transport) {
                return None;
            }
            Some(json!({
                "type": transport,
                "name": name,
                "url": server["url"].as_str()?,
                "headers": pairs(&server["headers"]),
            }))
        })
        .collect();
    json!(list)
}

#[cfg(test)]
#[path = "client_policy_tests.rs"]
mod tests;
