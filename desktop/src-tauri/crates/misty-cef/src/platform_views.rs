//! Native child view positioning for embedded CEF Alloy views (agent/Bot panes & previews)
//! on Windows (`HWND`) and Linux (`X11` Window). macOS uses `macos_app.rs`.

use crate::tab::TabBounds;
use crate::NativeWindowHandle;

#[cfg(windows)]
pub fn position_child_view(child: NativeWindowHandle, bounds: TabBounds, visible: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetParent, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE,
        SW_SHOWNOACTIVATE,
    };

    if child.0.is_null() {
        return;
    }
    let hwnd = HWND(child.0.cast());
    unsafe {
        if !visible || bounds.width < 1.0 || bounds.height < 1.0 {
            let _ = ShowWindow(hwnd, SW_HIDE);
            return;
        }
        let parent = GetParent(hwnd).unwrap_or(hwnd);
        let dpi = GetDpiForWindow(parent);
        let scale = if dpi > 0 { dpi as f64 / 96.0 } else { 1.0 };
        let _ = SetWindowPos(
            hwnd,
            None,
            (bounds.x * scale).round() as i32,
            (bounds.y * scale).round() as i32,
            (bounds.width * scale).max(1.0).round() as i32,
            (bounds.height * scale).max(1.0).round() as i32,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

#[cfg(target_os = "linux")]
pub fn position_child_view(child: NativeWindowHandle, bounds: TabBounds, visible: bool) {
    if child == 0 {
        return;
    }
    if let Ok(xlib) = x11_dl::xlib::Xlib::open() {
        unsafe {
            let display = (xlib.XOpenDisplay)(std::ptr::null());
            if display.is_null() {
                return;
            }
            if !visible || bounds.width < 1.0 || bounds.height < 1.0 {
                (xlib.XUnmapWindow)(display, child);
            } else {
                (xlib.XMoveResizeWindow)(
                    display,
                    child,
                    bounds.x.round() as i32,
                    bounds.y.round() as i32,
                    bounds.width.max(1.0).round() as u32,
                    bounds.height.max(1.0).round() as u32,
                );
                (xlib.XMapWindow)(display, child);
            }
            (xlib.XFlush)(display);
            (xlib.XCloseDisplay)(display);
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn position_child_view(_child: NativeWindowHandle, _bounds: TabBounds, _visible: bool) {}
