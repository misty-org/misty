use crate::browser::*;

#[cfg(target_os = "macos")]
pub(in crate::browser) fn remember_main_macos_webview(
    app: &AppHandle,
    window_label: &str,
) -> Result<(), String> {
    use objc2_app_kit::NSView;
    let main_webview = app
        .get_webview(window_label)
        .ok_or_else(|| "Misty's main webview is unavailable.".to_owned())?;
    let renderer_label = window_label.to_owned();
    main_webview
        .with_webview(move |platform_webview| unsafe {
            let view: &NSView = &*platform_webview.inner().cast();
            if let Ok(mut map) = renderers().lock() {
                map.entry(renderer_label.clone()).or_default().native =
                    view as *const NSView as usize;
            }
        })
        .map_err(|error| error.to_string())?;
    if !renderer(window_label).transparent {
        if let Err(error) =
            main_webview.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)))
        {
            return Err(error.to_string());
        }
    }
    if let Ok(mut map) = renderers().lock() {
        map.entry(window_label.to_owned()).or_default().transparent = true;
    }
    Ok(())
}

#[cfg(windows)]
pub(in crate::browser) fn remember_main_macos_webview(
    app: &AppHandle,
    window_label: &str,
) -> Result<(), String> {
    use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::FindWindowExW};

    let main_webview = app
        .get_webview(window_label)
        .ok_or_else(|| "Misty's main webview is unavailable.".to_owned())?;
    if renderer(window_label).native == 0 {
        let window = main_webview.window();
        let parent = window.hwnd().map_err(|error| error.to_string())?;
        let class = "WRY_WEBVIEW\0".encode_utf16().collect::<Vec<_>>();
        let hwnd = unsafe {
            FindWindowExW(
                parent.0 as HWND,
                std::ptr::null_mut(),
                class.as_ptr(),
                std::ptr::null(),
            )
        };
        if let Ok(mut map) = renderers().lock() {
            map.entry(window_label.to_owned()).or_default().native = hwnd as usize;
        }
    }
    if renderer(window_label).native == 0 {
        return Err("Misty's main WebView2 window is unavailable.".to_owned());
    }
    if !renderer(window_label).transparent {
        main_webview
            .set_background_color(Some(tauri::window::Color(0, 0, 0, 0)))
            .map_err(|error| error.to_string())?;
        if let Ok(mut map) = renderers().lock() {
            map.entry(window_label.to_owned()).or_default().transparent = true;
        }
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(in crate::browser) fn remember_main_macos_webview(
    _app: &AppHandle,
    _window_label: &str,
) -> Result<(), String> {
    Ok(())
}
