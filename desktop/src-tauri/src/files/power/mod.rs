// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! Finder's power tools: a file's checksum, Make Alias, Rename Items (several at once), finding
//! duplicates in a folder and comparing two folders by what is in their files.
use std::{io::Read, path::Path};

use misty_core::files::disk::fs_files;
use sha2::{Digest, Sha256};

use super::transfer::TransferResult;
use super::undo::{record, Change};
use super::{display_name, failed, files_gate};

mod compare;
mod duplicates;
mod rename;
mod steps;

pub use compare::CompareRow;
#[cfg(test)]
pub use compare::CompareState;
pub use duplicates::DuplicateGroup;
#[cfg(test)]
pub use rename::At;
pub use rename::{RenamePreview, RenameRule};
#[cfg(test)]
pub use steps::{DateFrom, Dating, Letters, Numbering, Steps, Typed};

pub(crate) fn sha256_of(
    path: &Path,
    mut read: impl FnMut(u64) -> bool,
) -> Result<Option<String>, String> {
    let mut file = files_gate::open_read(path).map_err(|error| failed(path, error))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let count = file
            .read(&mut buffer)
            .map_err(|error| failed(path, error))?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
        if !read(count as u64) {
            return Ok(None);
        }
    }
    Ok(Some(hex::encode(hasher.finalize())))
}

fn alias_path(path: &Path) -> Result<std::path::PathBuf, String> {
    let dir = path
        .parent()
        .ok_or_else(|| failed(path, "an alias can't be made here"))?;
    let name = display_name(path);
    let mut number = 1u32;
    loop {
        let alias = if number == 1 {
            format!("{name} alias")
        } else {
            format!("{name} alias {number}")
        };
        let candidate = dir.join(alias);
        if !fs_files::exists(&candidate) {
            return Ok(candidate);
        }
        number += 1;
    }
}

pub(crate) fn find_duplicates(
    dir: &Path,
    op: &mut super::progress::Op,
) -> Result<Vec<DuplicateGroup>, String> {
    duplicates::find(dir, op)
}

pub(crate) fn compare_folders(
    left: &Path,
    right: &Path,
    op: &mut super::progress::Op,
) -> Result<Vec<CompareRow>, String> {
    compare::compare(left, right, op)
}

pub(crate) fn checksum(path: &Path) -> Result<String, String> {
    if files_gate::is_dir(path) {
        return Err(failed(path, "a folder has no checksum"));
    }
    if misty_core::files::disk::fs_files::symlink_metadata(path)
        .is_ok_and(|meta| misty_core::files::disk::placeholder(&meta))
    {
        return Err(failed(
            path,
            "it's only in the cloud, and its checksum would download it",
        ));
    }
    sha256_of(path, |_| true)?.ok_or_else(|| failed(path, "the checksum was stopped"))
}

pub(crate) fn make_link(window: &str, path: &Path) -> Result<String, String> {
    files_gate::stat(path).map_err(|error| failed(path, error))?;
    let link = alias_path(path)?;
    fs_files::symlink(path, &link).map_err(|error| failed(&link, error))?;
    record(window, "Make Alias", Change::Created(link.clone()));
    super::search::note_added(&link);
    Ok(link.display().to_string())
}

pub(crate) fn rename_preview(
    paths: &[std::path::PathBuf],
    rule: &RenameRule,
) -> Result<Vec<RenamePreview>, String> {
    let plans = rename::plan(paths, rule)?;
    Ok(plans.into_iter().map(|plan| plan.preview).collect())
}

pub(crate) fn rename_many(
    window: &str,
    paths: &[std::path::PathBuf],
    rule: &RenameRule,
) -> Result<TransferResult, String> {
    rename::rename_many(window, paths, rule)
}
