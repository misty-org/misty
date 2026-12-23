// 7-state companion cursor.
//! Buddy's floating companion cursor: a small transparent, click-through, always-on-top window that
//! glides to targets and shows the 7 live states (`idle`, `listening`, `thinking`, `working`,
//! `paused`, `error`, `done`) plus an optional short action label.

use crate::browser::site_data::app_store::OwnStore;
use serde::Serialize;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

pub(crate) const LABEL: &str = "misty-buddy-cursor";
pub const COMPANION_EVENT: &str = "misty://companion-state";
const WIDTH: f64 = 240.0;
const HEIGHT: f64 = 72.0;
const HOTSPOT: (f64, f64) = (26.0, 22.0);
const GLIDE_PX_PER_SEC: f64 = 2200.0;
const GLIDE_MAX_SECS: f64 = 0.45;
const IDLE_HIDE_SECS: u64 = 30;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CompanionMood {
    #[default]
    Idle,
    Listening,
    Thinking,
    Working,
    Paused,
    Error,
    Done,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionStatePayload {
    pub mood: CompanionMood,
    pub caption: Option<String>,
}

struct Inner {
    visible: bool,
    mood: CompanionMood,
    caption: Option<String>,
    pos: (f64, f64),
    target: (f64, f64),
    generation: u64,
    last_event: Instant,
}

static INNER: LazyLock<Mutex<Inner>> = LazyLock::new(|| {
    Mutex::new(Inner {
        visible: false,
        mood: CompanionMood::Idle,
        caption: None,
        pos: (0.0, 0.0),
        target: (0.0, 0.0),
        generation: 0,
        last_event: Instant::now(),
    })
});
static APP: OnceLock<AppHandle> = OnceLock::new();

fn inner() -> std::sync::MutexGuard<'static, Inner> {
    INNER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        loop {
            interval.tick().await;
            let idle = {
                let held = inner();
                held.visible
                    && held.mood != CompanionMood::Paused
                    && held.last_event.elapsed() > Duration::from_secs(IDLE_HIDE_SECS)
            };
            if idle {
                hide();
            }
        }
    });
}

fn on_main(op: impl FnOnce() + Send + 'static) {
    if let Some(app) = APP.get() {
        let _ = app.run_on_main_thread(op);
    }
}

fn ensure_window() -> Result<(), String> {
    let app = APP.get().ok_or("The companion window isn't set up yet.")?;
    if app.get_webview_window(LABEL).is_some() {
        return Ok(());
    }
    let (send, receive) = std::sync::mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let result = tauri::WebviewWindowBuilder::new(
            &handle,
            LABEL,
            tauri::WebviewUrl::App("index.html".into()),
        )
        .initialization_script("window.__MISTY_VIEW__ = \"cursor\";")
        .own_store()
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .inner_size(WIDTH, HEIGHT)
        .visible(false)
        .build()
        .map(|window| {
            let _ = window.set_ignore_cursor_events(true);
        })
        .map_err(|error| format!("Couldn't make the companion window: {error}"));
        let _ = send.send(result);
    })
    .map_err(|error| error.to_string())?;
    receive
        .recv()
        .map_err(|_| "The companion window never answered.".to_string())?
}

fn emit_mood(mood: CompanionMood, caption: Option<String>) {
    if let Some(app) = APP.get() {
        let _ = app.emit_to(
            LABEL,
            COMPANION_EVENT,
            CompanionStatePayload { mood, caption },
        );
    }
}

pub(crate) fn current_mood() -> CompanionMood {
    inner().mood
}

fn place(window: &tauri::WebviewWindow, x: f64, y: f64) {
    let _ = window.set_position(tauri::LogicalPosition::new(x, y));
}

fn present(window: &tauri::WebviewWindow) {
    let _ = window.show();
}

pub(crate) fn current_state() -> CompanionStatePayload {
    let held = inner();
    CompanionStatePayload {
        mood: held.mood,
        caption: held.caption.clone(),
    }
}

fn default_anchor_coords() -> (f64, f64) {
    if let Some((x, y)) = super::driver::current_pointer_location() {
        return (f64::from(x) + 28.0, f64::from(y) - 18.0);
    }
    if let Ok((display, _, _)) = super::driver::display_geometry(None) {
        let scale = if display.scale > 0.0 {
            display.scale
        } else {
            1.0
        };
        let logical_w = f64::from(display.width) / scale;
        let logical_h = f64::from(display.height) / scale;
        return (
            f64::from(display.x) + logical_w * 0.5 + 180.0,
            f64::from(display.y) + logical_h - 160.0,
        );
    }
    (480.0, 360.0)
}

pub(crate) fn show_state(mood: CompanionMood, coords: Option<(f64, f64)>, caption: Option<String>) {
    let clean_caption = caption
        .map(|s| s.trim().chars().take(48).collect::<String>())
        .filter(|s| !s.is_empty());
    let already_visible = {
        let mut held = inner();
        held.mood = mood;
        held.caption = clean_caption.clone();
        held.last_event = Instant::now();
        held.visible
    };
    if let Some((x, y)) = coords {
        show_at_with_state(x, y, mood, clean_caption);
    } else if already_visible {
        emit_mood(mood, clean_caption);
    } else if mood != CompanionMood::Idle {
        // Pop Buddy's floating cursor out near the pointer even for Accessibility/voice/thinking
        // turns that haven't dispatched a raw mouse coordinate yet.
        let (ax, ay) = default_anchor_coords();
        show_at_with_state(ax, ay, mood, clean_caption);
    }
}

