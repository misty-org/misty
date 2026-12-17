// Orca src/main/git/source-control/mutations/staging.ts and
// src/shared/git/status/git-status-conflict-entries.ts. MIT, see NOTICE.
// Copyright (c) 2026 Lovecast Inc.
use super::{clones::require_git, write_guard::CheckoutWrite};
use crate::project::{
    files::{workspace_save, MAX_READ_BYTES},
    workspace_folder,
};
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path};

#[cfg(test)]
mod tests;

const INVALID: &str = "Choose an unmerged file in this linked checkout.";
const UNSUPPORTED: &str = "Only regular UTF-8 text conflicts up to 1 MB can be resolved here.";
const STALE: &str = "This conflict changed. Review the latest version before continuing.";
const DIRTY: &str = "Save or discard open editor changes before resolving this file.";

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    kind: &'static str,
    revision: String,
    text: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Resolution {
    Save { content: String },
    MarkResolved,
    KeepFile,
    KeepDeletion,
}

fn read_text(root: &Path, path: &str) -> Result<Option<String>, String> {
    let mut file = root.to_path_buf();
    for part in path.split('/') {
        if part.is_empty()
            || matches!(part, "." | "..")
            || part.eq_ignore_ascii_case(".git")
            || part.contains([':', '\\', '\0', '\u{fffd}'])
        {
            return Err(INVALID.into());
        }
        file.push(part);
        match std::fs::symlink_metadata(&file) {
            Ok(stat) if stat.is_symlink() => return Err(INVALID.into()),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(INVALID.into()),
        }
    }
    let stat = match std::fs::symlink_metadata(&file) {
        Ok(stat) => stat,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(INVALID.into()),
    };
    if !stat.is_file() || file.canonicalize().ok().as_ref() != Some(&file) {
        return Err(INVALID.into());
    }
    if stat.len() > MAX_READ_BYTES as u64 || crate::project::files::is_image(&file) {
        return Err(UNSUPPORTED.into());
    }
    let mut text = String::new();
    ::files::fs::File::open(&file)
        .map_err(|_| INVALID)?
        .take((MAX_READ_BYTES + 1) as u64)
        .read_to_string(&mut text)
        .map_err(|_| UNSUPPORTED)?;
    if text.contains('\0') || text.len() > MAX_READ_BYTES {
        return Err(UNSUPPORTED.into());
    }
    Ok(Some(text))
}

fn inspect(root: &Path, path: &str) -> Result<Conflict, String> {
    // git2::Index::get_path unwraps the repo-relative conversion. Validate
    // every raw component before libgit2 can normalize or reject the path.
    if path.starts_with('-')
        || path.is_empty()
        || path.len() > 4096
        || Path::new(path).is_absolute()
        || path
            .split('/')
            .any(|part| matches!(part, "" | "." | "..") || part.eq_ignore_ascii_case(".git"))
        || path.contains(['\0', '\r', '\n', '\\', ':', '\u{fffd}'])
    {
        return Err(INVALID.into());
    }
    let repo = git2::Repository::open(root).map_err(|_| INVALID)?;
    if repo
        .workdir()
        .and_then(|p| p.canonicalize().ok())
        .as_deref()
        != Some(root)
    {
        return Err(INVALID.into());
    }
    // Ordinary checkouts must own their Git directory. Linked worktrees
    // also need a Git-admin backlink pointing at this exact checkout.
    let dotgit = root.join(".git");
    let meta = std::fs::symlink_metadata(&dotgit).map_err(|_| INVALID)?;
    let admin = repo.path().canonicalize().map_err(|_| INVALID)?;
    if meta.is_dir() {
        if admin != dotgit {
            return Err(INVALID.into());
        }
    } else if !meta.is_file()
        || !repo.is_worktree()
        || std::fs::read_to_string(admin.join("gitdir"))
            .ok()
            .and_then(|p| {
                admin
                    .join(p.trim_end_matches(['\r', '\n']))
                    .canonicalize()
                    .ok()
            })
            .as_ref()
            != Some(&dotgit)
    {
        return Err(INVALID.into());
    }
    if !std::fs::symlink_metadata(admin.join("index")).is_ok_and(|m| m.is_file()) {
        return Err(INVALID.into());
    }

    let index = repo.index().map_err(|_| INVALID)?;
    let mut stamp = blake3::Hasher::new();
    stamp
        .update(root.as_os_str().as_encoded_bytes())
        .update(b"\0")
        .update(path.as_bytes())
        .update(b"\0");
    let head = repo.head().map_err(|_| INVALID)?;
    stamp
        .update(head.name_bytes())
        .update(b"\0")
        .update(head.target().ok_or(INVALID)?.as_bytes());
    let mut mask = 0;
    for stage in 1..=3 {
        if let Some(entry) = index.get_path(Path::new(path), stage) {
            if entry.path != path.as_bytes() || !matches!(entry.mode, 0o100644 | 0o100755) {
                return Err(UNSUPPORTED.into());
            }
            stamp
                .update(&stage.to_le_bytes())
                .update(&entry.mode.to_le_bytes())
                .update(entry.id.as_bytes());
            mask |= 1 << (stage - 1);
        }
    }
    let kind = match mask {
        1 => "both_deleted",
        2 => "added_by_us",
        3 => "deleted_by_them",
        4 => "added_by_them",
        5 => "deleted_by_us",
        6 => "both_added",
        7 => "both_modified",
        _ => return Err(STALE.into()),
    };
    let text = read_text(root, path)?;
    if let Some(contents) = text.as_ref() {
        stamp.update(b"file\0").update(contents.as_bytes());
    } else {
        stamp.update(b"missing");
    }
    Ok(Conflict {
        kind,
        text,
        revision: stamp.finalize().to_hex().to_string(),
    })
}

