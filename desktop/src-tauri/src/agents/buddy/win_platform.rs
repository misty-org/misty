//! Cross-platform OS window, capture-exclusion, notch geometry, active-window tracking,
//! screen-edge glow, and paste-at-cursor helpers for Buddy (macOS + Windows in lockstep).

use serde::{Deserialize, Serialize};
use tauri::WebviewWindow;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ActiveWindowInfo {
    pub pid: i32,
    pub window_id: u64,
    pub app_name: String,
    pub title: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NotchGeometry {
    /// True when the primary display has a physical camera housing / notch cutout.
    pub has_notch: bool,
    /// Display-global logical X origin of the primary display.
    pub display_x: f64,
    /// Display-global logical Y origin of the primary display.
    pub display_y: f64,
    /// Logical width of the primary display.
    pub display_width: f64,
    /// Logical height of the primary display.
    pub display_height: f64,
    /// Top safe-area inset (notch height in points on notched MacBooks, 0 elsewhere).
    pub safe_top: f64,
    /// Suggested logical width of the hardware notch cutout (or 0 if none).
    pub notch_width: f64,
}

impl Default for NotchGeometry {
    fn default() -> Self {
        Self {
            has_notch: false,
            display_x: 0.0,
            display_y: 0.0,
            display_width: 1440.0,
            display_height: 900.0,
            safe_top: 0.0,
            notch_width: 0.0,
        }
    }
}

/// Configure a transparent, borderless, click-through 2D annotation overlay window:
/// - Joins all Spaces / virtual desktops and floats above fullscreen apps.
/// - Excludes itself from OS screen captures so Buddy never sees its own arrows/boxes.
/// - Ignores all pointer/mouse events so clicks pass straight through.
pub(crate) fn configure_overlay_window(window: &WebviewWindow, exclude_capture: bool) {
    let _ = window.set_ignore_cursor_events(true);

    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{
            NSFloatingWindowLevel, NSWindow, NSWindowCollectionBehavior, NSWindowSharingType,
        };
        if let Ok(raw) = window.ns_window() {
            // SAFETY: Tauri returns a valid, main-thread-owned NSWindow pointer.
            let ns_win = unsafe { &*(raw as *const NSWindow) };
            ns_win.setLevel(NSFloatingWindowLevel + 4);
            ns_win.setIgnoresMouseEvents(true);
            ns_win.setHasShadow(false);
            ns_win.setHidesOnDeactivate(false);
            ns_win.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
            let sharing = if exclude_capture {
                NSWindowSharingType::None
            } else {
                NSWindowSharingType::ReadOnly
            };
            ns_win.setSharingType(sharing);
        }
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos,
            GWL_EXSTYLE, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_EX_TRANSPARENT,
        };
        if let Ok(hwnd) = window.hwnd() {
            let hwnd = hwnd.0 as HWND;
            // SAFETY: hwnd is a valid window owned by this process.
            unsafe {
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let desired = ex
                    | (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW)
                        as isize;
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
                SetWindowDisplayAffinity(
                    hwnd,
                    if exclude_capture {
                        WDA_EXCLUDEFROMCAPTURE
                    } else {
                        WDA_NONE
                    },
                );
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = exclude_capture;
    }
}

/// Toggle whether a per-monitor annotation overlay accepts pointer input (for User Draw-to-Ask
/// canvas mode) or passes all clicks straight through to apps underneath.
/// Capture exclusion (`sharingType = .none` / `WDA_EXCLUDEFROMCAPTURE`) stays ON in both states.
pub(crate) fn set_overlay_interactive(window: &WebviewWindow, interactive: bool) {
    let _ = window.set_ignore_cursor_events(!interactive);

    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSWindow;
        if let Ok(raw) = window.ns_window() {
            // SAFETY: Tauri returns a valid, main-thread-owned NSWindow pointer.
            let ns_win = unsafe { &*(raw as *const NSWindow) };
            ns_win.setIgnoresMouseEvents(!interactive);
            if interactive {
                let _ = window.set_focus();
            }
        }
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_TRANSPARENT,
        };
        if let Ok(hwnd) = window.hwnd() {
            let hwnd = hwnd.0 as HWND;
            // SAFETY: hwnd is a valid window owned by this process.
            unsafe {
                let mut ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                if interactive {
                    ex &= !(WS_EX_TRANSPARENT as isize);
                } else {
                    ex |= WS_EX_TRANSPARENT as isize;
                }
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }
}

/// Configure an interactive floating Buddy shell (notch/top-center island or rich card):
/// - Floats above fullscreen apps across all Spaces / virtual desktops.
/// - Excluded from self-capture so screenshots never contain the Buddy UI.
/// - Accepts clicks/drags while avoiding stealing activation unnecessarily.
pub(crate) fn configure_island_window(
    window: &WebviewWindow,
    exclude_capture: bool,
    interactive_without_stealing_focus: bool,
) {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{
            NSStatusWindowLevel, NSWindow, NSWindowCollectionBehavior, NSWindowSharingType,
        };
        if let Ok(raw) = window.ns_window() {
            // SAFETY: Tauri returns a valid, main-thread-owned NSWindow pointer.
            let ns_win = unsafe { &*(raw as *const NSWindow) };
            // Sit just above the menu bar / notch layer when top-anchored.
            let level = if interactive_without_stealing_focus {
                NSStatusWindowLevel + 1
            } else {
                NSStatusWindowLevel - 1
            };
            ns_win.setLevel(level);
            ns_win.setHidesOnDeactivate(false);
            ns_win.setHasShadow(false);
            ns_win.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
            let sharing = if exclude_capture {
                NSWindowSharingType::None
            } else {
                NSWindowSharingType::ReadOnly
            };
            ns_win.setSharingType(sharing);
        }
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos,
            GWL_EXSTYLE, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        };
        if let Ok(hwnd) = window.hwnd() {
            let hwnd = hwnd.0 as HWND;
            // SAFETY: hwnd is a valid window owned by this process.
            unsafe {
                let mut ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) | (WS_EX_TOOLWINDOW as isize);
                if interactive_without_stealing_focus {
                    ex |= WS_EX_NOACTIVATE as isize;
                } else {
                    ex &= !(WS_EX_NOACTIVATE as isize);
                }
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
                SetWindowDisplayAffinity(
                    hwnd,
                    if exclude_capture {
                        WDA_EXCLUDEFROMCAPTURE
                    } else {
                        WDA_NONE
                    },
                );
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (exclude_capture, interactive_without_stealing_focus);
    }
}