/// Gently glide Buddy's floating cursor across a short arc so the person can see it working.
pub(crate) fn preview_glide() {
    let (cx, cy) = default_anchor_coords();
    let (ox, oy) = if let Ok((display, _, _)) = super::driver::display_geometry(None) {
        let scale = if display.scale > 0.0 {
            display.scale
        } else {
            1.0
        };
        let logical_w = f64::from(display.width) / scale;
        let logical_h = f64::from(display.height) / scale;
        (
            f64::from(display.x) + logical_w * 0.5,
            f64::from(display.y) + logical_h * 0.42,
        )
    } else {
        (cx, cy)
    };
    show_at_with_state(
        cx,
        cy,
        CompanionMood::Listening,
        Some("Buddy is here".into()),
    );
    let after_first = inner().generation;
    tauri::async_runtime::spawn(async move {
        let waypoints = [
            (
                ox - 160.0,
                oy - 30.0,
                CompanionMood::Thinking,
                "Thinking…",
                550u64,
            ),
            (
                ox + 120.0,
                oy + 20.0,
                CompanionMood::Working,
                "Gliding…",
                550u64,
            ),
            (ox, oy - 60.0, CompanionMood::Done, "Ready", 650u64),
        ];
        let mut expected_gen = after_first;
        for (wx, wy, mood, label, wait_ms) in waypoints {
            tokio::time::sleep(Duration::from_millis(wait_ms)).await;
            if inner().generation != expected_gen {
                return;
            }
            show_at_with_state(wx, wy, mood, Some(label.into()));
            expected_gen = inner().generation;
        }
        tokio::time::sleep(Duration::from_millis(1200)).await;
        if inner().generation == expected_gen {
            hide();
        }
    });
}

#[tauri::command]
pub fn buddy_cursor_state() -> CompanionStatePayload {
    current_state()
}

#[tauri::command]
pub fn buddy_preview_cursor(webview: tauri::Webview) -> Result<(), String> {
    let label = webview.label();
    if label == super::bar::LABEL
        || label == super::annotations::LABEL
        || crate::browser::app_windows::is_person_window(label)
    {
        preview_glide();
        Ok(())
    } else {
        Err("Only Misty windows can preview the Buddy cursor.".into())
    }
}

pub(crate) fn show_at(x: f64, y: f64) {
    let (mood, caption) = {
        let held = inner();
        (
            if held.mood == CompanionMood::Idle {
                CompanionMood::Working
            } else {
                held.mood
            },
            held.caption.clone(),
        )
    };
    show_at_with_state(x, y, mood, caption);
}

fn show_at_with_state(x: f64, y: f64, mood: CompanionMood, caption: Option<String>) {
    if ensure_window().is_err() {
        return;
    }
    let Some(window) = APP.get().and_then(|app| app.get_webview_window(LABEL)) else {
        return;
    };
    let target = (x - HOTSPOT.0, y - HOTSPOT.1);
    let (first_show, generation) = {
        let mut held = inner();
        let first_show = !held.visible;
        held.visible = true;
        held.mood = mood;
        held.caption = caption.clone();
        held.target = target;
        held.generation += 1;
        held.last_event = Instant::now();
        if first_show {
            held.pos = target;
        }
        (first_show, held.generation)
    };
    emit_mood(mood, caption);
    if first_show {
        on_main(move || {
            place(&window, target.0, target.1);
            present(&window);
        });
        return;
    }
    tauri::async_runtime::spawn(async move {
        loop {
            let (from, to, current) = {
                let held = inner();
                (held.pos, held.target, held.generation)
            };
            if current != generation {
                return;
            }
            let (dx, dy) = (to.0 - from.0, to.1 - from.1);
            let distance = (dx * dx + dy * dy).sqrt();
            if distance < 1.0 {
                let last = window.clone();
                on_main(move || place(&last, to.0, to.1));
                inner().pos = to;
                return;
            }
            let total = (distance / GLIDE_PX_PER_SEC).min(GLIDE_MAX_SECS);
            let frame = 1.0 / 60.0;
            let share = (frame / total).min(1.0);
            let next = (from.0 + dx * share, from.1 + dy * share);
            let step = window.clone();
            on_main(move || place(&step, next.0, next.1));
            inner().pos = next;
            tokio::time::sleep(Duration::from_secs_f64(frame)).await;
        }
    });
}

pub(crate) fn hide() {
    {
        let mut held = inner();
        held.visible = false;
        held.mood = CompanionMood::Idle;
        held.caption = None;
        held.generation += 1;
    }
    emit_mood(CompanionMood::Idle, None);
    if let Some(window) = APP.get().and_then(|app| app.get_webview_window(LABEL)) {
        on_main(move || {
            let _ = window.hide();
        });
    }
}
