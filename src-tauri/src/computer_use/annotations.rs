// Adapted from Freefall (MIT, Copyright (c) 2026 Walid Boulanouar), Draw.swift & DrawOverlay.swift.
//! Full-screen click-through per-monitor Buddy drawing & annotation overlay:
//! supports `label`, `box`, `highlight`, `circle`, `ellipse`, `line`, `arrow`, `step`, `card`,
//! `math` (KaTeX), and sanitized `svg` with semantic color tones, `clipRect` window clipping,
//! `keep` persistence, automatic 6-second fade for transient marks, screen-edge active glow,
//! and OS capture exclusion (`sharingType = .none` / `WDA_EXCLUDEFROMCAPTURE`).

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use regex::Regex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::browser::site_data::app_store::OwnStore;

use super::driver::{display_geometry, DisplayInfo};

pub(crate) const LABEL: &str = "misty-computer-annotations";
pub(crate) const LABEL_PREFIX: &str = "misty-computer-annotations-";
pub const ANNOTATIONS_EVENT: &str = "misty://computer-annotations";

/// Freefall `DrawLimits`: max 24 drawings on screen, 6 s transient lifetime unless `keep: true`.
const MAX_ON_SCREEN: usize = 24;
const TRANSIENT_LIFE: Duration = Duration::from_secs(6);
const KEPT_IDLE_LIFE: Duration = Duration::from_secs(45);
const MAX_SVG_CHARS: usize = 24_000;
const MAX_MATH_CHARS: usize = 2_000;

/// Returns true for primary or per-monitor annotation overlay window labels.
pub(crate) fn is_annotation_label(label: &str) -> bool {
    label == LABEL
        || label
            .strip_prefix(LABEL_PREFIX)
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

fn label_for_display(display: &DisplayInfo) -> String {
    if display.primary {
        LABEL.to_string()
    } else {
        format!("{LABEL_PREFIX}{}", display.id)
    }
}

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
    /// Inline or display LaTeX equation rendered via KaTeX (`trust: false`).
    Math,
    /// Strictly sanitized inline vector SVG (zero scripts, zero external refs, zero handlers).
    Svg,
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
            "math" | "latex" | "equation" => Some(Self::Math),
            "svg" | "vector" | "sketch" => Some(Self::Svg),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ClipRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScreenAnnotation {
    pub id: u64,
    pub kind: AnnotationKind,
    #[serde(default)]
    pub display_id: u32,
    /// Display-local logical X coordinate (CSS pixels inside that monitor's overlay window).
    pub x: f64,
    /// Display-local logical Y coordinate (CSS pixels inside that monitor's overlay window).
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub svg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clip_rect: Option<ClipRect>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_window_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_tier: Option<u8>,
    #[serde(default)]
    pub sketchy: bool,
    #[serde(default)]
    pub keep: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GlowState {
    pub active: bool,
    pub waiting: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StrokePoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UserStroke {
    pub id: String,
    pub points: Vec<StrokePoint>,
    #[serde(default = "default_stroke_color")]
    pub color: String,
    #[serde(default = "default_stroke_width")]
    pub width: f64,
}

fn default_stroke_color() -> String {
    "amber".into()
}
fn default_stroke_width() -> f64 {
    3.5
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StrokeRegion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub display_width: f64,
    pub display_height: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationsSnapshot {
    pub items: Vec<ScreenAnnotation>,
    pub glow: GlowState,
    pub draw_mode: bool,
    pub user_strokes: Vec<UserStroke>,
}

struct StoredAnnotation {
    item: ScreenAnnotation,
    display_label: String,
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
    open_windows: HashSet<String>,
    glow: GlowState,
    auto_clear_on_switch: bool,
    draw_mode: bool,
    user_strokes: Vec<UserStroke>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| {
    Mutex::new(State {
        items: Vec::new(),
        open_windows: HashSet::new(),
        glow: GlowState::default(),
        auto_clear_on_switch: true,
        draw_mode: false,
        user_strokes: Vec::new(),
    })
});
static APP: OnceLock<AppHandle> = OnceLock::new();
static INITIALIZED: AtomicBool = AtomicBool::new(false);

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    if INITIALIZED.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            interval.tick().await;
            let active_win = super::win_platform::active_window_info();
            let (changed, remaining_by_label, glow, idle_labels) = {
                let mut held = state();
                let before = held.items.len();
                let now = Instant::now();
                let auto_clear = held.auto_clear_on_switch;
                held.items.retain(|entry| {
                    let ttl = if entry.item.keep {
                        KEPT_IDLE_LIFE
                    } else {
                        TRANSIENT_LIFE
                    };
                    if now.saturating_duration_since(entry.created_at) >= ttl {
                        return false;
                    }
                    // Auto-hide window-anchored marks when the user switches to another app/window.
                    if auto_clear {
                        if let (Some(anchor_wid), Some(cur)) =
                            (entry.item.anchor_window_id, active_win.as_ref())
                        {
                            if anchor_wid != 0
                                && cur.window_id != 0
                                && cur.window_id != anchor_wid
                                && !cur.title.to_ascii_lowercase().contains("misty")
                            {
                                return false;
                            }
                        }
                    }
                    true
                });
                let after = held.items.len();
                let glow = held.glow;
                let mut labels: HashSet<String> = held.open_windows.clone();
                for entry in &held.items {
                    labels.insert(entry.display_label.clone());
                }
                let mut by_label = Vec::new();
                let mut idle = Vec::new();
                for label in labels {
                    let subset: Vec<ScreenAnnotation> = held
                        .items
                        .iter()
                        .filter(|e| e.display_label == label)
                        .map(|e| e.item.clone())
                        .collect();
                    if subset.is_empty() && !glow.active && !held.draw_mode && held.user_strokes.is_empty() {
                        idle.push(label.clone());
                    }
                    by_label.push((label, subset));
                }
                for l in &idle {
                    held.open_windows.remove(l);
                }
                (before != after, by_label, glow, idle)
            };
            if changed {
                for (label, subset) in &remaining_by_label {
                    emit_items_to(label, subset, glow);
                }
                for label in idle_labels {
                    hide_window(&label);
                }
                super::sticky::prune_removed();
            }
        }
    });
}

