// Adapted from Freefall (MIT, Copyright (c) 2026 Walid Boulanouar), Draw.swift & DrawOverlay.swift.
//! Full-screen click-through Freefall drawing & annotation overlay:
//! supports `label`, `box`, `highlight`, `circle`, `ellipse`, `line`, `arrow`, `step`, and `card`
//! with semantic color tones, `keep` persistence, and automatic 6-second fade for transient marks.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::browser::site_data::app_store::OwnStore;

use super::driver::{display_geometry, DisplayInfo};

pub(crate) const LABEL: &str = "misty-computer-annotations";
pub const ANNOTATIONS_EVENT: &str = "misty://computer-annotations";

/// Freefall `DrawLimits`: max 24 drawings on screen, 6 s transient lifetime unless `keep: true`.
const MAX_ON_SCREEN: usize = 24;
const TRANSIENT_LIFE: Duration = Duration::from_secs(6);
const KEPT_IDLE_LIFE: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AnnotationKind {
    Label,
    Box,
    Highlight,
    Circle,
    Ellipse,
    Line,
    Arrow,
    Step,
    Card,
}

impl AnnotationKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "label" | "point" => Some(Self::Label),
            "box" | "rect" | "rectangle" => Some(Self::Box),
            "highlight" | "marker" => Some(Self::Highlight),
            "circle" => Some(Self::Circle),
            "ellipse" | "oval" => Some(Self::Ellipse),
            "line" => Some(Self::Line),
            "arrow" => Some(Self::Arrow),
            "step" | "badge" => Some(Self::Step),
            "card" | "callout" | "answer" => Some(Self::Card),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScreenAnnotation {
    pub id: u64,
    pub kind: AnnotationKind,
    /// Display-local logical X coordinate (CSS pixels inside the overlay window).
    pub x: f64,
    /// Display-local logical Y coordinate (CSS pixels inside the overlay window).
    pub y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_y: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default)]
    pub keep: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationsSnapshot {
    pub items: Vec<ScreenAnnotation>,
}

struct StoredAnnotation {
    item: ScreenAnnotation,
    created_at: Instant,
}

struct Bounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

struct State {
    items: Vec<StoredAnnotation>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State { items: Vec::new() }));
static APP: OnceLock<AppHandle> = OnceLock::new();

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            interval.tick().await;
            let (changed, remaining) = {
                let mut held = state();
                let before = held.items.len();
                let now = Instant::now();
                held.items.retain(|entry| {
                    let ttl = if entry.item.keep {
                        KEPT_IDLE_LIFE
                    } else {
                        TRANSIENT_LIFE
                    };
                    now.saturating_duration_since(entry.created_at) < ttl
                });
                let after = held.items.len();
                let snapshot: Vec<ScreenAnnotation> =
                    held.items.iter().map(|e| e.item.clone()).collect();
                (before != after, snapshot)
            };
            if changed {
                emit_items(&remaining);
                if remaining.is_empty() {
                    hide_window();
                }
            }
        }
    });
}

fn display_logical_bounds(display: &DisplayInfo) -> Bounds {
    let scale = if display.scale > 0.0 {
        display.scale
    } else {
        1.0
    };
    Bounds {
        x: f64::from(display.x),
        y: f64::from(display.y),
        width: (f64::from(display.width) / scale).max(1.0),
        height: (f64::from(display.height) / scale).max(1.0),
    }
}

fn frame_to_display_local(
    x: f64,
    y: f64,
    frame_w: u32,
    frame_h: u32,
    display: &DisplayInfo,
) -> (f64, f64) {
    let bounds = display_logical_bounds(display);
    let lx = (x * bounds.width / f64::from(frame_w.max(1))).clamp(0.0, bounds.width);
    let ly = (y * bounds.height / f64::from(frame_h.max(1))).clamp(0.0, bounds.height);
    (lx, ly)
}