/// Detect the primary display geometry and whether macOS has a hardware camera notch cutout.
/// Falls back cleanly to `display_geometry(None)` on Windows / non-notch displays.
pub(crate) fn notch_geometry() -> NotchGeometry {
    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::NSScreen;
        if let Some(mtm) = MainThreadMarker::new() {
            if let Some(screen) = NSScreen::mainScreen(mtm) {
                let frame = screen.frame();
                let insets = screen.safeAreaInsets();
                let left = screen.auxiliaryTopLeftArea();
                let right = screen.auxiliaryTopRightArea();
                let has_notch = insets.top > 0.5;
                let notch_width = if has_notch {
                    let gap = right.origin.x - (left.origin.x + left.size.width);
                    if gap > 40.0 && gap < frame.size.width * 0.5 {
                        gap
                    } else {
                        200.0
                    }
                } else {
                    0.0
                };
                // Convert AppKit bottom-left origin to top-left origin matching Tauri LogicalPosition.
                let display_y = 0.0;
                return NotchGeometry {
                    has_notch,
                    display_x: frame.origin.x,
                    display_y,
                    display_width: frame.size.width.max(1.0),
                    display_height: frame.size.height.max(1.0),
                    safe_top: insets.top.max(0.0),
                    notch_width,
                };
            }
        }
    }

    if let Ok((display, _, _)) = super::driver::display_geometry(None) {
        let scale = if display.scale > 0.0 {
            display.scale
        } else {
            1.0
        };
        return NotchGeometry {
            has_notch: false,
            display_x: f64::from(display.x),
            display_y: f64::from(display.y),
            display_width: (f64::from(display.width) / scale).max(1.0),
            display_height: (f64::from(display.height) / scale).max(1.0),
            safe_top: 0.0,
            notch_width: 0.0,
        };
    }

    NotchGeometry::default()
}