/// Strictly sanitize inline SVG from an LLM or agent:
/// - Rejects anything without an `<svg` root or exceeding `MAX_SVG_CHARS`.
/// - Strips `<script>`, `<foreignObject>`, `<iframe>`, `<object>`, `<embed>`, `<link>`.
/// - Strips inline `on*` event handler attributes and `javascript:`/`vbscript:`/`data:text/html` URIs.
/// - Strips external `http(s)://` `href` / `xlink:href` / `src` attributes so SVGs cannot phone home.
pub(crate) fn sanitize_svg(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("SVG markup is empty.".into());
    }
    if trimmed.chars().count() > MAX_SVG_CHARS {
        return Err(format!("SVG exceeds {MAX_SVG_CHARS} character limit."));
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.contains("<svg") {
        return Err("Expected an <svg> element.".into());
    }

    static RE_DANGEROUS_BLOCKS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<(script|foreignobject|iframe|object|embed|style|link)\b[^>]*>.*?</(script|foreignobject|iframe|object|embed|style|link)>").expect("valid regex")
    });
    static RE_DANGEROUS_SELF: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)<(script|foreignobject|iframe|object|embed|link)\b[^>]*/?>").expect("valid regex")
    });
    static RE_EVENT_ATTRS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)\s+on[a-z]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#).expect("valid regex")
    });
    static RE_EXTERNAL_HREF: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)\s+(?:xlink:)?(?:href|src)\s*=\s*(?:"\s*(?:https?:|javascript:|vbscript:|data:text)[^"]*"|'\s*(?:https?:|javascript:|vbscript:|data:text)[^']*')"#).expect("valid regex")
    });
    static RE_CSS_URL_EXTERNAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)url\(\s*['\x22]?\s*(?:https?:|javascript:|data:text)[^)]*\)").expect("valid regex")
    });

    let mut clean = RE_DANGEROUS_BLOCKS.replace_all(trimmed, "").into_owned();
    clean = RE_DANGEROUS_SELF.replace_all(&clean, "").into_owned();
    clean = RE_EVENT_ATTRS.replace_all(&clean, "").into_owned();
    clean = RE_EXTERNAL_HREF.replace_all(&clean, "").into_owned();
    clean = RE_CSS_URL_EXTERNAL.replace_all(&clean, "none").into_owned();

    if clean.trim().is_empty() {
        return Err("SVG was empty after sanitization.".into());
    }
    Ok(clean)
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

