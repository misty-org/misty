use serde_json::{json, Value};
use tauri::Webview;

use super::protocol;
use crate::project::person_window;

pub fn secret_service(install_id: &str) -> Result<String, String> {
    let clean = protocol::sanitize_install_id(install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    Ok(format!("com.mistysys.plugin.{clean}"))
}

pub fn valid_secret_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    (1..=128).contains(&bytes.len())
        && bytes.iter().all(|b| {
            b.is_ascii_alphanumeric() || matches!(*b, b'_' | b'.' | b':' | b'-')
        })
}

#[tauri::command]
pub fn ext_secret_set(
    webview: Webview,
    install_id: String,
    key: String,
    value: String,
) -> Result<Value, String> {
    person_window(&webview)?;
    if !valid_secret_key(&key) {
        return Err("Invalid secret key.".into());
    }
    let service = secret_service(&install_id)?;
    storage::keychain::store(&service, &key, &value)
        .map_err(|_| "Could not store secret in OS keyring.".to_owned())?;
    Ok(json!({ "protection": "os-keyring" }))
}

#[tauri::command]
pub fn ext_secret_get(
    webview: Webview,
    install_id: String,
    key: String,
) -> Result<Value, String> {
    person_window(&webview)?;
    if !valid_secret_key(&key) {
        return Err("Invalid secret key.".into());
    }
    let service = secret_service(&install_id)?;
    match storage::keychain::load(&service, &key) {
        Ok(Some(value)) => Ok(json!({
            "hasValue": true,
            "value": value,
            "protection": "os-keyring",
        })),
        Ok(None) => Ok(json!({
            "hasValue": false,
            "value": Value::Null,
            "protection": "os-keyring",
        })),
        Err(_) => Ok(json!({
            "hasValue": false,
            "value": Value::Null,
            "protection": "unavailable",
        })),
    }
}

#[tauri::command]
pub fn ext_secret_delete(
    webview: Webview,
    install_id: String,
    key: String,
) -> Result<(), String> {
    person_window(&webview)?;
    if !valid_secret_key(&key) {
        return Err("Invalid secret key.".into());
    }
    let service = secret_service(&install_id)?;
    storage::keychain::delete(&service, &key)
        .map_err(|_| "Could not delete secret from OS keyring.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespaces_secrets_per_extension_and_validates_keys() {
        let alpha = secret_service("file.alpha").unwrap();
        let beta = secret_service("file.beta").unwrap();
        assert_eq!(alpha, "com.mistysys.plugin.file-alpha");
        assert_ne!(alpha, beta);
        assert!(secret_service("x").is_err());

        assert!(valid_secret_key("api_token.v1"));
        assert!(!valid_secret_key(""));
        assert!(!valid_secret_key("../escape"));
        assert!(!valid_secret_key("has space"));
        assert!(!valid_secret_key(&"a".repeat(129)));
    }
}
