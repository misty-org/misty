//! Keeps an agent's clicks and keys out of Misty's own windows. The person answers there what their
//! agents may do: folders, tools, screen control. A click of an agent's would count as theirs.
//!
//! Only what an agent does goes through here. The person's own spoken commands use the driver.
use std::time::Duration;

use enigo::Button;
use tauri::{AppHandle, Manager};

use super::driver;

const CLICK: &str = "That place is in one of Misty's own windows, which agents can't control, so \
nothing was clicked. Bring the app you need to the front with computer_open_app, or ask the person \
to move Misty's window, then take a new screenshot.";
const KEYS: &str =
    "One of Misty's own windows is in front, and agents can't control it, so nothing \
was done. Bring the app you need to the front first.";
const UNSURE: &str = "Misty couldn't tell which window is there, so nothing was done. Try again.";

pub(super) fn click(
    button: Button,
    label: &str,
    x: Option<f64>,
    y: Option<f64>,
    times: u32,
    display: Option<u32>,
) -> Result<String, String> {
    let point = match (x, y) {
        (Some(x), Some(y)) => driver::frame_point_to_logical(x, y, display),
        _ => driver::current_pointer_location(),
    };
    not_at(&[point.ok_or(UNSURE)?])?;
    driver::action_click(button, label, x, y, times, display)
}

pub(super) fn drag(
    from: (f64, f64),
    to: (f64, f64),
    display: Option<u32>,
) -> Result<String, String> {
    let point = |(x, y)| driver::frame_point_to_logical(x, y, display).ok_or(UNSURE);
    not_at(&[point(from)?, point(to)?])?;
    driver::action_drag(from.0, from.1, to.0, to.1, display)
}

pub(super) fn type_text(text: &str) -> Result<String, String> {
    not_in_front()?;
    driver::action_type(text)
}

pub(super) fn press_key(chord: &str) -> Result<String, String> {
    not_in_front()?;
    driver::action_key(chord)
}

/// Fails while keys would go to Misty.
pub(super) fn not_in_front() -> Result<(), String> {
    if look(system::in_front)? {
        return Err(KEYS.into());
    }
    Ok(())
}

fn not_at(points: &[(i32, i32)]) -> Result<(), String> {
    let points = points.to_vec();
    if look(move |app| points.iter().any(|point| system::is_at(app, *point)))? {
        return Err(CLICK.into());
    }
    Ok(())
}

/// Windows are looked up on the main thread. Without an answer nothing is clicked or typed.
fn look(find: impl FnOnce(&AppHandle) -> bool + Send + 'static) -> Result<bool, String> {
    let app = crate::engines::runs::app().ok_or(UNSURE)?;
    let (send, receive) = std::sync::mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let _ = send.send(find(&handle));
    })
    .map_err(|_| UNSURE)?;
    receive
        .recv_timeout(Duration::from_secs(3))
        .map_err(|_| UNSURE.into())
}

#[cfg(target_os = "macos")]
mod system {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSScreen, NSWindow};
    use objc2_foundation::NSPoint;
    use tauri::AppHandle;

    pub(super) fn in_front(_app: &AppHandle) -> bool {
        MainThreadMarker::new().is_none_or(|main| {
            let app = NSApplication::sharedApplication(main);
            // A panel of Misty's can take the keys while another app is active.
            app.isActive() || app.keyWindow().is_some()
        })
    }

    /// Whether a click there lands in a window of Misty's. The cursor and the drawings it shows over
    /// the screen let clicks through, and the system leaves those out.
    pub(super) fn is_at(_app: &AppHandle, (x, y): (i32, i32)) -> bool {
        let Some(main) = MainThreadMarker::new() else {
            return true;
        };
        // Points count from the top of the first screen here, and from its bottom in AppKit.
        let Some(first) = NSScreen::screens(main).firstObject() else {
            return true;
        };
        let point = NSPoint::new(f64::from(x), first.frame().size.height - f64::from(y));
        let number = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(point, 0, main);
        NSApplication::sharedApplication(main)
            .windowWithWindowNumber(number)
            .is_some()
    }
}

#[cfg(windows)]
mod system {
    use tauri::AppHandle;
    use windows_sys::Win32::{
        Foundation::{HWND, POINT},
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, WindowFromPoint},
    };

    fn ours(window: HWND) -> bool {
        let mut process = 0;
        // SAFETY: the window comes from the system, which checks it, and process is writable.
        unsafe { GetWindowThreadProcessId(window, &mut process) };
        process == std::process::id()
    }

    pub(super) fn in_front(_app: &AppHandle) -> bool {
        // SAFETY: reads which window is in front.
        ours(unsafe { GetForegroundWindow() })
    }

    pub(super) fn is_at(_app: &AppHandle, (x, y): (i32, i32)) -> bool {
        // SAFETY: reads which window is at a point.
        ours(unsafe { WindowFromPoint(POINT { x, y }) })
    }
}

/// Here nothing says which window is on top, so a window of Misty's counts even when it is covered.
#[cfg(not(any(target_os = "macos", windows)))]
mod system {
    use tauri::{AppHandle, Manager};

    pub(super) fn in_front(app: &AppHandle) -> bool {
        app.webview_windows()
            .values()
            .any(|window| window.is_focused().unwrap_or(true))
    }

    pub(super) fn is_at(app: &AppHandle, (x, y): (i32, i32)) -> bool {
        app.webview_windows().values().any(|window| {
            // The cursor and the drawings Misty shows over the screen let clicks through.
            if !window.is_visible().unwrap_or(true) || window.is_always_on_top().unwrap_or(false) {
                return false;
            }
            let (Ok(at), Ok(size), Ok(scale)) = (
                window.outer_position(),
                window.outer_size(),
                window.scale_factor(),
            ) else {
                return true;
            };
            let (at, size) = (at.to_logical::<f64>(scale), size.to_logical::<f64>(scale));
            let (x, y) = (f64::from(x) - at.x, f64::from(y) - at.y);
            (0.0..size.width).contains(&x) && (0.0..size.height).contains(&y)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_clicked_or_typed_when_the_windows_can_t_be_looked_up() {
        // Tests run without an app.
        assert_eq!(not_in_front().unwrap_err(), UNSURE);
        assert_eq!(not_at(&[(1, 1)]).unwrap_err(), UNSURE);
        assert_eq!(type_text("x").unwrap_err(), UNSURE);
    }
}
