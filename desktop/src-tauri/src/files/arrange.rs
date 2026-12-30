// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Rearranging a folder by organizing, flattening or merging it: each is first a plan the
//! person reads (which file goes into which folder), then a `files.transfer` job of moves, so it
//! pauses, resumes, shows in Transfers and is undone like any move. Organize sorts a folder's files
//! into folders by when they were taken or changed, by kind or by extension; Flatten brings every
//! file in its folders up into it, keeping both names on a clash; Merge moves one folder's files into
//! another, skipping, replacing (the replaced file to the Trash first), keeping both or keeping the
//! newer. Folders a plan empties go to the Trash once nothing is left in them. Attribute changes (a
//! file's permissions, modified time and hidden flag) are undone the same way as moves.
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use misty_core::files::{
    disk::{
        fs_files, place,
        walk::{tree_size_checked, WalkFor},
        Attributes, ItemKind,
    },
    Access,
};
use serde::{Deserialize, Serialize};

use super::entry::{files_entry_for, is_package_name, FileEntry};
use super::listing::{io_text, is_os_junk};
use super::transfer::{How, Step, TransferJob, TransferResult};
use super::undo::{self, Change};
use super::{asked_path, failed, files_gate, person_window};

#[derive(Clone, Debug, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    pub from: String,
    pub to: String,
    pub name: String,
    #[serde(default)]
    pub replace: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub moves: Vec<Move>,
    pub skipped: Vec<String>,
    pub trash_after: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum OrganizeBy {
    Taken,
    Modified,
    Kind,
    Extension,
}

#[derive(Clone, Copy, Debug, Deserialize, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    Year,
    Month,
    Day,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, ts_rs::TS)]
#[serde(rename_all = "kebab-case")]
pub enum MergePolicy {
    Skip,
    Replace,
    KeepBoth,
    KeepNewer,
}

pub(crate) fn ensure_dir(path: &Path) -> io::Result<()> {
    let mut missing = Vec::new();
    let mut at = path.to_path_buf();
    while fs_files::metadata(&at).is_err() {
        let Some(name) = at.file_name().map(|name| name.to_owned()) else {
            break;
        };
        missing.push(name);
        if !at.pop() {
            break;
        }
    }
    while let Some(name) = missing.pop() {
        let dir = files_gate::dir(&at, Access::Write)?;
        match dir.create_dir(&name) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        at.push(name);
    }
    Ok(())
}

pub(crate) fn holds_no_files(folder: &Path) -> bool {
    let Ok(dir) = files_gate::dir(folder, Access::Read) else {
        return false;
    };
    let Ok(items) = dir.read_dir() else {
        return false;
    };
    items.iter().all(|item| match item.kind {
        ItemKind::Dir => holds_no_files(&folder.join(&item.name)),
        _ => is_os_junk(&item.name.to_string_lossy()),
    })
}

type Found<N> = (PathBuf, N, u64, Option<SystemTime>);

fn files_in(folder: &Path) -> io::Result<Vec<Found<OsString>>> {
    let dir = files_gate::dir(folder, Access::Read)?;
    Ok(dir
        .read_dir()?
        .into_iter()
        .filter(|item| matches!(item.kind, ItemKind::File | ItemKind::Link))
        .filter(|item| !item.name.to_string_lossy().starts_with('.'))
        .map(|item| (folder.join(&item.name), item.name, item.len, item.modified))
        .collect())
}

/// Every file in a folder and the folders in it, with a package counting as one file, and the hidden
/// items, which stay.
fn files_under(root: &Path) -> io::Result<(Vec<Found<PathBuf>>, Vec<String>)> {
    let (mut found, mut hidden) = (Vec::new(), Vec::new());
    let mut folders = vec![(root.to_path_buf(), PathBuf::new())];
    while let Some((folder, relative)) = folders.pop() {
        let dir = files_gate::dir(&folder, Access::Read)?;
        for item in dir.read_dir()? {
            if item.name.to_string_lossy().starts_with('.') {
                if !is_os_junk(&item.name.to_string_lossy()) {
                    hidden.push(folder.join(&item.name).display().to_string());
                }
                continue;
            }
            let path = folder.join(&item.name);
            let inside = relative.join(&item.name);
            match item.kind {
                // An app or a photo library is one item to the person, and works only whole.
                ItemKind::Dir if !is_package_name(&item.name.to_string_lossy()) => {
                    folders.push((path, inside))
                }
                ItemKind::Dir => found.push((path, inside, 0, item.modified)),
                ItemKind::File | ItemKind::Link => {
                    found.push((path, inside, item.len, item.modified))
                }
                ItemKind::Other => {}
            }
        }
    }
    Ok((found, hidden))
}

