use crate::browser::*;
use misty_cef::cef::{ImplBrowser, ImplBrowserHost};
use misty_cef::WebviewCefExt;

pub(in crate::browser) fn remember_main_macos_webview(
    app: &AppHandle,
    window_label: &str,
) -> Result<(), String> {
    let main_webview = app
        .get_webview(window_label)
        .ok_or_else(|| "Misty's main webview is unavailable.".to_owned())?;
    let current = renderer(window_label);
    if current.native == 0 {
        let renderer_label = window_label.to_owned();
        main_webview
            .with_cef_webview(move |cef_webview| {
                let handle = cef_webview
                    .browser()
                    .host()
                    .map(|host| host.window_handle() as usize)
                    .unwrap_or(0);
                if handle != 0 {
                    if let Ok(mut map) = renderers().lock() {
                        map.entry(renderer_label.clone()).or_default().native = handle;
                    }
                    #[cfg(target_os = "macos")]
                    misty_cef::macos_app::remember_shell_view(handle as *mut std::ffi::c_void);
                }
            })
            .map_err(|error| error.to_string())?;
    }
    if !current.transparent {
        if let Err(error) =
            main_webview.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)))
        {
            return Err(error.to_string());
        }
        if let Ok(mut map) = renderers().lock() {
            map.entry(window_label.to_owned()).or_default().transparent = true;
        }
    }
    Ok(())
}
