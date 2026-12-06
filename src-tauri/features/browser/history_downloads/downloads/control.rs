use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, OnceLock},
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

use crate::browser::history_downloads::library::{self, BrowserDownloadRequest};
use crate::browser::{browser_owner_label, BrowserDownload, BrowserSessionState};

#[cfg(target_os = "macos")]
use crate::browser::pages::macos::webkit_hooks::downloads as native;
#[cfg(windows)]
use super::webview2_operations as native;

const PROGRESS_STEP: Duration = Duration::from_millis(250);
const ENDED_KEPT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Running,
    Paused,
    Stopping,
}

struct Tracked {
    tab_id: String,
    url: String,
    path: PathBuf,
    phase: Phase,
    received: u64,
    total: Option<u64>,
    shown: Option<Instant>,
    ended: Option<Instant>,
}

pub(in crate::browser) enum Settled {
    Held,
    Stopped,
    Ended,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct BrowserDownloadProgress {
    id: String,
    state: &'static str,
    received: u64,
    total: Option<u64>,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static TRACKED: OnceLock<Mutex<HashMap<String, Tracked>>> = OnceLock::new();

fn tracked() -> MutexGuard<'static, HashMap<String, Tracked>> {
    let mut map = TRACKED
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map.retain(|_, item| item.ended.is_none_or(|at| at.elapsed() < ENDED_KEPT));
    map
}

pub(in crate::browser) fn begin(app: &AppHandle, record: &BrowserDownload) {
    let _ = APP.set(app.clone());
    tracked().insert(
        record.download_id.clone(),
        Tracked {
            tab_id: record.tab_id.clone(),
            url: record.url.clone(),
            path: PathBuf::from(&record.path),
            phase: Phase::Running,
            received: 0,
            total: None,
            shown: None,
            ended: None,
        },
    );
    #[cfg(target_os = "macos")]
    native::claim(&record.download_id, Path::new(&record.path));
}

pub(in crate::browser) fn settle(tab_id: &str, url: &str, success: bool) -> Settled {
    let mut map = tracked();
    let key = map
        .iter()
        .filter(|(_, item)| item.tab_id == tab_id && item.url == url)
        .min_by_key(|(_, item)| item.ended.is_some())
        .map(|(id, _)| id.clone());
    let Some(item) = key.and_then(|key| map.get_mut(&key)) else {
        return Settled::Ended;
    };
    if item.ended.is_some() {
        return Settled::Held;
    }
    match item.phase {
        Phase::Paused if !success => Settled::Held,
        Phase::Stopping if !success => {
            item.ended = Some(Instant::now());
            Settled::Stopped
        }
        _ => {
            item.ended = Some(Instant::now());
            Settled::Ended
        }
    }
}

pub(crate) fn progress_of(id: &str) -> Option<(u64, Option<u64>)> {
    tracked()
        .get(id)
        .filter(|item| item.ended.is_none())
        .map(|item| (item.received, item.total))
}

#[cfg(windows)]
pub(in crate::browser) fn id_for_path(path: &Path) -> Option<String> {
    let wanted = dunce::simplified(path);
    tracked()
        .iter()
        .find(|(_, item)| item.ended.is_none() && dunce::simplified(&item.path) == wanted)
        .map(|(id, _)| id.clone())
}

pub(in crate::browser) fn report(id: &str, received: u64, total: Option<u64>) {
    let event = {
        let mut map = tracked();
        let Some(item) = map.get_mut(id) else { return };
        if item.ended.is_some() || item.phase != Phase::Running {
            return;
        }
        item.received = received;
        item.total = total.filter(|total| *total > 0);
        let done = item.total.is_some_and(|total| received >= total);
        if !done && item.shown.is_some_and(|at| at.elapsed() < PROGRESS_STEP) {
            return;
        }
        item.shown = Some(Instant::now());
        progress_event(id, item)
    };
    emit(event);
}

pub(in crate::browser) fn ended_natively(id: &str, success: bool) {
    let Some(app) = APP.get() else { return };
    let Some((tab_id, url, path)) = tracked()
        .get(id)
        .map(|item| (item.tab_id.clone(), item.url.clone(), item.path.clone()))
    else {
        return;
    };
    let Ok(url) = Url::parse(&url) else { return };
    let state = app.state::<BrowserSessionState>();
    super::download_ended(
        app,
        &state,
        &tab_id,
        &url,
        success.then_some(path.as_path()),
        success,
    );
}

pub(in crate::browser) fn fail_natively(id: &str) {
    if let Some(item) = tracked().get_mut(id) {
        item.phase = Phase::Running;
    }
    ended_natively(id, false);
}

fn progress_event(id: &str, item: &Tracked) -> (String, BrowserDownloadProgress) {
    (
        item.tab_id.clone(),
        BrowserDownloadProgress {
            id: id.to_owned(),
            state: if item.phase == Phase::Paused {
                "paused"
            } else {
                "in_progress"
            },
            received: item.received,
            total: item.total,
        },
    )
}

fn emit((tab_id, event): (String, BrowserDownloadProgress)) {
    let Some(app) = APP.get() else { return };
    let _ = app.emit_to(
        browser_owner_label(app, &tab_id),
        "misty://browser-download-progress",
        event,
    );
}

fn shift(id: &str, from: Phase, to: Phase) -> Result<Phase, String> {
    let mut map = tracked();
    let item = map
        .get_mut(id)
        .filter(|item| item.ended.is_none())
        .ok_or("This download has already ended.")?;
    if item.phase != from {
        return Err(match item.phase {
            Phase::Paused => "This download is paused.",
            Phase::Stopping => "This download is stopping.",
            Phase::Running => "This download is still running.",
        }
        .to_owned());
    }
    item.phase = to;
    Ok(from)
}

fn announce(id: &str) {
    let event = tracked().get(id).map(|item| progress_event(id, item));
    if let Some(event) = event {
        emit(event);
    }
}

async fn on_main<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (send, receive) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = send.send(work());
    })
    .map_err(|error| error.to_string())?;
    receive
        .await
        .map_err(|_| "Misty couldn't reach the download.".to_owned())?
}

