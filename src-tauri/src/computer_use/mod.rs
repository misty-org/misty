// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
//! Computer use: an outside engine sees and works the person's screen with Misty's own cursor.
//!
//! ccgui ships this as a separate stdio MCP binary that an engine spawns. In Misty the tools are
//! offered through Misty's own local MCP server (`engines/mcp.rs`), only to a run the person sent
//! with computer use turned on, and every call passes the same native gate as any other tool
//! (`agents/run_control/tool_policy.rs`) with the mode the run started in: Ask asks before each
//! action, Auto and Bypass go on, and Plan only looks. What stays here:
//! - the OS permission status and the System Settings links (macOS is the only platform that
//!   gates this; elsewhere the driver works as it is),
//! - Escape to stop, watched while an engine acts,
//! - the virtual cursor (overlay.rs).

pub(crate) mod annotations;
mod ax;
pub(crate) mod browser_bridge;
pub(crate) mod clocks;
pub(crate) mod copilot;
pub(crate) mod driver;
pub(crate) mod global_dictation;
pub(crate) mod hotkeys;
pub(crate) mod local_commands;
pub(crate) mod macos_onboarding;
pub(crate) mod overlay;
pub(crate) mod proactive;
pub(crate) mod rich_card;
pub(crate) mod safety_gate;
pub(crate) mod speech_reply;
pub(crate) mod sticky;
pub(crate) mod tools;
pub(crate) mod tts;
pub(crate) mod win_platform;

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const STOPPED_EVENT: &str = "misty://computer-use-stopped";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionStatus {
    pub accessibility: bool,
    pub screen_recording: bool,
    pub microphone: String,
    pub os_permissions_required: bool,
    pub active: bool,
    pub app_name: String,
    pub app_path: String,
    pub bundle_id: Option<String>,
    pub is_app_bundle: bool,
}

pub fn permission_status() -> PermissionStatus {
    let identity = macos_onboarding::app_identity();
    PermissionStatus {
        accessibility: driver::accessibility_granted(),
        screen_recording: driver::screen_recording_granted(),
        microphone: macos_onboarding::microphone_status(),
        os_permissions_required: cfg!(target_os = "macos"),
        active: !active().is_empty(),
        app_name: identity.app_name,
        app_path: identity.app_path,
        bundle_id: identity.bundle_id,
        is_app_bundle: identity.is_app_bundle,
    }
}

#[tauri::command]
pub fn computer_use_permission_status() -> PermissionStatus {
    permission_status()
}

#[tauri::command]
pub fn computer_use_open_permission_settings(kind: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let url = match kind.as_str() {
            "accessibility" => {
                let _ = crate::agents::macos_screen::accessibility::request_prompt();
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
            }
            "screenRecording" => {
                let _ = objc2_core_graphics::CGRequestScreenCaptureAccess();
                "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
            }
            "microphone" => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
            }
            other => return Err(format!("There's no settings pane named {other}.")),
        };
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|error| format!("Couldn't open System Settings: {error}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = kind;
        Err("Only macOS asks for these permissions.".into())
    }
}

static ACTIVE: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
static STOPPED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
static WATCHING: AtomicBool = AtomicBool::new(false);
static ACTING: AtomicBool = AtomicBool::new(false);

thread_local! {
    static CURRENT_RUN: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn active() -> std::sync::MutexGuard<'static, HashSet<String>> {
    ACTIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn stopped_runs() -> std::sync::MutexGuard<'static, HashSet<String>> {
    STOPPED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn stopped() -> bool {
    CURRENT_RUN.with(|run| stopped_runs().contains(run.borrow().as_str()))
}

fn escape_down() -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2_core_graphics::{CGEventSource, CGEventSourceStateID};
        const VK_ESCAPE: u16 = 0x35;
        CGEventSource::key_state(CGEventSourceStateID::HIDSystemState, VK_ESCAPE)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
        // SAFETY: a plain query of the key's state.
        (unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) } as u16 & 0x8000) != 0
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        false
    }
}

fn watch_escape(app: &AppHandle) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(40));
        let runs: Vec<String> = active().iter().cloned().collect();
        if runs.is_empty() {
            WATCHING.store(false, Ordering::SeqCst);
            if !active().is_empty() && !WATCHING.swap(true, Ordering::SeqCst) {
                continue;
            }
            return;
        }
        if ACTING.load(Ordering::SeqCst) || !escape_down() {
            continue;
        }
        for run in runs {
            stop_run(&app, &run);
        }
    });
}

fn stop_run<R: tauri::Runtime>(app: &AppHandle<R>, run_id: &str) {
    stopped_runs().insert(run_id.to_string());
    let ended = remove_active(run_id);
    speech_reply::stop();
    overlay::hide();
    annotations::clear();
    let _ = crate::engines::runs::cancel(run_id);
    let _ = app.emit(STOPPED_EVENT, serde_json::json!({ "runId": run_id }));
    if ended {
        crate::app::tray::changed();
    }
}

pub(crate) fn screen_in_use() -> bool {
    !active().is_empty()
}

fn remove_active(run_id: &str) -> bool {
    let mut runs = active();
    runs.remove(run_id) && runs.is_empty()
}

pub(crate) fn release(run_id: &str) {
    let ended = remove_active(run_id);
    stopped_runs().remove(run_id);
    if ended {
        crate::app::tray::changed();
    }
    if active().is_empty() {
        overlay::hide();
    }
}

#[tauri::command]
pub fn computer_use_stop(app: AppHandle) {
    stop_all(&app);
}

fn stop_all<R: tauri::Runtime>(app: &AppHandle<R>) {
    let runs: Vec<String> = active().iter().cloned().collect();
    for run in runs {
        stop_run(app, &run);
    }
    annotations::clear();
    rich_card::dismiss();
    win_platform::set_edge_glow(false, false);
    copilot::stop_active();
}

pub(crate) fn acting<T>(app: &AppHandle, run_id: &str, work: impl FnOnce() -> T) -> T {
    let started = {
        let mut runs = active();
        let first = runs.is_empty();
        runs.insert(run_id.to_string());
        first
    };
    if started {
        crate::app::tray::changed();
    }
    watch_escape(app);
    CURRENT_RUN.with(|run| *run.borrow_mut() = run_id.to_string());
    ACTING.store(true, Ordering::SeqCst);
    let result = work();
    ACTING.store(false, Ordering::SeqCst);
    CURRENT_RUN.with(|run| run.borrow_mut().clear());
    result
}

pub fn init(app: &AppHandle) {
    overlay::init(app);
    annotations::init(app);
    rich_card::init(app);
    tts::init(app);
    clocks::init(app);
    proactive::init(app);
    copilot::init(app);
    hotkeys::init(app);
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "bench_tests.rs"]
mod bench_tests;
