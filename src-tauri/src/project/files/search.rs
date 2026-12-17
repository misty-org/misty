// Search over a linked folder: lines of text, the overlay's index of every file, and the
// composer's `@` lookup.
//
// Adapted from desktop-cc-gui's files.rs (MIT, Copyright (c) 2026 zhukunpenglinyutong).

use std::path::Path;

use serde::Serialize;

#[path = "workspace_text.rs"]
mod workspace_text;
pub use workspace_text::WorkspaceSearchOptions;

use super::super::{linked_path, person_window};
use super::{blocking, MAX_READ_BYTES};

const MAX_SEARCH_RESULTS: usize = 200;
const MAX_INDEX_ENTRIES: usize = 20_000;
const HEAVY: [&str; 3] = [".git", "node_modules", "target"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub path: String,
    pub line: usize,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlight: Option<[usize; 2]>,
}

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
        let Ok(entries) = ::files::fs::read_dir(&dir) else {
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
            let Ok(file) = ::files::fs::File::open(&path) else {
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
            workspace_text::search(&root, &query, workspace_options.unwrap_or_default())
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
    let mut out = Vec::new();
    let walker = ignore::WalkBuilder::new(root)
        .hidden(true)
        .require_git(false)
        .follow_links(false)
        .filter_entry(move |entry| {
            if workspace
                && (!entry
                    .file_type()
                    .is_some_and(|kind| kind.is_dir() || kind.is_file())
                    || entry.file_name().to_str().is_none_or(|name| {
                        name.contains([':', '\\']) || name.eq_ignore_ascii_case(".git")
                    }))
            {
                return false;
            }
            !(entry.file_type().is_some_and(|kind| kind.is_dir())
                && (entry.file_name() == "node_modules" || entry.file_name() == "target"))
        })
        .build();
    for entry in walker.flatten() {
        let path = entry.path();
        if path == root {
            continue;
        }
        out.push(FileIndexEntry {
            rel: path
                .strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/"),
            is_dir: entry.file_type().is_some_and(|kind| kind.is_dir()),
        });
        if out.len() >= MAX_INDEX_ENTRIES {
            break;
        }
    }
    out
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    path: String,
    relative: String,
    is_dir: bool,
}

#[tauri::command]
pub async fn project_find_files(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    account: String,
    folder: String,
    query: String,
) -> Result<Vec<Found>, String> {
    person_window(&webview)?;
    let root = linked_path(&app, &account, &folder).await?;
    tokio::task::spawn_blocking(move || Ok(find_files(&root, &query, 40)))
        .await
        .map_err(|error| error.to_string())?
}

const WALK_LIMIT: usize = 20_000;

pub(crate) fn find_files(root: &std::path::Path, query: &str, limit: usize) -> Vec<Found> {
    let words: Vec<String> = query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|word| !word.is_empty())
        .collect();
    let mut found: Vec<(usize, Found)> = Vec::new();
    let mut queue = std::collections::VecDeque::from([root.to_path_buf()]);
    let mut seen = 0usize;
    while let Some(folder) = queue.pop_front() {
        let Ok(items) = ::files::fs::read_dir(&folder) else {
            continue;
        };
        for item in items.flatten() {
            seen += 1;
            if seen > WALK_LIMIT {
                queue.clear();
                break;
            }
            let name = item.file_name().to_string_lossy().to_string();
            let Ok(kind) = item.file_type() else { continue };
            if kind.is_symlink() {
                continue;
            }
            let is_dir = kind.is_dir();
            if is_dir && (HEAVY.contains(&name.as_str()) || name.starts_with('.')) {
                continue;
            }
            let path = item.path();
            let relative = path
                .strip_prefix(root)
                .map(|inside| inside.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| name.clone());
            if is_dir {
                queue.push_back(path.clone());
            }
            let lower = relative.to_lowercase();
            if !words.iter().all(|word| lower.contains(word.as_str())) {
                continue;
            }
            let name_lower = name.to_lowercase();
            let in_name = words
                .iter()
                .filter(|word| name_lower.contains(word.as_str()))
                .count();
            let rank = (words.len() - in_name) * 1000 + relative.len();
            found.push((
                rank,
                Found {
                    path: path.to_string_lossy().to_string(),
                    relative,
                    is_dir,
                },
            ));
        }
    }
    found.sort_by_key(|(rank, _)| *rank);
    found
        .into_iter()
        .take(limit)
        .map(|(_, item)| item)
        .collect()
}

#[cfg(test)]
mod find_tests {
    use super::find_files;

    #[test]
    fn finds_by_every_word_and_skips_heavy_folders() {
        let root = std::env::temp_dir().join(format!("misty-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src/app")).unwrap();
        std::fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        std::fs::write(root.join("src/app/main.ts"), "").unwrap();
        std::fs::write(root.join("node_modules/pkg/main.ts"), "").unwrap();
        std::fs::write(root.join("README.md"), "").unwrap();
        let found = find_files(&root, "app main", 10);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].relative, "src/app/main.ts");
        assert!(find_files(&root, "", 10).len() >= 4);
        let _ = std::fs::remove_dir_all(&root);
    }
}