fn ensure_window(label: &str, display_id: u32, bounds: &Bounds) -> Result<(), String> {
    let app = APP.get().ok_or("The drawing overlay isn't set up yet.")?;
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = app.clone();
    let lbl = label.to_string();
    let (bx, by, bw, bh) = (bounds.x, bounds.y, bounds.width, bounds.height);
    app.run_on_main_thread(move || {
        let result = if let Some(window) = handle.get_webview_window(&lbl) {
            let _ = window.set_position(tauri::LogicalPosition::new(bx, by));
            let _ = window.set_size(tauri::LogicalSize::new(bw, bh));
            super::win_platform::configure_overlay_window(&window, true);
            let _ = window.show();
            Ok(())
        } else {
            let init_script = format!(
                "window.__MISTY_VIEW__ = \"annotations\"; window.__MISTY_DISPLAY_ID__ = {display_id};"
            );
            tauri::WebviewWindowBuilder::new(
                &handle,
                &lbl,
                tauri::WebviewUrl::App("index.html".into()),
            )
            .initialization_script(&init_script)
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
                super::win_platform::configure_overlay_window(&window, true);
            })
            .map_err(|error| format!("Couldn't create drawing overlay: {error}"))
        };
        let _ = tx.send(result);
    })
    .map_err(|error| error.to_string())?;
    let res = rx
        .recv()
        .map_err(|_| "The drawing overlay never answered.".to_string())?;
    if res.is_ok() {
        state().open_windows.insert(label.to_string());
    }
    res
}

fn hide_window(label: &str) {
    if let Some(app) = APP.get() {
        let handle = app.clone();
        let lbl = label.to_string();
        let _ = app.run_on_main_thread(move || {
            if let Some(window) = handle.get_webview_window(&lbl) {
                let _ = window.hide();
            }
        });
    }
}

fn emit_items_to(label: &str, items: &[ScreenAnnotation], glow: GlowState) {
    let (draw_mode, user_strokes) = {
        let held = state();
        (held.draw_mode, held.user_strokes.clone())
    };
    if let Some(app) = APP.get() {
        let _ = app.emit_to(
            label,
            ANNOTATIONS_EVENT,
            AnnotationsSnapshot {
                items: items.to_vec(),
                glow,
                draw_mode,
                user_strokes,
            },
        );
    }
}

/// Compute the padded union bounding box of user-drawn freehand strokes in display-logical pixels.
pub(crate) fn compute_strokes_region(
    strokes: &[UserStroke],
    display_width: f64,
    display_height: f64,
) -> Option<StrokeRegion> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut any = false;
    for stroke in strokes {
        for pt in &stroke.points {
            if !pt.x.is_finite() || !pt.y.is_finite() {
                continue;
            }
            any = true;
            min_x = min_x.min(pt.x);
            min_y = min_y.min(pt.y);
            max_x = max_x.max(pt.x);
            max_y = max_y.max(pt.y);
        }
    }
    if !any {
        return None;
    }
    let pad = 16.0;
    let x = (min_x - pad).max(0.0);
    let y = (min_y - pad).max(0.0);
    let right = (max_x + pad).min(display_width.max(1.0));
    let bottom = (max_y + pad).min(display_height.max(1.0));
    Some(StrokeRegion {
        x,
        y,
        width: (right - x).max(16.0),
        height: (bottom - y).max(16.0),
        display_width: display_width.max(1.0),
        display_height: display_height.max(1.0),
    })
}

