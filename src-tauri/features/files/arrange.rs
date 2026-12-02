// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Rearranging a folder after Spacedrive's organize, flatten and merge: each is first a plan the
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
    io::{self, Read},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use file_access::{
    disk::{fs_disk, place, walk::WalkFor, Attributes, CheckedDir, ItemKind},
    Access,
};
use serde::{Deserialize, Serialize};

use super::entry::{entry_for, FileEntry};
use super::listing::io_text;
use super::transfer::{How, Step, TransferJob, TransferResult};
use super::undo::{self, Change};
use super::{asked_path, failed, gated, person_window};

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
    while fs_disk::metadata(&at).is_err() {
        let Some(name) = at.file_name().map(|name| name.to_owned()) else {
            break;
        };
        missing.push(name);
        if !at.pop() {
            break;
        }
    }
    while let Some(name) = missing.pop() {
        let dir = CheckedDir::open(&at, Access::Write)?;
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
    let Ok(dir) = gated::dir(folder, Access::Read, WalkFor::Person) else {
        return false;
    };
    let Ok(items) = dir.read_dir() else {
        return false;
    };
    items
        .iter()
        .all(|item| item.kind == ItemKind::Dir && holds_no_files(&folder.join(&item.name)))
}

fn hash_of(path: &Path) -> io::Result<blake3::Hash> {
    let mut file = gated::open_read(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize())
}

pub(crate) fn same_bytes(original: &Path, copy: &Path) -> io::Result<bool> {
    let meta = gated::stat(original)?;
    if !meta.is_file() {
        return Ok(true);
    }
    if gated::stat(copy)?.len() != meta.len() {
        return Ok(false);
    }
    Ok(hash_of(original)? == hash_of(copy)?)
}

fn files_in(folder: &Path) -> io::Result<Vec<(PathBuf, OsString, u64, Option<SystemTime>)>> {
    let dir = gated::dir(folder, Access::Read, WalkFor::Person)?;
    Ok(dir
        .read_dir()?
        .into_iter()
        .filter(|item| matches!(item.kind, ItemKind::File | ItemKind::Link))
        .filter(|item| !item.name.to_string_lossy().starts_with('.'))
        .map(|item| (folder.join(&item.name), item.name, item.len, item.modified))
        .collect())
}

