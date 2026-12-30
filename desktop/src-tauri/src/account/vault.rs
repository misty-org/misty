use crate::account::credential_store;
use crate::browser::app_windows::person_window;

const SERVICE: &str = "com.mistysys.desktop";
const ENTRY: &str = "vault";

#[tauri::command]
pub async fn vault_retrieve(webview: tauri::Webview) -> Result<Option<String>, String> {
    person_window(&webview)?;
    credential_store::load(SERVICE, ENTRY).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn vault_store(webview: tauri::Webview, value: String) -> Result<(), String> {
    person_window(&webview)?;
    credential_store::store(SERVICE, ENTRY, &value).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn vault_remove(webview: tauri::Webview) -> Result<(), String> {
    person_window(&webview)?;
    credential_store::delete(SERVICE, ENTRY).map_err(|error| error.to_string())
}