/// Toggle interactive User Draw-to-Ask canvas mode. Always keeps capture exclusion ON and
/// snaps safely back to click-through whenever disabled or cleared.
pub(crate) fn set_draw_mode(active: bool) -> Result<bool, String> {
    if active {
        if let Ok((display, _, _)) = display_geometry(None) {
            let bounds = display_logical_bounds(&display);
            ensure_window(LABEL, display.id, &bounds)?;
        }
    }
    let (labels, items_by_label, glow, keep_open) = {
        let mut held = state();
        held.draw_mode = active;
        if active {
            held.open_windows.insert(LABEL.to_string());
        }
        let mut ls: HashSet<String> = held.open_windows.clone();
        ls.insert(LABEL.to_string());
        let mut by_label = Vec::new();
        for l in &ls {
            let subset: Vec<ScreenAnnotation> = held
                .items
                .iter()
                .filter(|e| &e.display_label == l)
                .map(|e| e.item.clone())
                .collect();
            by_label.push((l.clone(), subset));
        }
        let keep = active || held.glow.active || !held.items.is_empty() || !held.user_strokes.is_empty();
        (ls, by_label, held.glow, keep)
    };

    if let Some(app) = APP.get() {
        let handle = app.clone();
        let win_labels: Vec<String> = labels.iter().cloned().collect();
        let _ = app.run_on_main_thread(move || {
            for label in win_labels {
                if let Some(window) = handle.get_webview_window(&label) {
                    super::win_platform::set_overlay_interactive(&window, active);
                    if active {
                        let _ = window.show();
                    } else if !keep_open {
                        let _ = window.hide();
                    }
                }
            }
        });
    }

    for (label, subset) in &items_by_label {
        emit_items_to(label, subset, glow);
    }
    Ok(active)
}

/// Save user strokes from Draw-to-Ask mode, snap back to click-through, and return the
/// circled region in normalized frame pixels for Buddy's next prompt.
pub(crate) fn commit_user_strokes(strokes: Vec<UserStroke>) -> Result<Option<String>, String> {
    let clamped: Vec<UserStroke> = strokes
        .into_iter()
        .take(32)
        .map(|mut s| {
            s.points.truncate(512);
            s
        })
        .filter(|s| !s.points.is_empty())
        .collect();

    let region_prompt = if !clamped.is_empty() {
        let (display, fw, fh) = display_geometry(None)?;
        let bounds = display_logical_bounds(&display);
        compute_strokes_region(&clamped, bounds.width, bounds.height).map(|r| {
            let sx = f64::from(fw) / r.display_width;
            let sy = f64::from(fh) / r.display_height;
            format!(
                "The user drew/circled a region on screen at x={:.0}, y={:.0}, width={:.0}, height={:.0} (in {}x{} screenshot pixels). Focus specifically on what is inside that circled area.",
                r.x * sx,
                r.y * sy,
                r.width * sx,
                r.height * sy,
                fw,
                fh
            )
        })
    } else {
        None
    };

    {
        let mut held = state();
        held.user_strokes = clamped;
    }
    let _ = set_draw_mode(false)?;
    Ok(region_prompt)
}

pub(crate) fn is_draw_mode() -> bool {
    state().draw_mode
}

pub(crate) fn set_glow_state(active: bool, waiting: bool) {
    let glow = GlowState { active, waiting };
    let (primary_items, extra_labels) = {
        let mut held = state();
        held.glow = glow;
        let primary: Vec<ScreenAnnotation> = held
            .items
            .iter()
            .filter(|e| e.display_label == LABEL)
            .map(|e| e.item.clone())
            .collect();
        let extras: Vec<(String, Vec<ScreenAnnotation>)> = held
            .open_windows
            .iter()
            .filter(|l| l.as_str() != LABEL)
            .map(|l| {
                let subset = held
                    .items
                    .iter()
                    .filter(|e| &e.display_label == l)
                    .map(|e| e.item.clone())
                    .collect();
                (l.clone(), subset)
            })
            .collect();
        (primary, extras)
    };
    if active {
        if let Ok((display, _, _)) = display_geometry(None) {
            let bounds = display_logical_bounds(&display);
            let _ = ensure_window(LABEL, display.id, &bounds);
        }
    }
    emit_items_to(LABEL, &primary_items, glow);
    for (label, subset) in extra_labels {
        emit_items_to(&label, &subset, glow);
    }
    if !active && primary_items.is_empty() {
        hide_window(LABEL);
        state().open_windows.remove(LABEL);
    }
}

