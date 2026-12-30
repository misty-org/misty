//! `files.history` says what agents changed at a path and which earlier versions there are, and
//! `files.restore` brings one back. The versions of a file in a chat's own folders were kept by
//! Misty's background program, in the same place as the app's.
use std::path::{Path, PathBuf};

use misty_core::files::{
    agent_files::{self, optional, text, Want},
    disk::{fs_disk, WalkFor},
    Access,
};
use serde_json::{json, Value};
use tauri::AppHandle;

use super::admit;
use crate::files::{agent_authorize as authorize, gated, listing::io_text, versions};

const CHANGES_MOST: usize = 50;

/// Notes what a write changed, beside the row that says it was allowed.
pub(super) fn note(done: &Value) -> Result<(), String> {
    let Some(caller) = authorize::caller() else {
        return Ok(());
    };
    let path = PathBuf::from(text(done, "path")?);
    let replaced = done["earlierVersion"]
        .as_i64()
        .map(|version| format!("version:{version}"));
    authorize::record(
        &caller,
        &authorize::Entry {
            grant: None,
            op: &caller.op,
            path: &path,
            result: "ok",
            reason: None,
            content_hash: done["sha256"].as_str(),
            replaced: replaced.as_deref(),
            bytes: done["bytes"].as_u64(),
        },
    )
}

pub(super) fn history(input: &Value) -> Result<Value, String> {
    let path = admit(&Want::one(text(input, "path")?, Access::Read))?;
    Ok(json!({
        "path": path.display().to_string(),
        "changes": authorize::changes_at(&path, CHANGES_MOST)?,
        "versions": versions::list(&path),
    }))
}

/// What to bring back, as `files.history` lists it.
#[derive(Debug, PartialEq)]
pub(super) enum Earlier<'a> {
    Version(i64),
    Replaced(&'a str),
}

pub(super) fn earlier(input: &Value) -> Result<Earlier<'_>, String> {
    if let Some(version) = input["version"].as_i64() {
        return Ok(Earlier::Version(version));
    }
    optional(input, "replaced")
        .map(Earlier::Replaced)
        .ok_or_else(|| {
            "Say which version, or what was replaced, as files_history lists them.".into()
        })
}

pub(super) fn restore(app: &AppHandle, input: &Value) -> Result<Value, String> {
    let path = admit(&Want::one(text(input, "path")?, Access::Write))?;
    match kept(&path, input)? {
        Kept::AsVersion(version) => bring_back(&path, version),
        Kept::InTrash(id) => from_the_trash(app, &path, &id),
    }
}

/// Where the bytes to bring back are.
#[derive(Debug, PartialEq)]
pub(super) enum Kept {
    AsVersion(i64),
    InTrash(String),
}

pub(super) fn kept(path: &Path, input: &Value) -> Result<Kept, String> {
    let replaced = match earlier(input)? {
        Earlier::Version(version) => return Ok(Kept::AsVersion(version)),
        Earlier::Replaced(replaced) => replaced,
    };
    let known = authorize::changes_at(path, 200)?
        .into_iter()
        .any(|change| change.replaced.as_deref() == Some(replaced));
    if !known {
        return Err("That isn't a change files_history lists for this path.".into());
    }
    let version = replaced
        .strip_prefix("version:")
        .and_then(|id| id.parse().ok());
    Ok(version.map_or_else(|| Kept::InTrash(replaced.into()), Kept::AsVersion))
}

/// Puts a version back, and keeps the file as it is now first.
pub(super) fn bring_back(path: &Path, version: i64) -> Result<Value, String> {
    misty_core::files::versions::restore_for(
        path,
        version,
        "agent",
        WalkFor::Agent,
        &gated::held_name(),
    )
    .map_err(|error| io_text(&error))?;
    Ok(json!({ "restored": [path.display().to_string()], "keptAsVersion": true }))
}

/// What a change replaced is in the Trash when it was too large to keep as a version.
fn from_the_trash(app: &AppHandle, path: &Path, replaced: &str) -> Result<Value, String> {
    // The Trash takes paths, so the folder the item is in is opened and checked first.
    gated::parent_for(path, Access::Write, WalkFor::Agent).map_err(|error| io_text(&error))?;
    crate::files::trash::attach(app);
    let mut set_aside = None;
    if fs_disk::symlink_metadata(path).is_ok() {
        set_aside = Some(crate::files::trash::trash_path(path)?.id);
    }
    let back = crate::files::trash::put_back(replaced)?;
    if let Some(caller) = authorize::caller() {
        // A row with a hash is one that history lists, also when the file is too large for one.
        let now = agent_files::run(
            "files.stat",
            &json!({ "path": back }),
            &|want| Ok(want.path.clone()),
            false,
        )
        .unwrap_or_default();
        authorize::record(
            &caller,
            &authorize::Entry {
                grant: None,
                op: "files.restore",
                path: &back,
                result: "ok",
                reason: None,
                content_hash: Some(now["sha256"].as_str().unwrap_or("")),
                replaced: set_aside.as_deref(),
                bytes: now["size"].as_u64(),
            },
        )?;
    }
    Ok(json!({ "restored": [back.display().to_string()], "setAsideToTrash": set_aside.is_some() }))
}
