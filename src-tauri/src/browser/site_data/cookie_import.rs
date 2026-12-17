use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};

use crate::browser::{
    site_data::profile_store::webkit_store_identifier, webview_label,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieBrowserSource {
    pub id: String,
    pub browser: String,
    pub profile_name: String,
    pub db_path: String,
    pub kind: String,
    pub available: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserCookieImportRequest {
    pub source_id: String,
    #[serde(default)]
    pub domains: Option<Vec<String>>,
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub tab_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieImportResult {
    pub source_id: String,
    pub browser: String,
    pub imported: usize,
    pub skipped: usize,
    pub domains: Vec<String>,
    pub hydrated_tab_id: Option<String>,
}

#[derive(Debug, Clone)]
struct ImportedCookie {
    domain: String,
    name: String,
    value: String,
    path: String,
    expires_unix: Option<f64>,
    is_secure: bool,
    is_http_only: bool,
}

fn discover_sources() -> Vec<CookieBrowserSource> {
    let mut sources = Vec::new();
    let Some(home) = dirs::home_dir() else {
        return sources;
    };

    #[cfg(target_os = "macos")]
    {
        let app_support = home.join("Library/Application Support");
        let chromium_roots = [
            ("chrome", "Google Chrome", app_support.join("Google/Chrome")),
            ("arc", "Arc", app_support.join("Arc/User Data")),
            (
                "brave",
                "Brave",
                app_support.join("BraveSoftware/Brave-Browser"),
            ),
            (
                "edge",
                "Microsoft Edge",
                app_support.join("Microsoft Edge"),
            ),
        ];
        for (slug, label, root) in chromium_roots {
            collect_chromium_profiles(&mut sources, slug, label, &root);
        }
        collect_firefox_profiles(
            &mut sources,
            &app_support.join("Firefox/Profiles"),
        );
        let safari_candidates = [
            home.join("Library/Containers/com.apple.Safari/Data/Library/Cookies/Cookies.binarycookies"),
            home.join("Library/Cookies/Cookies.binarycookies"),
        ];
        for path in safari_candidates {
            if path.exists() {
                sources.push(CookieBrowserSource {
                    id: "safari:default".into(),
                    browser: "Safari".into(),
                    profile_name: "Default".into(),
                    db_path: path.to_string_lossy().into_owned(),
                    kind: "safari".into(),
                    available: true,
                });
                break;
            }
        }
    }

    #[cfg(windows)]
    {
        if let Some(local_app) = dirs::data_local_dir() {
            let chromium_roots = [
                ("chrome", "Google Chrome", local_app.join("Google/Chrome/User Data")),
                ("arc", "Arc", local_app.join("Packages/TheBrowserCompany.Arc_ttt1ap7aakyb4/LocalCache/Local/Arc/User Data")),
                ("brave", "Brave", local_app.join("BraveSoftware/Brave-Browser/User Data")),
                ("edge", "Microsoft Edge", local_app.join("Microsoft/Edge/User Data")),
            ];
            for (slug, label, root) in chromium_roots {
                collect_chromium_profiles(&mut sources, slug, label, &root);
            }
        }
        if let Some(roaming) = dirs::data_dir() {
            collect_firefox_profiles(&mut sources, &roaming.join("Mozilla/Firefox/Profiles"));
        }
    }

    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
        if let Some(cfg) = dirs::config_dir() {
            let chromium_roots = [
                ("chrome", "Google Chrome", cfg.join("google-chrome")),
                ("brave", "Brave", cfg.join("BraveSoftware/Brave-Browser")),
                ("edge", "Microsoft Edge", cfg.join("microsoft-edge")),
            ];
            for (slug, label, root) in chromium_roots {
                collect_chromium_profiles(&mut sources, slug, label, &root);
            }
        }
        collect_firefox_profiles(&mut sources, &home.join(".mozilla/firefox"));
    }

    sources
}

fn collect_chromium_profiles(
    out: &mut Vec<CookieBrowserSource>,
    slug: &str,
    browser: &str,
    root: &Path,
) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "Default" || name.starts_with("Profile ") {
            let direct = entry.path().join("Cookies");
            let network = entry.path().join("Network").join("Cookies");
            let db_path = if network.exists() {
                network
            } else if direct.exists() {
                direct
            } else {
                continue;
            };
            names.push((name, db_path));
        }
    }
    names.sort_by(|a, b| a.0.cmp(&b.0));
    for (profile_name, db_path) in names {
        out.push(CookieBrowserSource {
            id: format!("{slug}:{profile_name}"),
            browser: browser.to_owned(),
            profile_name,
            db_path: db_path.to_string_lossy().into_owned(),
            kind: "chromium".into(),
            available: true,
        });
    }
}

