//! What Codex may reach. Misty always starts it with its own rules, which count before a sandbox a
//! config file pins, in the person's settings or in the project. The engine crate fits them to the
//! mode and checks that Codex took them (`codex::args`).
use serde_json::{json, Value};

use super::codex_read_only;
use super::SendRequest;
use crate::engines::{folder_answers::closed_to_reading, kept_out};

const PROFILE: &str = "misty";

fn profile(req: &SendRequest) -> Value {
    let mut filesystem = serde_json::Map::new();
    let workspace = req.workspace.to_string_lossy();
    for dir in &req.additional_dirs {
        let dir = dir.trim();
        if !dir.is_empty() && dir != workspace {
            filesystem.insert(dir.to_string(), json!("write"));
        }
    }
    // The narrowest rule counts, so a folder that is only closed to changes isn't named inside one
    // that is closed to reading: that would open it.
    for (root, access) in &req.closed_folders {
        let left = if *access == misty_core::files::Access::Read {
            "deny"
        } else if closed_to_reading(&req.closed_folders, root) {
            continue;
        } else {
            "read"
        };
        filesystem.insert(root.to_string_lossy().into_owned(), json!(left));
    }
    for store in crate::engines::transcripts::chat_stores() {
        filesystem.insert(store.path.to_string_lossy().into_owned(), json!("deny"));
    }
    let places = kept_out::places();
    for place in &places {
        filesystem.insert(place.to_string_lossy().into_owned(), json!("deny"));
    }
    // The chat's own folder is in Misty's data.
    for own in kept_out::open_inside(req, &places) {
        filesystem.insert(own.to_string_lossy().into_owned(), json!("write"));
    }
    json!({ "extends": ":workspace", "filesystem": filesystem })
}

pub(in crate::engines) fn permission_profile(req: &SendRequest) -> Option<Value> {
    // These runs get a config of their own.
    if codex_read_only::requested(req) {
        return None;
    }
    let mut config = serde_json::Map::new();
    config.insert("default_permissions".into(), json!(PROFILE));
    config.insert(format!("permissions.{PROFILE}"), profile(req));
    Some(Value::Object(config))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_denies_every_chat_store_and_keeps_extra_folders_writable() {
        let _home = crate::config::support::HOME_ENV_LOCK.lock();
        let req = SendRequest {
            permission: Some("bypass".into()),
            additional_dirs: vec!["/data/shared".into(), "/work/space".into()],
            ..SendRequest::for_test("/work/space", "hi")
        };
        let profile = profile(&req);
        assert_eq!(profile["extends"], ":workspace");
        let filesystem = profile["filesystem"].as_object().unwrap();
        assert_eq!(filesystem["/data/shared"], "write");
        assert!(!filesystem.contains_key("/work/space"));
        for store in crate::engines::transcripts::chat_stores() {
            assert_eq!(filesystem[store.path.to_string_lossy().as_ref()], "deny");
        }
    }

    #[test]
    fn every_mode_starts_with_the_rules() {
        for mode in [
            Some("bypass"),
            Some("auto"),
            Some("plan"),
            Some("read-only"),
            None,
        ] {
            let req = SendRequest {
                permission: mode.map(str::to_owned),
                ..SendRequest::for_test("/work/space", "hi")
            };
            let config = permission_profile(&req).unwrap();
            assert_eq!(config["default_permissions"], PROFILE, "{mode:?}");
        }
    }

    #[test]
    fn a_chat_reaches_its_own_folder_in_misty_s_data_and_nothing_beside_it() {
        let places = kept_out::places();
        let chats = places
            .iter()
            .find(|place| place.ends_with("chats"))
            .unwrap();
        let own = chats.join("sess_1").to_string_lossy().into_owned();
        let profile = profile(&SendRequest::for_test(&own, "hi"));
        assert_eq!(profile["filesystem"][&own], "write");
        assert_eq!(profile["filesystem"][chats.to_str().unwrap()], "deny");
    }

    #[test]
    fn the_profile_keeps_codex_out_of_closed_folders() {
        use misty_core::files::Access;
        let req = SendRequest {
            permission: Some("bypass".into()),
            additional_dirs: vec!["/data".into()],
            closed_folders: vec![
                ("/data/shut".into(), Access::Read),
                ("/data/look".into(), Access::Write),
                ("/data/shut/look".into(), Access::Write),
            ],
            ..SendRequest::for_test("/work/space", "hi")
        };
        let profile = profile(&req);
        let filesystem = profile["filesystem"].as_object().unwrap();
        assert_eq!(filesystem["/data"], "write");
        assert_eq!(filesystem["/data/shut"], "deny");
        assert_eq!(filesystem["/data/look"], "read");
        assert!(!filesystem.contains_key("/data/shut/look"));
    }
}
