use serde_json::{json, Value};

use super::codex_read_only;
use super::SendRequest;

pub(super) fn sandbox_for(permission: Option<&str>) -> &'static str {
    match permission {
        Some(codex_read_only::PERMISSION | crate::engines::codex::READ_ONLY) => "read-only",
        _ => "workspace-write",
    }
}

pub(super) fn writable_roots(req: &SendRequest) -> Option<Value> {
    if sandbox_for(req.permission.as_deref()) != "workspace-write" {
        return None;
    }
    let workspace = req.workspace.to_string_lossy();
    let mut roots: Vec<&str> = Vec::new();
    for dir in &req.additional_dirs {
        let dir = dir.trim();
        if !dir.is_empty() && dir != workspace && !roots.contains(&dir) {
            roots.push(dir);
        }
    }
    (!roots.is_empty()).then(|| json!({ "sandbox_workspace_write.writable_roots": roots }))
}

const PROFILE: &str = "misty";

#[allow(
    clippy::disallowed_methods,
    reason = "reads the person's own Codex config to see whether it pins the older sandbox"
)]
fn sets_sandbox_mode(path: &std::path::Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(config) = text.parse::<toml::Table>() else {
        return true;
    };
    if config.contains_key("sandbox_mode") || config.contains_key("sandbox_workspace_write") {
        return true;
    }
    let Some(profile) = config.get("profile").and_then(toml::Value::as_str) else {
        return false;
    };
    config
        .get("profiles")
        .and_then(|profiles| profiles.get(profile))
        .and_then(toml::Value::as_table)
        .is_some_and(|profile| profile.contains_key("sandbox_mode"))
}

fn older_sandbox_pinned(req: &SendRequest) -> bool {
    [
        crate::engine_config::support::codex_home().join("config.toml"),
        req.workspace.join(".codex").join("config.toml"),
    ]
    .iter()
    .any(|path| sets_sandbox_mode(path))
}

fn profile(req: &SendRequest) -> Value {
    let mut filesystem = serde_json::Map::new();
    let workspace = req.workspace.to_string_lossy();
    for dir in &req.additional_dirs {
        let dir = dir.trim();
        if !dir.is_empty() && dir != workspace {
            filesystem.insert(dir.to_string(), json!("write"));
        }
    }
    for store in crate::engines::transcripts::chat_stores() {
        filesystem.insert(store.path.to_string_lossy().into_owned(), json!("deny"));
    }
    json!({ "extends": ":workspace", "filesystem": filesystem })
}

pub(super) fn permission_profile(req: &SendRequest) -> Option<Value> {
    if sandbox_for(req.permission.as_deref()) != "workspace-write" || older_sandbox_pinned(req) {
        return None;
    }
    let mut config = serde_json::Map::new();
    config.insert("default_permissions".into(), json!(PROFILE));
    config.insert(format!("permissions.{PROFILE}"), profile(req));
    Some(Value::Object(config))
}

#[cfg(test)]
mod tests {
    use super::super::approval_for;
    use super::*;

    #[test]
    fn sandbox_for_keeps_every_mode_inside_the_folder() {
        assert_eq!(sandbox_for(Some("bypass")), "workspace-write");
        assert_eq!(approval_for(Some("bypass")), "never");
        assert_eq!(sandbox_for(Some("manual")), "workspace-write");
        assert_eq!(approval_for(Some("manual")), "untrusted");
        assert_eq!(approval_for(Some("auto")), "never");
        assert_eq!(sandbox_for(Some("auto")), "workspace-write");
        assert_eq!(sandbox_for(Some("plan")), "workspace-write");
        assert_eq!(sandbox_for(None), "workspace-write");
        assert_eq!(sandbox_for(Some(codex_read_only::PERMISSION)), "read-only");
    }

    #[test]
    fn writable_roots_add_the_runs_extra_folders_once() {
        let mut req = SendRequest {
            permission: Some("bypass".into()),
            ..SendRequest::for_test("/work/space", "hi")
        };
        assert_eq!(writable_roots(&req), None);
        req.additional_dirs = vec![
            "/data/shared".into(),
            " ".into(),
            "/work/space".into(),
            "/data/shared".into(),
            "/data/other".into(),
        ];
        let expected = json!({
            "sandbox_workspace_write.writable_roots": ["/data/shared", "/data/other"]
        });
        for permission in ["bypass", "auto", "manual"] {
            req.permission = Some(permission.into());
            assert_eq!(writable_roots(&req), Some(expected.clone()), "{permission}");
        }
        req.permission = Some(codex_read_only::PERMISSION.into());
        assert_eq!(writable_roots(&req), None);
    }

    #[test]
    fn the_profile_denies_every_chat_store_and_keeps_extra_folders_writable() {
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
    fn a_pinned_older_sandbox_keeps_the_older_settings() {
        let dir = std::env::temp_dir().join(format!("misty-codex-pin-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "model = \"o3\"\n").unwrap();
        assert!(!sets_sandbox_mode(&path));
        std::fs::write(&path, "sandbox_mode = \"danger-full-access\"\n").unwrap();
        assert!(sets_sandbox_mode(&path));
        std::fs::write(
            &path,
            "profile = \"p\"\n[profiles.p]\nsandbox_mode = \"read-only\"\n",
        )
        .unwrap();
        assert!(sets_sandbox_mode(&path));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