fn collect_firefox_profiles(out: &mut Vec<CookieBrowserSource>, root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let cookies = entry.path().join("cookies.sqlite");
        if cookies.exists() {
            let profile_name = entry.file_name().to_string_lossy().into_owned();
            out.push(CookieBrowserSource {
                id: format!("firefox:{profile_name}"),
                browser: "Firefox".into(),
                profile_name,
                db_path: cookies.to_string_lossy().into_owned(),
                kind: "firefox".into(),
                available: true,
            });
        }
    }
}

#[tauri::command]
pub async fn browser_cookies_sources(
    caller: tauri::Webview,
) -> Result<Vec<CookieBrowserSource>, String> {
    crate::project::person_window(&caller)?;
    tokio::task::spawn_blocking(discover_sources)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn browser_cookies_import(
    caller: tauri::Webview,
    app: AppHandle,
    request: BrowserCookieImportRequest,
) -> Result<CookieImportResult, String> {
    crate::project::person_window(&caller)?;
    if let Some(ref profile_id) = request.profile_id {
        if !profile_id.trim().is_empty() {
            webkit_store_identifier(Some(profile_id))?;
        }
    }
    let sources = tokio::task::spawn_blocking(discover_sources)
        .await
        .map_err(|err| err.to_string())?;
    let source = sources
        .into_iter()
        .find(|s| s.id == request.source_id)
        .ok_or_else(|| "Selected browser profile was not found.".to_owned())?;

    let domain_filters: Vec<String> = request
        .domains
        .unwrap_or_default()
        .into_iter()
        .map(|d| d.trim().trim_start_matches('.').to_lowercase())
        .filter(|d| !d.is_empty())
        .collect();

    let source_clone = source.clone();
    let (cookies, skipped) = tokio::task::spawn_blocking(move || {
        read_cookies_from_source(&source_clone, &domain_filters)
    })
    .await
    .map_err(|err| err.to_string())??;

    let domains: Vec<String> = cookies
        .iter()
        .map(|c| c.domain.trim_start_matches('.').to_owned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let imported = inject_cookies(
        &app,
        request.profile_id.as_deref(),
        request.tab_id.as_deref(),
        &cookies,
    )
    .await?;

    let hydrated_tab_id = if let Some(ref tab_id) = request.tab_id {
        if let Ok(label) = webview_label(tab_id) {
            if let Some(webview) = app.get_webview(&label) {
                let _ = webview.eval("window.location && window.location.href !== 'about:blank' && window.location.reload();");
                Some(tab_id.clone())
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    Ok(CookieImportResult {
        source_id: source.id,
        browser: source.browser,
        imported,
        skipped,
        domains,
        hydrated_tab_id,
    })
}

fn domain_matches(host: &str, filters: &[String]) -> bool {
    if filters.is_empty() {
        return true;
    }
    let clean = host.trim().trim_start_matches('.').to_lowercase();
    filters
        .iter()
        .any(|f| clean == *f || clean.ends_with(&format!(".{f}")))
}

fn copy_temp_db(path: &Path) -> Result<tempfile::TempDir, String> {
    let dir = tempfile::tempdir().map_err(|err| format!("Couldn't create temp dir: {err}"))?;
    let target = dir.path().join("cookies.db");
    std::fs::copy(path, &target)
        .map_err(|err| format!("Couldn't read browser cookie database: {err}"))?;
    for suffix in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{suffix}", path.display()));
        if sidecar.exists() {
            let _ = std::fs::copy(&sidecar, dir.path().join(format!("cookies.db{suffix}")));
        }
    }
    Ok(dir)
}

fn read_cookies_from_source(
    source: &CookieBrowserSource,
    filters: &[String],
) -> Result<(Vec<ImportedCookie>, usize), String> {
    let path = Path::new(&source.db_path);
    match source.kind.as_str() {
        "firefox" => read_firefox_cookies(path, filters),
        "chromium" => read_chromium_cookies(source, path, filters),
        "safari" => read_safari_binary_cookies(path, filters),
        other => Err(format!("Unsupported cookie source: {other}")),
    }
}

fn read_firefox_cookies(
    path: &Path,
    filters: &[String],
) -> Result<(Vec<ImportedCookie>, usize), String> {
    let temp = copy_temp_db(path)?;
    let conn = Connection::open_with_flags(
        temp.path().join("cookies.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(|err| format!("Couldn't open Firefox cookies DB: {err}"))?;
    let mut stmt = conn
        .prepare("SELECT host, name, value, path, expiry, isSecure, isHttpOnly FROM moz_cookies")
        .map_err(|err| format!("Couldn't query Firefox cookies: {err}"))?;
    let mut out = Vec::new();
    let mut skipped = 0usize;
    let rows = stmt
        .query_map([], |row| {
            Ok(ImportedCookie {
                domain: row.get::<_, String>(0)?,
                name: row.get::<_, String>(1)?,
                value: row.get::<_, String>(2)?,
                path: row.get::<_, String>(3)?,
                expires_unix: row.get::<_, Option<i64>>(4)?.map(|s| s as f64),
                is_secure: row.get::<_, i64>(5).unwrap_or(0) != 0,
                is_http_only: row.get::<_, i64>(6).unwrap_or(0) != 0,
            })
        })
        .map_err(|err| err.to_string())?;
    for cookie in rows.flatten() {
        if cookie.name.is_empty() || !domain_matches(&cookie.domain, filters) {
            skipped += 1;
            continue;
        }
        out.push(cookie);
    }
    Ok((out, skipped))
}

fn read_chromium_cookies(
    source: &CookieBrowserSource,
    path: &Path,
    filters: &[String],
) -> Result<(Vec<ImportedCookie>, usize), String> {
    let temp = copy_temp_db(path)?;
    let key = chromium_decryption_key(source, path);
    let conn = Connection::open_with_flags(
        temp.path().join("cookies.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(|err| format!("Couldn't open Chromium cookies DB: {err}"))?;
    let mut stmt = conn
        .prepare("SELECT host_key, name, value, encrypted_value, path, expires_utc, is_secure, is_httponly FROM cookies")
        .map_err(|err| format!("Couldn't query Chromium cookies: {err}"))?;
    let mut out = Vec::new();
    let mut skipped = 0usize;
    let rows = stmt
        .query_map([], |row| {
            let domain: String = row.get(0)?;
            let name: String = row.get(1)?;
            let plain_value: String = row.get(2).unwrap_or_default();
            let encrypted: Vec<u8> = row.get(3).unwrap_or_default();
            let path: String = row.get(4).unwrap_or_else(|_| "/".into());
            let expires_utc: i64 = row.get(5).unwrap_or(0);
            let is_secure = row.get::<_, i64>(6).unwrap_or(0) != 0;
            let is_http_only = row.get::<_, i64>(7).unwrap_or(0) != 0;
            Ok((
                domain,
                name,
                plain_value,
                encrypted,
                path,
                expires_utc,
                is_secure,
                is_http_only,
            ))
        })
        .map_err(|err| err.to_string())?;

    for row in rows.flatten() {
        let (domain, name, plain, encrypted, path, expires_utc, is_secure, is_http_only) = row;
        if name.is_empty() || !domain_matches(&domain, filters) {
            skipped += 1;
            continue;
        }
        let value = if !plain.is_empty() {
            plain
        } else if !encrypted.is_empty() {
            match decrypt_chromium_value(&encrypted, key.as_deref()) {
                Some(decrypted) => decrypted,
                None => {
                    skipped += 1;
                    continue;
                }
            }
        } else {
            String::new()
        };
        // Chromium timestamps are microseconds since 1601-01-01.
        let expires_unix = if expires_utc > 11_644_473_600_000_000 {
            Some(((expires_utc - 11_644_473_600_000_000) / 1_000_000) as f64)
        } else {
            None
        };
        out.push(ImportedCookie {
            domain,
            name,
            value,
            path,
            expires_unix,
            is_secure,
            is_http_only,
        });
    }
    Ok((out, skipped))
}

#[cfg(target_os = "macos")]
fn chromium_decryption_key(source: &CookieBrowserSource, _db_path: &Path) -> Option<Vec<u8>> {
    let service = match source.id.split(':').next().unwrap_or("") {
        "chrome" => "Chrome Safe Storage",
        "arc" => "Arc Safe Storage",
        "brave" => "Brave Safe Storage",
        "edge" => "Microsoft Edge Safe Storage",
        _ => return None,
    };
    let output = std::process::Command::new("/usr/bin/security")
        .args(["find-generic-password", "-w", "-s", service])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let password = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if password.is_empty() {
        return None;
    }
    macos_pbkdf2_sha1(password.as_bytes(), b"saltysalt", 1003, 16)
}

#[cfg(target_os = "macos")]
fn macos_pbkdf2_sha1(password: &[u8], salt: &[u8], rounds: u32, key_len: usize) -> Option<Vec<u8>> {
    extern "C" {
        fn CCKeyDerivationPBKDF(
            algorithm: u32,
            password: *const u8,
            password_len: usize,
            salt: *const u8,
            salt_len: usize,
            prf: u32,
            rounds: u32,
            derived_key: *mut u8,
            derived_key_len: usize,
        ) -> i32;
    }
    const K_CC_PBKDF2: u32 = 2;
    const K_CC_PRF_HMAC_SHA1: u32 = 1;
    let mut key = vec![0u8; key_len];
    let rc = unsafe {
        CCKeyDerivationPBKDF(
            K_CC_PBKDF2,
            password.as_ptr(),
            password.len(),
            salt.as_ptr(),
            salt.len(),
            K_CC_PRF_HMAC_SHA1,
            rounds,
            key.as_mut_ptr(),
            key.len(),
        )
    };
    (rc == 0).then_some(key)
}

#[cfg(target_os = "macos")]
fn decrypt_chromium_value(encrypted: &[u8], key: Option<&[u8]>) -> Option<String> {
    let key = key?;
    let payload = encrypted
        .strip_prefix(b"v10")
        .or_else(|| encrypted.strip_prefix(b"v11"))?;
    extern "C" {
        fn CCCrypt(
            op: u32,
            alg: u32,
            options: u32,
            key: *const u8,
            key_len: usize,
            iv: *const u8,
            data_in: *const u8,
            data_in_len: usize,
            data_out: *mut u8,
            data_out_available: usize,
            data_out_moved: *mut usize,
        ) -> i32;
    }
    const K_CC_DECRYPT: u32 = 1;
    const K_CC_ALGORITHM_AES: u32 = 0;
    const K_CC_OPTION_PKCS7_PADDING: u32 = 1;
    let iv = [b' '; 16];
    let mut out = vec![0u8; payload.len() + 32];
    let mut out_len: usize = 0;
    let rc = unsafe {
        CCCrypt(
            K_CC_DECRYPT,
            K_CC_ALGORITHM_AES,
            K_CC_OPTION_PKCS7_PADDING,
            key.as_ptr(),
            key.len(),
            iv.as_ptr(),
            payload.as_ptr(),
            payload.len(),
            out.as_mut_ptr(),
            out.len(),
            &mut out_len,
        )
    };
    if rc != 0 {
        return None;
    }
    out.truncate(out_len);
    // Chrome v24+ prefixes decrypted cookie values with a 32-byte SHA-256 domain hash.
    if out.len() > 32 && std::str::from_utf8(&out).is_err() {
        if let Ok(s) = std::str::from_utf8(&out[32..]) {
            return Some(s.to_owned());
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(windows)]
fn chromium_decryption_key(_source: &CookieBrowserSource, db_path: &Path) -> Option<Vec<u8>> {
    use base64::Engine as _;
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
    let mut cursor = db_path.parent()?;
    let local_state = loop {
        let candidate = cursor.join("Local State");
        if candidate.exists() {
            break candidate;
        }
        cursor = cursor.parent()?;
    };
    let raw = std::fs::read_to_string(local_state).ok()?;
    let json: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let b64 = json["os_crypt"]["encrypted_key"].as_str()?;
    let decoded = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let dpapi_blob = decoded.strip_prefix(b"DPAPI")?;
    let mut in_blob = CRYPT_INTEGER_BLOB {
        cbData: dpapi_blob.len() as u32,
        pbData: dpapi_blob.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe {
        CryptUnprotectData(
            &mut in_blob,
            None,
            None,
            None,
            None,
            0,
            &mut out_blob,
        )
    };
    if ok.is_err() || out_blob.pbData.is_null() {
        return None;
    }
    let key = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) }.to_vec();
    Some(key)
}

#[cfg(windows)]
fn decrypt_chromium_value(encrypted: &[u8], key: Option<&[u8]>) -> Option<String> {
    use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
    let key = key?;
    if encrypted.len() > 15 && (encrypted.starts_with(b"v10") || encrypted.starts_with(b"v11")) {
        let cipher = Aes256Gcm::new_from_slice(key).ok()?;
        let nonce = Nonce::from_slice(&encrypted[3..15]);
        let plain = cipher.decrypt(nonce, &encrypted[15..]).ok()?;
        if plain.len() > 32 && std::str::from_utf8(&plain).is_err() {
            if let Ok(s) = std::str::from_utf8(&plain[32..]) {
                return Some(s.to_owned());
            }
        }
        return String::from_utf8(plain).ok();
    }
    None
}

#[cfg(all(not(target_os = "macos"), not(windows)))]
fn chromium_decryption_key(_source: &CookieBrowserSource, _db_path: &Path) -> Option<Vec<u8>> {
    None
}

#[cfg(all(not(target_os = "macos"), not(windows)))]
fn decrypt_chromium_value(_encrypted: &[u8], _key: Option<&[u8]>) -> Option<String> {
    None
}

fn read_safari_binary_cookies(
    path: &Path,
    filters: &[String],
) -> Result<(Vec<ImportedCookie>, usize), String> {
    let data = std::fs::read(path)
        .map_err(|err| format!("Couldn't read Safari Cookies.binarycookies (Full Disk Access may be required): {err}"))?;
    if data.len() < 8 || &data[0..4] != b"cook" {
        return Err("Invalid Safari binary cookies format.".into());
    }
    let num_pages = u32::from_be_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let mut offset = 8usize;
    let mut page_sizes = Vec::with_capacity(num_pages);
    for _ in 0..num_pages {
        if offset + 4 > data.len() {
            break;
        }
        page_sizes.push(u32::from_be_bytes([
            data[offset],
            data[offset + 1],
            data[offset + 2],
            data[offset + 3],
        ]) as usize);
        offset += 4;
    }
    let mut out = Vec::new();
    let mut skipped = 0usize;
    for page_size in page_sizes {
        if offset + page_size > data.len() {
            break;
        }
        let page = &data[offset..offset + page_size];
        offset += page_size;
        if page.len() < 8 {
            continue;
        }
        let num_cookies = u32::from_le_bytes([page[4], page[5], page[6], page[7]]) as usize;
        for i in 0..num_cookies {
            let off_pos = 8 + i * 4;
            if off_pos + 4 > page.len() {
                break;
            }
            let c_off = u32::from_le_bytes([
                page[off_pos],
                page[off_pos + 1],
                page[off_pos + 2],
                page[off_pos + 3],
            ]) as usize;
            if c_off + 48 > page.len() {
                continue;
            }
            let c = &page[c_off..];
            let flags = u32::from_le_bytes([c[8], c[9], c[10], c[11]]);
            let url_off = u32::from_le_bytes([c[16], c[17], c[18], c[19]]) as usize;
            let name_off = u32::from_le_bytes([c[20], c[21], c[22], c[23]]) as usize;
            let path_off = u32::from_le_bytes([c[24], c[25], c[26], c[27]]) as usize;
            let val_off = u32::from_le_bytes([c[28], c[29], c[30], c[31]]) as usize;
            let read_cstr = |start: usize| -> String {
                if start >= c.len() {
                    return String::new();
                }
                let end = c[start..]
                    .iter()
                    .position(|&b| b == 0)
                    .map(|p| start + p)
                    .unwrap_or(c.len());
                String::from_utf8_lossy(&c[start..end]).into_owned()
            };
            let domain = read_cstr(url_off);
            let name = read_cstr(name_off);
            let path_str = read_cstr(path_off);
            let value = read_cstr(val_off);
            if name.is_empty() || !domain_matches(&domain, filters) {
                skipped += 1;
                continue;
            }
            out.push(ImportedCookie {
                domain,
                name,
                value,
                path: if path_str.is_empty() { "/".into() } else { path_str },
                expires_unix: None,
                is_secure: (flags & 1) != 0,
                is_http_only: (flags & 4) != 0,
            });
        }
    }
    Ok((out, skipped))
}

async fn inject_cookies(
    app: &AppHandle,
    profile_id: Option<&str>,
    tab_id: Option<&str>,
    cookies: &[ImportedCookie],
) -> Result<usize, String> {
    if cookies.is_empty() {
        return Ok(0);
    }

    #[cfg(target_os = "macos")]
    {
        let _ = tab_id;
        let identifier = profile_id
            .filter(|id| !id.trim().is_empty())
            .and_then(|id| webkit_store_identifier(Some(id)).ok());
        let cookies_owned: Vec<ImportedCookie> = cookies.iter().take(2000).cloned().collect();
        let count = cookies_owned.len();
        let (tx, rx) = tokio::sync::oneshot::channel::<usize>();
        app.run_on_main_thread(move || {
            use block2::RcBlock;
            use objc2::{runtime::AnyObject, MainThreadMarker};
            use objc2_foundation::{NSDate, NSDictionary, NSHTTPCookie, NSString, NSUUID};
            use objc2_web_kit::WKWebsiteDataStore;
            use std::sync::{
                atomic::{AtomicUsize, Ordering},
                Arc, Mutex,
            };

            let Some(mtm) = MainThreadMarker::new() else {
                let _ = tx.send(0);
                return;
            };
            let store = unsafe {
                if let Some(id) = identifier {
                    WKWebsiteDataStore::dataStoreForIdentifier(&NSUUID::from_bytes(id), mtm)
                } else {
                    WKWebsiteDataStore::defaultDataStore(mtm)
                }
            };
            let cookie_store = unsafe { store.httpCookieStore() };
            let remaining = Arc::new(AtomicUsize::new(0));
            let inserted = Arc::new(AtomicUsize::new(0));
            let tx_slot = Arc::new(Mutex::new(Some(tx)));

            let mut prepared = Vec::new();
            for item in &cookies_owned {
                unsafe {
                    let k_domain = NSString::from_str("Domain");
                    let k_name = NSString::from_str("Name");
                    let k_value = NSString::from_str("Value");
                    let k_path = NSString::from_str("Path");
                    let v_domain = NSString::from_str(&item.domain);
                    let v_name = NSString::from_str(&item.name);
                    let v_value = NSString::from_str(&item.value);
                    let v_path = NSString::from_str(if item.path.is_empty() { "/" } else { &item.path });

                    let mut keys: Vec<&NSString> = vec![&k_domain, &k_name, &k_value, &k_path];
                    let mut vals: Vec<&AnyObject> = vec![
                        &*(v_domain.as_ref() as *const NSString as *const AnyObject),
                        &*(v_name.as_ref() as *const NSString as *const AnyObject),
                        &*(v_value.as_ref() as *const NSString as *const AnyObject),
                        &*(v_path.as_ref() as *const NSString as *const AnyObject),
                    ];
                    let k_secure = NSString::from_str("Secure");
                    let v_true = NSString::from_str("TRUE");
                    if item.is_secure {
                        keys.push(&k_secure);
                        vals.push(&*(v_true.as_ref() as *const NSString as *const AnyObject));
                    }
                    let k_expires = NSString::from_str("Expires");
                    let exp_date = item.expires_unix.map(NSDate::dateWithTimeIntervalSince1970);
                    if let Some(ref d) = exp_date {
                        keys.push(&k_expires);
                        vals.push(&*(d.as_ref() as *const NSDate as *const AnyObject));
                    }
                    let dict = NSDictionary::from_slices(&keys, &vals);
                    let cookie_ptr: *mut NSHTTPCookie =
                        objc2::msg_send![objc2::class!(NSHTTPCookie), cookieWithProperties: &*dict];
                    if !cookie_ptr.is_null() {
                        prepared.push(objc2::rc::Retained::retain(cookie_ptr));
                    }
                }
            }
            let total = prepared.iter().flatten().count();
            if total == 0 {
                if let Some(sender) = tx_slot.lock().ok().and_then(|mut s| s.take()) {
                    let _ = sender.send(0);
                }
                return;
            }
            remaining.store(total, Ordering::SeqCst);
            for cookie in prepared.into_iter().flatten() {
                let rem = Arc::clone(&remaining);
                let ins = Arc::clone(&inserted);
                let tx_ref = Arc::clone(&tx_slot);
                let handler = RcBlock::new(move || {
                    ins.fetch_add(1, Ordering::SeqCst);
                    if rem.fetch_sub(1, Ordering::SeqCst) == 1 {
                        if let Some(sender) = tx_ref.lock().ok().and_then(|mut s| s.take()) {
                            let _ = sender.send(ins.load(Ordering::SeqCst));
                        }
                    }
                });
                unsafe {
                    let _: () = objc2::msg_send![&*cookie_store, setCookie: &*cookie, completionHandler: &*handler];
                }
            }
        })
        .map_err(|err| err.to_string())?;
        let injected = tokio::time::timeout(std::time::Duration::from_secs(15), rx)
            .await
            .map_err(|_| "Cookie injection timed out.".to_owned())?
            .unwrap_or(count);
        Ok(injected)
    }

    #[cfg(windows)]
    {
        let _ = profile_id;
        let target_label = tab_id
            .and_then(|id| webview_label(id).ok())
            .or_else(|| {
                app.webviews()
                    .into_keys()
                    .find(|k| k.starts_with("misty-browser-"))
            });
        let Some(label) = target_label else {
            return Ok(0);
        };
        let Some(webview) = app.get_webview(&label) else {
            return Ok(0);
        };
        let cookies_owned: Vec<ImportedCookie> = cookies.iter().take(2000).cloned().collect();
        let (tx, rx) = tokio::sync::oneshot::channel::<usize>();
        webview
            .with_webview(move |platform| {
                use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
                use windows::core::{Interface, HSTRING};
                let mut injected = 0usize;
                unsafe {
                    if let Ok(core) = platform.controller().CoreWebView2() {
                        if let Ok(core2) = core.cast::<ICoreWebView2_2>() {
                            if let Ok(mgr) = core2.CookieManager() {
                                for item in &cookies_owned {
                                    let name = HSTRING::from(&item.name);
                                    let value = HSTRING::from(&item.value);
                                    let domain = HSTRING::from(&item.domain);
                                    let path = HSTRING::from(if item.path.is_empty() {
                                        "/"
                                    } else {
                                        &item.path
                                    });
                                    if let Ok(cookie) = mgr.CreateCookie(&name, &value, &domain, &path) {
                                        let _ = cookie.SetIsSecure(item.is_secure);
                                        let _ = cookie.SetIsHttpOnly(item.is_http_only);
                                        if let Some(exp) = item.expires_unix {
                                            let _ = cookie.SetExpires(exp);
                                        }
                                        if mgr.AddOrUpdateCookie(&cookie).is_ok() {
                                            injected += 1;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let _ = tx.send(injected);
            })
            .map_err(|err| err.to_string())?;
        let injected = tokio::time::timeout(std::time::Duration::from_secs(15), rx)
            .await
            .map_err(|_| "Cookie injection timed out.".to_owned())?
            .unwrap_or(0);
        Ok(injected)
    }

    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
        let _ = (app, profile_id, tab_id);
        Ok(cookies.len())
    }
}
