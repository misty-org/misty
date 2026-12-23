mod asks;
pub(crate) mod device;
#[cfg(test)]
pub(crate) mod fake_server;
mod http;
mod parts;

use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Manager};

pub(crate) use asks::Refused;
pub(crate) use http::{segment, Server, ServerError};
pub(crate) use parts::{Part, Parts, MOST_IN_PART};

#[derive(Clone)]
struct Active {
    base: url::Url,
    account: String,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);
static DEVICE: Mutex<Option<(String, String)>> = Mutex::new(None);
static APP: OnceLock<AppHandle> = OnceLock::new();

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let store = app
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    if let Ok(id) = device::device_id(&store) {
        if let Ok(mut guard) = DEVICE.lock() {
            *guard = Some((id, device::computer_name()));
        }
    }
}

pub(crate) fn store() -> Option<storage::store::Store> {
    let app = APP.get()?;
    Some(
        app.state::<crate::app::runtime::MistyRuntime>()
            .environment
            .store(),
    )
}

pub(crate) fn data_dir() -> Option<std::path::PathBuf> {
    let app = APP.get()?;
    Some(
        app.state::<crate::app::runtime::MistyRuntime>()
            .environment
            .cache_dir(),
    )
}

pub(crate) fn device() -> Option<(String, String)> {
    DEVICE.lock().ok()?.clone()
}

pub(crate) fn rotate_device_id() -> Option<(String, String)> {
    let store = store()?;
    let id = device::rotate_device_id(&store).ok()?;
    let entry = (id, device::computer_name());
    if let Ok(mut guard) = DEVICE.lock() {
        *guard = Some(entry.clone());
    }
    Some(entry)
}

#[derive(serde::Serialize)]
pub struct DeviceView {
    id: String,
    name: String,
}

#[tauri::command]
pub fn server_device(webview: tauri::Webview) -> Result<Option<DeviceView>, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only Misty's own windows can read this device's id.".into());
    }
    Ok(device().map(|(id, name)| DeviceView { id, name }))
}

pub(crate) fn account_changed(base: &url::Url, account: Option<&str>) {
    *ACTIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) =
        account.filter(|id| !id.is_empty()).map(|account| Active {
            base: base.clone(),
            account: account.to_owned(),
        });
}

// Keep the configured API path (which may include a prefix) while
// verifying the window's signed-in origin and account.
#[cfg(not(test))]
pub(crate) fn active_for_scope(scope: &str) -> Result<Server, String> {
    let active = ACTIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        .filter(|active| {
            crate::browser::profiles::account_scope(&active.base, Some(&active.account)) == scope
        })
        .ok_or("Reopen the original account before continuing.")?;
    Server::new(active.base, active.account)
}

pub(crate) fn account() -> Option<String> {
    ACTIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .map(|active| active.account.clone())
}

pub(crate) fn active() -> Result<Server, String> {
    let active = ACTIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        .ok_or("Sign in to Misty to reach your Spaces.")?;
    Server::new(active.base, active.account)
}
