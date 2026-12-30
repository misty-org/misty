#![cfg_attr(windows, allow(dead_code))]
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// A worktree's `.git` is a file of one line.
const MOST_GIT_FILE_BYTES: u64 = 16 * 1024;

pub struct ChosenFolder {
    pub real: PathBuf,
    pub is_folder: bool,
}

/// The main checkout of the repository a folder is a checkout of: the folder itself, or where its worktree comes from.
/// `None` when the folder isn't a checkout.
pub fn repository_folder(folder: &Path) -> Option<PathBuf> {
    let git = folder.join(".git");
    let about = fs::symlink_metadata(&git).ok()?;
    if about.is_dir() {
        return Some(folder.to_owned());
    }
    if !about.is_file() || about.len() > MOST_GIT_FILE_BYTES {
        return None;
    }
    let link = fs::read_to_string(&git).ok()?;
    let private = folder.join(link.trim().strip_prefix("gitdir:")?.trim());
    let common = fs::read_to_string(private.join("commondir"))
        .ok()
        .and_then(|common| fs::canonicalize(private.join(common.trim())).ok());
    Some(
        common
            .filter(|common| common.ends_with(".git"))
            .and_then(|common| common.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| folder.to_owned()),
    )
}

pub fn chosen_folder(path: &Path) -> io::Result<ChosenFolder> {
    let real = fs::canonicalize(path)?;
    let is_folder = real.is_dir();
    Ok(ChosenFolder { real, is_folder })
}
