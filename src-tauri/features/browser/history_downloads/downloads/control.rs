use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, OnceLock},
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

use crate::browser::{browser_owner_label, BrowserDownload, BrowserSessionState};

#[cfg(target_os = "macos")]
use crate::browser::pages::macos::webkit_hooks::downloads as native;

const PROGRESS_STEP: Duration = Duration::from_millis(250);
const ENDED_KEPT: Duration = Duration::from_secs(30);

struct Tracked {
    tab_id: String,
    url: String,
    path: PathBuf,
    received: u64,
    total: Option<u64>,
    shown: Option<Instant>,
    ended: Option<Instant>,
}

pub(in crate::browser) enum Settled {
    Held,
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
            received: 0,
            total: None,
            shown: None,
            ended: None,
        },
    );
    #[cfg(target_os = "macos")]
    native::claim(&record.download_id, Path::new(&record.path));
}

pub(in crate::browser) fn settle(tab_id: &str, url: &str) -> Settled {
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
    item.ended = Some(Instant::now());
    Settled::Ended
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
        if item.ended.is_some() {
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

fn progress_event(id: &str, item: &Tracked) -> (String, BrowserDownloadProgress) {
    (
        item.tab_id.clone(),
        BrowserDownloadProgress {
            id: id.to_owned(),
            state: "in_progress",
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