/// Compute the top-center island position for the given width (hugging the MacBook notch when
/// present, or centered cleanly at the top edge on Windows and external displays).
pub(crate) fn island_position(width: f64, geom: &NotchGeometry) -> (f64, f64) {
    let x = geom.display_x + ((geom.display_width - width) * 0.5).max(12.0);
    // On notched displays, tuck right under the camera housing seamlessly (y = 0..safe_top);
    // on standard monitors/Windows, leave a subtle 8px top breathing room.
    let y = if geom.has_notch {
        geom.display_y
    } else {
        geom.display_y + 8.0
    };
    (x, y)
}

/// Read metadata and screen bounds of the currently frontmost application window.
/// Used for window clip rects, app-switch auto-clear, and Tier 1/3 sticky anchoring.
pub(crate) fn active_window_info() -> Option<ActiveWindowInfo> {
    #[cfg(target_os = "macos")]
    {
        use core_foundation::array::CFArray;
        use core_foundation::base::{CFType, TCFType};
        use core_foundation::dictionary::CFDictionary;
        use core_foundation::number::CFNumber;
        use core_foundation::string::CFString;
        use core_graphics::window::{
            kCGNullWindowID, kCGWindowListExcludeDesktopElements, kCGWindowListOptionOnScreenOnly,
            CGWindowListCopyWindowInfo,
        };
        use objc2_app_kit::NSWorkspace;
        use std::ffi::c_void;

        let workspace = NSWorkspace::sharedWorkspace();
        let app = workspace.frontmostApplication()?;
        let pid = app.processIdentifier();
        let app_name = app
            .localizedName()
            .map(|s| s.to_string())
            .unwrap_or_default();

        // SAFETY: CoreGraphics returns a newly retained CFArrayRef or null.
        let list_ref = unsafe {
            CGWindowListCopyWindowInfo(
                kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
                kCGNullWindowID,
            )
        };
        if list_ref.is_null() {
            return None;
        }
        let list: CFArray<*const c_void> = unsafe { CFArray::wrap_under_create_rule(list_ref) };

        let get_i64 = |dict: &CFDictionary<CFString, CFType>, key: &str| -> Option<i64> {
            let val = dict.find(&CFString::new(key))?;
            val.downcast::<CFNumber>()?.to_i64()
        };
        let get_f64 = |dict: &CFDictionary<CFString, CFType>, key: &str| -> Option<f64> {
            let val = dict.find(&CFString::new(key))?;
            val.downcast::<CFNumber>()?.to_f64()
        };
        let get_str = |dict: &CFDictionary<CFString, CFType>, key: &str| -> Option<String> {
            let val = dict.find(&CFString::new(key))?;
            Some(val.downcast::<CFString>()?.to_string())
        };

        let mut found: Option<ActiveWindowInfo> = None;
        for i in 0..list.len() {
            let Some(raw) = list.get(i) else { continue };
            if raw.is_null() {
                continue;
            }
            let dict: CFDictionary<CFString, CFType> =
                unsafe { CFDictionary::wrap_under_get_rule(*raw as _) };
            let owner_pid = get_i64(&dict, "kCGWindowOwnerPID").unwrap_or(-1) as i32;
            if owner_pid != pid {
                continue;
            }
            if get_i64(&dict, "kCGWindowLayer").unwrap_or(999) != 0 {
                continue;
            }
            let Some(bounds_val) = dict.find(&CFString::new("kCGWindowBounds")) else {
                continue;
            };
            let Some(bounds_raw) = bounds_val.downcast::<CFDictionary>() else {
                continue;
            };
            let bounds: CFDictionary<CFString, CFType> =
                unsafe { CFDictionary::wrap_under_get_rule(bounds_raw.as_concrete_TypeRef() as _) };
            let w = get_f64(&bounds, "Width").unwrap_or(0.0);
            let h = get_f64(&bounds, "Height").unwrap_or(0.0);
            if w < 64.0 || h < 64.0 {
                continue;
            }
            let x = get_f64(&bounds, "X").unwrap_or(0.0);
            let y = get_f64(&bounds, "Y").unwrap_or(0.0);
            let window_id = get_i64(&dict, "kCGWindowNumber").unwrap_or(0) as u64;
            let title = get_str(&dict, "kCGWindowName").unwrap_or_default();
            found = Some(ActiveWindowInfo {
                pid,
                window_id,
                app_name,
                title,
                x,
                y,
                width: w,
                height: h,
            });
            break;
        }
        return found;
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
        };
        // SAFETY: Standard read-only Win32 foreground window queries.
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return None;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return None;
            }
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            let title = if len > 0 {
                String::from_utf16_lossy(&buf[..len as usize])
            } else {
                String::new()
            };
            Some(ActiveWindowInfo {
                pid: pid as i32,
                window_id: hwnd as usize as u64,
                app_name: title.clone(),
                title,
                x: f64::from(rect.left),
                y: f64::from(rect.top),
                width: f64::from((rect.right - rect.left).max(1)),
                height: f64::from((rect.bottom - rect.top).max(1)),
            })
        }
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    {
        None
    }
}

