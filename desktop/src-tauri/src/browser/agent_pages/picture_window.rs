//! The live picture of an agent's page in a small window of its own, over every other app.
//!
//! There is one at a time. The window it came from keeps telling it which page to show, and it closes with that window.

use std::sync::{Mutex, MutexGuard, PoisonError};

use tauri::{AppHandle, Emitter, Manager, Webview};

use super::live_picture::may_see;
use crate::browser::app_windows;
use crate::browser::site_data::app_store::OwnStore;

pub(crate) const LABEL: &str = "misty-page-picture";
/// Tells the small window that it shows another page now, or that the work on it began or ended.
const SHOWS: &str = "misty://page-picture";
/// Tells the window it came from that it is gone, and why.
const CLOSED: &str = "misty://page-picture-closed";

const WIDTH: f64 = 440.0;
const HEIGHT: f64 = 284.0;
const SMALLEST: (f64, f64) = (240.0, 170.0);
const MARGIN: f64 = 24.0;

#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PicturedPage {
    /// Chromium's page.
    view_id: String,
    tab_id: String,
    conversation_id: String,
    #[serde(default)]
    run_id: Option<String>,
    #[serde(default)]
    agent_id: Option<String>,
    #[serde(default)]
    title: String,
    /// Whether the agent works on it now.
    #[serde(default)]
    working: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PictureLeaves {
    /// It goes back over its chat.
    Back,
    /// The person opens the page itself.
    Open,
    Close,
}

#[derive(Clone, serde::Serialize)]
struct Closed {
    page: PicturedPage,
    how: PictureLeaves,
}

struct Shown {
    page: PicturedPage,
    owner: String,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);

fn shown() -> MutexGuard<'static, Option<Shown>> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The window whose page the small window shows, when it is this page.
pub(super) fn owner_of(id: &str) -> Option<String> {
    shown()
        .as_ref()
        .filter(|shown| shown.page.view_id == id)
        .map(|shown| shown.owner.clone())
}

/// Opens the small window, or shows another page in the one that is open.
#[tauri::command]
pub async fn browser_live_picture_pop_out(
    caller: Webview,
    app: AppHandle,
    page: PicturedPage,
) -> Result<(), String> {
    app_windows::person_window(&caller)?;
    may_see(&app, caller.label(), &page.view_id)?;
    let before = shown().replace(Shown {
        page: page.clone(),
        owner: caller.label().to_owned(),
    });
    if let Some(before) = before.filter(|before| before.owner != caller.label()) {
        tell(&app, before, PictureLeaves::Back);
    }
    let _ = app.emit_to(LABEL, SHOWS, page);
    let opened = ensure_window(&app, corner_of(&caller)).await;
    if opened.is_err() {
        shown().take();
    }
    opened
}

/// What the small window shows, which it asks for when it has loaded.
#[tauri::command]
pub async fn browser_live_picture_popped(caller: Webview) -> Result<Option<PicturedPage>, String> {
    if caller.label() != LABEL {
        return Err("Only the picture's own window asks for it.".into());
    }
    Ok(shown().as_ref().map(|shown| shown.page.clone()))
}

/// Closes the small window, from its own buttons or from the window it came from.
#[tauri::command]
pub async fn browser_live_picture_pop_in(
    caller: Webview,
    app: AppHandle,
    how: PictureLeaves,
) -> Result<(), String> {
    let ours = |shown: &mut Shown| caller.label() == LABEL || caller.label() == shown.owner;
    let Some(left) = shown().take_if(ours) else {
        return Ok(());
    };
    if how != PictureLeaves::Close {
        if let Some(window) = app.get_window(&left.owner) {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
    close(&app);
    // The window it came from knows already when it asked for this.
    if caller.label() == LABEL {
        tell(&app, left, how);
    }
    Ok(())
}

/// The small window goes with the window it came from.
pub(super) fn owner_closed(app: &AppHandle, window: &str) {
    if shown().take_if(|shown| shown.owner == window).is_some() {
        close(app);
    }
}

fn tell(app: &AppHandle, left: Shown, how: PictureLeaves) {
    let closed = Closed {
        page: left.page,
        how,
    };
    let _ = app.emit_to(left.owner, CLOSED, closed);
}

fn close(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(LABEL) {
            let _ = window.close();
        }
    });
}

/// The lower right corner of the screen that Misty is on.
fn corner_of(caller: &Webview) -> Option<(f64, f64)> {
    let monitor = caller.window().current_monitor().ok().flatten()?;
    let (area, scale) = (monitor.work_area(), monitor.scale_factor());
    let right = (f64::from(area.position.x) + f64::from(area.size.width)) / scale;
    let bottom = (f64::from(area.position.y) + f64::from(area.size.height)) / scale;
    Some((right - WIDTH - MARGIN, bottom - HEIGHT - MARGIN))
}

async fn ensure_window(app: &AppHandle, at: Option<(f64, f64)>) -> Result<(), String> {
    let (answer, answered) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let _ = answer.send(open_window(&handle, at));
    })
    .map_err(|error| error.to_string())?;
    answered
        .await
        .map_err(|_| "The picture's window never answered.".to_owned())?
}

fn open_window(app: &AppHandle, at: Option<(f64, f64)>) -> Result<(), String> {
    if app.get_webview_window(LABEL).is_some() {
        return Ok(());
    }
    let mut builder =
        tauri::WebviewWindowBuilder::new(app, LABEL, tauri::WebviewUrl::App("index.html".into()))
            .initialization_script("window.__MISTY_VIEW__ = \"page-picture\";")
            .own_store()
            .title("Agent's page")
            .transparent(true)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(true)
            .shadow(false)
            .focused(false)
            .inner_size(WIDTH, HEIGHT)
            .min_inner_size(SMALLEST.0, SMALLEST.1);
    if let Some((x, y)) = at {
        builder = builder.position(x, y);
    }
    let window = builder
        .visible(true)
        .build()
        .map_err(|error| format!("Couldn't open the picture's window: {error}"))?;
    #[cfg(any(target_os = "macos", windows))]
    crate::buddy::win_platform::configure_island_window(&window, false, true);
    let app = app.clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            super::live_picture::close_window(&app, LABEL);
            // Closed by the system, and not by one of Misty's buttons.
            let left = shown().take();
            if let Some(left) = left {
                tell(&app, left, PictureLeaves::Close);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_page_that_was_popped_out_belongs_to_the_small_window() {
        let page: PicturedPage = serde_json::from_value(serde_json::json!({
            "viewId": "agent-1",
            "tabId": "chat-page-1",
            "conversationId": "chat-1",
        }))
        .unwrap();
        *shown() = Some(Shown {
            page,
            owner: "window-2".to_owned(),
        });
        assert_eq!(owner_of("agent-1").as_deref(), Some("window-2"));
        assert_eq!(owner_of("agent-2"), None);
        shown().take();
        assert_eq!(owner_of("agent-1"), None);
    }
}
