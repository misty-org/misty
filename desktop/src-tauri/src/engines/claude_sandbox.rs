use std::path::Path;

use serde_json::Value;

use super::SendRequest;
use crate::engines::{folder_answers::rules_for, kept_out};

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

/// Keeps Claude Code out of the other chats, of what no engine may read, and of the folders the
/// person closed to the agent: its own file tools by rule, and what it runs by the sandbox, where it
/// runs one.
pub(super) fn keep_out(settings: &mut Value, req: &SendRequest) -> Result<(), String> {
    let rules = rules_for(req, crate::engines::transcripts::rule_path)?;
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
    let mut unread: Vec<String> = crate::engines::transcripts::chat_stores()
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
mod tests {
    use misty_core::files::Access;

    use super::*;

    fn has(list: &Value, wanted: &str) -> bool {
        list.as_array()
            .unwrap()
            .iter()
            .any(|item| item.as_str().unwrap() == wanted)
    }

    #[test]
    fn runs_cannot_read_other_chats_or_what_no_engine_may() {
        let req = SendRequest::for_test("/work/space", "hi");
        let mut settings = folder_sandbox_settings(&[]);
        keep_out(&mut settings, &req).unwrap();
        assert_eq!(
            settings["permissions"]["blockWritesOutsideWorkingDirectories"],
            true
        );
        let unread = &settings["sandbox"]["filesystem"]["denyRead"];
        let stores = crate::engines::transcripts::chat_stores();
        for path in stores
            .iter()
            .map(|store| &store.path)
            .chain(&kept_out::places())
        {
            assert!(has(unread, &path.to_string_lossy()), "{path:?}");
        }

        let mut plain = serde_json::json!({});
        keep_out(&mut plain, &req).unwrap();
        assert!(plain.get("sandbox").is_none());
        assert_eq!(
            plain["permissions"]["deny"],
            settings["permissions"]["deny"]
        );
    }

    #[test]
    fn a_chat_reads_its_own_folder_in_misty_s_data() {
        let places = kept_out::places();
        let chats = places
            .iter()
            .find(|place| place.ends_with("chats"))
            .unwrap();
        let own = chats.join("sess_1").to_string_lossy().into_owned();
        let mut settings = folder_sandbox_settings(&[]);
        std::fs::create_dir_all(&own).unwrap();
        keep_out(&mut settings, &SendRequest::for_test(&own, "hi")).unwrap();
        assert!(has(&settings["sandbox"]["filesystem"]["allowRead"], &own));
        let rules = settings["permissions"]["deny"].as_array().unwrap();
        assert!(rules
            .iter()
            .all(|rule| !rule.as_str().unwrap().contains("/chats/sess_1/")
                && !rule.as_str().unwrap().contains("/chats/**")));
    }

    #[test]
    fn closed_folders_are_denied_by_rule_and_by_the_sandbox() {
        let req = SendRequest {
            closed_folders: vec![
                ("/data/shut".into(), Access::Read),
                ("/data/look".into(), Access::Write),
            ],
            ..SendRequest::for_test("/work/space", "hi")
        };
        let mut settings = folder_sandbox_settings(&[]);
        keep_out(&mut settings, &req).unwrap();
        let rules = &settings["permissions"]["deny"];
        for rule in [
            "Read(//data/shut/**)",
            "Edit(//data/shut/**)",
            "Edit(//data/look/**)",
        ] {
            assert!(has(rules, rule), "{rule}");
        }
        assert!(!has(rules, "Read(//data/look/**)"));
        let filesystem = &settings["sandbox"]["filesystem"];
        assert!(has(&filesystem["denyRead"], "/data/shut"));
        assert!(!has(&filesystem["denyRead"], "/data/look"));
        assert_eq!(
            filesystem["denyWrite"],
            serde_json::json!(["/data/shut", "/data/look"])
        );
    }
}