fn has_markers(text: &str) -> bool {
    text.lines().any(|line| {
        line.starts_with("<<<<<<<")
            || line.starts_with(">>>>>>>")
            || line.starts_with("|||||||")
            || line.trim_end() == "======="
    })
}

// Match Orca's live exact-path check. Compare all three index entries and
// the saved bytes again after taking both the Git and editor write locks.
fn resolve(
    root: &Path,
    path: &str,
    expected: &str,
    resolution: Resolution,
    allowed: impl Fn() -> Result<(), String>,
) -> Result<Option<Conflict>, String> {
    let _write = CheckoutWrite::acquire(root)?;
    let _save = workspace_save::SAVES.lock().map_err(|_| DIRTY)?;
    allowed()?;
    let file = inspect(root, path)?;
    if file.revision != expected {
        return Err(STALE.into());
    }
    let delete_choice = matches!(file.kind, "deleted_by_us" | "deleted_by_them");
    if let Resolution::Save { content } = resolution {
        let original = file.text.as_deref().ok_or(STALE)?;
        if has_markers(&content) {
            return Err("Resolve all conflict markers before saving.".into());
        }
        allowed()?;
        workspace_save::save_existing_text(&root.join(path), original, &content)?;
        return inspect(root, path).map(Some);
    }
    let remove = match resolution {
        Resolution::KeepDeletion if file.text.is_none() || delete_choice => true,
        Resolution::KeepFile if delete_choice && file.text.is_some() => false,
        Resolution::MarkResolved if !delete_choice && file.text.is_some() => false,
        _ => return Err(STALE.into()),
    };
    if !remove && file.text.as_deref().is_some_and(has_markers) {
        return Err("Resolve and save all conflict markers before staging.".into());
    }
    let git = require_git()?;
    if !remove {
        // Don't run a custom clean filter installed by the repository.
        let filter = git
            .in_dir(root)
            .args([
                "--literal-pathspecs",
                "check-attr",
                "-z",
                "filter",
                "--",
                path,
            ])
            .run()
            .map_err(|_| UNSUPPORTED)?;
        if !matches!(
            filter.text().split('\0').nth(2),
            Some("unspecified" | "unset")
        ) {
            return Err("This path uses a custom Git filter. Resolve it in Git.".into());
        }
    }
    let command = git.in_dir(root).arg("--literal-pathspecs");
    let command = if remove {
        command.args(["rm", "--force", "--quiet"])
    } else {
        command.arg("add")
    };
    if inspect(root, path)?.revision != expected {
        return Err(STALE.into());
    }
    allowed()?;
    command
        .args(["--", path])
        .run()
        .map_err(|_| "Git couldn't stage this resolution. Refresh changes.")?;
    Ok(None)
}

#[tauri::command]
pub async fn repo_git_conflict<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    folder: String,
    path: String,
) -> Result<Conflict, String> {
    let root = workspace_folder(&webview, &account, &folder).await?;
    let target = root.clone();
    let read = tokio::task::spawn_blocking(move || inspect(&target, &path))
        .await
        .map_err(|_| INVALID)?;
    if workspace_folder(&webview, &account, &folder).await? != root {
        return Err(INVALID.into());
    }
    read
}

#[tauri::command]
pub async fn repo_git_resolve_conflict<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    folder: String,
    path: String,
    expected: String,
    resolution: Resolution,
) -> Result<Option<Conflict>, String> {
    use tauri::Manager;
    let root = workspace_folder(&webview, &account, &folder).await?;
    let label = webview.label().to_owned();
    let db = webview
        .app_handle()
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let target = root.clone();
    let owner = account.clone();
    let result = tokio::task::spawn_blocking(move || {
        resolve(&target, &path, &expected, resolution, || {
            if crate::agents::run_control::windows::account_of_window(&label).as_deref()
                != Some(owner.as_str())
                || target.canonicalize().ok().as_ref() != Some(&target)
                || !crate::engines::store::in_linked_project(
                    &db.connect().map_err(|_| INVALID)?,
                    &owner,
                    &target,
                )?
            {
                return Err(INVALID.into());
            }
            if workspace_save::dirty_count(None) > workspace_save::dirty_count(Some(&label)) {
                return Err(DIRTY.into());
            }
            Ok(())
        })
    })
    .await
    .map_err(|_| INVALID)?;
    if workspace_folder(&webview, &account, &folder).await? != root {
        return Err(INVALID.into());
    }
    result
}