fn millis(time: Option<SystemTime>) -> Option<i64> {
    time.and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|since| since.as_millis() as i64)
}

fn dated(ms: i64, period: Period, local: bool) -> String {
    use chrono::{Datelike, TimeZone};
    let (year, month, day) = if local {
        match chrono::Local.timestamp_millis_opt(ms).single() {
            Some(at) => (at.year(), at.month(), at.day()),
            None => return "Undated".into(),
        }
    } else {
        match chrono::Utc.timestamp_millis_opt(ms).single() {
            Some(at) => (at.year(), at.month(), at.day()),
            None => return "Undated".into(),
        }
    };
    match period {
        Period::Year => format!("{year}"),
        Period::Month => format!("{year}-{month:02}"),
        Period::Day => format!("{year}-{month:02}-{day:02}"),
    }
}

fn kind_folder(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "heic" | "heif" | "tif" | "tiff" | "bmp"
        | "avif" | "svg" | "raw" | "dng" | "cr2" | "cr3" | "nef" | "arw" => "Pictures",
        "mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi" => "Videos",
        "mp3" | "m4a" | "aac" | "flac" | "wav" | "ogg" | "opus" | "aif" | "aiff" => "Audio",
        "pdf" | "doc" | "docx" | "pages" | "odt" | "rtf" | "txt" | "md" | "xls" | "xlsx"
        | "numbers" | "csv" | "ppt" | "pptx" | "key" => "Documents",
        "zip" | "tar" | "gz" | "tgz" | "7z" | "rar" | "dmg" | "iso" => "Archives",
        _ => "Other",
    }
}

/// What a picture, video or song says about itself. Nothing for another kind of file, or for one
/// that isn't downloaded, since reading it would fetch it.
pub(crate) fn media_of(path: &Path) -> io::Result<Option<misty_core::sources::media::Media>> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if misty_core::sources::media::kind_of(&name).is_none()
        || files_gate::online_only(&files_gate::stat(path)?)
    {
        return Ok(None);
    }
    Ok(misty_core::sources::media::read(
        &name,
        &mut files_gate::open_read(path)?,
    ))
}

pub(crate) fn organize_plan(dir: &Path, by: OrganizeBy, period: Period) -> io::Result<Plan> {
    let mut plan = Plan::default();
    for (path, name, _, modified) in files_in(dir)? {
        let shown = name.to_string_lossy().into_owned();
        let folder = match by {
            OrganizeBy::Taken | OrganizeBy::Modified => {
                let taken = matches!(by, OrganizeBy::Taken)
                    .then(|| media_of(&path).ok().flatten()?.taken_at)
                    .flatten();
                match taken.or_else(|| millis(modified)) {
                    Some(ms) => dated(ms, period, true),
                    None => "Undated".into(),
                }
            }
            OrganizeBy::Kind => kind_folder(&shown).to_owned(),
            OrganizeBy::Extension => shown
                .rsplit_once('.')
                .filter(|(stem, _)| !stem.is_empty())
                .map(|(_, ext)| ext.to_uppercase())
                .unwrap_or_else(|| "No extension".into()),
        };
        plan.moves.push(Move {
            from: path.display().to_string(),
            to: dir.join(folder).display().to_string(),
            name: shown,
            replace: false,
        });
    }
    Ok(plan)
}

