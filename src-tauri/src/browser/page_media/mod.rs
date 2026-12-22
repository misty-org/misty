use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

#[cfg(test)]
mod tests;

const MOST_TEXT: usize = 200;
const MOST_ARTWORK: usize = 2048;
const MOST_SECONDS: f64 = 1.0e7;
const ACTIONS: [&str; 5] = ["play", "pause", "previoustrack", "nexttrack", "seekto"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PageMedia {
    active: bool,
    playing: bool,
    title: String,
    artist: String,
    album: String,
    artwork: String,
    duration: Option<f64>,
    position: Option<f64>,
    can_previous: bool,
    can_next: bool,
    can_seek: bool,
}

fn seconds(value: Option<f64>) -> Option<Option<f64>> {
    match value {
        None => Some(None),
        Some(seconds) if seconds.is_finite() && (0.0..=MOST_SECONDS).contains(&seconds) => {
            Some(Some(seconds))
        }
        Some(_) => None,
    }
}

fn artwork(raw: &str) -> Option<String> {
    if raw.is_empty() {
        return Some(String::new());
    }
    if raw.len() > MOST_ARTWORK {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    (url.scheme() == "https" && url.username().is_empty() && url.password().is_none())
        .then(|| url.to_string())
}

fn short(text: &str) -> Option<String> {
    (text.chars().count() <= MOST_TEXT).then(|| text.to_owned())
}

pub(crate) fn read(raw: &str) -> Option<PageMedia> {
    if raw.len() > 8 * 1024 {
        return None;
    }
    let media: PageMedia = serde_json::from_str(raw).ok()?;
    Some(PageMedia {
        title: short(&media.title)?,
        artist: short(&media.artist)?,
        album: short(&media.album)?,
        artwork: artwork(&media.artwork)?,
        duration: seconds(media.duration)?,
        position: seconds(media.position)?,
        ..media
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PageMediaEvent {
    kind: &'static str,
    id: String,
    app_id: Option<String>,
    space_id: Option<String>,
    media: PageMedia,
}

pub(crate) fn receive(app: &AppHandle, tab_id: &str, raw: &str) {
    let Some(media) = read(raw) else { return };
    let _ = app.emit(
        "misty://page-media",
        PageMediaEvent {
            kind: "browser",
            id: tab_id.to_owned(),
            app_id: None,
            space_id: None,
            media,
        },
    );
}

pub(crate) fn forget(app: &AppHandle, tab_id: &str) {
    let _ = app.emit(
        "misty://page-media",
        PageMediaEvent {
            kind: "browser",
            id: tab_id.to_owned(),
            app_id: None,
            space_id: None,
            media: PageMedia::default(),
        },
    );
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageMediaPage {
    pub kind: String,
    pub id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageMediaActRequest {
    pub page: PageMediaPage,
    pub action: String,
    #[serde(default)]
    pub position: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageMediaMuteRequest {
    pub page: PageMediaPage,
    pub muted: bool,
}

pub(crate) fn act_script(action: &str, position: Option<f64>) -> Result<String, String> {
    if !ACTIONS.contains(&action) {
        return Err("Unknown media action.".to_owned());
    }
    let position = match seconds(position) {
        Some(Some(seconds)) => seconds.to_string(),
        Some(None) => "null".to_owned(),
        None => return Err("That position isn't valid.".to_owned()),
    };
    let action = serde_json::to_string(action).map_err(|error| error.to_string())?;
    Ok(format!(
        "window.__mistyMedia && window.__mistyMedia.act({action}, {position});"
    ))
}

fn cef_tab(page: &PageMediaPage) -> Result<String, String> {
    if page.kind != "browser" {
        return Err("That page isn't one of Misty's.".to_owned());
    }
    crate::browser::webview_label(&page.id)?;
    Ok(page.id.clone())
}

#[tauri::command]
pub async fn page_media_act(app: AppHandle, request: PageMediaActRequest) -> Result<(), String> {
    let script = act_script(&request.action, request.position)?;
    let tab = cef_tab(&request.page)?;
    crate::browser::cef_bridge::on_page(&app, move || {
        misty_cef::live::send_cdp_on_ui_thread(
            &tab,
            None,
            "Runtime.evaluate",
            &serde_json::json!({ "expression": script, "userGesture": true }),
        )
        .is_some()
    })
    .await
}

#[tauri::command]
pub async fn page_media_set_muted(
    app: AppHandle,
    request: PageMediaMuteRequest,
) -> Result<(), String> {
    let tab = cef_tab(&request.page)?;
    crate::browser::cef_bridge::control(&app, tab, misty_cef::live::TabControl::Mute(request.muted))
        .await?
        .then_some(())
        .ok_or_else(|| "That page has closed.".to_owned())
}
