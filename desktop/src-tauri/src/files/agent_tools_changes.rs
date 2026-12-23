use std::path::Path;

use ::files::{
    disk::{fs_disk, place, walk},
    Access,
};
use serde_json::{json, Value};
use tauri::AppHandle;

use super::{all_failed, failure, path_list, text};
use crate::files::{
    agent_authorize::instructions_inside,
    agent_paths::{admit, admit_path, admit_whole},
    agent_trash::{move_to_trash_for_agent, Landed},
    display_name,
    entry::{entry_for, FinderTag},
    failed, gated,
};

fn agent_parent(path: &Path) -> Result<(::files::disk::CheckedDir, std::ffi::OsString), String> {
    gated::parent_for(path, Access::Write, walk::WalkFor::Agent)
        .map_err(|error| failed(path, error))
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

fn valid_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    let bad = name.is_empty()
        || name == "."
        || name == ".."
        || name.len() > 255
        || name.contains(['/', '\\', '\0']);
    if bad {
        return Err(format!(
            "{name:?} can't be a name: use one without slashes."
        ));
    }
    Ok(name)
}

fn crosses_drives(error: &std::io::Error) -> bool {
    #[cfg(unix)]
    let code = libc::EXDEV;
    #[cfg(windows)]
    let code = 17;
    #[cfg(not(any(unix, windows)))]
    let code = -1;
    error.raw_os_error() == Some(code)
}

pub(super) fn create_folder(input: &Value) -> Result<Value, String> {
    let path = admit(text(input, "path")?, Access::Write)?;
    let name = display_name(&path);
    valid_name(&name)?;
    let (folder, made) = agent_parent(&path)?;
    folder.create_dir(&made).map_err(|error| {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            format!("{name} is there already.")
        } else {
            failed(&path, error)
        }
    })?;
    let created = entry_for(&path).map_err(|error| failed(&path, error))?;
    Ok(json!({ "created": created }))
}

pub(super) fn rename(input: &Value) -> Result<Value, String> {
    let path = admit_whole(text(input, "path")?, Access::Write)?;
    let name = valid_name(text(input, "name")?)?;
    let folder = path
        .parent()
        .ok_or_else(|| format!("{} can't be renamed.", display_name(&path)))?;
    let target = admit_path(&folder.join(name), Access::Write)?;
    if target == path {
        return Ok(json!({ "renamed": { "from": shown(&path), "to": shown(&target) } }));
    }
    instructions_inside(&path, Some(&target))?;
    let (from_dir, from) = agent_parent(&path)?;
    let (to_dir, to) = agent_parent(&target)?;
    place::rename_new(&from_dir, &from, &to_dir, &to).map_err(|error| {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            format!("An item named {name} is there already.")
        } else {
            failed(&path, error)
        }
    })?;
    Ok(json!({ "renamed": { "from": shown(&path), "to": shown(&target) } }))
}

/// Copies an item, and answers with what was left out of it and why.
fn copy_item(source: &Path, target: &Path) -> std::io::Result<Vec<Value>> {
    let (folder, name) = gated::split(target)?;
    let done =
        walk::copy_tree_checked(source, folder, name, walk::WalkFor::Agent, &mut |_, _| true)?;
    Ok(done
        .skipped
        .iter()
        .take(LEFT_OUT_SHOWN)
        .map(|(path, why)| json!({ "path": shown(path), "why": why }))
        .collect())
}

/// How many of the items a copy left out are named.
const LEFT_OUT_SHOWN: usize = 20;

fn transfer_one(source: &str, folder: &Path, copy: bool) -> Result<Value, String> {
    let source = admit_whole(source, if copy { Access::Read } else { Access::Write })?;
    let name = display_name(&source);
    let target = admit_path(&folder.join(&name), Access::Write)?;
    if target == source {
        return Err(format!("{name} is in that folder already."));
    }
    if folder.starts_with(&source) {
        return Err(format!("{name} can't go inside itself."));
    }
    let taken = || format!("An item named {name} is in that folder already. Rename one first.");
    let mut left_out = Vec::new();
    if copy {
        left_out = copy_item(&source, &target).map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                taken()
            } else {
                failed(&source, error)
            }
        })?;
    } else {
        instructions_inside(&source, Some(&target))?;
        let (from_dir, from) = agent_parent(&source)?;
        let (to_dir, to) = agent_parent(&target)?;
        place::rename_new(&from_dir, &from, &to_dir, &to).map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                taken()
            } else if crosses_drives(&error) {
                format!(
                    "{name} is on another drive, and moving it there would mean deleting the \
original. Copy it instead."
                )
            } else {
                failed(&source, error)
            }
        })?;
    }
    let mut went = json!({ "from": shown(&source), "to": shown(&target) });
    if !left_out.is_empty() {
        went["leftOut"] = json!(left_out);
    }
    Ok(went)
}