fn ensure_window(bounds: &Bounds) -> Result<(), String> {
    let app = APP.get().ok_or("The drawing overlay isn't set up yet.")?;
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = app.clone();
    let (bx, by, bw, bh) = (bounds.x, bounds.y, bounds.width, bounds.height);
    app.run_on_main_thread(move || {
        let result = if let Some(window) = handle.get_webview_window(LABEL) {
            let _ = window.set_position(tauri::LogicalPosition::new(bx, by));
            let _ = window.set_size(tauri::LogicalSize::new(bw, bh));
            let _ = window.set_ignore_cursor_events(true);
            let _ = window.show();
            Ok(())
        } else {
            tauri::WebviewWindowBuilder::new(
                &handle,
                LABEL,
                tauri::WebviewUrl::App("index.html".into()),
            )
            .initialization_script("window.__MISTY_VIEW__ = \"annotations\";")
            .own_store()
            .transparent(true)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
            .focused(false)
            .position(bx, by)
            .inner_size(bw, bh)
            .visible(true)
            .build()
            .map(|window| {
                let _ = window.set_ignore_cursor_events(true);
            })
            .map_err(|error| format!("Couldn't create drawing overlay: {error}"))
        };
        let _ = tx.send(result);
    })
    .map_err(|error| error.to_string())?;
    rx.recv()
        .map_err(|_| "The drawing overlay never answered.".to_string())?
}

fn hide_window() {
    if let Some(app) = APP.get() {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(window) = handle.get_webview_window(LABEL) {
                let _ = window.hide();
            }
        });
    }
}

fn emit_items(items: &[ScreenAnnotation]) {
    if let Some(app) = APP.get() {
        let _ = app.emit_to(
            LABEL,
            ANNOTATIONS_EVENT,
            AnnotationsSnapshot {
                items: items.to_vec(),
            },
        );
    }
}

pub(crate) fn snapshot() -> AnnotationsSnapshot {
    AnnotationsSnapshot {
        items: state().items.iter().map(|e| e.item.clone()).collect(),
    }
}

pub(crate) fn show_centered_label(text: &str, display_id: Option<u32>) -> Result<String, String> {
    let (display, fw, fh) = display_geometry(display_id)?;
    add_from_frame(
        DrawInput {
            kind: AnnotationKind::Label,
            x: f64::from(fw) * 0.5,
            y: f64::from(fh) * 0.4,
            text: Some(text.to_string()),
            clear_previous: true,
            keep: true,
            display_id,
            ..DrawInput::default()
        },
    )?;
    Ok(format!("Labeled \"{text}\" on {}.", display.name))
}

#[derive(Debug, Clone)]
pub(crate) struct DrawInput {
    pub kind: AnnotationKind,
    pub x: f64,
    pub y: f64,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub radius: Option<f64>,
    pub to_x: Option<f64>,
    pub to_y: Option<f64>,
    pub step: Option<u32>,
    pub color: Option<String>,
    pub text: Option<String>,
    pub clear_previous: bool,
    pub keep: bool,
    pub display_id: Option<u32>,
}

impl Default for DrawInput {
    fn default() -> Self {
        Self {
            kind: AnnotationKind::Label,
            x: 0.0,
            y: 0.0,
            width: None,
            height: None,
            radius: None,
            to_x: None,
            to_y: None,
            step: None,
            color: None,
            text: None,
            clear_previous: false,
            keep: false,
            display_id: None,
        }
    }
}

fn sanitize_color(raw: Option<String>) -> Option<String> {
    let token = raw?.trim().to_ascii_lowercase();
    match token.as_str() {
        "blue" | "red" | "green" | "amber" | "yellow" | "orange" | "violet" | "purple"
        | "teal" | "cyan" | "pink" => Some(match token.as_str() {
            "yellow" => "amber".into(),
            "purple" => "violet".into(),
            "cyan" => "teal".into(),
            other => other.into(),
        }),
        _ => None,
    }
}

