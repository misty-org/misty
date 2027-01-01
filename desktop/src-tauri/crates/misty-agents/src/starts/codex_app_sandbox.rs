//! What Codex may reach. Misty always starts it with its own rules, which count before a sandbox a
//! config file pins, in the person's settings or in the project. The engine crate fits them to the
//! mode and checks that Codex took them (`codex::args`).

use crate::starts::folder_answers::closed_to_reading;
use crate::starts::kept_out;
use crate::starts::{codex_read_only, SendRequest};
use serde_json::{json, Value};

pub const PROFILE: &str = "misty";

pub fn profile(req: &SendRequest) -> Value {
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
    for store in crate::starts::transcripts::chat_stores() {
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

pub fn permission_profile(req: &SendRequest) -> Option<Value> {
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
#[path = "codex_app_sandbox_tests.rs"]
mod tests;
