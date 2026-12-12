pub mod region;

fn trusted(window: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(window.label()) {
        Ok(())
    } else {
        Err("Screen context is available only to Misty.".into())
    }
}