fn files_under(root: &Path) -> io::Result<Vec<(PathBuf, PathBuf, u64, Option<SystemTime>)>> {
    let mut found = Vec::new();
    let mut folders = vec![(root.to_path_buf(), PathBuf::new())];
    while let Some((folder, relative)) = folders.pop() {
        let dir = gated::dir(&folder, Access::Read, WalkFor::Person)?;
        for item in dir.read_dir()? {
            if item.name.to_string_lossy().starts_with('.') {
                continue;
            }
            let path = folder.join(&item.name);
            let inside = relative.join(&item.name);
            match item.kind {
                ItemKind::Dir => folders.push((path, inside)),
                ItemKind::File | ItemKind::Link => {
                    found.push((path, inside, item.len, item.modified))
                }
                ItemKind::Other => {}
            }
        }
    }
    Ok(found)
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

fn taken_at(path: &Path, name: &str) -> Option<i64> {
    sources::media::kind_of(name)?;
    let mut file = gated::open_read(path).ok()?;
    sources::media::read(name, &mut file)?.taken_at
}

pub(crate) fn organize_plan(dir: &Path, by: OrganizeBy, period: Period) -> io::Result<Plan> {
    let mut plan = Plan::default();
    for (path, name, _, modified) in files_in(dir)? {
        let shown = name.to_string_lossy().into_owned();
        let folder = match by {
            OrganizeBy::Taken => match taken_at(&path, &shown) {
                Some(ms) => dated(ms, period, false),
                None => match millis(modified) {
                    Some(ms) => dated(ms, period, true),
                    None => "Undated".into(),
                },
            },
            OrganizeBy::Modified => match millis(modified) {
                Some(ms) => dated(ms, period, true),
                None => "Undated".into(),
            },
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
    let top = gated::dir(dir, Access::Read, WalkFor::Person)?.read_dir()?;
    let mut taken: HashSet<String> = top
        .iter()
        .map(|item| item.name.to_string_lossy().to_lowercase())
        .collect();
    let folders: Vec<PathBuf> = top
        .iter()
        .filter(|item| item.kind == ItemKind::Dir && !item.name.to_string_lossy().starts_with('.'))
        .map(|item| dir.join(&item.name))
        .collect();
    let mut plan = Plan::default();
    for folder in &folders {
        for (path, _, _, _) in files_under(folder)? {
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

pub(crate) fn merge_plan(from: &Path, into: &Path, policy: MergePolicy) -> io::Result<Plan> {
    if into.starts_with(from) || from.starts_with(into) {
        return Err(io::Error::other(
            "A folder can't be merged into itself or a folder inside it.",
        ));
    }
    let mut plan = Plan::default();
    let mut taken: HashMap<PathBuf, HashSet<String>> = HashMap::new();
    for (path, relative, _, modified) in files_under(from)? {
        let parent = relative.parent().map(Path::to_path_buf).unwrap_or_default();
        let target_dir = into.join(&parent);
        let name = relative
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let existing = target_dir.join(&name);
        let there = fs_disk::symlink_metadata(&existing).ok();
        let mut chosen = name.clone();
        let mut replace = false;
        if let Some(there) = there {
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
                                && fs_disk::symlink_metadata(target_dir.join(candidate)).is_err()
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

fn steps_of(plan: &Plan) -> Result<Vec<Step>, String> {
    plan.moves
        .iter()
        .map(|planned| {
            let source = asked_path(&planned.from)?;
            let dir = asked_path(&planned.to)?;
            let size = gated::stat(&source).map(|meta| meta.len()).unwrap_or(0);
            let parent_exists = fs_disk::metadata(&dir).is_ok();
            let how = if parent_exists && super::transfer::same_volume(&source, &dir) {
                How::Rename
            } else if !parent_exists
                && dir
                    .parent()
                    .is_some_and(|up| super::transfer::same_volume(&source, up))
            {
                How::Rename
            } else {
                How::CopyThenRemove
            };
            Ok(Step {
                source,
                name: OsString::from(&planned.name),
                how,
                replace: planned.replace,
                size: if how == How::Rename { 0 } else { size },
                dir: Some(dir),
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub mode: Option<u32>,
    pub modified_ms: i64,
    pub hidden: bool,
}

fn kept_now(path: &Path) -> io::Result<Kept> {
    let meta = fs_disk::symlink_metadata(path)?;
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        Some(meta.permissions().mode() & 0o7777)
    };
    #[cfg(not(unix))]
    let mode = None;
    let hidden = entry_for(path).map(|entry| entry.hidden).unwrap_or(false)
        && !path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with('.'));
    Ok(Kept {
        mode,
        modified_ms: millis(meta.modified().ok()).unwrap_or(0),
        hidden,
    })
}

fn put(path: &Path, attributes: &Attributes) -> io::Result<()> {
    let (folder, name) = gated::parent(path, Access::Write)?;
    folder.set_attributes(&name, attributes)
}

pub(crate) fn set_modified(path: &Path, ms: i64) -> io::Result<()> {
    put(
        path,
        &Attributes {
            mode: None,
            modified: Some(UNIX_EPOCH + Duration::from_millis(ms.max(0) as u64)),
            hidden: None,
        },
    )
}

fn as_attributes(kept: &Kept) -> Attributes {
    Attributes {
        mode: kept.mode,
        modified: (kept.modified_ms > 0)
            .then(|| UNIX_EPOCH + Duration::from_millis(kept.modified_ms as u64)),
        hidden: Some(kept.hidden),
    }
}

pub(crate) fn put_back(path: &Path, kept: &Kept) -> Result<Kept, String> {
    let now = kept_now(path).map_err(|error| failed(path, io_text(&error)))?;
    put(path, &as_attributes(kept)).map_err(|error| failed(path, io_text(&error)))?;
    Ok(now)
}

pub(crate) fn set_attributes(
    window: &str,
    path: &Path,
    mode: Option<u32>,
    modified_ms: Option<i64>,
    hidden: Option<bool>,
) -> Result<FileEntry, String> {
    let before = kept_now(path).map_err(|error| failed(path, io_text(&error)))?;
    let change = Attributes {
        mode,
        modified: modified_ms
            .filter(|ms| *ms > 0)
            .map(|ms| UNIX_EPOCH + Duration::from_millis(ms as u64)),
        hidden,
    };
    put(path, &change).map_err(|error| failed(path, io_text(&error)))?;
    undo::record(
        window,
        "Change Attributes",
        Change::Attributes {
            path: path.to_path_buf(),
            before,
        },
    );
    super::search::note_added(path);
    entry_for(path).map_err(|error| failed(path, io_text(&error)))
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