pub(crate) fn show_centered_label(text: &str, display_id: Option<u32>) -> Result<String, String> {
    let (display, fw, fh) = display_geometry(display_id)?;
    add_from_frame(DrawInput {
        kind: AnnotationKind::Label,
        x: f64::from(fw) * 0.5,
        y: f64::from(fh) * 0.4,
        text: Some(text.to_string()),
        clear_previous: true,
        keep: true,
        display_id,
        ..DrawInput::default()
    })?;
    Ok(format!("Labeled \"{text}\" on {}.", display.name))
}

pub(crate) fn snapshot() -> AnnotationsSnapshot {
    let held = state();
    AnnotationsSnapshot {
        items: held.items.iter().map(|e| e.item.clone()).collect(),
        glow: held.glow,
        draw_mode: held.draw_mode,
        user_strokes: held.user_strokes.clone(),
    }
}

pub(crate) fn snapshot_for_label(label: &str) -> AnnotationsSnapshot {
    let held = state();
    AnnotationsSnapshot {
        items: held
            .items
            .iter()
            .filter(|e| e.display_label == label || label == LABEL && e.display_label == LABEL)
            .map(|e| e.item.clone())
            .collect(),
        glow: held.glow,
        draw_mode: held.draw_mode,
        user_strokes: held.user_strokes.clone(),
    }
}

pub(crate) fn active_ids() -> HashSet<u64> {
    state().items.iter().map(|e| e.item.id).collect()
}

