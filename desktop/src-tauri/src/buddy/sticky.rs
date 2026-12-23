//! 3-tier sticky scroll-tracking anchor engine for Buddy screen drawings:
//! - **Tier 1 (Native UI controls):** macOS `AXUIElementCopyElementAtPosition` / Windows
//!   `IUIAutomation::ElementFromPoint` — re-queries real element bounds & window clip rect.
//! - **Tier 2 (Web pages & PDFs):** receives live DOM bounding-box updates from Misty's CEF
//!   `Browser` or the optional MV3 external browser bridge (60 fps scroll-locked!).
//! - **Tier 3 (Unstructured canvas / video / PDFs):** captures a small grayscale template patch
//!   strictly **in RAM** (zeroized/dropped on clear, never persisted), offsets by scroll/window
//!   delta, and runs fast cropped Normalized Cross-Correlation (`ncc_match`) to snap accurately.
//!
//! Runs a lightweight ~30 Hz background loop **ONLY while sticky anchors exist** (0% CPU when idle).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use xcap::Monitor;
use zeroize::Zeroize;

use super::annotations::{self, ClipRect};

const PATCH_RADIUS: usize = 20; // 41×41 grayscale patch (~1.6 KB in RAM per annotation)
const SEARCH_MARGIN: usize = 64;
const NCC_MIN_SCORE: f64 = 0.62;

