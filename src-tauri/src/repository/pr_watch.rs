use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use super::forge::repo_pr_list;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrWatchEntry {
    pub id: String,
    pub folder: String,
    pub pr_number: u64,
    pub thread_id: Option<String>,
    pub last_failed_checks: Vec<String>,
    pub last_review_comment_ids: Vec<String>,
    pub last_review_decision: Option<String>,
    pub created_at_ms: i64,
    pub last_polled_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrWatchWakeup {
    pub watch_id: String,
    pub folder: String,
    pub pr_number: u64,
    pub thread_id: Option<String>,
    pub kind: String, // "ci_failure" | "review_comment" | "changes_requested"
    pub summary: String,
    pub details: Vec<String>,
}

static WATCH_STORE: OnceLock<Mutex<Option<Vec<PrWatchEntry>>>> = OnceLock::new();

fn store_lock() -> &'static Mutex<Option<Vec<PrWatchEntry>>> {
    WATCH_STORE.get_or_init(|| Mutex::new(None))
}

fn watch_file_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|err| format!("Couldn't resolve app data directory: {err}"))?;
    Ok(dir.join("pr_watches.json"))
}

fn load_watches(app: &AppHandle) -> Result<Vec<PrWatchEntry>, String> {
    let mut guard = store_lock().lock().map_err(|_| "PR watch store busy.")?;
    if let Some(cached) = guard.as_ref() {
        return Ok(cached.clone());
    }
    let path = watch_file_path(app)?;
    let entries = if path.is_file() {
        let raw = std::fs::read_to_string(&path).unwrap_or_default();
        serde_json::from_str::<Vec<PrWatchEntry>>(&raw).unwrap_or_default()
    } else {
        Vec::new()
    };
    *guard = Some(entries.clone());
    Ok(entries)
}

fn save_watches(app: &AppHandle, entries: &[PrWatchEntry]) -> Result<(), String> {
    let path = watch_file_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("Couldn't create app data directory: {err}"))?;
    }
    let json = serde_json::to_string_pretty(entries)
        .map_err(|err| format!("Couldn't serialize PR watches: {err}"))?;
    std::fs::write(&path, json).map_err(|err| format!("Couldn't write PR watches: {err}"))?;
    if let Ok(mut guard) = store_lock().lock() {
        *guard = Some(entries.to_vec());
    }
    Ok(())
}

#[tauri::command]
pub async fn repo_pr_watch_list(app: AppHandle) -> Result<Vec<PrWatchEntry>, String> {
    load_watches(&app)
}

#[tauri::command]
pub async fn repo_pr_watch_add(
    app: AppHandle,
    folder: String,
    pr_number: u64,
    thread_id: Option<String>,
) -> Result<PrWatchEntry, String> {
    let mut entries = load_watches(&app)?;
    if let Some(existing) = entries
        .iter()
        .find(|entry| entry.folder == folder && entry.pr_number == pr_number)
    {
        return Ok(existing.clone());
    }

    let mut initial_failed = Vec::new();
    let mut initial_comments = Vec::new();
    let mut initial_decision = None;

    if let Ok(prs) = repo_pr_list(folder.clone(), None).await {
        if let Some(pr) = prs.into_iter().find(|item| item.number == pr_number) {
            initial_failed = pr
                .checks
                .iter()
                .filter(|c| c.status == "fail")
                .map(|c| c.name.clone())
                .collect();
            initial_comments = pr.review_comments.iter().map(|c| c.id.clone()).collect();
            initial_decision = pr.review_decision;
        }
    }

    let entry = PrWatchEntry {
        id: format!("prwatch-{}", uuid::Uuid::new_v4().simple()),
        folder,
        pr_number,
        thread_id,
        last_failed_checks: initial_failed,
        last_review_comment_ids: initial_comments,
        last_review_decision: initial_decision,
        created_at_ms: chrono::Utc::now().timestamp_millis(),
        last_polled_ms: Some(chrono::Utc::now().timestamp_millis()),
    };
    entries.push(entry.clone());
    save_watches(&app, &entries)?;
    Ok(entry)
}

