#[cfg(target_os = "macos")]
use tauri::Manager;
use tauri::{Runtime, Webview};

#[cfg(target_os = "macos")]
static RESTORE: std::sync::Mutex<std::collections::BTreeMap<String, [f64; 4]>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

#[tauri::command]
pub async fn window_zoom_toggle<R: Runtime>(window: Webview<R>) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    {
        let label = window.window().label().to_owned();
        let ns_window = window
            .window()
            .ns_window()
            .map_err(|error| error.to_string())? as usize;
        let (send, receive) = tokio::sync::oneshot::channel();
        window
            .run_on_main_thread(move || unsafe {
                let _ = send.send(toggle(ns_window as *mut _, &label));
            })
            .map_err(|error| error.to_string())?;
        receive.await.map_err(|error| error.to_string())?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        Err("Only macOS zooms the window this way.".to_owned())
    }
}

#[cfg(target_os = "macos")]
fn same_frame(a: objc2_foundation::NSRect, b: objc2_foundation::NSRect) -> bool {
    let near = |x: f64, y: f64| (x - y).abs() <= 2.0;
    near(a.origin.x, b.origin.x)
        && near(a.origin.y, b.origin.y)
        && near(a.size.width, b.size.width)
        && near(a.size.height, b.size.height)
}

#[cfg(target_os = "macos")]
unsafe fn toggle(ns_window: *mut objc2_app_kit::NSWindow, label: &str) -> Result<bool, String> {
    use objc2::{class, msg_send, rc::Retained, runtime::AnyObject, runtime::Bool};
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    let window = ns_window.as_ref().ok_or("The window is gone.")?;
    let screen = window.screen().ok_or("The window isn't on a screen.")?;
    let visible = screen.visibleFrame();
    let frame = window.frame();
    let zoomed = same_frame(frame, visible);
    let target = {
        let mut restore = RESTORE
            .lock()
            .map_err(|_| "The window's size couldn't be remembered.".to_owned())?;
        if zoomed {
            let Some([x, y, width, height]) = restore.remove(label) else {
                return Ok(true);
            };
            NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
        } else {
            restore.insert(
                label.to_owned(),
                [
                    frame.origin.x,
                    frame.origin.y,
                    frame.size.width,
                    frame.size.height,
                ],
            );
            visible
        }
    };
    let duration: f64 = msg_send![window, animationResizeTime: target];
    let _: () = msg_send![class!(NSAnimationContext), beginGrouping];
    let context: Retained<AnyObject> = msg_send![class!(NSAnimationContext), currentContext];
    let _: () = msg_send![&*context, setDuration: duration];
    let _: () = msg_send![&*context, setAllowsImplicitAnimation: Bool::YES];
    let animator: Retained<AnyObject> = msg_send![window, animator];
    let _: () = msg_send![&*animator, setFrame: target, display: Bool::YES];
    let _: () = msg_send![class!(NSAnimationContext), endGrouping];
    Ok(!zoomed)
}