pub struct GrayPatch {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Drop for GrayPatch {
    fn drop(&mut self) {
        self.data.zeroize();
    }
}

struct AnchorEntry {
    id: u64,
    display_id: u32,
    /// Display-local origin captured at draw time.
    origin_local_x: f64,
    origin_local_y: f64,
    window_id: Option<u64>,
    window_origin: Option<(f64, f64, f64, f64)>,
    /// Tier 1: macOS/Windows accessibility element offset relative to element bounds.
    ax_handle: Option<super::ax::StickyElementRef>,
    ax_offset: (f64, f64),
    /// Tier 2: optional DOM selector for CEF / MV3 browser bridge updates.
    dom_selector: Option<String>,
    /// Tier 3: in-RAM local grayscale template patch around target (never persisted).
    patch: Option<GrayPatch>,
    last_patch_check: Instant,
}

static ANCHORS: LazyLock<Mutex<HashMap<u64, AnchorEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static LOOP_RUNNING: AtomicBool = AtomicBool::new(false);

#[allow(clippy::too_many_arguments)]
pub(crate) fn register(
    id: u64,
    display_id: u32,
    global_x: f64,
    global_y: f64,
    local_x: f64,
    local_y: f64,
    window_id: Option<u64>,
    dom_selector: Option<String>,
) {
    let win_origin =
        super::win_platform::active_window_info().map(|w| (w.x, w.y, w.width, w.height));

    // Attempt Tier 1 AX/UIA element capture at the target screen point.
    let (ax_handle, ax_offset) = match super::ax::element_at_point(global_x, global_y) {
        Some((handle, (ex, ey, _ew, _eh))) => (Some(handle), (global_x - ex, global_y - ey)),
        None => (None, (0.0, 0.0)),
    };

    // Only capture Tier 3 RAM patch if neither Tier 1 nor Tier 2 DOM selector is bound.
    let patch = if ax_handle.is_none() && dom_selector.is_none() {
        capture_gray_patch(display_id, local_x, local_y)
    } else {
        None
    };

    {
        let mut map = ANCHORS.lock().unwrap_or_else(|p| p.into_inner());
        map.insert(
            id,
            AnchorEntry {
                id,
                display_id,
                origin_local_x: local_x,
                origin_local_y: local_y,
                window_id,
                window_origin: win_origin,
                ax_handle,
                ax_offset,
                dom_selector,
                patch,
                last_patch_check: Instant::now(),
            },
        );
    }

    ensure_worker_loop();
}

/// Tier 2 update pushed from Misty's CEF Browser or the optional MV3 external browser extension.
pub(crate) fn update_dom_rect(
    selector: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    viewport_clip: Option<ClipRect>,
) -> usize {
    let targets: Vec<u64> = ANCHORS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .values()
        .filter(|e| e.dom_selector.as_deref() == Some(selector))
        .map(|e| e.id)
        .collect();
    let count = targets.len();
    for id in targets {
        annotations::update_position(id, x, y, Some(width), Some(height), viewport_clip, 2);
    }
    count
}

pub(crate) fn prune_removed() {
    let active = annotations::active_ids();
    let mut map = ANCHORS.lock().unwrap_or_else(|p| p.into_inner());
    map.retain(|id, _| active.contains(id));
}

pub(crate) fn clear() {
    // Dropping AnchorEntry invokes GrayPatch::drop → zeroize().
    ANCHORS.lock().unwrap_or_else(|p| p.into_inner()).clear();
}

fn ensure_worker_loop() {
    if LOOP_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::Builder::new()
        .name("misty-buddy-sticky".into())
        .spawn(|| loop {
            std::thread::sleep(Duration::from_millis(33)); // ~30 Hz only while anchors exist
            let is_empty = ANCHORS.lock().unwrap_or_else(|p| p.into_inner()).is_empty();
            if is_empty {
                LOOP_RUNNING.store(false, Ordering::SeqCst);
                return;
            }
            tick_once();
        })
        .ok();
}

fn tick_once() {
    let active_win = super::win_platform::active_window_info();
    let mut updates: Vec<(u64, f64, f64, Option<ClipRect>, u8)> = Vec::new();
    let mut tier3_candidates: Vec<(u64, u32, f64, f64, GrayPatch)> = Vec::new();

    {
        let mut map = ANCHORS.lock().unwrap_or_else(|p| p.into_inner());
        for entry in map.values_mut() {
            // Skip updates when user switched to another window.
            if let (Some(anchor_wid), Some(cur)) = (entry.window_id, active_win.as_ref()) {
                if anchor_wid != 0 && cur.window_id != 0 && cur.window_id != anchor_wid {
                    continue;
                }
            }

            let clip = active_win.as_ref().map(|w| ClipRect {
                x: w.x.max(0.0),
                y: w.y.max(0.0),
                width: w.width,
                height: w.height,
            });

            // Tier 1: live AX/UIA element position re-query.
            if let Some(ref handle) = entry.ax_handle {
                if let Some((ex, ey, _ew, _eh)) = super::ax::element_bounds(handle) {
                    let nx = ex + entry.ax_offset.0;
                    let ny = ey + entry.ax_offset.1;
                    updates.push((entry.id, nx, ny, clip, 1));
                    continue;
                }
            }

            // Window move delta fallback (keeps marks glued when dragging a window).
            if let (Some((ox, oy, _ow, _oh)), Some(cur)) =
                (entry.window_origin, active_win.as_ref())
            {
                let dx = cur.x - ox;
                let dy = cur.y - oy;
                if dx.abs() > 0.5 || dy.abs() > 0.5 {
                    let nx = entry.origin_local_x + dx;
                    let ny = entry.origin_local_y + dy;
                    updates.push((entry.id, nx, ny, clip, 1));
                    entry.window_origin = Some((cur.x, cur.y, cur.width, cur.height));
                    entry.origin_local_x = nx;
                    entry.origin_local_y = ny;
                }
            }

            // Tier 3: rate-limited (~4 Hz) RAM patch NCC re-snap for canvas/video/PDF apps.
            if entry.ax_handle.is_none()
                && entry.dom_selector.is_none()
                && entry.last_patch_check.elapsed() >= Duration::from_millis(250)
            {
                entry.last_patch_check = Instant::now();
                if let Some(ref p) = entry.patch {
                    tier3_candidates.push((
                        entry.id,
                        entry.display_id,
                        entry.origin_local_x,
                        entry.origin_local_y,
                        GrayPatch {
                            width: p.width,
                            height: p.height,
                            data: p.data.clone(),
                        },
                    ));
                }
            }
        }
    }

    for (id, nx, ny, clip, tier) in updates {
        annotations::update_position(id, nx, ny, None, None, clip, tier);
    }

    for (id, display_id, ox, oy, patch) in tier3_candidates {
        if let Some((dx, dy, score)) = match_patch_on_display(display_id, ox, oy, &patch) {
            if score >= NCC_MIN_SCORE && (dx.abs() >= 2.0 || dy.abs() >= 2.0) {
                let nx = ox + dx;
                let ny = oy + dy;
                if let Some(entry) = ANCHORS
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .get_mut(&id)
                {
                    entry.origin_local_x = nx;
                    entry.origin_local_y = ny;
                }
                annotations::update_position(id, nx, ny, None, None, None, 3);
            }
        }
    }
}

fn rgba_to_luma(
    rgba: &[u8],
    w: usize,
    h: usize,
    cx: usize,
    cy: usize,
    half: usize,
) -> Option<GrayPatch> {
    if w == 0 || h == 0 {
        return None;
    }
    let x0 = cx.saturating_sub(half);
    let y0 = cy.saturating_sub(half);
    let x1 = (cx + half + 1).min(w);
    let y1 = (cy + half + 1).min(h);
    let pw = x1.saturating_sub(x0);
    let ph = y1.saturating_sub(y0);
    if pw < 8 || ph < 8 {
        return None;
    }
    let mut data = Vec::with_capacity(pw * ph);
    for y in y0..y1 {
        let row = y * w * 4;
        for x in x0..x1 {
            let idx = row + x * 4;
            if idx + 2 < rgba.len() {
                let luma = (u32::from(rgba[idx]) * 77
                    + u32::from(rgba[idx + 1]) * 150
                    + u32::from(rgba[idx + 2]) * 29)
                    >> 8;
                data.push(luma as u8);
            } else {
                data.push(0);
            }
        }
    }
    Some(GrayPatch {
        width: pw,
        height: ph,
        data,
    })
}

fn capture_gray_patch(display_id: u32, local_x: f64, local_y: f64) -> Option<GrayPatch> {
    let monitors = Monitor::all().ok()?;
    let mon = monitors
        .into_iter()
        .find(|m| m.id().unwrap_or(0) == display_id)?;
    let scale = mon.scale_factor().unwrap_or(1.0) as f64;
    let raw = mon.capture_image().ok()?;
    let cx = (local_x * scale).round().max(0.0) as usize;
    let cy = (local_y * scale).round().max(0.0) as usize;
    rgba_to_luma(
        raw.as_raw(),
        raw.width() as usize,
        raw.height() as usize,
        cx,
        cy,
        PATCH_RADIUS,
    )
}

fn match_patch_on_display(
    display_id: u32,
    local_x: f64,
    local_y: f64,
    patch: &GrayPatch,
) -> Option<(f64, f64, f64)> {
    let monitors = Monitor::all().ok()?;
    let mon = monitors
        .into_iter()
        .find(|m| m.id().unwrap_or(0) == display_id)?;
    let scale = mon.scale_factor().unwrap_or(1.0).max(0.5) as f64;
    let raw = mon.capture_image().ok()?;
    let cx = (local_x * scale).round().max(0.0) as usize;
    let cy = (local_y * scale).round().max(0.0) as usize;
    let region = rgba_to_luma(
        raw.as_raw(),
        raw.width() as usize,
        raw.height() as usize,
        cx,
        cy,
        PATCH_RADIUS + SEARCH_MARGIN,
    )?;
    let (dx_px, dy_px, score) = ncc_match(&region, patch)?;
    Some((dx_px as f64 / scale, dy_px as f64 / scale, score))
}

/// Fast Normalized Cross-Correlation template match with coarse step 2 → fine refine step 1.
/// Returns `(dx, dy, score)` relative to the center of `search`.
pub(crate) fn ncc_match(search: &GrayPatch, template: &GrayPatch) -> Option<(isize, isize, f64)> {
    if search.width < template.width || search.height < template.height {
        return None;
    }
    let tw = template.width;
    let th = template.height;
    let n = (tw * th) as f64;
    let t_mean = template.data.iter().map(|&v| f64::from(v)).sum::<f64>() / n;
    let t_var = template
        .data
        .iter()
        .map(|&v| {
            let d = f64::from(v) - t_mean;
            d * d
        })
        .sum::<f64>();
    if t_var < 1.0 {
        return None; // Flat solid-color patch cannot track reliably.
    }

    let max_x = search.width - tw;
    let max_y = search.height - th;
    let expected_x = (max_x / 2) as isize;
    let expected_y = (max_y / 2) as isize;

    let score_at = |ox: usize, oy: usize| -> f64 {
        let mut s_sum = 0.0;
        let mut s_sq = 0.0;
        let mut cross = 0.0;
        for y in 0..th {
            let s_row = (oy + y) * search.width + ox;
            let t_row = y * tw;
            for x in 0..tw {
                let sv = f64::from(search.data[s_row + x]);
                let tv = f64::from(template.data[t_row + x]) - t_mean;
                s_sum += sv;
                s_sq += sv * sv;
                cross += sv * tv;
            }
        }
        let s_var = (s_sq - (s_sum * s_sum) / n).max(0.0);
        if s_var < 1.0 {
            return -1.0;
        }
        cross / (t_var * s_var).sqrt()
    };

    let mut best = (expected_x, expected_y, -1.0_f64);
    for oy in (0..=max_y).step_by(2) {
        for ox in (0..=max_x).step_by(2) {
            let s = score_at(ox, oy);
            if s > best.2 {
                best = (ox as isize, oy as isize, s);
            }
        }
    }
    let rx0 = (best.0 - 2).max(0) as usize;
    let ry0 = (best.1 - 2).max(0) as usize;
    let rx1 = (best.0 + 2).min(max_x as isize) as usize;
    let ry1 = (best.1 + 2).min(max_y as isize) as usize;
    for oy in ry0..=ry1 {
        for ox in rx0..=rx1 {
            let s = score_at(ox, oy);
            if s > best.2 {
                best = (ox as isize, oy as isize, s);
            }
        }
    }

    Some((best.0 - expected_x, best.1 - expected_y, best.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ncc_match_recovers_exact_shifted_patch() {
        let sw = 64usize;
        let sh = 64usize;
        let mut s_data = vec![10u8; sw * sh];
        // Stamp a distinct asymmetrical feature at (30, 26)
        let tw = 16usize;
        let th = 16usize;
        let mut t_data = Vec::with_capacity(tw * th);
        for y in 0..th {
            for x in 0..tw {
                let v = ((x * 13 + y * 29) % 240) as u8;
                t_data.push(v);
                s_data[(26 + y) * sw + (30 + x)] = v;
            }
        }
        let search = GrayPatch {
            width: sw,
            height: sh,
            data: s_data,
        };
        let tmpl = GrayPatch {
            width: tw,
            height: th,
            data: t_data,
        };
        let (dx, dy, score) = ncc_match(&search, &tmpl).unwrap();
        // Center expected = ((64-16)/2, (64-16)/2) = (24, 24); actual = (30, 26) → (+6, +2)
        assert_eq!((dx, dy), (6, 2));
        assert!(score > 0.99);
    }
}
