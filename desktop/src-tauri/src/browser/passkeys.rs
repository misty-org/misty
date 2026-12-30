//! Public passkey (WebAuthn) account index for Misty's Browser.
//! Stores only public relying-party account metadata (never private keys).

use std::path::PathBuf;

use misty_core::clock::now_ms;
use serde::{Deserialize, Serialize};
use tauri::Webview;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserPasskeyAccount {
    pub credential_id: String,
    pub relying_party_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub last_used_at_ms: i64,
}

fn passkeys_store_path() -> Option<PathBuf> {
    misty_core::files::paths::misty_home_dir().map(|h| h.join("browser_passkeys.json"))
}

fn load_accounts() -> Vec<BrowserPasskeyAccount> {
    passkeys_store_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<Vec<BrowserPasskeyAccount>>(&raw).ok())
        .unwrap_or_default()
}

fn save_accounts(items: &[BrowserPasskeyAccount]) -> Result<(), String> {
    let Some(path) = passkeys_store_path() else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Couldn't prepare passkey directory: {e}"))?;
    }
    let bytes = serde_json::to_vec_pretty(items)
        .map_err(|e| format!("Couldn't serialize passkeys: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| format!("Couldn't write passkeys file: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Couldn't save passkeys file: {e}"))?;
    Ok(())
}

#[tauri::command]
pub fn browser_passkey_list(
    webview: Webview,
    relying_party_id: Option<String>,
) -> Result<Vec<BrowserPasskeyAccount>, String> {
    crate::project::person_window(&webview)?;
    let filter = relying_party_id
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .filter(|s| !s.is_empty());
    let mut items = load_accounts();
    if let Some(rp) = filter {
        items.retain(|a| {
            let host = a.relying_party_id.to_ascii_lowercase();
            host == rp || rp.ends_with(&format!(".{host}"))
        });
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.last_used_at_ms));
    Ok(items)
}

#[tauri::command]
pub fn browser_passkey_remember(
    webview: Webview,
    account: BrowserPasskeyAccount,
) -> Result<BrowserPasskeyAccount, String> {
    crate::project::person_window(&webview)?;
    let rp = account.relying_party_id.trim().to_ascii_lowercase();
    let cid = account.credential_id.trim().to_owned();
    if rp.is_empty() || cid.is_empty() {
        return Err("Passkey relying party and credential ID are required.".into());
    }
    let mut items = load_accounts();
    let next = BrowserPasskeyAccount {
        credential_id: cid.clone(),
        relying_party_id: rp.clone(),
        display_name: account
            .display_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        name: account
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        last_used_at_ms: now_ms(),
    };
    items.retain(|item| !(item.credential_id == cid && item.relying_party_id == rp));
    items.push(next.clone());
    save_accounts(&items)?;
    Ok(next)
}

#[tauri::command]
pub fn browser_passkey_forget(
    webview: Webview,
    credential_id: String,
    relying_party_id: String,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    let mut items = load_accounts();
    items.retain(|item| {
        !(item.credential_id == credential_id.trim()
            && item
                .relying_party_id
                .eq_ignore_ascii_case(relying_party_id.trim()))
    });
    save_accounts(&items)
}
