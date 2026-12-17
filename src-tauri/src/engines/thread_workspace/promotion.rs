//! T3 Code ThreadWorkspaceService.promote, 3230a8a3 (MIT © 2026 T3 Tools Inc.).
//! A Personal project adopts the existing managed thread, never its directory
//! as a root grant. The host never uploads, links, moves or opens these files.
use super::*;
use crate::engines::chat_folder;
use ::files::fs;
use reqwest::Method;
use serde_json::json;

const MANAGED: &str = "Use a private thread with its own existing thread folder.";

pub(super) fn managed(
    db: &Store,
    key: &binding::Key,
    expected: &Snapshot,
    thread: &str,
) -> Result<(), String> {
    if expected.target != Target::Scratch || binding::read(db, key)? != *expected {
        return Err(MANAGED.into());
    }
    // Legacy side chats share their parent's directory, even when archived.
    // Their records have no provable account/Space owner. Refuse the whole set.
    let conn = db.connect().map_err(|_| CHANGED)?;
    let shared: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM chat_side_chats WHERE thread = ?1 OR parent = ?1)",
            [thread],
            |row| row.get(0),
        )
        .map_err(|_| CHANGED)?;
    if shared {
        return Err(MANAGED.into());
    }
    let folder = chat_folder::thread_folder(db, thread)?;
    let root = folder.parent().ok_or(MANAGED)?;
    if !fs::symlink_metadata(root)
        .map_err(|_| MANAGED)?
        .file_type()
        .is_dir()
        || !fs::symlink_metadata(&folder)
            .map_err(|_| MANAGED)?
            .file_type()
            .is_dir()
    {
        return Err(MANAGED.into());
    }
    let canonical = fs::canonicalize(&folder).map_err(|_| MANAGED)?;
    if canonical != fs::canonicalize(root).map_err(|_| MANAGED)?.join(thread) {
        return Err(MANAGED.into());
    }
    // Inspect only the immediate directory entries, including archived names.
    // Any alias to the candidate invalidates exclusive ownership of its cwd.
    for item in fs::read_dir(root).map_err(|_| MANAGED)? {
        let path = item.map_err(|_| MANAGED)?.path();
        if path != folder
            && fs::symlink_metadata(&path)
                .map_err(|_| MANAGED)?
                .file_type()
                .is_symlink()
            && fs::canonicalize(&path).map_err(|_| MANAGED)? == canonical
        {
            return Err(MANAGED.into());
        }
    }
    Ok(())
}

pub(super) async fn create(
    owner: &Owner,
    server: &crate::server_api::Server,
    name: &str,
) -> Result<String, String> {
    if name.is_empty()
        || name.trim() != name
        || name.chars().count() > 80
        || name.chars().any(char::is_control)
    {
        return Err("Choose a project name of up to 80 characters.".into());
    }
    let path = format!(
        "/spaces/{}/conversations/{}/agent-threads/{}/project",
        owner.space_id, owner.channel_id, owner.thread_id
    );
    let response: Value = server
        .json(
            Method::POST,
            &path,
            Some(json!({
                "agent_id":owner.agent_id,"name":name,"last_seq":owner.last_seq,
                "session_version":owner.session_version
            })),
        )
        .await
        .map_err(|err| {
            let lower = format!("{} {}", err.code, err.message).to_ascii_lowercase();
            if lower.contains("409") || lower.contains("busy") {
                "Wait for this thread to finish before creating a project.".to_owned()
            } else if lower.contains("403") || lower.contains("forbidden") {
                "You can only promote your own private thread.".to_owned()
            } else if lower.contains("400") {
                "Choose a project name of up to 80 characters.".to_owned()
            } else {
                CHANGED.to_owned()
            }
        })?;
    if response["space_id"] != owner.space_id || response["thread_id"] != owner.thread_id {
        return Err(CHANGED.into());
    }
    response["project_id"]
        .as_str()
        .filter(|id| app_windows::valid_key(id))
        .map(str::to_owned)
        .ok_or_else(|| CHANGED.to_owned())
}
