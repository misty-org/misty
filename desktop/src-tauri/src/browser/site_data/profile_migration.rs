//! Read-only browser profile discovery & import data extraction across Chrome, Arc, Brave,
//! Edge, Safari, and Firefox.
//!
//! Security boundaries (`SECURITY.md`):
//! - Strictly read-only: never writes to external browser profiles or databases.
//! - NEVER reads Login Data, Keychain items, saved passwords, credit cards, or autofill secrets.
//! - Rejects symlinks and path traversal; only reads well-known browser profile directories
//!   inside the signed-in OS user's home/app-data directory.

use std::path::{Path, PathBuf};

use misty_core::files::fs;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use serde_json::Value;

use crate::project::person_window;

const MAX_BOOKMARKS: usize = 500;
const MAX_EXTENSIONS: usize = 100;
const MAX_HISTORY: usize = 60;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredBrowserProfile {
    pub id: String,
    pub browser: String, // "chrome" | "arc" | "brave" | "microsoft-edge" | "safari" | "firefox"
    pub browser_label: String,
    pub profile_name: String,
    pub has_bookmarks: bool,
    pub has_extensions: bool,
    pub has_history: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportedBrowserBookmark {
    pub title: String,
    pub url: String,
    pub folder: String,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportedBrowserExtension {
    pub id: String,
    pub name: String,
    pub version: String,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ImportedBrowserHistoryItem {
    pub title: String,
    pub url: String,
    pub visit_count: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserProfileDataResponse {
    pub profile_id: String,
    pub browser: String,
    pub bookmarks: Vec<ImportedBrowserBookmark>,
    pub extensions: Vec<ImportedBrowserExtension>,
    pub history: Vec<ImportedBrowserHistoryItem>,
}

struct ProfileLocation {
    id: String,
    browser: &'static str,
    browser_label: &'static str,
    profile_name: String,
    dir: PathBuf,
    kind: &'static str, // "chromium" | "firefox" | "safari"
}

fn app_support_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir().map(|h| h.join("Library").join("Application Support"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        dirs::config_dir()
    }
}

fn is_safe_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| !m.file_type().is_symlink() && m.is_file())
        .unwrap_or(false)
}

fn is_safe_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| !m.file_type().is_symlink() && m.is_dir())
        .unwrap_or(false)
}

fn scan_known_profiles() -> Vec<ProfileLocation> {
    let mut out = Vec::new();
    let Some(home) = dirs::home_dir() else {
        return out;
    };

    if let Some(support) = app_support_dir() {
        let chromium_roots: &[(&str, &str, PathBuf)] = &[
            (
                "chrome",
                "Google Chrome",
                support.join("Google").join("Chrome"),
            ),
            ("arc", "Arc", support.join("Arc").join("User Data")),
            (
                "brave",
                "Brave",
                support.join("BraveSoftware").join("Brave-Browser"),
            ),
            (
                "microsoft-edge",
                "Microsoft Edge",
                support.join("Microsoft Edge"),
            ),
        ];

        for (browser, label, root) in chromium_roots {
            if !is_safe_dir(root) {
                continue;
            }
            if let Ok(entries) = fs::read_dir(root) {
                for entry in entries.flatten().take(40) {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name != "Default" && !name.starts_with("Profile ") {
                        continue;
                    }
                    let dir = entry.path();
                    if !is_safe_dir(&dir) {
                        continue;
                    }
                    out.push(ProfileLocation {
                        id: format!("{browser}:{name}"),
                        browser,
                        browser_label: label,
                        profile_name: name,
                        dir,
                        kind: "chromium",
                    });
                }
            }
        }

        // Firefox profiles
        let ff_roots = [
            support.join("Firefox").join("Profiles"),
            home.join(".mozilla").join("firefox"),
        ];
        for ff_root in ff_roots {
            if !is_safe_dir(&ff_root) {
                continue;
            }
            if let Ok(entries) = fs::read_dir(&ff_root) {
                for entry in entries.flatten().take(20) {
                    let dir = entry.path();
                    if !is_safe_dir(&dir) || !is_safe_regular_file(&dir.join("places.sqlite")) {
                        continue;
                    }
                    let name = entry.file_name().to_string_lossy().into_owned();
                    out.push(ProfileLocation {
                        id: format!("firefox:{name}"),
                        browser: "firefox",
                        browser_label: "Firefox",
                        profile_name: name,
                        dir,
                        kind: "firefox",
                    });
                }
            }
        }
    }

    // Safari (macOS)
    #[cfg(target_os = "macos")]
    {
        let safari_dir = home.join("Library").join("Safari");
        if is_safe_dir(&safari_dir) {
            out.push(ProfileLocation {
                id: "safari:Default".into(),
                browser: "safari",
                browser_label: "Safari",
                profile_name: "Default".into(),
                dir: safari_dir,
                kind: "safari",
            });
        }
    }

    out
}

