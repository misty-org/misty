use serde_json::Value;

use super::SendRequest;

pub(super) fn extra_dirs(req: &SendRequest) -> Vec<String> {
    let workspace = req.workspace.to_string_lossy();
    let mut seen = std::collections::HashSet::new();
    req.additional_dirs
        .iter()
        .map(|dir| dir.trim())
        .filter(|dir| !dir.is_empty() && *dir != workspace && seen.insert(dir.to_string()))
        .map(str::to_string)
        .collect()
}

pub(super) fn folder_sandbox_runs() -> bool {
    cfg!(target_os = "macos")
}

pub(super) fn folder_sandbox_settings(extra_dirs: &[String]) -> Value {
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

fn read_denials() -> Vec<String> {
    crate::engines::transcripts::tool_read_rules(crate::engines::transcripts::rule_path)
}

fn object_at<'a>(value: &'a mut Value, key: &str) -> &'a mut serde_json::Map<String, Value> {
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

fn extend_list(map: &mut serde_json::Map<String, Value>, key: &str, items: Vec<String>) {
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

pub(super) fn hide_chat_transcripts(settings: &mut Value) {
    extend_list(object_at(settings, "permissions"), "deny", read_denials());
    let Some(sandbox) = settings
        .get_mut("sandbox")
        .filter(|sandbox| sandbox.is_object())
    else {
        return;
    };
    let paths = crate::engines::transcripts::chat_stores()
        .iter()
        .map(|store| store.path.to_string_lossy().into_owned())
        .collect();
    extend_list(object_at(sandbox, "filesystem"), "denyRead", paths);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_cannot_read_other_chats() {
        let mut settings = folder_sandbox_settings(&[]);
        hide_chat_transcripts(&mut settings);
        let deny = settings["permissions"]["deny"].as_array().unwrap();
        assert_eq!(deny.len(), read_denials().len());
        assert_eq!(
            settings["permissions"]["blockWritesOutsideWorkingDirectories"],
            true
        );
        let deny_read = settings["sandbox"]["filesystem"]["denyRead"]
            .as_array()
            .unwrap();
        assert_eq!(
            deny_read.len(),
            crate::engines::transcripts::chat_stores().len()
        );

        let mut plain = serde_json::json!({});
        hide_chat_transcripts(&mut plain);
        assert!(plain.get("sandbox").is_none());
        assert!(!plain["permissions"]["deny"].as_array().unwrap().is_empty());
    }
}
