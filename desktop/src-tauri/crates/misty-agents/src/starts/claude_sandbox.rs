use super::SendRequest;
use crate::starts::folder_answers::rules_for;
use crate::starts::kept_out;
use serde_json::Value;
use std::path::Path;

pub fn extra_dirs(req: &SendRequest) -> Vec<String> {
    let workspace = req.workspace.to_string_lossy();
    let mut seen = std::collections::HashSet::new();
    req.additional_dirs
        .iter()
        .map(|dir| dir.trim())
        .filter(|dir| !dir.is_empty() && *dir != workspace && seen.insert(dir.to_string()))
        .map(str::to_string)
        .collect()
}

pub fn folder_sandbox_runs() -> bool {
    cfg!(target_os = "macos")
}

pub fn folder_sandbox_settings(extra_dirs: &[String]) -> Value {
    serde_json::json!({
        "sandbox": {
            "enabled": true,
            "failIfUnavailable": true,
            "allowUnsandboxedCommands": false,
            "autoAllowBashIfSandboxed": true,
            "filesystem": { "allowWrite": extra_dirs },
        },
        "permissions": { "blockWritesOutsideWorkingDirectories": true },
    })
}

pub fn object_at<'a>(value: &'a mut Value, key: &str) -> &'a mut serde_json::Map<String, Value> {
    if !value.is_object() {
        *value = Value::Object(Default::default());
    }
    let entry = value
        .as_object_mut()
        .expect("object")
        .entry(key)
        .or_insert_with(|| Value::Object(Default::default()));
    if !entry.is_object() {
        *entry = Value::Object(Default::default());
    }
    entry.as_object_mut().expect("object")
}

pub fn extend_list(map: &mut serde_json::Map<String, Value>, key: &str, items: Vec<String>) {
    let entry = map.entry(key).or_insert_with(|| Value::Array(Vec::new()));
    if !entry.is_array() {
        *entry = Value::Array(Vec::new());
    }
    let list = entry.as_array_mut().expect("array");
    for item in items {
        if !list.iter().any(|have| have.as_str() == Some(item.as_str())) {
            list.push(Value::String(item));
        }
    }
}

/// Keeps Claude Code out of the other chats, of what no engine may read, and of the folders the
/// person closed to the agent: its own file tools by rule, and what it runs by the sandbox, where it
/// runs one.
pub fn keep_out(settings: &mut Value, req: &SendRequest) -> Result<(), String> {
    let rules = rules_for(req, crate::starts::transcripts::rule_path)?;
    extend_list(object_at(settings, "permissions"), "deny", rules);
    let Some(sandbox) = settings
        .get_mut("sandbox")
        .filter(|sandbox| sandbox.is_object())
    else {
        return Ok(());
    };
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let closed = |all: bool| {
        req.closed_folders
            .iter()
            .filter(|(_, access)| all || *access == misty_core::files::Access::Read)
            .map(|(root, _)| text(root))
            .collect::<Vec<_>>()
    };
    let places = kept_out::places();
    let own = kept_out::open_inside(req, &places);
    let mut unread: Vec<String> = crate::starts::transcripts::chat_stores()
        .iter()
        .map(|store| text(&store.path))
        .collect();
    unread.extend(places.iter().map(|place| text(place)));
    unread.extend(closed(false));
    let filesystem = object_at(sandbox, "filesystem");
    extend_list(filesystem, "denyRead", unread);
    extend_list(filesystem, "denyWrite", closed(true));
    // The chat's own folder is in Misty's data.
    extend_list(
        filesystem,
        "allowRead",
        own.iter().map(|dir| text(dir)).collect(),
    );
    Ok(())
}

#[cfg(test)]
#[path = "claude_sandbox_tests.rs"]
mod tests;