pub(crate) fn flatten_plan(dir: &Path) -> io::Result<Plan> {
    let top = files_gate::dir(dir, Access::Read)?.read_dir()?;
    let mut taken: HashSet<String> = top
        .iter()
        .map(|item| item.name.to_string_lossy().to_lowercase())
        .collect();
    let folders: Vec<PathBuf> = top
        .iter()
        .filter(|item| {
            let name = item.name.to_string_lossy();
            item.kind == ItemKind::Dir && !name.starts_with('.') && !is_package_name(&name)
        })
        .map(|item| dir.join(&item.name))
        .collect();
    let mut plan = Plan::default();
    for folder in &folders {
        let (files, hidden) = files_under(folder)?;
        plan.skipped.extend(hidden);
        for (path, _, _, _) in files {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let free = std::iter::once(name.clone())
                .chain(place::keep_both_names(&name))
                .find(|candidate| !taken.contains(&candidate.to_lowercase()))
                .unwrap_or_else(|| name.clone());
            taken.insert(free.to_lowercase());
            plan.moves.push(Move {
                from: path.display().to_string(),
                to: dir.display().to_string(),
                name: free,
                replace: false,
            });
        }
        plan.trash_after.push(folder.display().to_string());
    }
    Ok(plan)
}

fn inside(outer: &Path, inner: &Path) -> io::Result<bool> {
    let (parent, name) = files_gate::parent(outer, Access::Read)?;
    Ok(place::sits_in(
        &files_gate::dir(inner, Access::Read)?,
        &parent,
        &name,
    ))
}

pub(crate) fn merge_plan(from: &Path, into: &Path, policy: MergePolicy) -> io::Result<Plan> {
    if into.starts_with(from)
        || from.starts_with(into)
        || inside(from, into)?
        || inside(into, from)?
    {
        return Err(io::Error::other(
            "A folder can't be merged into itself or a folder inside it.",
        ));
    }
    let mut plan = Plan::default();
    let mut taken: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    let (files, hidden) = files_under(from)?;
    plan.skipped.extend(hidden);
    for (path, relative, _, modified) in files {
        let parent = relative.parent().map(Path::to_path_buf).unwrap_or_default();
        let target_dir = into.join(&parent);
        let name = relative
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let existing = target_dir.join(&name);
        let there = fs_files::symlink_metadata(&existing).ok();
        let mut chosen = name.clone();
        let mut replace = false;
        if let Some(there) = there {
            // A file never takes the place of a folder, or the other way round. And when a package
            // was changed says little about what is inside it.
            let ours = fs_files::symlink_metadata(&path)?;
            let policy = match policy {
                MergePolicy::Replace | MergePolicy::KeepNewer
                    if ours.is_dir() != there.is_dir() =>
                {
                    MergePolicy::KeepBoth
                }
                MergePolicy::KeepNewer if ours.is_dir() => MergePolicy::KeepBoth,
                policy => policy,
            };
            match policy {
                MergePolicy::Skip => {
                    plan.skipped.push(path.display().to_string());
                    continue;
                }
                MergePolicy::Replace => replace = true,
                MergePolicy::KeepNewer => {
                    let ours = millis(modified).unwrap_or(0);
                    let theirs = millis(there.modified().ok()).unwrap_or(0);
                    if ours > theirs {
                        replace = true;
                    } else {
                        plan.skipped.push(path.display().to_string());
                        continue;
                    }
                }
                MergePolicy::KeepBoth => {
                    let used = taken.entry(target_dir.clone()).or_default();
                    chosen = place::keep_both_names(&name)
                        .find(|candidate| {
                            !used.contains(candidate)
                                && fs_files::symlink_metadata(target_dir.join(candidate)).is_err()
                        })
                        .unwrap_or(name.clone());
                }
            }
        }
        taken
            .entry(target_dir.clone())
            .or_default()
            .insert(chosen.clone());
        plan.moves.push(Move {
            from: path.display().to_string(),
            to: target_dir.display().to_string(),
            name: chosen,
            replace,
        });
    }
    plan.trash_after.push(from.display().to_string());
    Ok(plan)
}

pub(super) fn steps_of(plan: &Plan) -> Result<Vec<Step>, String> {
    plan.moves
        .iter()
        .map(|planned| {
            let source = asked_path(&planned.from)?;
            let dir = asked_path(&planned.to)?;
            let size = tree_size_checked(&source, WalkFor::Files, &|| false)
                .map(|(bytes, _)| bytes)
                .unwrap_or(0);
            let parent_exists = fs_files::metadata(&dir).is_ok();
            let same_volume = if parent_exists {
                super::transfer::same_volume(&source, &dir)
            } else {
                dir.parent()
                    .is_some_and(|up| super::transfer::same_volume(&source, up))
            };
            let how = if same_volume {
                How::Rename
            } else {
                How::CopyThenRemove
            };
            let identity = match how {
                How::Rename => misty_core::files::disk::settle::identity(&source, WalkFor::Files)
                    .ok()
                    .flatten(),
                _ => None,
            };
            Ok(Step {
                source,
                name: OsString::from(&planned.name),
                how,
                replace: planned.replace,
                size: if how == How::Rename { 0 } else { size },
                dir: Some(dir),
                identity,
            })
        })
        .collect()
}

