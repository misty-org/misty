//! Making folders, and moving, copying, packing and unpacking what is there. Nothing here takes the
//! place of an item that has the name already.
use std::{
    io,
    path::{Path, PathBuf},
};

use serde_json::{json, Value};

use super::{
    all_failed, display_name, failed, failure, open::parent, optional, path_list, shown, text,
    Find, Want,
};
use crate::files::{
    agent_names::{instructions_inside, protected},
    archive::{free_name, pack, unpack_zip, Limits, Naming, Unpacker, Watch},
    disk::{gated, holds_closed, place, walk, CheckedDir, WalkFor},
    secrets::closed_to_agents,
    Access,
};

/// How many of the items a copy left out are named.
const LEFT_OUT_SHOWN: usize = 20;
const ENTRIES_MOST: usize = 100_000;
const BYTES_MOST: u64 = 8 << 30;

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

fn crosses_drives(error: &io::Error) -> bool {
    #[cfg(unix)]
    let code = libc::EXDEV;
    #[cfg(windows)]
    let code = 17;
    #[cfg(not(any(unix, windows)))]
    let code = -1;
    error.raw_os_error() == Some(code)
}

fn folder(path: &Path) -> Result<CheckedDir, String> {
    gated::dir(path, Access::Write, WalkFor::Agent).map_err(|error| failed(path, &error))
}

