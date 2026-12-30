//! Filesystem snapshot & lent-folder inspection and restoration helpers for `turn_undo`.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use misty_core::storage::store::Store;
use rusqlite::params;
use tauri::AppHandle;

use crate::engines::store;
use crate::engines::thread_turns::{self, FileRecord, TurnRecord, BEFORE, TURN};

use super::{TurnUndoFilePreview, TurnUndoItemFailure};

struct LentWrite {
    path: String,
    replaced: Option<String>,
    at: i64,
}

pub(super) struct LentTarget {
    pub(super) path: PathBuf,
    pub(super) relative: String,
    pub(super) before_version: Option<i64>,
}

pub(super) fn has_git_segment(path: &Path) -> bool {
    path.components().any(|part| match part {
        Component::Normal(name) => name.to_string_lossy().eq_ignore_ascii_case(".git"),
        _ => true,
    })
}

/// Checks that no existing component from `root` down to `root.join(relative)` is a symlink.
pub(super) fn symlink_in_chain(root: &Path, relative: &Path) -> bool {
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(part) = component else {
            return true;
        };
        current.push(part);
        if let Ok(meta) = misty_core::files::fs::symlink_metadata(&current) {
            if meta.file_type().is_symlink() {
                return true;
            }
        }
    }
    false
}

pub(super) fn find_turn(dir: &Path, run_id: &str) -> Option<(u64, TurnRecord)> {
    let state = thread_turns::progress(dir);
    for n in (1..=state.last).rev() {
        let record: TurnRecord = thread_turns::read_json(&dir.join(n.to_string()).join(TURN));
        if record.n == n && record.run_id == run_id {
            return Some((n, record));
        }
    }
    None
}

pub(super) fn later_touched_paths(dir: &Path, after_n: u64, last: u64) -> HashSet<String> {
    let mut touched = HashSet::new();
    for n in (after_n + 1)..=last {
        let record: TurnRecord = thread_turns::read_json(&dir.join(n.to_string()).join(TURN));
        if record.n == n && record.reverted_at_ms.is_none() {
            for file in record.files {
                touched.insert(file.path);
            }
        }
    }
    touched
}

fn version_id(replaced: &Option<String>) -> Option<i64> {
    replaced.as_deref()?.strip_prefix("version:")?.parse().ok()
}

fn lent_roots(app: &AppHandle, db: &Store, account: &str, chat: &str) -> Vec<PathBuf> {
    let agent = crate::agents::lent_changes::agent_of_chat(db, account, chat);
    if agent.is_empty() {
        return Vec::new();
    }
    crate::agents::file_grants::listed(app, Some(&agent), true)
        .unwrap_or_default()
        .into_iter()
        .map(|grant| grant.root)
        .collect()
}

fn root_of<'a>(roots: &'a [PathBuf], path: &Path) -> Option<&'a PathBuf> {
    roots
        .iter()
        .filter(|root| store::within(path, root))
        .max_by_key(|root| root.as_os_str().len())
}

fn relative_to(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

pub(super) fn lent_targets_for_turn(
    app: &AppHandle,
    db: &Store,
    account: &str,
    chat: &str,
    record: &TurnRecord,
) -> Vec<LentTarget> {
    if record.started_ms <= 0 {
        return Vec::new();
    }
    let until = if record.ended_ms > 0 {
        record.ended_ms
    } else {
        i64::MAX
    };
    let roots = lent_roots(app, db, account, chat);
    if roots.is_empty() {
        return Vec::new();
    }
    let Ok(connection) = db.connect() else {
        return Vec::new();
    };
    let Ok(mut statement) = connection.prepare(
        "SELECT path, replaced, at FROM agent_file_audit
         WHERE chat_id = ?1 AND op IN ('files.write', 'files.edit') AND result = 'ok'
           AND content_hash IS NOT NULL
         ORDER BY at ASC, id ASC",
    ) else {
        return Vec::new();
    };
    let writes: Vec<LentWrite> = statement
        .query_map(params![chat], |row| {
            Ok(LentWrite {
                path: row.get(0)?,
                replaced: row.get(1)?,
                at: row.get(2)?,
            })
        })
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default();

    let mut order: Vec<String> = Vec::new();
    let mut by_path: HashMap<String, Vec<&LentWrite>> = HashMap::new();
    for write in &writes {
        if !by_path.contains_key(&write.path) {
            order.push(write.path.clone());
        }
        by_path.entry(write.path.clone()).or_default().push(write);
    }

    let mut targets = Vec::new();
    for path_text in order {
        let path = PathBuf::from(&path_text);
        let Some(root) = root_of(&roots, &path) else {
            continue;
        };
        let rows = &by_path[&path_text];
        let Some(first) = rows
            .iter()
            .position(|write| write.at >= record.started_ms && write.at <= until)
        else {
            continue;
        };
        targets.push(LentTarget {
            relative: relative_to(root, &path),
            before_version: version_id(&rows[first].replaced),
            path,
        });
    }
    targets
}

fn file_action(file: &FileRecord) -> &'static str {
    match (file.before, file.after) {
        (true, true) => "restore",
        (true, false) => "recreate",
        (false, true) => "delete",
        (false, false) => "restore",
    }
}

