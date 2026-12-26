use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

pub const SELF_UPDATE_EVENT: &str = "misty://self-update";
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const PROGRESS_STEP: u64 = 1 << 20;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SelfUpdateState {
    phase: &'static str,
    version: Option<String>,
    notes: Option<String>,
    date: Option<String>,
    received: u64,
    total: Option<u64>,
    error: Option<String>,
}

impl SelfUpdateState {
    const fn idle() -> Self {
        Self {
            phase: "idle",
            version: None,
            notes: None,
            date: None,
            received: 0,
            total: None,
            error: None,
        }
    }
}

struct Pending {
    update: Update,
    bytes: Vec<u8>,
}

static STATE: LazyLock<Mutex<SelfUpdateState>> =
    LazyLock::new(|| Mutex::new(SelfUpdateState::idle()));
static PENDING: LazyLock<Mutex<Option<Pending>>> = LazyLock::new(|| Mutex::new(None));
static FOUND: LazyLock<Mutex<Option<Update>>> = LazyLock::new(|| Mutex::new(None));
static BUSY: AtomicBool = AtomicBool::new(false);

fn lock<T>(held: &'static Mutex<T>) -> MutexGuard<'static, T> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn set(app: &AppHandle, change: impl FnOnce(&mut SelfUpdateState)) {
    let state = {
        let mut held = lock(&STATE);
        change(&mut held);
        held.clone()
    };
    let _ = app.emit(SELF_UPDATE_EVENT, state);
}

#[tauri::command]
pub fn app_self_update_state() -> SelfUpdateState {
    lock(&STATE).clone()
}

struct BusyGuard;
impl Drop for BusyGuard {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

async fn guarded(app: &AppHandle, work: impl std::future::Future<Output = Result<(), String>>) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let guard = BusyGuard;
    let done = work.await;
    drop(guard);
    if let Err(error) = done {
        set(app, |state| {
            state.phase = "failed";
            state.error = Some(error);
        });
    }
}

#[tauri::command]
pub async fn app_self_update_check(webview: tauri::Webview, app: AppHandle) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Updates are available only to Misty.".into());
    }
    if crate::app::lifecycle::is_hidden_bot_browser() {
        return Ok(());
    }
    if lock(&PENDING).is_some() {
        return Ok(());
    }
    guarded(&app, find(&app)).await;
    Ok(())
}

#[tauri::command]
pub async fn app_self_update_download(
    webview: tauri::Webview,
    app: AppHandle,
) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Updates are available only to Misty.".into());
    }
    if crate::app::lifecycle::is_hidden_bot_browser() {
        return Ok(());
    }
    if lock(&PENDING).is_some() {
        return Ok(());
    }
    guarded(&app, async {
        if lock(&FOUND).is_none() {
            find(&app).await?;
        }
        let found = lock(&FOUND).take();
        match found {
            Some(update) => download(&app, update).await,
            None => Ok(()),
        }
    })
    .await;
    Ok(())
}

async fn find(app: &AppHandle) -> Result<(), String> {
    set(app, |state| {
        *state = SelfUpdateState {
            phase: "checking",
            ..SelfUpdateState::idle()
        }
    });
    let updater = app
        .updater_builder()
        .timeout(CHECK_TIMEOUT)
        .build()
        .map_err(text)?;
    let Some(update) = updater.check().await.map_err(text)? else {
        *lock(&FOUND) = None;
        set(app, |state| state.phase = "current");
        return Ok(());
    };
    let date = update.raw_json["pub_date"].as_str().map(str::to_owned);
    set(app, |state| {
        state.phase = "available";
        state.version = Some(update.version.clone());
        state.notes = update.body.clone();
        state.date = date;
    });
    *lock(&FOUND) = Some(update);
    Ok(())
}

async fn download(app: &AppHandle, mut update: Update) -> Result<(), String> {
    set(app, |state| {
        state.phase = "downloading";
        state.received = 0;
        state.total = None;
    });
    update.timeout = Some(DOWNLOAD_TIMEOUT);
    let mut received = 0u64;
    let mut shown = 0u64;
    let bytes = update
        .download(
            |chunk, total| {
                received += chunk as u64;
                if received - shown >= PROGRESS_STEP || Some(received) == total {
                    shown = received;
                    set(app, |state| {
                        state.received = received;
                        state.total = total;
                    });
                }
            },
            || {},
        )
        .await;
    let bytes = match bytes {
        Ok(bytes) => bytes,
        Err(error) => {
            *lock(&FOUND) = Some(update);
            return Err(text(error));
        }
    };
    *lock(&PENDING) = Some(Pending { update, bytes });
    set(app, |state| state.phase = "ready");
    Ok(())
}

#[tauri::command]
pub fn app_self_update_install(webview: tauri::Webview, app: AppHandle) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the main workspace can restart Misty".into());
    }
    let Some(pending) = lock(&PENDING).take() else {
        return Err("There's no update ready yet.".into());
    };
    if let Err(error) = pending.update.install(&pending.bytes) {
        let error = text(error);
        *lock(&PENDING) = Some(pending);
        return Err(error);
    }
    app.request_restart();
    Ok(())
}
