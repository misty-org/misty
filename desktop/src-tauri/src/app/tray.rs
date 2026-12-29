use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock,
};

use serde::Serialize;
use tauri::{
    menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{TrayIcon, TrayIconBuilder},
    AppHandle, DynRuntime, Emitter, Manager, Runtime,
};

const TRAY_ID: &str = "misty";

static HIDDEN: AtomicBool = AtomicBool::new(false);

pub fn hidden() -> bool {
    HIDDEN.load(Ordering::SeqCst)
}
const OPEN: &str = "tray_open";
const RESTART: &str = "tray_restart";
pub(super) const QUIT: &str = "tray_quit";
const STOP_SCREEN: &str = "tray_stop_screen";
const BUDDY: &str = "tray_buddy";
const UPDATES: &str = "tray_updates";
const SETTINGS: &str = "tray_settings";

const CHECK_UPDATES_EVENT: &str = "misty://tray-check-updates";
const SHORTCUT_EVENT: &str = "misty://shortcut-command";
const OPEN_SETTINGS_COMMAND: &str = "app.open_settings";

#[cfg(not(target_os = "macos"))]
const TRAY_ICON: &[u8] = include_bytes!("../../icons/32x32.png");

#[derive(Default)]
struct TrayMenuState {
    update: Option<String>,
}

static APP: OnceLock<AppHandle<DynRuntime>> = OnceLock::new();

#[path = "tray_glyphs.rs"]
mod glyphs;
use glyphs::{set_glyphs, Glyph};
#[path = "tray_windows.rs"]
mod windows;
pub(crate) use windows::show_main_window;
use windows::to_main_window;

struct BuiltMenu {
    menu: Menu<DynRuntime>,
    glyphs: Vec<Option<Glyph>>,
}

pub struct MistyTrayState {
    _tray_icon: TrayIcon<DynRuntime>,
    menu: Mutex<TrayMenuState>,
}

pub fn setup(app: &tauri::App<DynRuntime>) -> Result<(), String> {
    let handle = app.handle();
    let built = build_menu(handle, &TrayMenuState::default())?;
    let builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Misty")
        .menu(&built.menu)
        .show_menu_on_left_click(cfg!(not(windows)));
    #[cfg(target_os = "macos")]
    let builder = builder.icon_templated(super::tray_mark::image());
    #[cfg(not(target_os = "macos"))]
    let builder = builder.icon(
        tauri::image::Image::from_bytes(TRAY_ICON)
            .map_err(|error| format!("Could not load Misty tray icon: {error}"))?,
    );
    let tray_icon = builder
        .on_tray_icon_event(|tray, event| {
            #[cfg(windows)]
            if let tauri::tray::TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            } = event
            {
                let _ = show_main_window(tray.app_handle());
            }
            #[cfg(not(windows))]
            let _ = (tray, event);
        })
        .build(handle)
        .map_err(|error| format!("Could not create Misty tray icon: {error}"))?;
    app.manage(MistyTrayState {
        _tray_icon: tray_icon,
        menu: Mutex::new(TrayMenuState::default()),
    });
    let _ = APP.set(handle.clone());
    set_glyphs(handle, built.glyphs);
    Ok(())
}

fn build_menu(app: &AppHandle<DynRuntime>, state: &TrayMenuState) -> Result<BuiltMenu, String> {
    let error = |error: tauri::Error| format!("Could not build the menu bar menu: {error}");
    let menu = Menu::new(app).map_err(error)?;
    let mut glyphs: Vec<Option<Glyph>> = Vec::new();
    let mut add = |item: &dyn IsMenuItem<DynRuntime>, glyph: Option<Glyph>| -> Result<(), String> {
        menu.append(item).map_err(error)?;
        glyphs.push(glyph);
        Ok(())
    };
    let item = |id: &str, text: &str, enabled: bool, accelerator: Option<&str>| {
        MenuItem::with_id(app, id, text, enabled, accelerator).map_err(error)
    };
    let separator = || PredefinedMenuItem::separator(app).map_err(error);

    let version = format!("Misty {}", app.package_info().version);
    add(&item("tray_version", &version, false, None)?, None)?;
    add(&separator()?, None)?;

    #[cfg(any(target_os = "macos", windows))]
    if crate::buddy::screen_in_use() {
        add(
            &item(STOP_SCREEN, "Device use is on — Stop", true, None)?,
            Some(Glyph::Symbol("hand.raised")),
        )?;
    }
    #[cfg(any(target_os = "macos", windows))]
    add(
        &item(BUDDY, "Buddy", true, None)?,
        Some(Glyph::Symbol("sparkles")),
    )?;

    add(&separator()?, None)?;
    let updates = match &state.update {
        Some(version) => format!("Update to Misty {version}"),
        None => "Check for Updates".to_string(),
    };
    add(
        &item(UPDATES, &updates, true, None)?,
        Some(Glyph::Symbol("arrow.down.circle")),
    )?;
    add(
        &item(SETTINGS, "Settings", true, Some("CmdOrCtrl+,"))?,
        Some(Glyph::Symbol("gearshape")),
    )?;
    add(
        &item(OPEN, "Open Misty", true, None)?,
        Some(Glyph::Symbol("macwindow")),
    )?;
    add(
        &item(RESTART, "Restart Misty", true, None)?,
        Some(Glyph::Symbol("arrow.clockwise")),
    )?;
    add(
        &item(QUIT, "Quit Misty", true, Some("CmdOrCtrl+Q"))?,
        Some(Glyph::Symbol("power")),
    )?;
    Ok(BuiltMenu { menu, glyphs })
}

