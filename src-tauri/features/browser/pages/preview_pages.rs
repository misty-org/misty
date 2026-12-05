use crate::browser::*;

fn previews() -> &'static Mutex<HashSet<String>> {
    static PREVIEWS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    PREVIEWS.get_or_init(Default::default)
}

pub(in crate::browser) fn is_preview_label(label: &str) -> bool {
    previews().lock().is_ok_and(|labels| labels.contains(label))
}

#[derive(Debug, Deserialize)]
pub struct BrowserWebviewPreviewRequest {
    pub id: String,
    pub preview: bool,
}

#[tauri::command]
pub fn browser_webview_set_preview(
    app: AppHandle,
    request: BrowserWebviewPreviewRequest,
) -> Result<(), String> {
    let label = webview_label(&request.id)?;
    if let Ok(mut labels) = previews().lock() {
        if request.preview {
            labels.insert(label.clone());
        } else {
            labels.remove(&label);
        }
    }
    let Some(webview) = app.get_webview(&label) else {
        return Ok(());
    };
    #[cfg(target_os = "macos")]
    {
        let preview = request.preview;
        webview
            .with_webview(move |platform_webview| unsafe {
                let view: &objc2_app_kit::NSView = &*platform_webview.inner().cast();
                crate::browser::pages::macos::pointer_guard::set_look_only(view, preview);
            })
            .map_err(|error| error.to_string())?;
        position_macos_webview(&webview, false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = webview;
        Ok(())
    }
}
