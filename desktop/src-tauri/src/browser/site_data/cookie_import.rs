use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
use tauri::AppHandle;

use crate::browser::{signins::valid, site_data_commands::ask};
use misty_cef::cookies::{OutsideCookie, SameSite};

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
    pub profile_id: String,
    #[serde(default)]
    pub cookie_file_text: Option<String>,
    #[serde(default)]
    pub cookie_file_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieImportResult {
    pub source_id: String,
    pub browser: String,
    pub imported: usize,
    pub skipped: usize,
    pub domains: Vec<String>,
}

const MAC_EPOCH: f64 = 978_307_200.0;
const CHROMIUM_EPOCH: i64 = 11_644_473_600;

fn expired(cookie: &OutsideCookie) -> bool {
    cookie
        .expires
        .is_some_and(|at| at <= chrono::Utc::now().timestamp())
}

fn firefox_expiry(value: i64) -> i64 {
    if value > 100_000_000_000 {
        value / 1000
    } else {
        value
    }
}

fn discover_sources() -> Vec<CookieBrowserSource> {
    let mut sources = Vec::new();
    #[cfg_attr(windows, allow(unused_variables))]
    let Some(home) = dirs::home_dir() else {
        return sources;
    };

    #[cfg(target_os = "macos")]
    {
        let app_support = home.join("Library/Application Support");
        let chromium_roots = [
            ("chrome", "Google Chrome", app_support.join("Google/Chrome")),
            ("chromium", "Chromium", app_support.join("Chromium")),
            ("arc", "Arc", app_support.join("Arc/User Data")),
            (
                "brave",
                "Brave",
                app_support.join("BraveSoftware/Brave-Browser"),
            ),
            ("edge", "Microsoft Edge", app_support.join("Microsoft Edge")),
            ("vivaldi", "Vivaldi", app_support.join("Vivaldi")),
            (
                "opera",
                "Opera",
                app_support.join("com.operasoftware.Opera"),
            ),
            (
                "opera-gx",
                "Opera GX",
                app_support.join("com.operasoftware.OperaGX"),
            ),
            ("helium", "Helium", app_support.join("net.imput.helium")),
            ("aside", "Aside", app_support.join("Aside")),
        ];
        for (slug, label, root) in chromium_roots {
            collect_chromium_profiles(&mut sources, slug, label, &root);
        }
        for (slug, label, folder) in [
            ("firefox", "Firefox", "Firefox/Profiles"),
            ("zen", "Zen", "zen/Profiles"),
        ] {
            collect_firefox_profiles(&mut sources, slug, label, &app_support.join(folder));
        }
        let safari_candidates = [
            home.join(
                "Library/Containers/com.apple.Safari/Data/Library/Cookies/Cookies.binarycookies",
            ),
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
                ("chromium", "Chromium", local_app.join("Chromium/User Data")),
                ("arc", "Arc", local_app.join("Packages/TheBrowserCompany.Arc_ttt1ap7aakyb4/LocalCache/Local/Arc/User Data")),
                ("brave", "Brave", local_app.join("BraveSoftware/Brave-Browser/User Data")),
                ("edge", "Microsoft Edge", local_app.join("Microsoft/Edge/User Data")),
                ("vivaldi", "Vivaldi", local_app.join("Vivaldi/User Data")),
                ("helium", "Helium", local_app.join("Helium/User Data")),
                ("aside", "Aside", local_app.join("Aside/User Data")),
            ];
            for (slug, label, root) in chromium_roots {
                collect_chromium_profiles(&mut sources, slug, label, &root);
            }
        }
        if let Some(roaming) = dirs::data_dir() {
            for (slug, label, rel) in [
                ("opera", "Opera", "Opera Software/Opera Stable"),
                ("opera-gx", "Opera GX", "Opera Software/Opera GX Stable"),
            ] {
                collect_chromium_profiles(&mut sources, slug, label, &roaming.join(rel));
            }
            collect_firefox_profiles(
                &mut sources,
                "firefox",
                "Firefox",
                &roaming.join("Mozilla/Firefox/Profiles"),
            );
        }
    }

    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
        if let Some(cfg) = dirs::config_dir() {
            let chromium_roots = [
                ("chrome", "Google Chrome", cfg.join("google-chrome")),
                ("chromium", "Chromium", cfg.join("chromium")),
                ("brave", "Brave", cfg.join("BraveSoftware/Brave-Browser")),
                ("edge", "Microsoft Edge", cfg.join("microsoft-edge")),
                ("vivaldi", "Vivaldi", cfg.join("vivaldi")),
                ("opera", "Opera", cfg.join("opera")),
                ("helium", "Helium", cfg.join("helium")),
                ("aside", "Aside", cfg.join("aside")),
            ];
            for (slug, label, root) in chromium_roots {
                collect_chromium_profiles(&mut sources, slug, label, &root);
            }
        }
        collect_firefox_profiles(
            &mut sources,
            "firefox",
            "Firefox",
            &home.join(".mozilla/firefox"),
        );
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