pub(crate) fn refresh(app: &AppHandle<DynRuntime>) {
    let Some(tray_state) = app.try_state::<MistyTrayState>() else {
        return;
    };
    let Ok(state) = tray_state.menu.lock() else {
        return;
    };
    let Ok(built) = build_menu(app, &state) else {
        return;
    };
    drop(state);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_menu(Some(built.menu));
    }
    set_glyphs(app, built.glyphs);
}

pub(crate) fn show_count(app: &AppHandle<DynRuntime>, text: Option<&str>) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let tooltip = match text {
        Some(text) => format!("Misty, {text} new"),
        None => "Misty".to_string(),
    };
    let _ = tray.set_tooltip(Some(tooltip));
    #[cfg(target_os = "macos")]
    let _ = tray.set_title(text);
    #[cfg(not(target_os = "macos"))]
    if let Ok(base) = tauri::image::Image::from_bytes(TRAY_ICON) {
        let (width, height) = (base.width(), base.height());
        let mut pixels = base.rgba().to_vec();
        if let Some(text) = text {
            super::badge::draw_bubble(&mut pixels, width, text, width * 9 / 16);
        }
        let _ = tray.set_icon(Some(tauri::image::Image::new_owned(pixels, width, height)));
    }
}

pub(crate) fn changed() {
    if let Some(app) = APP.get() {
        refresh(app);
    }
}

fn update(app: &AppHandle<DynRuntime>, change: impl FnOnce(&mut TrayMenuState) -> bool) {
    let Some(tray_state) = app.try_state::<MistyTrayState>() else {
        return;
    };
    let changed = match tray_state.menu.lock() {
        Ok(mut state) => change(&mut state),
        Err(_) => false,
    };
    if changed {
        refresh(app);
    }
}

pub fn handle_menu_event(app: &AppHandle<DynRuntime>, id: &str) {
    match id {
        OPEN => {
            let _ = show_main_window(app);
        }
        RESTART => app.request_restart(),
        QUIT => app.exit(0),
        #[cfg(any(target_os = "macos", windows))]
        STOP_SCREEN => crate::buddy::buddy_stop(),
        #[cfg(any(target_os = "macos", windows))]
        BUDDY => {
            let _ = crate::buddy::bar::toggle_bar();
        }
        UPDATES => to_main_window(app, CHECK_UPDATES_EVENT, ()),
        SETTINGS => to_main_window(app, SHORTCUT_EVENT, OPEN_SETTINGS_COMMAND),
        _ => {}
    }
}

#[tauri::command]
pub fn tray_update(
    webview: tauri::Webview,
    app: AppHandle<DynRuntime>,
    version: String,
) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only Misty's own windows can change the menu bar.".into());
    }
    let version = version.trim().chars().take(40).collect::<String>();
    let found = (!version.is_empty()).then_some(version);
    update(&app, |state| {
        let changed = state.update != found;
        state.update = found;
        changed
    });
    Ok(())
}

#[tauri::command]
pub fn app_set_tray_hidden(
    webview: tauri::Webview,
    app: AppHandle<DynRuntime>,
    hidden: bool,
) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only the main workspace can change the icon".into());
    }
    HIDDEN.store(hidden, Ordering::SeqCst);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        tray.set_visible(!hidden)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}