pub(crate) fn add_from_frame(input: DrawInput) -> Result<String, String> {
    let (display, fw, fh) = display_geometry(input.display_id)?;
    let bounds = display_logical_bounds(&display);
    let (lx, ly) = frame_to_display_local(input.x, input.y, fw, fh, &display);
    let lw = input
        .width
        .map(|w| (w * bounds.width / f64::from(fw.max(1))).max(4.0));
    let lh = input
        .height
        .map(|h| (h * bounds.height / f64::from(fh.max(1))).max(4.0));
    let lr = input
        .radius
        .map(|r| (r * bounds.width / f64::from(fw.max(1))).clamp(8.0, 420.0));
    let (ltx, lty) = match (input.to_x, input.to_y) {
        (Some(tx), Some(ty)) => {
            let (px, py) = frame_to_display_local(tx, ty, fw, fh, &display);
            (Some(px), Some(py))
        }
        _ => (None, None),
    };
    let max_chars = if input.kind == AnnotationKind::Card {
        600
    } else {
        160
    };
    let clean_text = input
        .text
        .map(|s| s.trim().chars().take(max_chars).collect::<String>())
        .filter(|s| !s.is_empty());

    let item = ScreenAnnotation {
        id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        kind: input.kind.clone(),
        x: lx,
        y: ly,
        width: lw,
        height: lh,
        radius: lr,
        to_x: ltx,
        to_y: lty,
        step: input.step.map(|n| n.clamp(1, 99)),
        color: sanitize_color(input.color),
        text: clean_text.clone(),
        keep: input.keep,
    };

    let items: Vec<ScreenAnnotation> = {
        let mut held = state();
        if input.clear_previous {
            held.items.clear();
        }
        held.items.push(StoredAnnotation {
            item,
            created_at: Instant::now(),
        });
        while held.items.len() > MAX_ON_SCREEN {
            if let Some(pos) = held.items.iter().position(|e| !e.item.keep) {
                held.items.remove(pos);
            } else {
                held.items.remove(0);
            }
        }
        held.items.iter().map(|e| e.item.clone()).collect()
    };

    if APP.get().is_some() {
        ensure_window(&bounds)?;
        emit_items(&items);
    }

    // Also fly the Freefall companion cursor to the drawn target in Guide/Dry-run flows.
    super::overlay::show_state(
        super::overlay::CompanionMood::Working,
        Some((bounds.x + lx, bounds.y + ly)),
        clean_text.clone(),
    );

    let kind_name = format!("{:?}", input.kind);
    Ok(match clean_text {
        Some(label) => format!("{kind_name} \"{label}\" drawn at ({lx:.0}, {ly:.0})."),
        None => format!("{kind_name} drawn at ({lx:.0}, {ly:.0})."),
    })
}

pub(crate) fn clear() {
    {
        let mut held = state();
        held.items.clear();
    }
    emit_items(&[]);
    hide_window();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_display() -> DisplayInfo {
        DisplayInfo {
            id: 1,
            name: "Main".into(),
            x: 0,
            y: 0,
            width: 3024,
            height: 1964,
            scale: 2.0,
            primary: true,
        }
    }

    #[test]
    fn maps_frame_pixels_to_display_logical_coordinates() {
        let display = sample_display();
        let (lx, ly) = frame_to_display_local(784.0, 509.0, 1568, 1018, &display);
        assert!((lx - 756.0).abs() < 0.5);
        assert!((ly - 491.0).abs() < 0.5);
    }

    #[test]
    fn clamps_out_of_bounds_coordinates_inside_display() {
        let display = sample_display();
        let (lx, ly) = frame_to_display_local(-50.0, 9999.0, 1568, 1018, &display);
        assert_eq!(lx, 0.0);
        assert!((ly - 982.0).abs() < 0.5);
    }

    #[test]
    fn parses_all_freefall_shapes_and_aliases() {
        assert_eq!(AnnotationKind::parse("circle"), Some(AnnotationKind::Circle));
        assert_eq!(AnnotationKind::parse("arrow"), Some(AnnotationKind::Arrow));
        assert_eq!(AnnotationKind::parse("highlight"), Some(AnnotationKind::Highlight));
        assert_eq!(AnnotationKind::parse("step"), Some(AnnotationKind::Step));
        assert_eq!(AnnotationKind::parse("card"), Some(AnnotationKind::Card));
        assert_eq!(AnnotationKind::parse("rect"), Some(AnnotationKind::Box));
        assert_eq!(AnnotationKind::parse("oval"), Some(AnnotationKind::Ellipse));
    }
}