fn collect_firefox_profiles(
    out: &mut Vec<CookieBrowserSource>,
    slug: &str,
    browser: &str,
    root: &Path,
) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let cookies = entry.path().join("cookies.sqlite");
        if cookies.exists() {
            let profile_name = entry.file_name().to_string_lossy().into_owned();
            out.push(CookieBrowserSource {
                id: format!("{slug}:{profile_name}"),
                browser: browser.to_owned(),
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
    let profile = valid(&request.profile_id)?.to_owned();
    let domain_filters: Vec<String> = request
        .domains
        .unwrap_or_default()
        .into_iter()
        .map(|d| d.trim().trim_start_matches('.').to_lowercase())
        .filter(|d| !d.is_empty())
        .collect();

    if request.source_id == "file:cookies" || request.cookie_file_text.is_some() {
        let raw_text = request
            .cookie_file_text
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Select or paste a Netscape (.txt) or JSON cookie file.".to_owned())?
            .to_owned();
        let file_label = request
            .cookie_file_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Cookie file")
            .to_owned();
        let (cookies, skipped) = parse_cookie_file(&raw_text, &domain_filters)?;
        let domains: Vec<String> = cookies
            .iter()
            .map(|c| c.domain.trim_start_matches('.').to_owned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if cookies.is_empty() {
            return Err("No valid matching cookies were found in that file.".into());
        }
        let imported = keep_cookies(&app, profile, cookies).await?;
        if imported == 0 {
            return Err("The Browser couldn't keep the cookies from that file.".into());
        }
        return Ok(CookieImportResult {
            source_id: "file:cookies".into(),
            browser: file_label,
            imported,
            skipped,
            domains,
        });
    }

    let sources = tokio::task::spawn_blocking(discover_sources)
        .await
        .map_err(|err| err.to_string())?;
    let source = sources
        .into_iter()
        .find(|s| s.id == request.source_id)
        .ok_or_else(|| "Selected browser profile was not found.".to_owned())?;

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

    if cookies.is_empty() {
        return Err(format!(
            "No matching cookies were found in {}.",
            source.browser
        ));
    }
    let imported = keep_cookies(&app, profile, cookies).await?;
    if imported == 0 {
        return Err(format!(
            "The Browser couldn't keep the cookies from {}.",
            source.browser
        ));
    }

    Ok(CookieImportResult {
        source_id: source.id,
        browser: source.browser,
        imported,
        skipped,
        domains,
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
) -> Result<(Vec<OutsideCookie>, usize), String> {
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
) -> Result<(Vec<OutsideCookie>, usize), String> {
    let temp = copy_temp_db(path)?;
    let conn = Connection::open_with_flags(
        temp.path().join("cookies.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(|err| format!("Couldn't open Firefox cookies DB: {err}"))?;
    let mut stmt = conn
        .prepare("SELECT host, name, value, path, expiry, isSecure, isHttpOnly, sameSite FROM moz_cookies WHERE originAttributes = ''")
        .map_err(|err| format!("Couldn't query Firefox cookies: {err}"))?;
    let mut out = Vec::new();
    let mut skipped = 0usize;
    let rows = stmt
        .query_map([], |row| {
            Ok(OutsideCookie {
                domain: row.get::<_, String>(0)?,
                name: row.get::<_, String>(1)?,
                value: row.get::<_, String>(2)?,
                path: row.get::<_, String>(3)?,
                expires: row.get::<_, Option<i64>>(4)?.map(firefox_expiry),
                secure: row.get::<_, i64>(5).unwrap_or(0) != 0,
                http_only: row.get::<_, i64>(6).unwrap_or(0) != 0,
                same_site: match row.get::<_, i64>(7).unwrap_or(256) {
                    0 => SameSite::None,
                    1 => SameSite::Lax,
                    2 => SameSite::Strict,
                    _ => SameSite::Unset,
                },
            })
        })
        .map_err(|err| err.to_string())?;
    for cookie in rows.flatten() {
        if cookie.name.is_empty() || expired(&cookie) || !domain_matches(&cookie.domain, filters) {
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
) -> Result<(Vec<OutsideCookie>, usize), String> {
    let temp = copy_temp_db(path)?;
    let key = chromium_decryption_key(source, path);
    let conn = Connection::open_with_flags(
        temp.path().join("cookies.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .map_err(|err| format!("Couldn't open Chromium cookies DB: {err}"))?;
    let mut stmt = conn
        .prepare("SELECT host_key, name, value, encrypted_value, path, expires_utc, is_secure, is_httponly, samesite FROM cookies WHERE top_frame_site_key = ''")
        .map_err(|err| format!("Couldn't query Chromium cookies: {err}"))?;
    let mut out = Vec::new();
    let mut locked = 0usize;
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
            let same_site = match row.get::<_, i64>(8).unwrap_or(-1) {
                0 => SameSite::None,
                1 => SameSite::Lax,
                2 => SameSite::Strict,
                _ => SameSite::Unset,
            };
            Ok((
                domain,
                name,
                plain_value,
                encrypted,
                path,
                expires_utc,
                is_secure,
                is_http_only,
                same_site,
            ))
        })
        .map_err(|err| err.to_string())?;

    for row in rows.flatten() {
        let (domain, name, plain, encrypted, path, expires_utc, is_secure, is_http_only, same_site) =
            row;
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
                    locked += 1;
                    skipped += 1;
                    continue;
                }
            }
        } else {
            String::new()
        };
        let cookie = OutsideCookie {
            domain,
            name,
            value,
            path,
            expires: (expires_utc > 0).then(|| expires_utc / 1_000_000 - CHROMIUM_EPOCH),
            secure: is_secure,
            http_only: is_http_only,
            same_site,
        };
        if expired(&cookie) {
            skipped += 1;
            continue;
        }
        out.push(cookie);
    }
    if out.is_empty() && locked > 0 {
        return Err(format!(
            "Misty couldn't unlock the cookies saved by {}.",
            source.browser
        ));
    }
    Ok((out, skipped))
}

#[cfg(target_os = "macos")]
fn chromium_decryption_key(source: &CookieBrowserSource, _db_path: &Path) -> Option<Vec<u8>> {
    let service = match source.id.split(':').next().unwrap_or("") {
        "chrome" => "Chrome Safe Storage",
        "chromium" => "Chromium Safe Storage",
        "arc" => "Arc Safe Storage",
        "brave" => "Brave Safe Storage",
        "edge" => "Microsoft Edge Safe Storage",
        "vivaldi" => "Vivaldi Safe Storage",
        "opera" | "opera-gx" => "Opera Safe Storage",
        "helium" => "Helium Safe Storage",
        "aside" => "Aside Safe Storage",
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
    let ok = unsafe { CryptUnprotectData(&mut in_blob, None, None, None, None, 0, &mut out_blob) };
    if ok.is_err() || out_blob.pbData.is_null() {
        return None;
    }
    let key =
        unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) }.to_vec();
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
) -> Result<(Vec<OutsideCookie>, usize), String> {
    let data = std::fs::read(path).map_err(|err| {
        format!(
            "Couldn't read Safari Cookies.binarycookies (Full Disk Access may be required): {err}"
        )
    })?;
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
            let expiry = c[40..48].try_into().map(f64::from_le_bytes).unwrap_or(0.0);
            let cookie = OutsideCookie {
                domain,
                name,
                value,
                path: path_str,
                expires: (expiry > 0.0).then(|| (expiry + MAC_EPOCH) as i64),
                secure: (flags & 1) != 0,
                http_only: (flags & 4) != 0,
                same_site: SameSite::Unset,
            };
            if expired(&cookie) {
                skipped += 1;
                continue;
            }
            out.push(cookie);
        }
    }
    Ok((out, skipped))
}

fn parse_cookie_file(raw: &str, filters: &[String]) -> Result<(Vec<OutsideCookie>, usize), String> {
    let trimmed = raw.trim();
    if trimmed.starts_with('[') || trimmed.starts_with('{') {
        let parsed: serde_json::Value =
            serde_json::from_str(trimmed).map_err(|e| format!("Invalid JSON cookie file: {e}"))?;
        let items = if let Some(arr) = parsed.as_array() {
            arr.as_slice()
        } else if let Some(arr) = parsed.get("cookies").and_then(|v| v.as_array()) {
            arr.as_slice()
        } else {
            return Err("JSON cookie file must contain an array of cookies.".into());
        };
        let mut out = Vec::new();
        let mut skipped = 0usize;
        for entry in items {
            let domain = entry["domain"]
                .as_str()
                .or_else(|| entry["host"].as_str())
                .unwrap_or("")
                .trim()
                .to_owned();
            let name = entry["name"].as_str().unwrap_or("").trim().to_owned();
            let value = entry["value"].as_str().unwrap_or("").to_owned();
            if domain.is_empty() || name.is_empty() || !domain_matches(&domain, filters) {
                skipped += 1;
                continue;
            }
            let path = entry["path"].as_str().unwrap_or("/").to_owned();
            let expires = entry["expirationDate"]
                .as_f64()
                .or_else(|| entry["expires"].as_f64())
                .map(|n| n as i64)
                .filter(|&n| n > 0)
                .map(firefox_expiry);
            let same_site = match entry["sameSite"]
                .as_str()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str()
            {
                "no_restriction" | "none" => SameSite::None,
                "lax" => SameSite::Lax,
                "strict" => SameSite::Strict,
                _ => SameSite::Unset,
            };
            let cookie = OutsideCookie {
                domain,
                name,
                value,
                path,
                expires,
                secure: entry["secure"].as_bool().unwrap_or(false),
                http_only: entry["httpOnly"].as_bool().unwrap_or(false),
                same_site,
            };
            if expired(&cookie) {
                skipped += 1;
                continue;
            }
            out.push(cookie);
        }
        return Ok((out, skipped));
    }

    // Netscape HTTP Cookie File format (tab-separated 7 columns).
    let mut out = Vec::new();
    let mut skipped = 0usize;
    for raw_line in trimmed.lines() {
        let mut line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let mut http_only = false;
        if let Some(rest) = line.strip_prefix("#HttpOnly_") {
            http_only = true;
            line = rest;
        } else if line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 7 {
            skipped += 1;
            continue;
        }
        let domain = parts[0].trim().to_owned();
        let path = parts[2].trim().to_owned();
        let secure = parts[3].trim().eq_ignore_ascii_case("TRUE");
        let expiry_raw = parts[4].trim().parse::<i64>().unwrap_or(0);
        let name = parts[5].trim().to_owned();
        let value = parts[6].to_owned();
        if domain.is_empty() || name.is_empty() || !domain_matches(&domain, filters) {
            skipped += 1;
            continue;
        }
        let cookie = OutsideCookie {
            domain,
            name,
            value,
            path: if path.is_empty() { "/".into() } else { path },
            expires: (expiry_raw > 0).then(|| firefox_expiry(expiry_raw)),
            secure,
            http_only,
            same_site: SameSite::Unset,
        };
        if expired(&cookie) {
            skipped += 1;
            continue;
        }
        out.push(cookie);
    }
    Ok((out, skipped))
}

async fn keep_cookies(
    app: &AppHandle,
    profile: String,
    cookies: Vec<OutsideCookie>,
) -> Result<usize, String> {
    ask(app, move |chromium, done| {
        let cookies = cookies.into_iter().map(Into::into).collect();
        misty_cef::cookies::write(&chromium, &profile, cookies, done)
    })
    .await
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    #[test]
    fn firefox_cookies_keep_their_rules_and_leave_expired_and_container_ones() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("cookies.sqlite");
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE moz_cookies (originAttributes TEXT, host TEXT, name TEXT, value TEXT, path TEXT, expiry INTEGER, isSecure INTEGER, isHttpOnly INTEGER, sameSite INTEGER);
                 INSERT INTO moz_cookies VALUES
                   ('', '.a.com', 'live', '1', '/', 4102444800000, 1, 1, 0),
                   ('', '.a.com', 'old', '1', '/', 1, 1, 1, 0),
                   ('^userContextId=1', '.a.com', 'work', '1', '/', 4102444800, 1, 1, 0),
                   ('', '.b.com', 'other', '1', '/', 4102444800, 1, 1, 0);",
            )
            .unwrap();
        let (cookies, skipped) = read_firefox_cookies(&path, &["a.com".to_owned()]).unwrap();
        assert_eq!(cookies.len(), 1);
        assert_eq!(skipped, 2);
        assert_eq!(cookies[0].name, "live");
        assert_eq!(cookies[0].expires, Some(4_102_444_800));
        assert_eq!(cookies[0].same_site, SameSite::None);
    }
}
