//! Local, workspace-owned Markdown memory (`<workspace-root>/.misty/memory/`).
//!
//! Strictly local and workspace-scoped:
//! - No global unified memory
//! - No server-side agent memory
//! - No implicit cross-workspace sharing
//! - Git-ignored by default via `.git/info/exclude`, with explicit user toggle to track in Git.

use std::path::{Component, Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use storage::store::Store;
use tauri::State;

use crate::app::runtime::MistyRuntime;
use crate::project::person_window;

pub const MEMORY_REL_DIR: &str = ".misty/memory";
pub const INDEX_FILE: &str = "INDEX.md";
const MAX_FILE_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceMemoryFile {
    pub name: String,
    pub relative_path: String,
    pub content: String,
    pub size_bytes: u64,
    pub modified_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceMemorySearchHit {
    pub file: String,
    pub title: String,
    pub snippet: String,
}

fn validate_rel_md_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 200 || trimmed.contains('\0') {
        return Err("Invalid workspace memory filename.".into());
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return Err("Workspace memory filename must be relative.".into());
    }
    for comp in path.components() {
        if !matches!(comp, Component::Normal(_)) {
            return Err("Workspace memory filename must not contain '..' or root components.".into());
        }
    }
    if path.extension().and_then(|e| e.to_str()) != Some("md") {
        return Err("Workspace memory files must use the .md extension.".into());
    }
    Ok(path.to_path_buf())
}

/// Resolves the canonical memory directory `<root>/.misty/memory` for a workspace folder.
/// For linked Git worktrees, resolves to the main repository common root when available so
/// worktrees of the same workspace share workspace memory without duplication.
pub fn resolve_memory_dir(workspace_folder: &Path) -> Result<PathBuf, String> {
    if !workspace_folder.is_dir() {
        return Err("Workspace folder does not exist.".into());
    }
    let root = std::fs::canonicalize(workspace_folder)
        .map_err(|e| format!("Couldn't resolve workspace folder: {e}"))?;
    let git_file = root.join(".git");
    if git_file.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&git_file) {
            if let Some(gitdir) = raw.trim().strip_prefix("gitdir:").map(str::trim) {
                let gitdir_path = Path::new(gitdir);
                let resolved_gitdir = if gitdir_path.is_absolute() {
                    gitdir_path.to_path_buf()
                } else {
                    root.join(gitdir_path)
                };
                // Linked worktree gitdir is `<main>/.git/worktrees/<name>`
                if let Some(main_git) = resolved_gitdir.parent().and_then(|p| p.parent()) {
                    if let Some(main_root) = main_git.parent() {
                        if main_root.is_dir() {
                            return Ok(main_root.join(MEMORY_REL_DIR));
                        }
                    }
                }
            }
        }
    }
    Ok(root.join(MEMORY_REL_DIR))
}

/// Manages `.git/info/exclude` so `.misty/memory/` stays git-ignored by default unless
/// the user explicitly toggles Git tracking on.
pub fn set_git_tracking(workspace_folder: &Path, track_in_git: bool) -> Result<bool, String> {
    let git_dir = workspace_folder.join(".git");
    if !git_dir.is_dir() {
        // Non-Git folder workspace: nothing to update in .git/info/exclude.
        return Ok(false);
    }
    let info_dir = git_dir.join("info");
    let exclude_path = info_dir.join("exclude");
    std::fs::create_dir_all(&info_dir).map_err(|e| e.to_string())?;
    let existing = std::fs::read_to_string(&exclude_path).unwrap_or_default();
    let rule = ".misty/memory/";
    let mut lines: Vec<String> = existing.lines().map(str::to_owned).collect();
    if track_in_git {
        lines.retain(|line| line.trim() != rule);
    } else if !lines.iter().any(|line| line.trim() == rule) {
        lines.push(rule.to_owned());
    }
    let next = if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    };
    std::fs::write(&exclude_path, next).map_err(|e| e.to_string())?;
    Ok(track_in_git)
}

fn collect_md_files(base: &Path, current: &Path, out: &mut Vec<WorkspaceMemoryFile>) {
    let Ok(entries) = std::fs::read_dir(current) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_md_files(base, &path, out);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.len() as usize > MAX_FILE_BYTES {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(rel) = path.strip_prefix(base) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&rel_str)
            .to_owned();
        let modified_at_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        out.push(WorkspaceMemoryFile {
            name,
            relative_path: rel_str,
            content,
            size_bytes: meta.len(),
            modified_at_ms,
        });
    }
}

