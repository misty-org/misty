use super::*;

pub(super) fn open_chat(app: &AppHandle<Wry>, id: &str) {
    let found = app.try_state::<MistyTrayState>().and_then(|tray_state| {
        tray_state
            .menu
            .lock()
            .ok()
            .and_then(|state| state.chats.iter().find(|chat| chat.id == id).cloned())
    });
    let Some(found) = found else {
        return;
    };
    let _ = show_main_window(app);
    if let Some(label) = crate::browser::app_windows::primary_label(app) {
        let _ = app.emit_to(label.as_str(), OPEN_CHAT_EVENT, found);
    }
}

pub(super) fn to_main_window(app: &AppHandle<Wry>, event: &str, payload: impl Serialize + Clone) {
    let _ = show_main_window(app);
    if let Some(label) = crate::browser::app_windows::primary_label(app) {
        let _ = app.emit_to(label.as_str(), event, payload);
    }
}

pub(crate) fn show_main_window<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    if !crate::app::macos_window_effects::mac_rounded_corners::main_window_ready() {
        return Ok(());
    }
    let Some(window) = crate::browser::app_windows::primary(app) else {
        return crate::browser::app_windows::restore(app);
    };
    window
        .show()
        .map_err(|error| format!("Could not show Misty: {error}"))?;
    window
        .unminimize()
        .map_err(|error| format!("Could not unminimize Misty: {error}"))?;
    window
        .set_focus()
        .map_err(|error| format!("Could not focus Misty: {error}"))?;
    Ok(())
}
