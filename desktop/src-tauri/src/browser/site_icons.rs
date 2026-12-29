use base64::Engine;

use regex::Regex;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{Duration, SystemTime},
};
use tauri::{AppHandle, Manager};

use misty_core::link_preview::fetch::{fetch_raw_with_options, RawResponse};

const ICON_BYTES: usize = 512 * 1024;
const PAGE_HEAD_BYTES: usize = 128 * 1024;
const MAX_CANDIDATES: usize = 4;
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);
const CACHE_CAPACITY: usize = 1024;
const HIT_TTL: Duration = Duration::from_secs(14 * 24 * 60 * 60);
const MISS_TTL: Duration = Duration::from_secs(5 * 60);
const MAX_CACHED_DATA_URL_BYTES: usize = ICON_BYTES * 4 / 3 + 128;

struct CacheEntry {
    icon: Option<String>,
    stored_at: SystemTime,
}

fn memory_cache() -> &'static Mutex<HashMap<String, CacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cache_get_memory(key: &str) -> Option<Option<String>> {
    let mut cache = memory_cache().lock().ok()?;
    let entry = cache.get(key)?;
    let ttl = if entry.icon.is_some() {
        HIT_TTL
    } else {
        MISS_TTL
    };
    if entry.stored_at.elapsed().unwrap_or(ttl) >= ttl {
        cache.remove(key);
        return None;
    }
    Some(entry.icon.clone())
}

fn cache_put_memory(key: &str, icon: Option<String>) {
    let Ok(mut cache) = memory_cache().lock() else {
        return;
    };
    if cache.len() >= CACHE_CAPACITY && !cache.contains_key(key) {
        if let Some(oldest) = cache
            .iter()
            .min_by_key(|(_, entry)| entry.stored_at)
            .map(|(k, _)| k.clone())
        {
            cache.remove(&oldest);
        }
    }
    cache.insert(
        key.to_owned(),
        CacheEntry {
            icon,
            stored_at: SystemTime::now(),
        },
    );
}

fn disk_cache_path(app: &AppHandle, key: &str) -> Option<PathBuf> {
    let dir = app.path().app_cache_dir().ok()?.join("favicons");
    let digest = Sha256::digest(key.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    Some(dir.join(format!("{hex}.cache")))
}

async fn cache_get_disk(app: &AppHandle, key: &str) -> Option<String> {
    let path = disk_cache_path(app, key)?;
    let metadata = tokio::fs::metadata(&path).await.ok()?;
    let modified = metadata.modified().ok()?;
    if modified.elapsed().unwrap_or(HIT_TTL) >= HIT_TTL {
        let _ = tokio::fs::remove_file(&path).await;
        return None;
    }
    let data = tokio::fs::read_to_string(&path).await.ok()?;
    if !data.starts_with("data:image/") || data.len() > MAX_CACHED_DATA_URL_BYTES {
        return None;
    }
    Some(data)
}

fn cache_put_disk(app: &AppHandle, key: &str, data: &str) {
    if data.len() > MAX_CACHED_DATA_URL_BYTES || !data.starts_with("data:image/") {
        return;
    }
    let Some(path) = disk_cache_path(app, key) else {
        return;
    };
    let payload = data.to_owned();
    tokio::spawn(async move {
        if let Some(parent) = path.parent() {
            if tokio::fs::create_dir_all(parent).await.is_err() {
                return;
            }
        }
        let tmp = path.with_extension("cache.tmp");
        if tokio::fs::write(&tmp, payload.as_bytes()).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, &path).await;
        }
    });
}

fn looks_like_icon_url(url: &url::Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    path.ends_with(".ico")
        || path.ends_with(".png")
        || path.ends_with(".svg")
        || path.ends_with(".jpg")
        || path.ends_with(".jpeg")
        || path.ends_with(".webp")
        || path.ends_with(".gif")
        || path.ends_with(".bmp")
        || path.ends_with("/favicon")
}

fn may_be_icon(content_type: &str) -> bool {
    content_type.is_empty()
        || content_type.starts_with("image/")
        || content_type.contains("octet-stream")
        || content_type.contains("xml")
        || content_type.starts_with("text/plain")
}

fn image_kind(body: &[u8]) -> Option<&'static str> {
    if body.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if body.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("image/jpeg");
    }
    if body.starts_with(b"GIF8") {
        return Some("image/gif");
    }
    if body.starts_with(&[0, 0, 1, 0]) {
        return Some("image/x-icon");
    }
    if body.starts_with(b"BM") {
        return Some("image/bmp");
    }
    if body.len() >= 12 && body.starts_with(b"RIFF") && &body[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    let start = &body[..body.len().min(1024)];
    let text = String::from_utf8_lossy(start);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if text.starts_with("<svg") || (text.starts_with("<?xml") && text.contains("<svg")) {
        return Some("image/svg+xml");
    }
    None
}