pub fn list_memory_files(workspace_folder: &Path) -> Result<Vec<WorkspaceMemoryFile>, String> {
    let dir = resolve_memory_dir(workspace_folder)?;
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    collect_md_files(&dir, &dir, &mut files);
    files.sort_by(|a, b| {
        if a.relative_path == INDEX_FILE {
            std::cmp::Ordering::Less
        } else if b.relative_path == INDEX_FILE {
            std::cmp::Ordering::Greater
        } else {
            a.relative_path.cmp(&b.relative_path)
        }
    });
    Ok(files)
}

pub fn read_memory_file(workspace_folder: &Path, relative_path: &str) -> Result<WorkspaceMemoryFile, String> {
    let rel = validate_rel_md_path(relative_path)?;
    let dir = resolve_memory_dir(workspace_folder)?;
    let full = dir.join(&rel);
    let content = std::fs::read_to_string(&full)
        .map_err(|e| format!("Couldn't read workspace memory file `{relative_path}`: {e}"))?;
    let meta = std::fs::metadata(&full).map_err(|e| e.to_string())?;
    let modified_at_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    Ok(WorkspaceMemoryFile {
        name: full
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(relative_path)
            .to_owned(),
        relative_path: rel.to_string_lossy().replace('\\', "/"),
        content,
        size_bytes: meta.len(),
        modified_at_ms,
    })
}

pub fn write_memory_file(
    store: &Store,
    workspace_id: &str,
    workspace_folder: &Path,
    relative_path: &str,
    content: &str,
) -> Result<WorkspaceMemoryFile, String> {
    if content.len() > MAX_FILE_BYTES {
        return Err("Workspace memory file exceeds 256 KiB limit.".into());
    }
    let rel = validate_rel_md_path(relative_path)?;
    let dir = resolve_memory_dir(workspace_folder)?;
    let first_time = !dir.exists();
    let full = dir.join(&rel);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if first_time {
        // Git-ignored by default on initialization
        let _ = set_git_tracking(workspace_folder, false);
    }
    std::fs::write(&full, content).map_err(|e| e.to_string())?;

    let rel_norm = rel.to_string_lossy().replace('\\', "/");
    let title = content
        .lines()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().trim_start_matches('#').trim().to_owned())
        .unwrap_or_else(|| rel_norm.clone());
    if let Ok(conn) = store.connect() {
        let _ = conn.execute(
            "DELETE FROM workspace_memory_recall WHERE workspace_id = ?1 AND file = ?2",
            params![workspace_id, rel_norm],
        );
        let _ = conn.execute(
            "INSERT INTO workspace_memory_recall (text, title, workspace_id, file, stamp)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![content, title, workspace_id, rel_norm, chrono::Utc::now().to_rfc3339()],
        );
    }

    read_memory_file(workspace_folder, &rel_norm)
}

pub fn delete_memory_file(
    store: &Store,
    workspace_id: &str,
    workspace_folder: &Path,
    relative_path: &str,
) -> Result<(), String> {
    let rel = validate_rel_md_path(relative_path)?;
    let dir = resolve_memory_dir(workspace_folder)?;
    let full = dir.join(&rel);
    if full.exists() {
        std::fs::remove_file(&full).map_err(|e| e.to_string())?;
    }
    let rel_norm = rel.to_string_lossy().replace('\\', "/");
    if let Ok(conn) = store.connect() {
        let _ = conn.execute(
            "DELETE FROM workspace_memory_recall WHERE workspace_id = ?1 AND file = ?2",
            params![workspace_id, rel_norm],
        );
    }
    Ok(())
}