#[tauri::command]
pub async fn browser_download_pause(
    app: AppHandle,
    request: BrowserDownloadRequest,
) -> Result<(), String> {
    let id = request.id;
    shift(&id, Phase::Running, Phase::Paused)?;
    let target = id.clone();
    if let Err(error) = on_main(&app, move || native::pause(&target)).await {
        let _ = shift(&id, Phase::Paused, Phase::Running);
        return Err(error);
    }
    library::download_paused(&id, true);
    announce(&id);
    Ok(())
}

#[tauri::command]
pub async fn browser_download_resume(
    app: AppHandle,
    request: BrowserDownloadRequest,
) -> Result<(), String> {
    let id = request.id;
    shift(&id, Phase::Paused, Phase::Running)?;
    let target = id.clone();
    if let Err(error) = on_main(&app, move || native::resume(&target)).await {
        let _ = shift(&id, Phase::Running, Phase::Paused);
        return Err(error);
    }
    library::download_paused(&id, false);
    announce(&id);
    Ok(())
}

#[tauri::command]
pub async fn browser_download_stop(
    app: AppHandle,
    request: BrowserDownloadRequest,
) -> Result<(), String> {
    let id = request.id;
    let was = shift(&id, Phase::Running, Phase::Stopping)
        .or_else(|_| shift(&id, Phase::Paused, Phase::Stopping))?;
    library::download_stopped(&id);
    let target = id.clone();
    let paused = was == Phase::Paused;
    if let Err(error) = on_main(&app, move || native::stop(&target, paused)).await {
        let _ = shift(&id, Phase::Stopping, was);
        library::download_paused(&id, paused);
        return Err(error);
    }
    if paused {
        let path = tracked().get(&id).map(|item| item.path.clone());
        if let Some(path) = path {
            let _ = file_access::fs::remove_file(&path);
        }
        ended_natively(&id, false);
    }
    Ok(())
}