fn may_be_icon_or_page(content_type: &str) -> bool {
    may_be_icon(content_type) || is_page(content_type)
}

fn is_page(content_type: &str) -> bool {
    content_type.contains("text/html") || content_type.contains("application/xhtml")
}

fn encoded(response: &RawResponse) -> Option<String> {
    if response.status >= 400 || response.truncated || response.body.is_empty() {
        return None;
    }
    let kind = image_kind(&response.body)?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&response.body);
    Some(format!("data:{kind};base64,{encoded}"))
}

fn link_pattern(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid pattern"))
}

fn declared_icons(body: &[u8], base: &url::Url) -> Vec<url::Url> {
    static LINK: OnceLock<Regex> = OnceLock::new();
    static REL: OnceLock<Regex> = OnceLock::new();
    static HREF: OnceLock<Regex> = OnceLock::new();
    let link = link_pattern(&LINK, r"(?is)<link\b[^>]*>");
    let rel = link_pattern(
        &REL,
        r#"(?is)\brel\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#,
    );
    let href = link_pattern(
        &HREF,
        r#"(?is)\bhref\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#,
    );
    let text = String::from_utf8_lossy(body);
    let mut icons = Vec::new();
    let mut touch = Vec::new();
    let value = |captures: regex::Captures<'_>| {
        captures
            .get(1)
            .or_else(|| captures.get(2))
            .or_else(|| captures.get(3))
            .map(|found| found.as_str().trim().replace("&amp;", "&"))
    };
    for tag in link.find_iter(&text) {
        let tag = tag.as_str();
        let Some(kinds) = rel.captures(tag).and_then(value) else {
            continue;
        };
        let kinds = kinds.to_ascii_lowercase();
        let Some(address) = href.captures(tag).and_then(value) else {
            continue;
        };
        let Ok(address) = base.join(&address) else {
            continue;
        };
        if !matches!(address.scheme(), "http" | "https" | "data") {
            continue;
        }
        let words: Vec<&str> = kinds.split_whitespace().collect();
        if words.contains(&"icon") {
            icons.push(address);
        } else if words
            .iter()
            .any(|word| word.starts_with("apple-touch-icon"))
        {
            touch.push(address);
        }
    }
    icons.extend(touch);
    icons
}

fn inline_icon(address: &url::Url) -> Option<String> {
    let text = address.as_str();
    (text.starts_with("data:image/") && text.len() <= ICON_BYTES * 4 / 3).then(|| text.to_owned())
}

async fn icon_at(address: &url::Url) -> Option<String> {
    if address.scheme() == "data" {
        return inline_icon(address);
    }
    let response = fetch_raw_with_options(
        address.as_str(),
        "image/*,*/*;q=0.5",
        ICON_BYTES,
        FETCH_TIMEOUT,
        false,
        may_be_icon,
    )
    .await
    .ok()?;
    encoded(&response)
}