pub(super) fn transfer(input: &Value, copy: bool) -> Result<Value, String> {
    let sources = path_list(input, "paths")?;
    let folder = admit(text(input, "to")?, Access::Write)?;
    if !fs_disk::is_dir(&folder) {
        return Err(format!("{} isn't a folder.", display_name(&folder)));
    }
    let (mut done, mut failures) = (Vec::new(), Vec::new());
    for source in &sources {
        match transfer_one(source, &folder, copy) {
            Ok(went) => done.push(went),
            Err(error) => failures.push(failure(source, error)),
        }
    }
    all_failed(&done, &failures)?;
    let mut result = json!({ "failed": failures });
    result[if copy { "copied" } else { "moved" }] = json!(done);
    Ok(result)
}

pub(super) fn trash(app: &AppHandle, input: &Value) -> Result<Value, String> {
    let paths = path_list(input, "paths")?;
    let (mut done, mut failures) = (Vec::new(), Vec::new());
    for asked in &paths {
        let moved = admit_whole(asked, Access::Write).and_then(|path| {
            instructions_inside(&path, None)?;
            // The Trash takes paths, so the folder the item is in is opened and checked first.
            agent_parent(&path)?;
            let landed = move_to_trash_for_agent(app, &path)?;
            Ok((path, landed))
        });
        match moved {
            Ok((path, landed)) => done.push(json!({
                "path": shown(&path),
                "to": match landed {
                    Landed::SystemTrash => "the system Trash",
                },
            })),
            Err(error) => failures.push(failure(asked, error)),
        }
    }
    all_failed(&done, &failures)?;
    Ok(json!({
        "trashed": done,
        "failed": failures,
        "note": "They went to the system Trash, where the person puts back or deletes them. Nothing was deleted.",
    }))
}

pub(super) fn tag(input: &Value) -> Result<Value, String> {
    if !cfg!(target_os = "macos") {
        return Err("Tags are Finder's, so they work only on a Mac.".into());
    }
    let paths = path_list(input, "paths")?;
    let tags = input["tags"]
        .as_array()
        .ok_or("Say which tags, as a list (an empty one clears them).")?
        .iter()
        .map(|tag| -> Result<FinderTag, String> {
            let name = tag["name"]
                .as_str()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .ok_or("Each tag needs a name.")?;
            Ok(FinderTag {
                name: name.to_owned(),
                color: tag["color"].as_u64().unwrap_or(0).min(7) as u8,
            })
        })
        .collect::<Result<Vec<FinderTag>, String>>()?;
    let (mut done, mut failures) = (Vec::new(), Vec::new());
    for asked in &paths {
        let tagged = admit(asked, Access::Write).and_then(|path| {
            crate::files::tags::write_tags(&path, &tags)
                .map(|()| shown(&path))
                .map_err(|error| failed(&path, error))
        });
        match tagged {
            Ok(path) => done.push(json!(path)),
            Err(error) => failures.push(failure(asked, error)),
        }
    }
    all_failed(&done, &failures)?;
    Ok(json!({ "tagged": done, "tags": tags, "failed": failures }))
}

pub(super) fn delete(input: &Value) -> Result<Value, String> {
    let paths = path_list(input, "paths")?;
    let (mut done, mut failures) = (Vec::new(), Vec::new());
    for asked in &paths {
        let gone = admit_whole(asked, Access::Write).and_then(|path| {
            instructions_inside(&path, None)?;
            walk::remove_tree_checked(&path, walk::WalkFor::Agent, &mut |_| true)
                .map_err(|error| failed(&path, error))?;
            Ok(shown(&path))
        });
        match gone {
            Ok(path) => done.push(json!(path)),
            Err(error) => failures.push(failure(asked, error)),
        }
    }
    all_failed(&done, &failures)?;
    Ok(json!({ "deleted": done, "failed": failures }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_have_no_folders_in_them() {
        assert_eq!(valid_name(" Notes ").unwrap(), "Notes");
        for bad in ["", ".", "..", "a/b", "a\\b"] {
            assert!(valid_name(bad).is_err(), "{bad:?}");
        }
        assert!(valid_name(&"x".repeat(256)).is_err());
    }
}
