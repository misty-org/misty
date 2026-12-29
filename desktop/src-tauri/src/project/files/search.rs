// Search over a linked folder: lines of text, the overlay's index of every file, and the composer's
// `@` lookup.

use std::path::Path;

use serde::Serialize;

use misty_core::project::files::{Listing, MAX_SEARCH_RESULTS};
pub use misty_core::project::files::{
    ProjectSearchHit as SearchHit, ProjectSearchOptions as WorkspaceSearchOptions,
};
use misty_core::project::find::{find_files, FoundItem};

use super::super::{linked_path, person_window};
use super::{blocking, MAX_READ_BYTES};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileIndexEntry {
    pub rel: String,
    pub is_dir: bool,
}

fn contains_case_insensitive(line: &str, needle_lower: &str) -> bool {
    if line.is_ascii() && needle_lower.is_ascii() {
        line.as_bytes()
            .windows(needle_lower.len())
            .any(|window| window.eq_ignore_ascii_case(needle_lower.as_bytes()))
    } else {
        line.to_lowercase().contains(needle_lower)
    }
}

pub(crate) fn search_text_blocking(root: &Path, query: &str) -> Vec<SearchHit> {
    use std::io::BufRead;
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if hits.len() >= MAX_SEARCH_RESULTS {
            break;
        }
        let Ok(entries) = misty_core::files::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if hits.len() >= MAX_SEARCH_RESULTS {
                break;
            }
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || name == "node_modules" || name == "target" {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                stack.push(path);
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.len() > MAX_READ_BYTES as u64 * 4 {
                continue;
            }
            let Ok(file) = misty_core::files::fs::File::open(&path) else {
                continue;
            };
            for (index, line) in std::io::BufReader::new(file).lines().enumerate() {
                let Ok(line) = line else { break };
                if contains_case_insensitive(&line, &needle) {
                    hits.push(SearchHit {
                        path: path.to_string_lossy().to_string(),
                        column: None,
                        highlight: None,
                        line: index + 1,
                        text: line.trim().chars().take(200).collect(),
                    });
                    if hits.len() >= MAX_SEARCH_RESULTS {
                        break;
                    }
                }
            }
        }
    }
    hits
}

#[tauri::command]
pub async fn project_search_text<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    account: String,
    path: String,
    query: String,
    workspace_root: Option<String>,
    workspace_options: Option<WorkspaceSearchOptions>,
) -> Result<Vec<SearchHit>, String> {
    person_window(&webview)?;
    if let Some(workspace) = workspace_root {
        if path != workspace {
            return Err("Search within the active workspace.".into());
        }
        let root = crate::project::workspace_folder(&webview, &account, &workspace).await?;
        let hits = blocking(move || {
            misty_core::project::files::search_text(
                &root,
                &query,
                workspace_options.unwrap_or_default(),
                Listing::Workspace,
            )
        })
        .await?;
        // Searches can outlive the active view, Space or account.
        crate::project::workspace_folder(&webview, &account, &workspace).await?;
        return Ok(hits);
    }
    if workspace_options.is_some() {
        return Err("Choose a workspace to search.".into());
    }
    let root = linked_path(&app, &account, &path).await?;
    blocking(move || Ok(search_text_blocking(&root, &query))).await
}

#[cfg(test)]
pub(crate) fn file_index_blocking(root: &Path) -> Vec<FileIndexEntry> {
    index_entries(root, false)
}

fn index_entries(root: &Path, workspace: bool) -> Vec<FileIndexEntry> {
    let listing = if workspace {
        Listing::Workspace
    } else {
        Listing::Folder
    };
    misty_core::project::files::walk(root, listing)
        .into_iter()
        .map(|entry| FileIndexEntry {
            rel: entry.rel,
            is_dir: entry.is_dir,
        })
        .collect()
}

#[tauri::command]
pub async fn project_file_index<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    account: String,
    path: String,
    workspace_root: Option<String>,
) -> Result<Vec<FileIndexEntry>, String> {
    person_window(&webview)?;
    let root =
        super::workspace_path(&webview, &app, &account, &path, workspace_root.as_deref()).await?;
    blocking(move || Ok(index_entries(&root, workspace_root.is_some()))).await
}

#[tauri::command]
pub async fn project_find_files(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    account: String,
    folder: String,
    query: String,
) -> Result<Vec<FoundItem>, String> {
    person_window(&webview)?;
    let root = linked_path(&app, &account, &folder).await?;
    tokio::task::spawn_blocking(move || Ok(find_files(&root, &query)))
        .await
        .map_err(|error| error.to_string())?
}