/// Toggle the screen-edge active glow across both macOS and Windows.
/// Drives the GPU-composited perimeter glow inside the per-monitor click-through overlay
/// so both platforms share identical theme tokens and zero extra windows.
pub(crate) fn set_edge_glow(active: bool, waiting: bool) {
    super::annotations::set_glow_state(active, waiting);
}

/// Paste dictated text directly into the currently focused field across any app while
/// preserving the user's previous clipboard text whenever possible.
pub(crate) fn paste_text_into_focused_field(text: &str) -> Result<(), String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    // Try clipboard save → write → Cmd+V / Ctrl+V → delayed restore.
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("clipboard: {e}"))?;
    let previous_text = clipboard.get_text().ok();
    clipboard
        .set_text(trimmed.to_string())
        .map_err(|e| format!("clipboard write: {e}"))?;

    // Tiny settle delay so the OS clipboard updates before synthetic paste fires.
    std::thread::sleep(std::time::Duration::from_millis(35));

    let paste_chord = if cfg!(target_os = "macos") {
        "cmd+v"
    } else {
        "ctrl+v"
    };
    let res = super::driver::action_key(paste_chord);

    if let Some(prev) = previous_text {
        // Restore on a background thread after the target app has read the pasted content.
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(350));
            if let Ok(mut cb) = arboard::Clipboard::new() {
                let _ = cb.set_text(prev);
            }
        });
    }

    res.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_position_centers_under_notch_or_top_margin() {
        let notched = NotchGeometry {
            has_notch: true,
            display_x: 0.0,
            display_y: 0.0,
            display_width: 1512.0,
            display_height: 982.0,
            safe_top: 38.0,
            notch_width: 210.0,
        };
        let (x, y) = island_position(560.0, &notched);
        assert!((x - 476.0).abs() < 0.01);
        assert_eq!(y, 0.0);

        let standard = NotchGeometry {
            has_notch: false,
            display_x: 100.0,
            display_y: 0.0,
            display_width: 1920.0,
            display_height: 1080.0,
            safe_top: 0.0,
            notch_width: 0.0,
        };
        let (sx, sy) = island_position(560.0, &standard);
        assert!((sx - 780.0).abs() < 0.01);
        assert_eq!(sy, 8.0);
    }
}