#[tauri::command]
pub async fn repo_pr_watch_remove(app: AppHandle, id: String) -> Result<bool, String> {
    let mut entries = load_watches(&app)?;
    let before = entries.len();
    entries.retain(|entry| entry.id != id);
    let removed = entries.len() != before;
    if removed {
        save_watches(&app, &entries)?;
    }
    Ok(removed)
}

#[tauri::command]
pub async fn repo_pr_watch_poll(
    app: AppHandle,
    folder: Option<String>,
) -> Result<Vec<PrWatchWakeup>, String> {
    let mut entries = load_watches(&app)?;
    let target_folders: HashSet<String> = entries
        .iter()
        .filter(|e| folder.as_ref().is_none_or(|f| f == &e.folder))
        .map(|e| e.folder.clone())
        .collect();

    let mut prs_by_folder = std::collections::HashMap::new();
    for f in target_folders {
        if let Ok(prs) = repo_pr_list(f.clone(), None).await {
            prs_by_folder.insert(f, prs);
        }
    }

    let now_ms = chrono::Utc::now().timestamp_millis();
    let mut wakeups = Vec::new();
    let mut dirty = false;

    for entry in &mut entries {
        if let Some(filter_folder) = &folder {
            if &entry.folder != filter_folder {
                continue;
            }
        }
        let Some(prs) = prs_by_folder.get(&entry.folder) else {
            continue;
        };
        let Some(pr) = prs.iter().find(|p| p.number == entry.pr_number) else {
            continue;
        };

        let failed_now: Vec<String> = pr
            .checks
            .iter()
            .filter(|c| c.status == "fail")
            .map(|c| c.name.clone())
            .collect();
        let prev_failed: HashSet<&str> = entry.last_failed_checks.iter().map(String::as_str).collect();
        let new_failures: Vec<String> = failed_now
            .iter()
            .filter(|name| !prev_failed.contains(name.as_str()))
            .cloned()
            .collect();

        if !new_failures.is_empty() {
            wakeups.push(PrWatchWakeup {
                watch_id: entry.id.clone(),
                folder: entry.folder.clone(),
                pr_number: entry.pr_number,
                thread_id: entry.thread_id.clone(),
                kind: "ci_failure".to_owned(),
                summary: format!(
                    "PR #{} CI failed: {}",
                    entry.pr_number,
                    new_failures.join(", ")
                ),
                details: new_failures,
            });
        }

        let prev_comments: HashSet<&str> =
            entry.last_review_comment_ids.iter().map(String::as_str).collect();
        let new_comments: Vec<String> = pr
            .review_comments
            .iter()
            .filter(|c| !prev_comments.contains(c.id.as_str()))
            .map(|c| format!("{}: {}", c.author, c.body))
            .collect();

        if !new_comments.is_empty() {
            wakeups.push(PrWatchWakeup {
                watch_id: entry.id.clone(),
                folder: entry.folder.clone(),
                pr_number: entry.pr_number,
                thread_id: entry.thread_id.clone(),
                kind: "review_comment".to_owned(),
                summary: format!(
                    "PR #{} received {} new review comment{}",
                    entry.pr_number,
                    new_comments.len(),
                    if new_comments.len() == 1 { "" } else { "s" }
                ),
                details: new_comments,
            });
        }

        if pr.review_decision.as_deref() == Some("CHANGES_REQUESTED")
            && entry.last_review_decision.as_deref() != Some("CHANGES_REQUESTED")
        {
            wakeups.push(PrWatchWakeup {
                watch_id: entry.id.clone(),
                folder: entry.folder.clone(),
                pr_number: entry.pr_number,
                thread_id: entry.thread_id.clone(),
                kind: "changes_requested".to_owned(),
                summary: format!("Changes requested on PR #{}", entry.pr_number),
                details: Vec::new(),
            });
        }

        entry.last_failed_checks = failed_now;
        entry.last_review_comment_ids = pr.review_comments.iter().map(|c| c.id.clone()).collect();
        entry.last_review_decision = pr.review_decision.clone();
        entry.last_polled_ms = Some(now_ms);
        dirty = true;
    }

    if dirty {
        save_watches(&app, &entries)?;
    }
    for wakeup in &wakeups {
        let _ = app.emit("repo:pr-watch-wakeup", wakeup);
    }

    Ok(wakeups)
}