/// Apply live coordinate delta / bounds update from the 3-tier sticky anchor engine.
pub(crate) fn update_position(
    id: u64,
    new_x: f64,
    new_y: f64,
    new_w: Option<f64>,
    new_h: Option<f64>,
    clip_rect: Option<ClipRect>,
    tier: u8,
) {
    let (label, subset, glow) = {
        let mut held = state();
        let Some(entry) = held.items.iter_mut().find(|e| e.item.id == id) else {
            return;
        };
        let dx = new_x - entry.item.x;
        let dy = new_y - entry.item.y;
        if dx.abs() < 0.5 && dy.abs() < 0.5 && clip_rect == entry.item.clip_rect {
            return;
        }
        entry.item.x = new_x;
        entry.item.y = new_y;
        if let Some(tx) = entry.item.to_x.as_mut() {
            *tx += dx;
        }
        if let Some(ty) = entry.item.to_y.as_mut() {
            *ty += dy;
        }
        if new_w.is_some() {
            entry.item.width = new_w;
        }
        if new_h.is_some() {
            entry.item.height = new_h;
        }
        entry.item.clip_rect = clip_rect;
        entry.item.anchor_tier = Some(tier);
        let label = entry.display_label.clone();
        let subset: Vec<ScreenAnnotation> = held
            .items
            .iter()
            .filter(|e| e.display_label == label)
            .map(|e| e.item.clone())
            .collect();
        (label, subset, held.glow)
    };
    emit_items_to(&label, &subset, glow);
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
    pub svg: Option<String>,
    pub latex: Option<String>,
    pub clip_rect: Option<ClipRect>,
    pub anchor: bool,
    pub dom_selector: Option<String>,
    pub sketchy: bool,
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
            svg: None,
            latex: None,
            clip_rect: None,
            anchor: true,
            dom_selector: None,
            sketchy: false,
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
    let display_label = label_for_display(&display);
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

    let clean_svg = match (input.kind == AnnotationKind::Svg, input.svg) {
        (true, Some(raw)) => Some(sanitize_svg(&raw)?),
        (true, None) => return Err("Provide `svg` markup for kind=\"svg\".".into()),
        (false, Some(raw)) => Some(sanitize_svg(&raw)?),
        (false, None) => None,
    };

    let clean_latex = input
        .latex
        .map(|s| s.trim().chars().take(MAX_MATH_CHARS).collect::<String>())
        .filter(|s| !s.is_empty());
    if input.kind == AnnotationKind::Math && clean_latex.is_none() && input.text.as_deref().unwrap_or("").trim().is_empty() {
        return Err("Provide `latex` (or `text`) for kind=\"math\".".into());
    }

    let max_chars = if matches!(input.kind, AnnotationKind::Card | AnnotationKind::Math) {
        2_000
    } else {
        160
    };
    let clean_text = input
        .text
        .map(|s| s.trim().chars().take(max_chars).collect::<String>())
        .filter(|s| !s.is_empty());

    // Capture frontmost window metadata for clip rects & app-switch auto-hide.
    let active_win = super::win_platform::active_window_info();
    let clip_rect = input.clip_rect.or_else(|| {
        active_win.as_ref().map(|w| ClipRect {
            x: (w.x - bounds.x).max(0.0),
            y: (w.y - bounds.y).max(0.0),
            width: w.width,
            height: w.height,
        })
    });
    let anchor_window_id = if input.anchor {
        active_win.as_ref().map(|w| w.window_id)
    } else {
        None
    };

    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let item = ScreenAnnotation {
        id,
        kind: input.kind.clone(),
        display_id: display.id,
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
        svg: clean_svg,
        latex: clean_latex.clone(),
        clip_rect,
        anchor_window_id,
        anchor_tier: None,
        sketchy: input.sketchy,
        keep: input.keep,
    };

    let (subset, glow, cleared_labels) = {
        let mut held = state();
        let mut cleared = Vec::new();
        if input.clear_previous {
            for l in held.open_windows.iter() {
                if l != &display_label {
                    cleared.push(l.clone());
                }
            }
            held.items.clear();
        }
        held.items.push(StoredAnnotation {
            item: item.clone(),
            display_label: display_label.clone(),
            created_at: Instant::now(),
        });
        while held.items.len() > MAX_ON_SCREEN {
            if let Some(pos) = held.items.iter().position(|e| !e.item.keep) {
                held.items.remove(pos);
            } else {
                held.items.remove(0);
            }
        }
        let subset: Vec<ScreenAnnotation> = held
            .items
            .iter()
            .filter(|e| e.display_label == display_label)
            .map(|e| e.item.clone())
            .collect();
        (subset, held.glow, cleared)
    };

    if input.clear_previous {
        super::sticky::clear();
        for l in cleared_labels {
            emit_items_to(&l, &[], glow);
            hide_window(&l);
        }
    }

    if APP.get().is_some() {
        ensure_window(&display_label, display.id, &bounds)?;
        emit_items_to(&display_label, &subset, glow);
    }

    if input.anchor {
        super::sticky::register(
            id,
            display.id,
            bounds.x + lx,
            bounds.y + ly,
            lx,
            ly,
            anchor_window_id,
            input.dom_selector,
        );
    }

    // Fly the Buddy companion cursor to the drawn target in Guide/Dry-run flows.
    super::overlay::show_state(
        super::overlay::CompanionMood::Working,
        Some((bounds.x + lx, bounds.y + ly)),
        clean_text.clone().or_else(|| clean_latex.map(|_| "Math".into())),
    );

    let kind_name = format!("{:?}", input.kind);
    Ok(match clean_text {
        Some(label) => format!("{kind_name} \"{label}\" drawn at ({lx:.0}, {ly:.0}) on {}.", display.name),
        None => format!("{kind_name} drawn at ({lx:.0}, {ly:.0}) on {}.", display.name),
    })
}

