pub(crate) mod device;
#[cfg(test)]
pub(crate) mod fake_server;
mod http;
mod link;

use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Manager};

pub(crate) use http::{segment, Server, ServerError};

#[derive(Clone)]
struct Active {
    base: url::Url,
    account: String,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);
static DEVICE: OnceLock<(String, String)> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();

pub(crate) trait Link: Send + Sync {
    fn send(&self, message: serde_json::Value) -> bool;
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let store = app
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    if let Ok(id) = device::device_id(&store) {
        let _ = DEVICE.set((id, device::computer_name()));
    }
    let active = ACTIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if let Some(active) = active {
        link::start(active.base, active.account);
    }
}

pub(crate) fn store() -> Option<database::store::Store> {
    let app = APP.get()?;
    Some(
        app.state::<crate::app::runtime::MistyRuntime>()
            .environment
            .store(),
    )
}

pub(crate) fn app() -> Option<AppHandle> {
    APP.get().cloned()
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
    DEVICE.get().cloned()
}

#[derive(serde::Serialize)]
pub struct DeviceView {
    id: String,
    name: String,
}

#[tauri::command]
pub fn server_device(webview: tauri::Webview) -> Result<Option<DeviceView>, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only Misty's own windows can read this computer's id.".into());
    }
    Ok(device().map(|(id, name)| DeviceView { id, name }))
}

pub(crate) fn account_changed(base: &url::Url, account: Option<&str>) {
    let next = account.filter(|id| !id.is_empty()).map(|account| Active {
        base: base.clone(),
        account: account.to_owned(),
    });
    let changed = {
        let mut held = ACTIVE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let same = match (&*held, &next) {
            (Some(old), Some(new)) => old.base == new.base && old.account == new.account,
            (None, None) => true,
            _ => false,
        };
        *held = next.clone();
        !same
    };
    if !changed || APP.get().is_none() {
        return;
    }
    match next {
        Some(active) => link::start(active.base, active.account),
        None => link::stop(),
    }
}

pub(crate) fn active() -> Result<Server, String> {
    let active = ACTIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        .ok_or("Sign in to Misty to reach your Spaces.")?;
    Server::new(active.base, active.account)
}

pub(crate) fn shutdown() {
    link::stop();
}
