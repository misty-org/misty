use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use misty_core::files::fs;
use serde::Serialize;
use serde_json::Value;

use crate::agents::shared_folders::plain_path;

const MAX_SESSION_FILES: usize = 30;
const MAX_LINES_PER_FILE: usize = 40;
const MAX_FOLDERS: usize = 12;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFolder {
    pub path: String,
    pub name: String,
}

fn collect_jsonl(dir: &Path, depth: usize, out: &mut Vec<(SystemTime, PathBuf)>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            collect_jsonl(&path, depth - 1, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("jsonl") {
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            out.push((modified, path));
        }
    }
}

fn cwd_from_jsonl(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    for line in text.lines().take(MAX_LINES_PER_FILE) {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(cwd) = value.get("cwd").and_then(Value::as_str) {
            if !cwd.is_empty() {
                return Some(cwd.to_owned());
            }
        }
        if let Some(cwd) = value
            .get("payload")
            .and_then(|payload| payload.get("cwd"))
            .and_then(Value::as_str)
        {
            if !cwd.is_empty() {
                return Some(cwd.to_owned());
            }
        }
    }
    None
}

fn scan_jsonl_root(root: &Path, depth: usize, candidates: &mut Vec<String>) {
    let mut files = Vec::new();
    collect_jsonl(root, depth, &mut files);
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files.into_iter().take(MAX_SESSION_FILES) {
        if let Some(cwd) = cwd_from_jsonl(&path) {
            candidates.push(cwd);
        }
    }
}

fn scan_claude_json(path: &Path, candidates: &mut Vec<String>) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return;
    };
    let Some(projects) = value.get("projects").and_then(Value::as_object) else {
        return;
    };
    for key in projects.keys() {
        if !key.is_empty() {
            candidates.push(key.clone());
        }
    }
}

fn discover_recent_folders() -> Vec<RecentFolder> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let claude_dir = home.join(".claude");
    let codex_dir = home.join(".codex");
    misty_core::files::allow_engine_config_folder(&claude_dir);
    misty_core::files::allow_engine_config_file(&home, ".claude.json");
    misty_core::files::allow_engine_config_folder(&codex_dir);

    let mut candidates = Vec::new();
    scan_jsonl_root(&claude_dir.join("projects"), 3, &mut candidates);
    scan_jsonl_root(&codex_dir.join("sessions"), 4, &mut candidates);
    scan_claude_json(&home.join(".claude.json"), &mut candidates);

    let home_real = misty_core::files::looks::chosen_folder(&home)
        .ok()
        .map(|chosen| plain_path(&chosen.real));

    let mut seen = HashSet::new();
    let mut folders = Vec::new();
    for raw in candidates {
        let Ok(chosen) = misty_core::files::looks::chosen_folder(Path::new(&raw)) else {
            continue;
        };
        if !chosen.is_folder {
            continue;
        }
        let real = plain_path(&chosen.real);
        if home_real.as_ref() == Some(&real) {
            continue;
        }
        if !seen.insert(real.clone()) {
            continue;
        }
        let path = real.to_string_lossy().into_owned();
        let name = real
            .file_name()
            .map(|segment| segment.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.clone());
        folders.push(RecentFolder { path, name });
        if folders.len() >= MAX_FOLDERS {
            break;
        }
    }
    folders
}

#[tauri::command]
pub async fn agent_recent_folders(webview: tauri::Webview) -> Result<Vec<RecentFolder>, String> {
    crate::project::person_window(&webview)?;
    crate::files::blocking(|| Ok(discover_recent_folders())).await
}