fn prune_empty_parents(root: &Path, removed_file: &Path) {
    let mut current = removed_file.parent();
    while let Some(dir) = current {
        if dir == root || !dir.starts_with(root) {
            break;
        }
        let empty = misty_core::files::fs::read_dir(dir)
            .ok()
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
        if !empty {
            break;
        }
        if misty_core::files::fs::remove_dir(dir).is_err() {
            break;
        }
        current = dir.parent();
    }
}

pub(super) fn preview_files(
    app: &AppHandle,
    db: &Store,
    account: &str,
    conversation_id: &str,
    dir: &Path,
    n: u64,
    last: u64,
    record: &TurnRecord,
) -> Vec<TurnUndoFilePreview> {
    let turn_dir = dir.join(n.to_string());
    let later = later_touched_paths(dir, n, last);
    let folder_path = PathBuf::from(&record.folder);
    let canonical_root = if !record.folder.is_empty()
        && misty_core::files::fs::is_dir(&folder_path)
        && store::is_linked(db, account, &folder_path).unwrap_or(false)
    {
        misty_core::files::fs::canonicalize(&folder_path).ok()
    } else {
        None
    };

    let mut files = Vec::new();
    for file in &record.files {
        let action = file_action(file);
        let later_turns_affected = later.contains(&file.path);
        let Some(rel) = thread_turns::plain(&file.path) else {
            files.push(TurnUndoFilePreview {
                path: file.path.clone(),
                relative: file.path.clone(),
                place: "chat",
                action,
                status: "skipped",
                reason: Some("This path can't be restored safely.".into()),
                later_turns_affected,
            });
            continue;
        };
        let full_path = folder_path.join(&rel).to_string_lossy().into_owned();
        if has_git_segment(&rel) {
            files.push(TurnUndoFilePreview {
                path: full_path,
                relative: file.path.clone(),
                place: "chat",
                action,
                status: "skipped",
                reason: Some("Git internals are never overwritten by turn undo.".into()),
                later_turns_affected,
            });
            continue;
        }
        let Some(root) = canonical_root.as_ref() else {
            files.push(TurnUndoFilePreview {
                path: full_path,
                relative: file.path.clone(),
                place: "chat",
                action,
                status: "skipped",
                reason: Some("This chat's folder is no longer available or linked.".into()),
                later_turns_affected,
            });
            continue;
        };
        if symlink_in_chain(root, &rel) {
            files.push(TurnUndoFilePreview {
                path: full_path,
                relative: file.path.clone(),
                place: "chat",
                action,
                status: "skipped",
                reason: Some("Symlink targets are skipped for safety.".into()),
                later_turns_affected,
            });
            continue;
        }
        if file.before && thread_turns::kept(&turn_dir, BEFORE, &file.path).is_none() {
            files.push(TurnUndoFilePreview {
                path: full_path,
                relative: file.path.clone(),
                place: "chat",
                action,
                status: "skipped",
                reason: Some("The pre-turn file copy is no longer kept on disk.".into()),
                later_turns_affected,
            });
            continue;
        }
        files.push(TurnUndoFilePreview {
            path: full_path,
            relative: file.path.clone(),
            place: "chat",
            action,
            status: "ready",
            reason: None,
            later_turns_affected,
        });
    }

    for lent in lent_targets_for_turn(app, db, account, conversation_id, record) {
        let (action, status, reason) = match lent.before_version {
            Some(version) => {
                if crate::files::versions::bytes_of(&lent.path, version).is_some() {
                    ("restore", "ready", None)
                } else {
                    (
                        "restore",
                        "skipped",
                        Some("The earlier version of this lent file is no longer kept.".into()),
                    )
                }
            }
            None => ("delete", "ready", None),
        };
        files.push(TurnUndoFilePreview {
            path: lent.path.to_string_lossy().into_owned(),
            relative: lent.relative,
            place: "lent",
            action,
            status,
            reason,
            later_turns_affected: false,
        });
    }
    files
}