pub(crate) fn clear() {
    let (labels, glow, was_draw_mode) = {
        let mut held = state();
        held.items.clear();
        held.user_strokes.clear();
        let was_draw = held.draw_mode;
        held.draw_mode = false;
        let mut ls: HashSet<String> = held.open_windows.clone();
        ls.insert(LABEL.to_string());
        let glow = held.glow;
        if !glow.active {
            held.open_windows.clear();
        }
        (ls, glow, was_draw)
    };
    super::sticky::clear();
    if was_draw_mode {
        if let Some(app) = APP.get() {
            let handle = app.clone();
            let win_labels: Vec<String> = labels.iter().cloned().collect();
            let _ = app.run_on_main_thread(move || {
                for label in win_labels {
                    if let Some(window) = handle.get_webview_window(&label) {
                        super::win_platform::set_overlay_interactive(&window, false);
                    }
                }
            });
        }
    }
    for label in labels {
        emit_items_to(&label, &[], glow);
        if !glow.active {
            hide_window(&label);
        }
    }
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
    fn parses_all_shapes_including_math_and_svg() {
        for (raw, expected) in [
            ("circle", AnnotationKind::Circle),
            ("arrow", AnnotationKind::Arrow),
            ("highlight", AnnotationKind::Highlight),
            ("step", AnnotationKind::Step),
            ("card", AnnotationKind::Card),
            ("rect", AnnotationKind::Box),
            ("oval", AnnotationKind::Ellipse),
            ("math", AnnotationKind::Math),
            ("latex", AnnotationKind::Math),
            ("equation", AnnotationKind::Math),
            ("svg", AnnotationKind::Svg),
            ("sketch", AnnotationKind::Svg),
        ] {
            assert_eq!(AnnotationKind::parse(raw), Some(expected));
        }
    }

    #[test]
    fn sanitizes_dangerous_svg_markup() {
        let dirty = r#"<svg viewBox="0 0 100 100"><script>alert(1)</script><circle cx="50" cy="50" r="40" onclick="evil()"/><image href="https://evil.example/x.png"/><foreignObject><b>no</b></foreignObject></svg>"#;
        let clean = sanitize_svg(dirty).unwrap();
        assert!(!clean.to_ascii_lowercase().contains("script"));
        assert!(!clean.to_ascii_lowercase().contains("onclick"));
        assert!(!clean.to_ascii_lowercase().contains("https://evil"));
        assert!(!clean.to_ascii_lowercase().contains("foreignobject"));
        assert!(clean.contains("<circle"));
    }

    #[test]
    fn pythagorean_triangle_svg_passes_sanitizer_intact() {
        let triangle_svg = r##"<svg viewBox="0 0 360 270" xmlns="http://www.w3.org/2000/svg"><polygon points="160,130 160,220 280,220" fill="rgba(96,165,250,0.18)"/><line x1="160" y1="130" x2="280" y2="220" stroke="#f59e0b" stroke-width="4.5"/><polyline points="160,204 176,204 176,220" fill="none" stroke="#f8fafc"/><text x="234" y="164">c = 5</text></svg>"##;
        let clean = sanitize_svg(triangle_svg).unwrap();
        assert!(clean.contains("<polygon"));
        assert!(clean.contains("<polyline"));
        assert!(clean.contains("c = 5"));
    }

    #[test]
    fn computes_padded_user_stroke_region() {
        let strokes = vec![UserStroke {
            id: "s1".into(),
            color: "amber".into(),
            width: 3.5,
            points: vec![
                StrokePoint { x: 100.0, y: 120.0 },
                StrokePoint { x: 260.0, y: 200.0 },
            ],
        }];
        let region = compute_strokes_region(&strokes, 1440.0, 900.0).unwrap();
        assert_eq!(region.x, 84.0);
        assert_eq!(region.y, 104.0);
        assert_eq!(region.width, 192.0);
        assert_eq!(region.height, 112.0);
    }

    #[test]
    fn annotation_label_validation_is_exact() {
        assert!(is_annotation_label("misty-computer-annotations"));
        assert!(is_annotation_label("misty-computer-annotations-2"));
        assert!(is_annotation_label("misty-computer-annotations-12345"));
        assert!(!is_annotation_label("misty-computer-annotations-"));
        assert!(!is_annotation_label("misty-computer-annotations-evil"));
        assert!(!is_annotation_label("misty-computer-annotations2"));
    }
}