async fn fetch_site_icon_network(url: &str) -> Result<String, String> {
    let parsed = url::Url::parse(url).map_err(|_| "invalid_url".to_string())?;
    let favicon_url = parsed.join("/favicon.ico").ok();

    if looks_like_icon_url(&parsed) {
        let response = fetch_raw_with_options(
            url,
            "image/*,text/html;q=0.9,*/*;q=0.5",
            ICON_BYTES,
            FETCH_TIMEOUT,
            false,
            may_be_icon_or_page,
        )
        .await?;
        if let Some(icon) = encoded(&response) {
            return Ok(icon);
        }
        if let Some(fallback) = response.final_url.join("/favicon.ico").ok() {
            if fallback.as_str() != response.final_url.as_str() {
                if let Some(icon) = icon_at(&fallback).await {
                    return Ok(icon);
                }
            }
        }
        return Err("no_icon".into());
    }

    // Fast path: try /favicon.ico first (~1-15 KB) before downloading homepage HTML.
    let mut tried_favicon = false;
    if let Some(ref fav) = favicon_url {
        tried_favicon = true;
        match fetch_raw_with_options(
            fav.as_str(),
            "image/*,*/*;q=0.5",
            ICON_BYTES,
            FETCH_TIMEOUT,
            false,
            may_be_icon,
        )
        .await
        {
            Ok(response) => {
                if let Some(icon) = encoded(&response) {
                    return Ok(icon);
                }
            }
            Err(err) if err == "private_address" || err == "invalid_url" => {
                return Err(err);
            }
            Err(_) => {}
        }
    }

    // Fallback: fetch only the page <head> and probe declared icon candidates concurrently.
    let response = fetch_raw_with_options(
        url,
        "text/html,application/xhtml+xml,image/*;q=0.8,*/*;q=0.5",
        PAGE_HEAD_BYTES,
        FETCH_TIMEOUT,
        true,
        may_be_icon_or_page,
    )
    .await?;
    if let Some(icon) = encoded(&response) {
        return Ok(icon);
    }
    let mut candidates = if is_page(&response.content_type) {
        declared_icons(&response.body, &response.final_url)
    } else {
        Vec::new()
    };
    let mut seen = HashSet::from([response.final_url.to_string()]);
    if tried_favicon {
        if let Some(ref fav) = favicon_url {
            seen.insert(fav.to_string());
        }
    } else if let Ok(fallback) = response.final_url.join("/favicon.ico") {
        candidates.push(fallback);
    }
    let mut tasks = tokio::task::JoinSet::new();
    for candidate in candidates
        .into_iter()
        .filter(|candidate| seen.insert(candidate.to_string()))
        .take(MAX_CANDIDATES)
    {
        tasks.spawn(async move { icon_at(&candidate).await });
    }
    while let Some(result) = tasks.join_next().await {
        if let Ok(Some(icon)) = result {
            tasks.abort_all();
            return Ok(icon);
        }
    }
    Err("no_icon".into())
}

#[tauri::command]
pub async fn browser_site_icon(app: AppHandle, url: String) -> Result<String, String> {
    let key = url.trim().to_owned();
    if let Some(cached) = cache_get_memory(&key) {
        return cached.ok_or_else(|| "no_icon".to_string());
    }
    if let Some(disk_icon) = cache_get_disk(&app, &key).await {
        cache_put_memory(&key, Some(disk_icon.clone()));
        return Ok(disk_icon);
    }
    match fetch_site_icon_network(&key).await {
        Ok(icon) => {
            cache_put_memory(&key, Some(icon.clone()));
            cache_put_disk(&app, &key, &icon);
            Ok(icon)
        }
        Err(err) if err == "private_address" || err == "invalid_url" => Err(err),
        Err(err) => {
            cache_put_memory(&key, None);
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_an_image_by_its_bytes() {
        assert_eq!(image_kind(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(image_kind(&[0xff, 0xd8, 0xff, 0xe0]), Some("image/jpeg"));
        assert_eq!(image_kind(&[0, 0, 1, 0, 1, 0]), Some("image/x-icon"));
        assert_eq!(image_kind(b"GIF89a"), Some("image/gif"));
        assert_eq!(image_kind(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(
            image_kind(b"  <svg xmlns='x'></svg>"),
            Some("image/svg+xml")
        );
        assert_eq!(
            image_kind(b"<?xml version='1.0'?><svg></svg>"),
            Some("image/svg+xml")
        );
    }

    #[test]
    fn finds_the_icons_a_page_declares() {
        let base = url::Url::parse("https://example.com/a/b").unwrap();
        let page = br#"<head><link rel="stylesheet" href="/s.css"><link rel="apple-touch-icon" href="/touch.png"><LINK REL='shortcut icon' HREF='/fav.png?a=1&amp;b=2'><link rel=mask-icon href=/mask.svg><link href="//cdn.example.com/i.svg" rel="icon"></head>"#;
        let found: Vec<String> = declared_icons(page, &base)
            .into_iter()
            .map(|url| url.to_string())
            .collect();
        assert_eq!(
            found,
            vec![
                "https://example.com/fav.png?a=1&b=2",
                "https://cdn.example.com/i.svg",
                "https://example.com/touch.png",
            ]
        );
    }

    #[test]
    fn refuses_what_is_not_an_image() {
        assert_eq!(image_kind(b""), None);
        assert_eq!(image_kind(b"<!doctype html><html></html>"), None);
        assert_eq!(image_kind(b"<?xml version='1.0'?><rss></rss>"), None);
        assert!(!may_be_icon("text/html; charset=utf-8"));
        assert!(may_be_icon("image/vnd.microsoft.icon"));
        assert!(may_be_icon("application/octet-stream"));
        assert!(may_be_icon(""));
    }
}

#[cfg(test)]
#[path = "site_icons_tests.rs"]
mod more_tests;
