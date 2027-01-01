use super::*;
use crate::browser::site_data::app_store::OwnStore;
use std::sync::atomic::Ordering;

mod profiles;
pub use profiles::*;

fn window_config<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
) -> Result<tauri::utils::config::WindowConfig, String> {
    let mut config = app
        .config()
        .app
        .windows
        .first()
        .cloned()
        .ok_or("Misty has no window configuration.")?;
    config.label = label.into();
    config.create = true;
    Ok(config)
}

fn build_window<R: Runtime>(
    app: &AppHandle<R>,
    label: &str,
    title: &str,
    entry: &ProfileEntry,
) -> Result<(), String> {
    let config = window_config(app, label)?;
    let state = window_state(label).ok_or("This window has no profile.")?;
    let opening = serde_json::json!({
        "windowId": state.window_id,
        "profile": entry,
        "space": state.space,
    });
    tauri::WebviewWindowBuilder::from_config(app, &config)
        .map_err(|error| error.to_string())?
        .own_store()
        .initialization_script(format!("window.__MISTY_WINDOW__ = {opening};"))
        .on_page_load(|window, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started) {
                crate::agents::run_control::local_tools::window_reloaded(window.label());
            }
        })
        .title(title)
        .build()
        .map_err(|error| error.to_string())?;
    // The windows of tests are pretend ones, with no native window behind them.
    #[cfg(all(target_os = "macos", not(test)))]
    if let Some(view) = app.get_webview(label) {
        if let Ok(ns_window) = view.window().ns_window() {
            let ns_window = ns_window as usize;
            let _ = view.run_on_main_thread(move || unsafe {
                crate::app::macos_window_effects::mac_traffic_lights::hold_traffic_lights_of(
                    ns_window as *mut std::ffi::c_void,
                );
            });
        }
    }
    #[cfg(windows)]
    if let Some(view) = app.get_webview(label) {
        crate::browser::app_windows::windows::focus::watch(&view);
    }
    Ok(())
}

pub(super) fn focus<R: Runtime>(window: &Window<R>) {
    if crate::app::lifecycle::is_hidden_bot_browser() {
        return;
    }
    if !crate::app::macos_window_effects::mac_rounded_corners::window_revealed(window.label()) {
        return;
    }
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

pub(super) fn window_title(entry: &ProfileEntry) -> String {
    entry.name.clone()
}

fn new_window_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub(super) fn open_window<R: Runtime>(
    app: &AppHandle<R>,
    window: OpenWindow,
) -> Result<(), String> {
    let key = window.profile.clone();
    let entry = {
        let mut state = lock_registry().map_err(|_| "Profiles are unavailable.")?;
        state.current().get(&key).cloned()
    }
    .ok_or("Unknown profile.")?;
    let label = new_label();
    window_geometry::remember(&window.window_id, window.geometry.as_ref());
    let window_id = window.window_id.clone();
    set_current(
        &label,
        WindowState {
            profile: key,
            window_id: window.window_id,
            space: window.space,
        },
    );
    if let Err(error) = build_window(app, &label, &window_title(&entry), &entry) {
        forget_current(&label);
        return Err(error);
    }
    if let Some(built) = app.get_window(&label) {
        window_geometry::apply_and_track(&built, &window_id);
    }
    if let Ok(state) = lock_registry() {
        save(&state);
    }
    Ok(())
}

pub fn open_profile_window<R: Runtime>(app: &AppHandle<R>, key: &str) -> Result<(), String> {
    if !valid_key(key) {
        return Err("Unknown profile.".into());
    }
    let window_id = lock_registry()
        .ok()
        .and_then(|mut state| {
            let orphans = state.orphans.get_mut(key)?;
            (!orphans.is_empty()).then(|| orphans.remove(0))
        })
        .unwrap_or_else(new_window_id);
    open_window(
        app,
        OpenWindow {
            profile: key.to_owned(),
            window_id,
            space: None,
            geometry: None,
        },
    )
}

pub fn restore<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let open = lock_registry()
        .map(|state| state.open.clone())
        .unwrap_or_default();
    let mut opened = false;
    for window in open {
        opened |= open_window(app, window).is_ok();
    }
    if !opened {
        open_profile_window(app, PERSONAL)?;
    }
    if let Some(window) = primary(app) {
        focus(&window);
    }
    Ok(())
}

pub fn window_event(window: &Window, event: &tauri::WindowEvent) {
    let label = window.label();
    let Some(parsed) = parse(label) else { return };
    if matches!(event, tauri::WindowEvent::Focused(true)) {
        if let Ok(mut last) = LAST_FOCUSED.lock() {
            *last = Some(label.to_owned());
        }
        #[cfg(windows)]
        crate::browser::app_windows::windows::focus::window_activated(window);
    }
    #[cfg(windows)]
    if matches!(event, tauri::WindowEvent::Destroyed) {
        crate::browser::app_windows::windows::focus::forget(label);
    }
    match event {
        tauri::WindowEvent::Resized(_)
        | tauri::WindowEvent::Moved(_)
        | tauri::WindowEvent::ScaleFactorChanged { .. } => window_geometry::mark_dirty(label),
        tauri::WindowEvent::CloseRequested { .. } => window_geometry::flush(label),
        _ => {}
    }
    match event {
        tauri::WindowEvent::Focused(true) => note_focused(label),
        tauri::WindowEvent::Destroyed => {
            window_geometry::forget(label);
            crate::app::macos_window_effects::mac_rounded_corners::forget_window(label);
            // From another thread, because the window is still being taken apart on this one.
            let (app, closed) = (window.app_handle().clone(), label.to_owned());
            tauri::async_runtime::spawn(async move {
                crate::browser::close_window_pages(&app, &closed);
            });
            crate::agents::run_control::local_tools::window_closed(label);
            crate::project::terminal::close_window(label);
            crate::voice::close_share_audio_window(window.app_handle(), label);
            crate::devices::simulators::stream::close_window(label);
            crate::browser::agent_pages::live_picture::close_window(window.app_handle(), label);
            if QUITTING.load(Ordering::SeqCst) {
                return;
            }
            note_closed(window.app_handle(), label, &parsed.profile);
        }
        _ => {}
    }
}

fn note_focused(label: &str) {
    if let Ok(mut state) = lock_registry() {
        state.last_focused = Some(label.into());
    }
}

fn note_closed<R: Runtime>(app: &AppHandle<R>, label: &str, profile: &str) {
    let was_host = host_window().as_deref() == Some(label);
    let closed = forget_current(label);
    if was_host {
        if let Some(next) = host_window() {
            let _ = app.emit_to(next.as_str(), HOST_EVENT, ());
        }
    }
    if let Ok(mut state) = lock_registry() {
        if state.last_focused.as_deref() == Some(label) {
            state.last_focused = None;
        }
        if let Some(closed) = closed {
            state
                .orphans
                .entry(profile.to_owned())
                .or_default()
                .push(closed.window_id);
        }
        save(&state);
    }
    emit_to_profile(app, profile, ORPHANS_EVENT, ());
}

pub fn quitting() {
    QUITTING.store(true, Ordering::SeqCst);
    window_geometry::flush_all();
    if let Ok(state) = lock_registry() {
        save(&state);
    }
}

#[cfg(test)]
#[path = "lifecycle/window_tests.rs"]
mod window_tests;
