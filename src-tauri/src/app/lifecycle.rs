use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, RunEvent, Window, WindowEvent};

static QUIT_CONFIRMED: AtomicBool = AtomicBool::new(false);
static RUNS_STOPPED: AtomicBool = AtomicBool::new(false);
const UNSAVED_BEFORE_QUIT: &str = "misty://unsaved-before-quit";

fn must_ask() -> bool {
    !QUIT_CONFIRMED.load(Ordering::SeqCst)
        && crate::browser::app_windows::workspace_recovery::unsaved_count() > 0
}

#[derive(Default, Clone, Copy)]
struct Going {
    runs: u32,
    turns: u32,
    terminals: u32,
    unsure: bool,
}

impl Going {
    fn any(self) -> bool {
        self.unsure || self.runs > 0 || self.turns > 0 || self.terminals > 0
    }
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

fn must_ask_quitting(going: Going) -> bool {
    must_ask() || (!QUIT_CONFIRMED.load(Ordering::SeqCst) && going.any())
}

#[derive(Clone, serde::Serialize)]
struct UnsavedBeforeQuit {
    unsaved: usize,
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
        if code.is_none() && !crate::app::tray::hidden() {
            api.prevent_exit();
        } else if crate::browser::app_windows::primary(app).is_some()
            && !QUIT_CONFIRMED.load(Ordering::SeqCst)
        {
            let going = going();
            if must_ask_quitting(going) {
                api.prevent_exit();
                ask(app, None, going);
            } else {
                crate::browser::app_windows::quitting();
            }
        } else {
            crate::browser::app_windows::quitting();
        }
    }
    if matches!(event, RunEvent::Exit) {
        crate::project::terminal::leave_all();
        crate::app::workers::shutdown();
        if RUNS_STOPPED.load(Ordering::SeqCst) {
            tauri::async_runtime::block_on(crate::engines::shutdown());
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
    if let WindowEvent::CloseRequested { api, .. } = event {
        if !crate::browser::app_windows::is_person_window(window.label()) {
            return;
        }
        if must_ask() {
            api.prevent_close();
            ask(window.app_handle(), Some(window.label()), Going::default());
        } else if !crate::app::tray::hidden() && last_open_window(window) {
            api.prevent_close();
            let _ = window.hide();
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
) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the main workspace can confirm quitting".into());
    }
    if closing {
        let window = webview.window();
        if !crate::app::tray::hidden() && last_open_window(&window) {
            return window
                .hide()
                .map_err(|_| "Could not close the window".into());
        }
        return window
            .destroy()
            .map_err(|_| "Could not close the window".into());
    }
    match runs.as_deref() {
        None => {}
        Some("keep") => {}
        Some("stop") => {
            RUNS_STOPPED.store(true, Ordering::SeqCst);
            #[cfg(all(desktop, not(test)))]
            crate::host::end_runs();
        }
        Some(_) => return Err("Keep or stop the agents' runs.".into()),
    }
    QUIT_CONFIRMED.store(true, Ordering::SeqCst);
    app.exit(0);
    Ok(())
}