/// Strictly workspace-scoped FTS5 search over `<workspace-root>/.misty/memory/`.
/// Never returns hits from any other workspace.
pub fn search_workspace_memory(
    store: &Store,
    workspace_id: &str,
    query: &str,
    limit: i64,
) -> Result<Vec<WorkspaceMemorySearchHit>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let conn = store.connect().map_err(|e| e.to_string())?;
    let pattern = format!("%{}%", trimmed.to_lowercase());
    let mut stmt = conn
        .prepare(
            "SELECT file, title, substr(text, 1, 240)
             FROM workspace_memory_recall
             WHERE workspace_id = ?1 AND (lower(text) LIKE ?2 OR lower(title) LIKE ?2)
             LIMIT ?3",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![workspace_id, pattern, limit.clamp(1, 50)], |row| {
            Ok(WorkspaceMemorySearchHit {
                file: row.get(0)?,
                title: row.get(1)?,
                snippet: row.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn workspace_memory_list(workspace_folder: String) -> Result<Vec<WorkspaceMemoryFile>, String> {
    list_memory_files(Path::new(&workspace_folder))
}

#[tauri::command]
pub fn workspace_memory_read(
    workspace_folder: String,
    relative_path: String,
) -> Result<WorkspaceMemoryFile, String> {
    read_memory_file(Path::new(&workspace_folder), &relative_path)
}

#[tauri::command]
pub fn workspace_memory_write(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    workspace_id: String,
    workspace_folder: String,
    relative_path: String,
    content: String,
) -> Result<WorkspaceMemoryFile, String> {
    person_window(&webview)?;
    write_memory_file(
        &state.environment.store(),
        &workspace_id,
        Path::new(&workspace_folder),
        &relative_path,
        &content,
    )
}

#[tauri::command]
pub fn workspace_memory_delete(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    workspace_id: String,
    workspace_folder: String,
    relative_path: String,
) -> Result<(), String> {
    person_window(&webview)?;
    delete_memory_file(
        &state.environment.store(),
        &workspace_id,
        Path::new(&workspace_folder),
        &relative_path,
    )
}

#[tauri::command]
pub fn workspace_memory_search(
    state: State<'_, MistyRuntime>,
    workspace_id: String,
    query: String,
    limit: Option<i64>,
) -> Result<Vec<WorkspaceMemorySearchHit>, String> {
    search_workspace_memory(
        &state.environment.store(),
        &workspace_id,
        &query,
        limit.unwrap_or(20),
    )
}

#[tauri::command]
pub fn workspace_memory_set_git_tracking(
    webview: tauri::Webview,
    workspace_folder: String,
    track_in_git: bool,
) -> Result<bool, String> {
    person_window(&webview)?;
    set_git_tracking(Path::new(&workspace_folder), track_in_git)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_strict_workspace_isolation_and_git_exclude_default() {
        let scratch = std::env::temp_dir().join(format!("misty-wsmem-{}", uuid::Uuid::new_v4()));
        let ws_a = scratch.join("ws-a");
        let ws_b = scratch.join("ws-b");
        std::fs::create_dir_all(ws_a.join(".git")).unwrap();
        std::fs::create_dir_all(&ws_b).unwrap();
        let store = Store::at(scratch.join("misty.db"));

        // Path traversal rejected
        assert!(write_memory_file(&store, "ws-a", &ws_a, "../escape.md", "bad").is_err());

        write_memory_file(
            &store,
            "ws-a",
            &ws_a,
            "architecture.md",
            "# Architecture\nUses Rust EventSink",
        )
        .unwrap();
        write_memory_file(
            &store,
            "ws-b",
            &ws_b,
            "notes.md",
            "# Notes\nCompletely unrelated workspace",
        )
        .unwrap();

        // Git-ignored by default via .git/info/exclude
        let exclude = std::fs::read_to_string(ws_a.join(".git/info/exclude")).unwrap();
        assert!(exclude.contains(".misty/memory/"));

        // Toggling Git tracking removes the exclude entry
        set_git_tracking(&ws_a, true).unwrap();
        let exclude_after = std::fs::read_to_string(ws_a.join(".git/info/exclude")).unwrap();
        assert!(!exclude_after.contains(".misty/memory/"));

        // Search is strictly isolated per workspace — zero cross-workspace leakage
        let hits_a = search_workspace_memory(&store, "ws-a", "EventSink", 10).unwrap();
        assert_eq!(hits_a.len(), 1);
        let hits_b = search_workspace_memory(&store, "ws-b", "EventSink", 10).unwrap();
        assert!(hits_b.is_empty());

        let _ = std::fs::remove_dir_all(&scratch);
    }
}
