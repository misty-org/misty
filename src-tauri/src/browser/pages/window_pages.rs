use crate::browser::*;

// These two transient kinds are owned by a renderer instance. After a
// renderer reload, only close unclaimed pages in the same native window.
fn transient_page(label: &str) -> bool {
    label.starts_with("misty-browser-agent-")
        || label
            .strip_prefix("misty-browser-preview-")
            .is_some_and(|suffix| uuid::Uuid::parse_str(suffix).is_ok())
}

fn window_pages(caller: &Webview, app: &AppHandle, keep: &[String]) -> Vec<Webview> {
    let keep: HashSet<String> = keep
        .iter()
        .filter_map(|id| webview_label(id).ok())
        .collect();
    app.webviews()
        .into_iter()
        .filter(|(label, webview)| {
            transient_page(label)
                && !keep.contains(label)
                && webview.window().label() == caller.window().label()
        })
        .map(|(_, webview)| webview)
        .collect()
}

/// Chromium pages outlive a reload of Misty's own view, so each window closes
/// the ones it no longer knows.
fn cef_orphans(caller: &Webview, app: &AppHandle, keep: &[String]) -> Vec<String> {
    let window = caller.window().label().to_owned();
    app.state::<BrowserSessionState>()
        .sessions
        .lock()
        .map(|sessions| {
            sessions
                .iter()
                .filter(|(id, session)| session.window == window && !keep.contains(id))
                .map(|(id, _)| id.clone())
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Deserialize)]
pub struct BrowserWebviewsCloseExceptRequest {
    pub keep: Vec<String>,
}

#[tauri::command]
pub async fn browser_webviews_close_except(
    caller: Webview,
    app: AppHandle,
    request: BrowserWebviewsCloseExceptRequest,
) -> Result<(), String> {
    let orphans: Vec<String> = window_pages(&caller, &app, &request.keep)
        .iter()
        .filter_map(|webview| {
            webview
                .label()
                .strip_prefix("misty-browser-")
                .map(str::to_owned)
        })
        .chain(cef_orphans(&caller, &app, &request.keep))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let errors: Vec<String> = orphans
        .into_iter()
        .filter_map(|id| {
            close_browser_webview(
                app.clone(),
                app.state::<BrowserSessionState>(),
                BrowserWebviewIdRequest { id },
            )
            .err()
        })
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::transient_page;

    #[test]
    fn sweep_recognizes_only_transient_native_pages() {
        assert!(transient_page("misty-browser-agent-task"));
        assert!(transient_page(&format!(
            "misty-browser-preview-{}",
            uuid::Uuid::new_v4()
        )));
        for label in [
            "window-1",
            "misty-browser-123",
            "misty-browser-preview-not-a-page",
            "misty-browser-preview",
        ] {
            assert!(!transient_page(label));
        }
    }
}
