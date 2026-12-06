use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{LazyLock, Mutex};

use serde::Serialize;
use serde_json::Value;
use tauri::Emitter;

pub const TURNS_EVENT: &str = "project-turns";

const UNKNOWN: u8 = 0;
const UP: u8 = 1;
const DOWN: u8 = 2;
const OFFLINE: &str = "The Space's server isn't connected. An agent works in a Project only while it is, so send this again once it's back.";

static LINK: AtomicU8 = AtomicU8::new(UNKNOWN);

struct Turn {
    conversation: String,
    folder: PathBuf,
}

static TURNS: LazyLock<Mutex<HashMap<String, Turn>>> = LazyLock::new(Default::default);
static PAUSED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
static WAKES: LazyLock<Mutex<HashSet<i64>>> = LazyLock::new(Default::default);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Serialize, Clone)]
pub struct TurnsView {
    connected: bool,
    paused: Vec<String>,
}

fn view() -> TurnsView {
    let mut paused: Vec<String> = lock(&PAUSED).iter().cloned().collect();
    paused.sort();
    TurnsView { connected: LINK.load(Ordering::SeqCst) != DOWN, paused }
}

fn tell() {
    if let Some(app) = crate::server_api::app() {
        let _ = app.emit(TURNS_EVENT, view());
    }
}

fn in_project(account: &str, conversation: &str) -> bool {
    if conversation.is_empty() {
        return false;
    }
    crate::server_api::store()
        .and_then(|store| super::branches::chat_branch(&store, account, conversation))
        .is_some()
}

pub fn begin(account: &str, conversation: &str, run_id: &str, folder: &Path, agent_id: &str, agent: &Value) -> Result<(), String> {
    if !in_project(account, conversation) {
        return Ok(());
    }
    if LINK.load(Ordering::SeqCst) == DOWN {
        return Err(OFFLINE.into());
    }
    lock(&TURNS).insert(run_id.to_owned(), Turn { conversation: conversation.to_owned(), folder: folder.to_path_buf() });
    if lock(&PAUSED).remove(conversation) {
        tell();
    }
    let name = agent["name"].as_str().unwrap_or("").trim();
    super::live::agent_working(folder, agent_id, name);
    Ok(())
}

pub fn end(run_id: &str) {
    let Some(turn) = lock(&TURNS).remove(run_id) else { return };
    super::live::agent_resting(&turn.folder);
}

pub fn connection(up: bool) {
    let next = if up { UP } else { DOWN };
    if LINK.swap(next, Ordering::SeqCst) == next {
        return;
    }
    if up {
        super::live::reconnected();
    } else {
        let running: Vec<(String, String)> = lock(&TURNS).iter().map(|(run, turn)| (run.clone(), turn.conversation.clone())).collect();
        for (run, conversation) in running {
            if crate::engines::runs::cancel(&run) {
                lock(&PAUSED).insert(conversation);
            }
        }
    }
    tell();
}

#[tauri::command]
pub fn project_turns_state(webview: tauri::Webview) -> Result<TurnsView, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only Misty's own windows can do that.".into());
    }
    Ok(view())
}

#[tauri::command]
pub fn project_turn_dismiss(webview: tauri::Webview, conversation: String) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only Misty's own windows can do that.".into());
    }
    if lock(&PAUSED).remove(&conversation) {
        tell();
    }
    Ok(())
}

#[tauri::command]
pub fn project_wake_claim(webview: tauri::Webview, message_id: i64) -> Result<bool, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only Misty's own windows can do that.".into());
    }
    let mut claimed = lock(&WAKES);
    if claimed.len() > 4096 {
        claimed.clear();
    }
    Ok(claimed.insert(message_id))
}
