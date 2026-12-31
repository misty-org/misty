use std::borrow::Cow;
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
pub async fn app_self_update_check(
    webview: tauri::Webview,
    app: AppHandle,
    force: Option<bool>,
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
    let force_check = force.unwrap_or(false);
    guarded(&app, find(&app, force_check)).await;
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
            find(&app, true).await?;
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

async fn find(app: &AppHandle, force: bool) -> Result<(), String> {
    let policy = misty_core::protocol::update_policy::HostUpdatePolicy::load();
    let now = chrono::Utc::now();
    if let Some(reason) = policy.should_skip_check(now, env!("CARGO_PKG_VERSION"), force) {
        misty_core::protocol::update_policy::HostUpdateStatus {
            last_checked_at: Some(now.to_rfc3339()),
            available_version: None,
            status: reason.to_owned(),
            error: None,
        }
        .save();
        set(app, |state| {
            state.phase = if reason == "pinned_current" {
                "current"
            } else {
                "idle"
            };
            state.error = None;
        });
        return Ok(());
    }

    set(app, |state| {
        *state = SelfUpdateState {
            phase: "checking",
            ..SelfUpdateState::idle()
        }
    });
    let mut builder = app.updater_builder().timeout(CHECK_TIMEOUT);
    if let Ok(endpoint) = reqwest::Url::parse(&policy.manifest_url()) {
        builder = builder.endpoints(vec![endpoint]).map_err(text)?;
    }
    if let Ok(builder_with_header) = builder.header("X-Misty-Release-Channel", &policy.channel) {
        builder = builder_with_header;
    } else {
        builder = app.updater_builder().timeout(CHECK_TIMEOUT);
    }
    let updater = builder.build().map_err(text)?;
    let check_result = updater.check().await;
    let update = match check_result {
        Ok(Some(update)) => update,
        Ok(None) => {
            *lock(&FOUND) = None;
            misty_core::protocol::update_policy::HostUpdateStatus {
                last_checked_at: Some(chrono::Utc::now().to_rfc3339()),
                available_version: None,
                status: "current".to_owned(),
                error: None,
            }
            .save();
            set(app, |state| state.phase = "current");
            return Ok(());
        }
        Err(err) => {
            let msg = text(err);
            misty_core::protocol::update_policy::HostUpdateStatus {
                last_checked_at: Some(chrono::Utc::now().to_rfc3339()),
                available_version: None,
                status: "error".to_owned(),
                error: Some(msg.clone()),
            }
            .save();
            return Err(msg);
        }
    };

    if !policy.allows_target_version(&update.version) {
        *lock(&FOUND) = None;
        misty_core::protocol::update_policy::HostUpdateStatus {
            last_checked_at: Some(chrono::Utc::now().to_rfc3339()),
            available_version: Some(update.version.clone()),
            status: "pinned_mismatch".to_owned(),
            error: None,
        }
        .save();
        set(app, |state| state.phase = "current");
        return Ok(());
    }

    let date = update.raw_json["pub_date"].as_str().map(str::to_owned);
    misty_core::protocol::update_policy::HostUpdateStatus {
        last_checked_at: Some(chrono::Utc::now().to_rfc3339()),
        available_version: Some(update.version.clone()),
        status: "available".to_owned(),
        error: None,
    }
    .save();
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

/// What the updater can open. A Mac's update comes as `.tar.xz`, about a quarter smaller than gzip, and the updater only opens
/// gzip, so the system's own `tar` repacks it. Its signature was checked when it was downloaded.
#[cfg(target_os = "macos")]
fn installable(update: &[u8]) -> Result<Cow<'_, [u8]>, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    const XZ: &[u8] = b"\xFD7zXZ\0";
    if !update.starts_with(XZ) {
        return Ok(Cow::Borrowed(update));
    }
    let mut tar = Command::new("/usr/bin/tar")
        .args(["-czf", "-", "--options", "gzip:compression-level=1", "@-"])
        .env("COPYFILE_DISABLE", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(text)?;
    let mut input = tar.stdin.take().ok_or("The update couldn't be opened.")?;
    let (sent, unpacked) = std::thread::scope(|scope| {
        let sending = scope.spawn(move || input.write_all(update));
        let unpacked = tar.wait_with_output();
        (sending.join(), unpacked)
    });
    let unpacked = unpacked.map_err(text)?;
    if !unpacked.status.success() || !matches!(sent, Ok(Ok(()))) {
        let reason = String::from_utf8_lossy(&unpacked.stderr);
        return Err(format!("The update couldn't be opened. {}", reason.trim()));
    }
    Ok(Cow::Owned(unpacked.stdout))
}

#[cfg(not(target_os = "macos"))]
fn installable(update: &[u8]) -> Result<Cow<'_, [u8]>, String> {
    Ok(Cow::Borrowed(update))
}

#[tauri::command]
pub async fn app_self_update_install(
    webview: tauri::Webview,
    app: AppHandle,
) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the main workspace can restart Misty".into());
    }
    let Some(pending) = lock(&PENDING).take() else {
        return Err("There's no update ready yet.".into());
    };
    let (pending, installed) = tauri::async_runtime::spawn_blocking(move || {
        let installed = installable(&pending.bytes)
            .and_then(|update| pending.update.install(update).map_err(text));
        (pending, installed)
    })
    .await
    .map_err(text)?;
    if let Err(error) = installed {
        *lock(&PENDING) = Some(pending);
        return Err(error);
    }
    app.request_restart();
    Ok(())
}