pub(crate) fn parse_chromium_bookmarks_json(json_text: &str) -> Vec<ImportedBrowserBookmark> {
    let Ok(val) = serde_json::from_str::<Value>(json_text) else {
        return Vec::new();
    };
    let Some(roots) = val.get("roots").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    fn walk_node(node: &Value, folder: &str, out: &mut Vec<ImportedBrowserBookmark>) {
        if out.len() >= MAX_BOOKMARKS {
            return;
        }
        let kind = node.get("type").and_then(Value::as_str).unwrap_or("");
        if kind == "url" {
            let url = node.get("url").and_then(Value::as_str).unwrap_or("").trim();
            if url.starts_with("https://") || url.starts_with("http://") {
                let title = node
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(url);
                out.push(ImportedBrowserBookmark {
                    title: title.chars().take(160).collect(),
                    url: url.to_owned(),
                    folder: folder.to_owned(),
                });
            }
        } else if let Some(children) = node.get("children").and_then(Value::as_array) {
            let name = node
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let next_folder = if folder.is_empty() {
                name.to_owned()
            } else if name.is_empty() {
                folder.to_owned()
            } else {
                format!("{folder}/{name}")
            };
            for child in children {
                walk_node(child, &next_folder, out);
            }
        }
    }
    for root_node in roots.values() {
        walk_node(root_node, "", &mut out);
    }
    out
}

fn read_chromium_extensions(profile_dir: &Path) -> Vec<ImportedBrowserExtension> {
    let ext_dir = profile_dir.join("Extensions");
    if !is_safe_dir(&ext_dir) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(&ext_dir) else {
        return out;
    };
    for ext_entry in entries.flatten().take(MAX_EXTENSIONS) {
        let ext_id = ext_entry.file_name().to_string_lossy().into_owned();
        if ext_id.len() != 32 || !ext_id.chars().all(|c| c.is_ascii_lowercase()) {
            continue;
        }
        let Ok(versions) = fs::read_dir(ext_entry.path()) else {
            continue;
        };
        for ver_entry in versions.flatten().take(3) {
            let manifest_path = ver_entry.path().join("manifest.json");
            if !is_safe_regular_file(&manifest_path) {
                continue;
            }
            if let Ok(text) = fs::read_to_string(&manifest_path) {
                if let Ok(val) = serde_json::from_str::<Value>(&text) {
                    let version = val
                        .get("version")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let raw_name = val.get("name").and_then(Value::as_str).unwrap_or("");
                    let name = if raw_name.is_empty() || raw_name.starts_with("__MSG_") {
                        ext_id.clone()
                    } else {
                        raw_name.chars().take(120).collect()
                    };
                    out.push(ImportedBrowserExtension {
                        id: ext_id.clone(),
                        name,
                        version,
                    });
                    break;
                }
            }
        }
    }
    out
}

fn read_sqlite_readonly_snapshot<T>(db_path: &Path, f: impl FnOnce(&Connection) -> T) -> Option<T> {
    if !is_safe_regular_file(db_path) {
        return None;
    }
    // Copy to a private temp file so locked live browser DBs can be read safely without mutating them.
    let tmp = std::env::temp_dir().join(format!(
        "misty-browser-ro-{}.sqlite",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::copy(db_path, &tmp).ok()?;
    let res = Connection::open_with_flags(
        &tmp,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()
    .map(|conn| f(&conn));
    let _ = std::fs::remove_file(&tmp);
    res
}

fn read_chromium_history(profile_dir: &Path) -> Vec<ImportedBrowserHistoryItem> {
    read_sqlite_readonly_snapshot(&profile_dir.join("History"), |conn| {
        let mut out = Vec::new();
        let Ok(mut stmt) = conn.prepare(
            "SELECT url, title, visit_count FROM urls WHERE url LIKE 'http%' ORDER BY visit_count DESC, last_visit_time DESC LIMIT 60",
        ) else {
            return out;
        };
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1).unwrap_or_default(),
                row.get::<_, i64>(2).unwrap_or(1),
            ))
        }) {
            for (url, title, visit_count) in rows.flatten().take(MAX_HISTORY) {
                out.push(ImportedBrowserHistoryItem {
                    title: if title.trim().is_empty() {
                        url.clone()
                    } else {
                        title.chars().take(160).collect()
                    },
                    url,
                    visit_count,
                });
            }
        }
        out
    })
    .unwrap_or_default()
}

