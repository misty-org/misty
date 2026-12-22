use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalPosition, Manager};

#[derive(Debug, PartialEq)]
pub(in crate::browser) struct BrowserPointerNavigation {
    pub x: f64,
    pub y: f64,
    pub inside: bool,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct BrowserPointerEvent {
    id: String,
    x: f64,
    y: f64,
    inside: bool,
}

pub(in crate::browser) fn emit_browser_pointer(
    app: &AppHandle,
    id: &str,
    pointer: BrowserPointerNavigation,
) {
    let Some(origin) = app
        .get_webview(&format!("misty-browser-{id}"))
        .and_then(|webview| {
            let scale = webview.window().scale_factor().ok()?;
            Some(webview.position().ok()?.to_logical::<f64>(scale))
        })
    else {
        return;
    };
    let (x, y) = in_window(origin, &pointer);
    let _ = app.emit_to(
        crate::browser::browser_owner_label(app, id),
        "misty://browser-pointer",
        BrowserPointerEvent {
            id: id.to_owned(),
            x,
            y,
            inside: pointer.inside,
        },
    );
}

fn in_window(origin: LogicalPosition<f64>, pointer: &BrowserPointerNavigation) -> (f64, f64) {
    (origin.x + pointer.x, origin.y + pointer.y)
}

#[cfg(test)]
mod tests;
