use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalPosition, Manager};

pub(in crate::browser) const BROWSER_VIEWPORT_SCRIPT: &str = misty_page_runtime::browser::VIEWPORT;

pub(in crate::browser) fn browser_viewport_script(
    shortcut_token: &str,
    pointer_tracking: bool,
    bindings: &[crate::browser::input::shortcuts::BrowserShortcutBinding],
) -> String {
    let bindings_json = serde_json::to_string(bindings).unwrap_or_else(|_| "[]".to_owned());
    format!("\n{BROWSER_VIEWPORT_SCRIPT}")
        .replace(
            "__MISTY_WINDOW_DRAG_PLACEHOLDER__",
            misty_page_runtime::browser::WINDOW_DRAG,
        )
        .replace(
            "__WEB_API_HOST_SENDER_PLACEHOLDER__",
            web_api::channel::sender_script(),
        )
        .replace(
            "__MISTY_BACKGROUND_PLACEHOLDER__",
            if cfg!(target_os = "macos") {
                misty_page_runtime::browser::BACKGROUND
            } else {
                ""
            },
        )
        .replace(
            "__MISTY_CARET_PLACEHOLDER__",
            if cfg!(target_os = "macos") {
                misty_page_runtime::browser::CARET
            } else {
                ""
            },
        )
        .replace(
            "__MISTY_FULLSCREEN_PLACEHOLDER__",
            if cfg!(windows) {
                misty_page_runtime::browser::FULLSCREEN
            } else {
                ""
            },
        )
        .replace(
            "__MISTY_CONTEXT_MENU_PLACEHOLDER__",
            misty_page_runtime::browser::CONTEXT_MENU,
        )
        .replace(
            "__MISTY_SHORTCUT_TOKEN_PLACEHOLDER__",
            &serde_json::to_string(shortcut_token).unwrap_or_else(|_| "\"\"".to_owned()),
        )
        .replace(
            "__MISTY_POINTER_TRACKING_PLACEHOLDER__",
            if pointer_tracking { "true" } else { "false" },
        )
        .replace("__MISTY_INITIAL_SHORTCUTS_PLACEHOLDER__", &bindings_json)
}

pub(in crate::browser) fn browser_status_script(shortcut_token: &str) -> String {
    misty_page_runtime::browser::STATUS
        .replace(
            "__WEB_API_HOST_SENDER_PLACEHOLDER__",
            web_api::channel::sender_script(),
        )
        .replace(
            "__MISTY_STATUS_TOKEN_PLACEHOLDER__",
            &serde_json::to_string(shortcut_token).unwrap_or_else(|_| "\"\"".to_owned()),
        )
}

pub(in crate::browser) fn browser_status_update_script(state: &serde_json::Value) -> String {
    format!("window.__MISTY_SET_STATUS__?.({state});")
}

pub(in crate::browser) const BROWSER_FAVICON_SCRIPT: &str = r#"
(() => {
  const candidates = Array.from(document.querySelectorAll('link[rel][href]'))
    .map((link) => {
      const rel = String(link.rel || '').toLowerCase().split(/\s+/);
      const isIcon = rel.includes('icon') || rel.some((token) => token.includes('apple-touch-icon'));
      if (!isIcon || !/^https?:$/i.test(link.href ? new URL(link.href).protocol : '')) return null;
      const sizes = String(link.sizes?.value || link.getAttribute('sizes') || '').toLowerCase();
      const dimensions = Array.from(sizes.matchAll(/(\d+)x(\d+)/g));
      const largest = dimensions.reduce((value, match) => {
        return Math.max(value, Number(match[1]) || 0, Number(match[2]) || 0);
      }, 0);
      const vector = String(link.type || '').toLowerCase() === 'image/svg+xml' || /\.svg(?:$|[?#])/i.test(link.href);
      const scalable = sizes.includes('any');
      const standardIcon = rel.includes('icon') ? 100 : 0;
      return {
        href: link.href,
        score: vector ? 1_000_000 : scalable ? 900_000 : standardIcon + largest,
      };
    })
    .filter(Boolean)
    .sort((left, right) => right.score - left.score);
  return candidates[0]?.href || null;
})()
"#;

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