pub(super) fn restore_turn_files(
    app: &AppHandle,
    db: &Store,
    account: &str,
    conversation_id: &str,
    turn_dir: &Path,
    record: &TurnRecord,
) -> (
    Vec<String>,
    Vec<TurnUndoItemFailure>,
    Vec<TurnUndoItemFailure>,
) {
    let mut restored_files: Vec<String> = Vec::new();
    let mut skipped_files: Vec<TurnUndoItemFailure> = Vec::new();
    let mut failed_files: Vec<TurnUndoItemFailure> = Vec::new();

    let folder_path = PathBuf::from(&record.folder);
    let canonical_root = if !record.folder.is_empty()
        && misty_core::files::fs::is_dir(&folder_path)
        && store::is_linked(db, account, &folder_path).unwrap_or(false)
    {
        misty_core::files::fs::canonicalize(&folder_path).ok()
    } else {
        None
    };

    for file in &record.files {
        let Some(rel) = thread_turns::plain(&file.path) else {
            skipped_files.push(TurnUndoItemFailure {
                path: file.path.clone(),
                reason: "This path can't be restored safely.".into(),
            });
            continue;
        };
        if has_git_segment(&rel) {
            skipped_files.push(TurnUndoItemFailure {
                path: file.path.clone(),
                reason: "Git internals are never overwritten by turn undo.".into(),
            });
            continue;
        }
        let Some(root) = canonical_root.as_ref() else {
            skipped_files.push(TurnUndoItemFailure {
                path: file.path.clone(),
                reason: "This chat's folder is no longer available or linked.".into(),
            });
            continue;
        };
        if symlink_in_chain(root, &rel) {
            skipped_files.push(TurnUndoItemFailure {
                path: file.path.clone(),
                reason: "Refused to follow a symlink.".into(),
            });
            continue;
        }
        let target = root.join(&rel);
        if file.before {
            let Some(bytes) = thread_turns::kept(turn_dir, BEFORE, &file.path) else {
                skipped_files.push(TurnUndoItemFailure {
                    path: file.path.clone(),
                    reason: "The pre-turn file copy is no longer kept on disk.".into(),
                });
                continue;
            };
            if let Some(parent) = target.parent() {
                if let Err(error) = misty_core::files::fs::create_dir_all(parent) {
                    failed_files.push(TurnUndoItemFailure {
                        path: file.path.clone(),
                        reason: error.to_string(),
                    });
                    continue;
                }
            }
            if symlink_in_chain(root, &rel) {
                skipped_files.push(TurnUndoItemFailure {
                    path: file.path.clone(),
                    reason: "Refused to follow a symlink.".into(),
                });
                continue;
            }
            match misty_core::files::fs::write(&target, &bytes) {
                Ok(()) => restored_files.push(file.path.clone()),
                Err(error) => failed_files.push(TurnUndoItemFailure {
                    path: file.path.clone(),
                    reason: error.to_string(),
                }),
            }
        } else if !misty_core::files::fs::exists(&target) {
            restored_files.push(file.path.clone());
        } else {
            match misty_core::files::fs::remove_file(&target) {
                Ok(()) => {
                    prune_empty_parents(root, &target);
                    restored_files.push(file.path.clone());
                }
                Err(error) => failed_files.push(TurnUndoItemFailure {
                    path: file.path.clone(),
                    reason: error.to_string(),
                }),
            }
        }
    }

    for lent in lent_targets_for_turn(app, db, account, conversation_id, record) {
        let display = lent.path.to_string_lossy().into_owned();
        if let Ok(meta) = misty_core::files::fs::symlink_metadata(&lent.path) {
            if meta.file_type().is_symlink() {
                skipped_files.push(TurnUndoItemFailure {
                    path: display,
                    reason: "Refused to follow a symlink.".into(),
                });
                continue;
            }
        }
        match lent.before_version {
            Some(version) => {
                let Some(bytes) = crate::files::versions::bytes_of(&lent.path, version) else {
                    skipped_files.push(TurnUndoItemFailure {
                        path: display,
                        reason: "The earlier version of this lent file is no longer kept.".into(),
                    });
                    continue;
                };
                if misty_core::files::fs::is_file(&lent.path)
                    && crate::files::versions::keep(&lent.path, "person").is_none()
                {
                    failed_files.push(TurnUndoItemFailure {
                        path: display,
                        reason: "Misty couldn't keep the current version before restoring.".into(),
                    });
                    continue;
                }
                match misty_core::files::fs::write(&lent.path, &bytes) {
                    Ok(()) => restored_files.push(display),
                    Err(error) => failed_files.push(TurnUndoItemFailure {
                        path: display,
                        reason: error.to_string(),
                    }),
                }
            }
            None => {
                if !misty_core::files::fs::exists(&lent.path) {
                    restored_files.push(display);
                    continue;
                }
                if misty_core::files::fs::is_file(&lent.path) {
                    let _ = crate::files::versions::keep(&lent.path, "person");
                }
                match misty_core::files::fs::remove_file(&lent.path) {
                    Ok(()) => restored_files.push(display),
                    Err(error) => failed_files.push(TurnUndoItemFailure {
                        path: display,
                        reason: error.to_string(),
                    }),
                }
            }
        }
    }

    (restored_files, skipped_files, failed_files)
}