fn read_firefox_data(
    profile_dir: &Path,
) -> (
    Vec<ImportedBrowserBookmark>,
    Vec<ImportedBrowserHistoryItem>,
) {
    read_sqlite_readonly_snapshot(&profile_dir.join("places.sqlite"), |conn| {
        let mut bookmarks = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT COALESCE(b.title, p.title, p.url), p.url FROM moz_bookmarks b
             JOIN moz_places p ON b.fk = p.id
             WHERE b.type = 1 AND p.url LIKE 'http%' LIMIT 500",
        ) {
            if let Ok(rows) = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            }) {
                for (title, url) in rows.flatten().take(MAX_BOOKMARKS) {
                    bookmarks.push(ImportedBrowserBookmark {
                        title: title.chars().take(160).collect(),
                        url,
                        folder: "Firefox".into(),
                    });
                }
            }
        }
        let mut history = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT COALESCE(title, url), url, COALESCE(visit_count, 1) FROM moz_places
             WHERE url LIKE 'http%' ORDER BY visit_count DESC LIMIT 60",
        ) {
            if let Ok(rows) = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            }) {
                for (title, url, visit_count) in rows.flatten().take(MAX_HISTORY) {
                    history.push(ImportedBrowserHistoryItem {
                        title: title.chars().take(160).collect(),
                        url,
                        visit_count,
                    });
                }
            }
        }
        (bookmarks, history)
    })
    .unwrap_or_default()
}

/// Discovers local browser profiles across Chrome, Arc, Brave, Edge, Safari, and Firefox.
#[tauri::command]
pub async fn browser_profile_discover(
    webview: tauri::Webview,
) -> Result<Vec<DiscoveredBrowserProfile>, String> {
    person_window(&webview)?;
    crate::files::blocking(|| {
        let profiles = scan_known_profiles()
            .into_iter()
            .map(|loc| {
                let (has_bookmarks, has_extensions, has_history) = match loc.kind {
                    "chromium" => (
                        is_safe_regular_file(&loc.dir.join("Bookmarks")),
                        is_safe_dir(&loc.dir.join("Extensions")),
                        is_safe_regular_file(&loc.dir.join("History")),
                    ),
                    "firefox" => (
                        is_safe_regular_file(&loc.dir.join("places.sqlite")),
                        false,
                        is_safe_regular_file(&loc.dir.join("places.sqlite")),
                    ),
                    "safari" => (
                        is_safe_regular_file(&loc.dir.join("Bookmarks.plist")),
                        false,
                        false,
                    ),
                    _ => (false, false, false),
                };
                DiscoveredBrowserProfile {
                    id: loc.id,
                    browser: loc.browser.to_owned(),
                    browser_label: loc.browser_label.to_owned(),
                    profile_name: loc.profile_name,
                    has_bookmarks,
                    has_extensions,
                    has_history,
                }
            })
            .collect();
        Ok(profiles)
    })
    .await
}

/// Reads bookmarks, installed MV3 extension metadata, and recent history read-only for one profile.
/// Never accesses saved passwords, Login Data, or autofill credentials.
#[tauri::command]
pub async fn browser_profile_read_data(
    webview: tauri::Webview,
    profile_id: String,
) -> Result<BrowserProfileDataResponse, String> {
    person_window(&webview)?;
    crate::files::blocking(move || {
        let loc = scan_known_profiles()
            .into_iter()
            .find(|item| item.id == profile_id)
            .ok_or_else(|| "Selected browser profile was not found.".to_owned())?;

        let (bookmarks, extensions, history) = match loc.kind {
            "chromium" => {
                let bm = fs::read_to_string(loc.dir.join("Bookmarks"))
                    .map(|text| parse_chromium_bookmarks_json(&text))
                    .unwrap_or_default();
                let exts = read_chromium_extensions(&loc.dir);
                let hist = read_chromium_history(&loc.dir);
                (bm, exts, hist)
            }
            "firefox" => {
                let (bm, hist) = read_firefox_data(&loc.dir);
                (bm, Vec::new(), hist)
            }
            _ => (Vec::new(), Vec::new(), Vec::new()),
        };

        Ok(BrowserProfileDataResponse {
            profile_id: loc.id,
            browser: loc.browser.to_owned(),
            bookmarks,
            extensions,
            history,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chromium_bookmarks_json_and_filters_non_http_urls() {
        let json = r#"{
            "roots": {
                "bookmark_bar": {
                    "type": "folder",
                    "name": "Bookmarks Bar",
                    "children": [
                        { "type": "url", "name": "Misty", "url": "https://mistysys.com" },
                        { "type": "url", "name": "Bad JS", "url": "javascript:alert(1)" },
                        {
                            "type": "folder",
                            "name": "Work",
                            "children": [
                                { "type": "url", "name": "GitHub", "url": "https://github.com" }
                            ]
                        }
                    ]
                }
            }
        }"#;
        let items = parse_chromium_bookmarks_json(json);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "Misty");
        assert_eq!(items[0].folder, "Bookmarks Bar");
        assert_eq!(items[1].title, "GitHub");
        assert_eq!(items[1].folder, "Bookmarks Bar/Work");
    }
}