/// Makes a folder and those above it that aren't there. Says whether any was made.
pub fn make_folders(path: &Path) -> Result<bool, String> {
    let mut missing = Vec::new();
    let mut there = path;
    loop {
        match std::fs::symlink_metadata(there) {
            Ok(meta) if meta.is_dir() => break,
            Ok(_) => return Err(format!("{} isn't a folder.", display_name(there))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(failed(there, &error)),
        }
        let (above, name) = gated::split(there).map_err(|error| failed(path, &error))?;
        missing.push(name);
        there = above;
    }
    let error = |error: io::Error| failed(path, &error);
    let Some(first) = missing.last() else {
        return Ok(false);
    };
    let (mut at, _) = parent(&there.join(first), Access::Write)?;
    for name in missing.into_iter().rev() {
        match at.create_dir(name) {
            Err(why) if why.kind() != io::ErrorKind::AlreadyExists => return Err(error(why)),
            _ => at = at.child(name, Access::Write).map_err(error)?,
        }
    }
    Ok(true)
}

/// Whether an item may leave its place whole, to `target` or to the Trash.
pub fn may_leave(path: &Path, target: Option<&Path>) -> Result<(), String> {
    if let Some(why) = holds_closed(path) {
        return Err(format!("{}: {why}", display_name(path)));
    }
    instructions_inside(path, target)
}

/// Moves an item to a free name. An item that is there already stays as it is.
pub fn relocate(from: &Path, to: &Path) -> Result<(), String> {
    let (from_dir, from_name) = parent(from, Access::Write)?;
    let (to_dir, to_name) = parent(to, Access::Write)?;
    place::rename_new(&from_dir, &from_name, &to_dir, &to_name).map_err(|error| {
        let name = display_name(from);
        if error.kind() == io::ErrorKind::AlreadyExists {
            return taken(to);
        }
        if crosses_drives(&error) {
            return format!(
                "{name} is on another drive, and moving it there would mean deleting the \
original. Copy it instead."
            );
        }
        failed(from, &error)
    })
}

fn taken(to: &Path) -> String {
    format!(
        "Something is at {} already, and it stays as it is. Name a path that is free, with the \
item's own name at the end.",
        to.display()
    )
}

pub(super) fn create_folder(path: &Path) -> Result<Value, String> {
    valid_name(&display_name(path))?;
    let created = make_folders(path)?;
    Ok(json!({ "path": shown(path), "created": created }))
}

fn went(from: &Path, to: &Path) -> Value {
    json!({ "from": shown(from), "to": shown(to) })
}

pub(super) fn rename(input: &Value, find: Find<'_>) -> Result<Value, String> {
    let path = find(&Want::all_of(text(input, "path")?, Access::Write))?;
    let name = valid_name(text(input, "name")?)?;
    let folder = path
        .parent()
        .ok_or_else(|| format!("{} can't be renamed.", display_name(&path)))?;
    let named = folder.join(name);
    if named == path {
        return Ok(went(&path, &path));
    }
    let found = find(&Want::one(&named, Access::Write))?;
    // On a disk that ignores case, a name that differs only in that is the same item.
    let target = if found == path { named } else { found };
    may_leave(&path, Some(&target))?;
    relocate(&path, &target)?;
    Ok(went(&path, &target))
}

pub(super) fn move_one(input: &Value, find: Find<'_>) -> Result<Value, String> {
    let from = find(&Want::all_of(text(input, "from")?, Access::Write))?;
    let to = find(&Want::one(text(input, "to")?, Access::Write))?;
    if from == to {
        return Ok(went(&from, &to));
    }
    may_leave(&from, Some(&to))?;
    if let Some(folder) = to.parent().filter(|folder| !folder.starts_with(&from)) {
        make_folders(folder)?;
    }
    relocate(&from, &to)?;
    Ok(went(&from, &to))
}

fn copy_one(source: &str, folder: &Path, find: Find<'_>) -> Result<(PathBuf, Vec<Value>), String> {
    let source = find(&Want::all_of(source, Access::Read))?;
    let target = find(&Want::one(
        folder.join(display_name(&source)),
        Access::Write,
    ))?;
    if target == source {
        return Err(format!(
            "{} is in that folder already.",
            display_name(&source)
        ));
    }
    let (into, name) = gated::split(&target).map_err(|error| failed(&target, &error))?;
    let copied = walk::copy_tree_checked(&source, into, name, WalkFor::Agent, &mut |_, _| true)
        .map_err(|error| match error.kind() {
            io::ErrorKind::AlreadyExists => taken(&target),
            _ => failed(&source, &error),
        })?;
    let left_out = copied
        .skipped
        .iter()
        .take(LEFT_OUT_SHOWN)
        .map(|(path, why)| json!({ "path": shown(path), "why": why }))
        .collect();
    Ok((target, left_out))
}

pub(super) fn copy(input: &Value, find: Find<'_>) -> Result<Value, String> {
    let sources = path_list(input, "paths")?;
    let folder = find(&Want::one(text(input, "to")?, Access::Write))?;
    make_folders(&folder)?;
    let (mut copied, mut left_out, mut failures) = (Vec::new(), Vec::new(), Vec::new());
    for source in &sources {
        match copy_one(source, &folder, find) {
            Ok((made, left)) => {
                copied.push(json!(shown(&made)));
                left_out.extend(left);
            }
            Err(error) => failures.push(failure(source, error)),
        }
    }
    all_failed(&copied, &failures)?;
    let mut done = json!({ "copied": copied });
    for (key, items) in [("leftOut", left_out), ("failed", failures)] {
        if !items.is_empty() {
            done[key] = json!(items);
        }
    }
    Ok(done)
}

pub(super) fn zip(input: &Value, find: Find<'_>) -> Result<Value, String> {
    let sources = path_list(input, "paths")?
        .into_iter()
        .map(|path| find(&Want::all_of(path, Access::Read)))
        .collect::<Result<Vec<_>, String>>()?;
    let first = &sources[0];
    let asked = optional(input, "to");
    let target = match asked {
        Some(to) => {
            let target = find(&Want::one(to, Access::Write))?;
            if !display_name(&target).to_lowercase().ends_with(".zip") {
                return Err("The archive's name ends in .zip.".into());
            }
            target
        }
        None => {
            let folder = first
                .parent()
                .ok_or("That item has no folder to zip into.")?;
            let name = if sources.len() == 1 {
                format!("{}.zip", display_name(first))
            } else {
                "Archive.zip".to_owned()
            };
            find(&Want::one(folder.join(name), Access::Write))?
        }
    };
    if let Some(into) = target.parent() {
        make_folders(into)?;
    }
    let (into, name) = parent(&target, Access::Write)?;
    let name = name.to_string_lossy().into_owned();
    let naming = match asked {
        Some(_) => Naming::Exact(&name),
        None => Naming::KeepBoth(&name),
    };
    let (archive, tally) = pack(&sources, &into, naming, WalkFor::Agent, Watch::default())
        .map_err(|error| match error.kind() {
            io::ErrorKind::AlreadyExists => taken(&target),
            _ => failed(&target, &error),
        })?;
    Ok(json!({
        "archive": shown(&archive),
        "files": tally.files,
        "skipped": tally.skipped,
    }))
}

/// Secrets, and what tells agents how to work, are never an agent's to make.
fn never_made(path: &Path) -> Option<String> {
    protected(path).or_else(|| closed_to_agents(path).then(|| "secrets".to_owned()))
}

pub(super) fn extract(input: &Value, find: Find<'_>) -> Result<Value, String> {
    let archive = find(&Want::one(text(input, "path")?, Access::Read))?;
    let name = display_name(&archive);
    if !name.to_lowercase().ends_with(".zip") {
        return Err("Only zip archives can be unpacked here.".into());
    }
    let into = match optional(input, "to") {
        Some(to) => find(&Want::one(to, Access::Write))?,
        None => {
            let folder = archive
                .parent()
                .ok_or("That archive has no folder to unpack into.")?;
            let stem = name
                .get(..name.len() - 4)
                .filter(|stem| !stem.is_empty())
                .unwrap_or("Archive");
            find(&Want::one(free_name(folder, stem), Access::Write))?
        }
    };
    let file =
        gated::open_read_for(&archive, WalkFor::Agent).map_err(|error| failed(&archive, &error))?;
    make_folders(&into)?;
    let root = folder(&into)?;
    let limits = Limits {
        bytes: Limits::for_folder(&into).bytes.min(BYTES_MOST),
        entries: ENTRIES_MOST,
    };
    let mut unpacker = Unpacker::new(&root, limits).leaving_out(into.clone(), never_made);
    let unpacked = unpack_zip(file, &mut unpacker);
    let tally = std::mem::take(&mut unpacker.tally);
    let left_out = std::mem::take(&mut unpacker.left_out);
    unpacked.map_err(|error| failed(&archive, &error))?;
    let mut done = json!({
        "extractedTo": shown(&into),
        "files": tally.files,
        "skipped": tally.skipped,
    });
    if !left_out.is_empty() {
        // Secrets and files that tell agents how to work: the person unpacks those.
        done["leftOut"] = json!(left_out);
    }
    Ok(done)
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
