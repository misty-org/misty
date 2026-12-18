use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

use tauri::{
    webview::{NewWindowResponse, WebviewBuilder},
    AppHandle, LogicalPosition, LogicalSize, Manager, Webview, WebviewUrl,
};

use super::protocol;
use crate::project::person_window;

pub const MAX_KEPT_FRAMES: usize = 3;
const PARKED_POS: LogicalPosition<f64> = LogicalPosition::new(-10000.0, -10000.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameSurface {
    Panel,
    Editor,
    Worker,
}

impl FrameSurface {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Panel => "panel",
            Self::Editor => "editor",
            Self::Worker => "worker",
        }
    }

    pub fn parse(raw: Option<&str>) -> Result<Self, String> {
        match raw.map(str::trim) {
            None | Some("") | Some("panel") => Ok(Self::Panel),
            Some("editor") => Ok(Self::Editor),
            Some("worker") => Ok(Self::Worker),
            Some(other) => Err(format!("Unsupported plugin frame surface: {other}")),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FrameMeta {
    pub frame_id: String,
    pub install_id: String,
    pub owner_label: String,
    pub surface: FrameSurface,
}

#[derive(Clone, Debug)]
pub struct FrameRecord {
    pub frame_id: String,
    pub install_id: String,
    pub owner_label: String,
    pub webview_label: String,
    pub entry_path: String,
    pub surface: FrameSurface,
    pub is_declarative: bool,
    pub when_hidden_keep: bool,
    pub visible: bool,
    pub last_used_seq: u64,
}

static FRAMES: LazyLock<Mutex<HashMap<String, FrameRecord>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static SEQ: AtomicU64 = AtomicU64::new(1);

fn frames() -> MutexGuard<'static, HashMap<String, FrameRecord>> {
    FRAMES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn next_seq() -> u64 {
    SEQ.fetch_add(1, Ordering::Relaxed)
}

pub fn evict_hidden_lru(
    records: &mut HashMap<String, FrameRecord>,
    max_kept: usize,
) -> Vec<(String, String)> {
    let mut hidden: Vec<(u64, String, String)> = records
        .iter()
        .filter(|(_, rec)| !rec.visible && rec.when_hidden_keep && !rec.is_declarative)
        .map(|(id, rec)| (rec.last_used_seq, id.clone(), rec.webview_label.clone()))
        .collect();
    if hidden.len() <= max_kept {
        return Vec::new();
    }
    hidden.sort_by_key(|(seq, _, _)| *seq);
    let to_evict = hidden.len() - max_kept;
    let mut evicted = Vec::with_capacity(to_evict);
    for (_, frame_id, label) in hidden.into_iter().take(to_evict) {
        records.remove(&frame_id);
        evicted.push((frame_id, label));
    }
    evicted
}

pub fn frame_matches_install(webview_label: &str, install_id: &str) -> bool {
    frames()
        .values()
        .any(|rec| rec.webview_label == webview_label && rec.install_id == install_id)
}

pub fn meta_of(webview_label: &str) -> Option<FrameMeta> {
    frames().values().find_map(|rec| {
        (rec.webview_label == webview_label).then(|| FrameMeta {
            frame_id: rec.frame_id.clone(),
            install_id: rec.install_id.clone(),
            owner_label: rec.owner_label.clone(),
            surface: rec.surface,
        })
    })
}

pub fn owner_of(webview_label: &str) -> Option<(String, String, String)> {
    meta_of(webview_label).map(|m| (m.frame_id, m.install_id, m.owner_label))
}

pub fn allowed_origin(webview_label: &str, url: &url::Url) -> bool {
    let Some(install_id) = frames()
        .values()
        .find(|rec| rec.webview_label == webview_label)
        .map(|rec| rec.install_id.clone())
    else {
        return false;
    };
    origin_matches_install(&install_id, url)
}

pub fn origin_matches_install(install_id: &str, url: &url::Url) -> bool {
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if cfg!(windows) {
        url.scheme() == "http"
            && url.port().is_none()
            && url.host_str() == Some(&format!("{}.{install_id}.localhost", protocol::SCHEME))
    } else {
        url.scheme() == protocol::SCHEME && url.host_str() == Some(install_id)
    }
}

pub fn close_window_frames(app: &AppHandle, window_label: &str) {
    let to_close: Vec<(String, String)> = {
        let mut map = frames();
        let entries: Vec<(String, String)> = map
            .values()
            .filter(|rec| rec.owner_label == window_label)
            .map(|rec| (rec.frame_id.clone(), rec.webview_label.clone()))
            .collect();
        map.retain(|_, rec| rec.owner_label != window_label);
        entries
    };
    for (frame_id, label) in to_close {
        super::bridge::cancel_frame_pending(&frame_id);
        if let Some(wv) = app.get_webview(&label) {
            let _ = wv.close();
        }
    }
    protocol::unstage_window(window_label);
}

#[tauri::command]
pub fn plugin_stage_bundle(
    webview: Webview,
    install_id: String,
    assets: HashMap<String, String>,
) -> Result<String, String> {
    person_window(&webview)?;
    let id = protocol::stage_bundle(webview.label(), &install_id, &assets)?;
    Ok(protocol::sandbox_url(&id))
}

#[tauri::command]
pub fn plugin_unstage_bundle(webview: Webview, install_id: String) -> Result<(), String> {
    person_window(&webview)?;
    protocol::unstage_bundle(webview.label(), &install_id);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn plugin_frame_open(
    webview: Webview,
    app: AppHandle,
    frame_id: String,
    install_id: String,
    entry: String,
    when_hidden: Option<String>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    visible: bool,
    assets: Option<HashMap<String, String>>,
    surface: Option<String>,
    declarative: Option<bool>,
    document_id: Option<String>,
) -> Result<String, String> {
    person_window(&webview)?;
    let parsed_surface = FrameSurface::parse(surface.as_deref())?;
    let is_declarative = declarative.unwrap_or(false);
    let effective_visible = if is_declarative { false } else { visible };
    let owner_label = webview.label().to_owned();
    let id = if let Some(files) = assets {
        protocol::stage_bundle(&owner_label, &install_id, &files)?
    } else {
        protocol::sanitize_install_id(&install_id)
            .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?
    };
    let target_str = if is_declarative {
        protocol::declarative_host_url(&id, &entry, document_id.as_deref().unwrap_or(&frame_id))?
    } else {
        protocol::entry_url(&id, &entry)?
    };
    let target_url = url::Url::parse(&target_str).map_err(|_| "Invalid plugin URL.".to_owned())?;

    let existing = frames().get(&frame_id).cloned();
    if let Some(rec) = existing {
        if rec.owner_label != owner_label {
            return Err("Frame belongs to another window.".into());
        }
        if let Some(child) = app.get_webview(&rec.webview_label) {
            let pos = if effective_visible {
                LogicalPosition::new(x, y)
            } else {
                PARKED_POS
            };
            let _ = child.set_position(pos);
            let _ = child.set_size(LogicalSize::new(width.max(1.0), height.max(1.0)));
            return Ok(rec.webview_label);
        }
    }

    let wv_label = format!("misty-plugin-{}", uuid::Uuid::new_v4().simple());
    let nav_install = id.clone();
    let builder = WebviewBuilder::new(wv_label.clone(), WebviewUrl::External(target_url))
        .incognito(true)
        .focused(false)
        .on_navigation(move |url| {
            matches!(url.as_str(), "about:blank" | "about:srcdoc")
                || origin_matches_install(&nav_install, url)
        })
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false);

    let pos = if effective_visible {
        LogicalPosition::new(x, y)
    } else {
        PARKED_POS
    };
    let size = if is_declarative {
        LogicalSize::new(1.0, 1.0)
    } else {
        LogicalSize::new(width.max(1.0), height.max(1.0))
    };
    webview
        .window()
        .add_child(builder, pos, size)
        .map_err(|e| format!("Could not create isolated plugin frame: {e}"))?;

    let keep = when_hidden.as_deref() == Some("keep");
    let evicted = {
        let mut map = frames();
        map.insert(
            frame_id.clone(),
            FrameRecord {
                frame_id,
                install_id: id,
                owner_label,
                webview_label: wv_label.clone(),
                entry_path: entry,
                surface: parsed_surface,
                is_declarative,
                when_hidden_keep: keep,
                visible: effective_visible,
                last_used_seq: next_seq(),
            },
        );
        evict_hidden_lru(&mut map, MAX_KEPT_FRAMES)
    };
    for (old_frame_id, old_label) in evicted {
        super::bridge::cancel_frame_pending(&old_frame_id);
        if let Some(old_wv) = app.get_webview(&old_label) {
            let _ = old_wv.close();
        }
    }
    Ok(wv_label)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn plugin_frame_bounds(
    webview: Webview,
    app: AppHandle,
    frame_id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    visible: bool,
) -> Result<(), String> {
    person_window(&webview)?;
    let (label, evicted) = {
        let mut map = frames();
        let Some(rec) = map.get_mut(&frame_id) else {
            return Err("Plugin frame not found.".into());
        };
        if rec.owner_label != webview.label() {
            return Err("Frame belongs to another window.".into());
        }
        rec.visible = visible;
        rec.last_used_seq = next_seq();
        let label = rec.webview_label.clone();
        let evicted = if !visible {
            evict_hidden_lru(&mut map, MAX_KEPT_FRAMES)
        } else {
            Vec::new()
        };
        (label, evicted)
    };
    if let Some(child) = app.get_webview(&label) {
        let pos = if visible {
            LogicalPosition::new(x, y)
        } else {
            PARKED_POS
        };
        let _ = child.set_position(pos);
        let _ = child.set_size(LogicalSize::new(width.max(1.0), height.max(1.0)));
    }
    for (old_frame_id, old_label) in evicted {
        super::bridge::cancel_frame_pending(&old_frame_id);
        if let Some(old_wv) = app.get_webview(&old_label) {
            let _ = old_wv.close();
        }
    }
    Ok(())
}

#[tauri::command]
pub fn plugin_frame_close(webview: Webview, app: AppHandle, frame_id: String) -> Result<(), String> {
    person_window(&webview)?;
    let removed = {
        let mut map = frames();
        let owned = map
            .get(&frame_id)
            .is_some_and(|rec| rec.owner_label == webview.label());
        if owned {
            map.remove(&frame_id)
        } else {
            None
        }
    };
    if let Some(rec) = removed {
        super::bridge::cancel_frame_pending(&rec.frame_id);
        if let Some(child) = app.get_webview(&rec.webview_label) {
            let _ = child.close();
        }
    }
    Ok(())
}

#[tauri::command]
pub fn plugin_frame_post(
    webview: Webview,
    app: AppHandle,
    frame_id: String,
    message: serde_json::Value,
) -> Result<(), String> {
    person_window(&webview)?;
    let owner_label = webview.label();
    let label = {
        let map = frames();
        let Some(rec) = map.get(&frame_id) else {
            return Err("Plugin frame not found.".into());
        };
        if rec.owner_label != owner_label {
            return Err("Frame belongs to another window.".into());
        }
        rec.webview_label.clone()
    };
    if super::bridge::try_resolve_response(owner_label, &frame_id, &message) {
        return Ok(());
    }
    let child = app
        .get_webview(&label)
        .ok_or_else(|| "Plugin frame is closed.".to_owned())?;
    let json = serde_json::to_string(&message)
        .map_err(|_| "Invalid JSON message.".to_owned())?
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    child
        .eval(&format!(
            "window.__mistyPluginReceive && window.__mistyPluginReceive({json});"
        ))
        .map_err(|e| format!("Failed to post to plugin frame: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: &str, seq: u64, visible: bool, keep: bool) -> FrameRecord {
        FrameRecord {
            frame_id: id.into(),
            install_id: "demo-ext".into(),
            owner_label: "window-1".into(),
            webview_label: format!("misty-plugin-{id}"),
            entry_path: "index.html".into(),
            surface: FrameSurface::Panel,
            is_declarative: false,
            when_hidden_keep: keep,
            visible,
            last_used_seq: seq,
        }
    }

    #[test]
    fn evicts_oldest_hidden_kept_frames_beyond_lru_limit() {
        let mut map = HashMap::new();
        map.insert("f1".into(), mk("f1", 10, false, true));
        map.insert("f2".into(), mk("f2", 20, false, true));
        map.insert("f3".into(), mk("f3", 30, false, true));
        map.insert("f4".into(), mk("f4", 40, false, true));
        map.insert("vis".into(), mk("vis", 5, true, true));
        let mut decl = mk("decl", 1, false, true);
        decl.is_declarative = true;
        map.insert("decl".into(), decl);

        let evicted = evict_hidden_lru(&mut map, MAX_KEPT_FRAMES);
        assert_eq!(evicted, vec![("f1".to_owned(), "misty-plugin-f1".to_owned())]);
        assert!(!map.contains_key("f1"));
        assert!(map.contains_key("vis"));
        assert!(map.contains_key("decl"));
        assert_eq!(map.len(), 5);
    }

    #[test]
    fn enforces_exact_plugin_origin() {
        let ok_url = if cfg!(windows) {
            url::Url::parse("http://misty-plugin.demo-ext.localhost/index.html").unwrap()
        } else {
            url::Url::parse("misty-plugin://demo-ext/index.html").unwrap()
        };
        assert!(origin_matches_install("demo-ext", &ok_url));
        assert!(!origin_matches_install("other-ext", &ok_url));
        let evil = url::Url::parse("https://example.com/").unwrap();
        assert!(!origin_matches_install("demo-ext", &evil));
    }
}
