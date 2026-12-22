use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, RunEvent, Window, WindowEvent};

static QUIT_CONFIRMED: AtomicBool = AtomicBool::new(false);
const UNSAVED_BEFORE_QUIT: &str = "misty://unsaved-before-quit";

use crate::project::files::workspace_save::{dirty_count, set_dirty};

fn must_ask(label: &str) -> bool {
    !QUIT_CONFIRMED.load(Ordering::SeqCst)
        && (crate::browser::app_windows::workspace_recovery::unsaved_count() > 0
            || dirty_count(Some(label)) > 0)
}

#[derive(Default, Clone, Copy)]
struct Going {
    runs: u32,
    turns: u32,
    terminals: u32,
    unsure: bool,
}

#[cfg(all(desktop, not(test)))]
fn going() -> Going {
    let going = crate::host::going();
    Going {
        runs: going.runs,
        turns: going.turns,
        terminals: going.terminals,
        unsure: going.unsure,
    }
}

#[cfg(not(all(desktop, not(test))))]
fn going() -> Going {
    Going::default()
}

#[derive(Clone, serde::Serialize)]
struct UnsavedBeforeQuit {
    unsaved: usize,
    #[serde(rename = "workspaceFiles")]
    workspace_files: usize,
    closing: bool,
    runs: u32,
    turns: u32,
    terminals: u32,
    unsure: bool,
}

fn ask(app: &AppHandle, closing: Option<&str>, going: Going) {
    let unsaved = crate::browser::app_windows::workspace_recovery::unsaved_count();
    let payload = UnsavedBeforeQuit {
        unsaved,
        workspace_files: dirty_count(closing),
        closing: closing.is_some(),
        runs: going.runs,
        turns: going.turns,
        terminals: going.terminals,
        unsure: going.unsure,
    };
    match closing {
        Some(label) => {
            let _ = app.emit_to(label, UNSAVED_BEFORE_QUIT, payload);
        }
        None => {
            let _ = crate::app::tray::show_main_window(app);
            crate::browser::app_windows::emit_to_primary(app, UNSAVED_BEFORE_QUIT, payload);
        }
    }
}

pub fn run_event(app: &AppHandle, event: RunEvent) {
    #[cfg(target_os = "macos")]
    if matches!(event, RunEvent::Reopen { .. }) {
        if let Err(error) = crate::app::tray::show_main_window(app) {
            eprintln!("Could not reopen Misty: {error}");
        }
    }
    if let RunEvent::ExitRequested { code, api, .. } = &event {
        if *code != Some(tauri::RESTART_EXIT_CODE)
            && !QUIT_CONFIRMED.load(Ordering::SeqCst)
            && crate::browser::app_windows::primary(app).is_some()
        {
            api.prevent_exit();
            ask(app, None, going());
        } else if code.is_none()
            && !crate::app::tray::hidden()
            && !QUIT_CONFIRMED.load(Ordering::SeqCst)
        {
            api.prevent_exit();
        } else {
            crate::browser::app_windows::quitting();
        }
    }
    if matches!(event, RunEvent::Exit) {
        #[cfg(desktop)]
        if let Some(cef) = misty_cef::CefBrowserManager::global() {
            cef.shutdown();
        }
        crate::host::forwards::stop_all();
        crate::project::terminal::leave_all();
        crate::app::workers::shutdown();
        if QUIT_CONFIRMED.load(Ordering::SeqCst) {
            tauri::async_runtime::block_on(crate::engines::shutdown());
            #[cfg(all(desktop, not(test)))]
            tauri::async_runtime::block_on(crate::host::stop_hosts());
        } else {
            tauri::async_runtime::block_on(crate::engines::leave_running());
        }
    }
}

fn last_open_window(window: &Window) -> bool {
    !crate::browser::app_windows::person_windows(window.app_handle())
        .iter()
        .any(|other| other.label() != window.label() && other.is_visible().unwrap_or(false))
}

pub fn window_event(window: &Window, event: &WindowEvent) {
    if matches!(event, WindowEvent::Destroyed) {
        set_dirty(window.label(), false);
        crate::project::files::workspace_watch::cancel_window(window.label());
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        if !crate::browser::app_windows::is_person_window(window.label()) {
            return;
        }
        if QUIT_CONFIRMED.load(Ordering::SeqCst) {
            return;
        }
        if last_open_window(window) {
            api.prevent_close();
            ask(window.app_handle(), None, going());
        } else if must_ask(window.label()) {
            api.prevent_close();
            ask(window.app_handle(), Some(window.label()), Going::default());
        }
    }
}

#[tauri::command]
pub fn app_relaunch(webview: tauri::Webview, app: AppHandle) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the main workspace can restart Misty".into());
    }
    app.restart()
}

#[tauri::command]
pub fn app_quit_confirmed(
    webview: tauri::Webview,
    app: AppHandle,
    closing: bool,
    runs: Option<String>,
    discard_workspace_files: Option<bool>,
) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the main workspace can confirm quitting".into());
    }
    if (closing || runs.as_deref() == Some("stop"))
        && dirty_count(closing.then_some(webview.label())) > 0
        && discard_workspace_files != Some(true)
    {
        return Err(
            "There are unsaved workspace files. Save or discard them before closing.".into(),
        );
    }
    if closing {
        let window = webview.window();
        if last_open_window(&window) {
            return Err("This is now the last window. Please close it again.".into());
        }
        return window
            .destroy()
            .map_err(|_| "Could not close the window".into());
    }
    match runs.as_deref() {
        Some("hide") => {
            #[cfg(target_os = "macos")]
            app.hide().map_err(|error| error.to_string())?;
            #[cfg(not(target_os = "macos"))]
            for window in crate::browser::app_windows::person_windows(&app) {
                window.hide().map_err(|error| error.to_string())?;
            }
        }
        Some("stop") => {
            QUIT_CONFIRMED.store(true, Ordering::SeqCst);
            app.exit(0);
        }
        _ => return Err("Choose whether to hide Misty or stop and quit.".into()),
    }
    Ok(())
}