#[tauri::command]
pub async fn files_arrange(
    webview: tauri::Webview,
    plan: Plan,
    title: String,
    dir: String,
    op_id: String,
) -> Result<TransferResult, String> {
    person_window(&webview)?;
    let dir = asked_path(&dir)?;
    let steps = steps_of(&plan)?;
    let trash_after = plan
        .trash_after
        .iter()
        .map(|folder| asked_path(folder))
        .collect::<Result<Vec<_>, _>>()?;
    let job = TransferJob::planned(webview.label(), title, dir, steps, trash_after);
    super::jobs::run_transfer(&op_id, job).await
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub mode: Option<u32>,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
}

fn kept_now(path: &Path) -> io::Result<Kept> {
    let meta = fs_files::symlink_metadata(path)?;
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        Some(meta.permissions().mode() & 0o7777)
    };
    #[cfg(not(unix))]
    let mode = None;
    let hidden = files_entry_for(path)
        .map(|entry| entry.hidden)
        .unwrap_or(false)
        && !path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with('.'));
    Ok(Kept {
        mode,
        modified: meta.modified().ok(),
        hidden,
    })
}

fn put(path: &Path, attributes: &Attributes) -> io::Result<()> {
    let (folder, name) = files_gate::parent(path, Access::Write)?;
    folder.set_attributes(&name, attributes)
}

/// Puts back what a change to an item's attributes changed, or says no when the item's attributes
/// aren't what that change left.
pub(crate) fn put_back(path: &Path, after: &Kept, before: &Kept) -> Result<bool, String> {
    let now = kept_now(path).map_err(|error| failed(path, io_text(&error)))?;
    if now != *after {
        return Ok(false);
    }
    let change = Attributes {
        mode: before.mode.filter(|_| before.mode != after.mode),
        modified: before
            .modified
            .filter(|_| before.modified != after.modified),
        hidden: (before.hidden != after.hidden).then_some(before.hidden),
    };
    put(path, &change).map_err(|error| failed(path, io_text(&error)))?;
    Ok(true)
}

pub(crate) fn set_modified(path: &Path, modified_ms: u64) -> io::Result<()> {
    put(
        path,
        &Attributes {
            modified: Some(UNIX_EPOCH + Duration::from_millis(modified_ms)),
            ..Attributes::default()
        },
    )
}

pub(crate) fn set_attributes(
    window: &str,
    path: &Path,
    mode: Option<u32>,
    modified_ms: Option<i64>,
    hidden: Option<bool>,
) -> Result<FileEntry, String> {
    let told = |error: io::Error| failed(path, io_text(&error));
    let before = kept_now(path).map_err(told)?;
    let change = Attributes {
        mode,
        modified: modified_ms
            .filter(|ms| *ms > 0)
            .map(|ms| UNIX_EPOCH + Duration::from_millis(ms as u64)),
        hidden,
    };
    let changed = put(path, &change);
    let after = kept_now(path).map_err(told)?;
    if after != before {
        undo::record(
            window,
            "Change Attributes",
            Change::Attributes {
                path: path.to_path_buf(),
                before,
                after,
            },
        );
    }
    changed.map_err(told)?;
    super::search::note_added(path);
    files_entry_for(path).map_err(told)
}

#[cfg(test)]
#[path = "arrange_tests.rs"]
mod arrange_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_name_their_folders() {
        assert_eq!(dated(1_719_837_005_000, Period::Year, false), "2024");
        assert_eq!(dated(1_719_837_005_000, Period::Month, false), "2024-07");
        assert_eq!(dated(1_719_837_005_000, Period::Day, false), "2024-07-01");
    }

    #[test]
    fn kinds_have_their_folders() {
        assert_eq!(kind_folder("IMG.HEIC"), "Pictures");
        assert_eq!(kind_folder("talk.m4a"), "Audio");
        assert_eq!(kind_folder("notes"), "Other");
    }
}
