#[cfg(target_os = "macos")]
use tauri::Manager;
use tauri::{AppHandle, Runtime, Webview};

#[cfg(target_os = "macos")]
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2::runtime::{AnyObject, Bool};
#[cfg(target_os = "macos")]
use objc2::{class, msg_send};
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSWindow, NSWindowStyleMask};
#[cfg(target_os = "macos")]
use objc2_foundation::{NSNotification, NSNotificationCenter, NSRect, NSString};

#[cfg(target_os = "macos")]
use std::ffi::c_void;
#[cfg(target_os = "macos")]
use std::ptr::NonNull;

#[cfg(target_os = "macos")]
type ObjCId = *mut AnyObject;

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn objc_setAssociatedObject(object: ObjCId, key: *const c_void, value: ObjCId, policy: usize);
    fn objc_getAssociatedObject(object: ObjCId, key: *const c_void) -> ObjCId;
}

#[cfg(target_os = "macos")]
static TRAFFIC_LIGHT_CONSTRAINTS_ASSOCIATION_KEY: u8 = 0;

#[cfg(target_os = "macos")]
static TRAFFIC_LIGHT_PLACEMENT_ASSOCIATION_KEY: u8 = 1;

#[cfg(target_os = "macos")]
const PLACEMENT_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

#[cfg(target_os = "macos")]
const OBJC_ASSOCIATION_RETAIN_NONATOMIC: usize = 1;

#[cfg(target_os = "macos")]
static TRAFFIC_LIGHT_AWAY_ASSOCIATION_KEY: u8 = 2;

#[cfg(target_os = "macos")]
const TRAFFIC_LIGHT_DEFAULT_X: f64 = 20.0;

#[cfg(target_os = "macos")]
const TRAFFIC_LIGHT_DEFAULT_Y: f64 = 19.0;

#[cfg(target_os = "macos")]
const TRAFFIC_LIGHT_SPACING: f64 = 23.0;

#[tauri::command]
pub fn set_traffic_lights_visible<R: Runtime>(
    _app: AppHandle<R>,
    window: Webview<R>,
    visible: bool,
    distance: Option<f64>,
    rise: Option<f64>,
    duration_ms: Option<f64>,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let distance = distance.unwrap_or(0.0);
        let rise = rise.unwrap_or(0.0);
        let seconds = duration_ms.unwrap_or(0.0) / 1000.0;
        let ns_window = window.window().ns_window().map_err(|e| e.to_string())? as usize;
        window
            .run_on_main_thread(move || unsafe {
                let ns_window = ns_window as ObjCId;
                if away_offset(ns_window).is_none() == visible {
                    return;
                }
                remember_away(ns_window, (!visible).then_some((distance, rise)));
                let placed = placement(ns_window);
                let (offset_x, offset_y) = placed.unwrap_or((0.0, 0.0));
                let rest_x = TRAFFIC_LIGHT_DEFAULT_X + offset_x;
                let rest_y = TRAFFIC_LIGHT_DEFAULT_Y + offset_y;
                let key = &TRAFFIC_LIGHT_CONSTRAINTS_ASSOCIATION_KEY as *const u8 as *const c_void;
                let constraints = objc_getAssociatedObject(ns_window, key);
                let curve = if rise > 0.0 {
                    "linear"
                } else {
                    "easeInEaseOut"
                };
                let mut moves: Vec<(ObjCId, f64, f64)> = Vec::with_capacity(3);
                for kind in 0..3_usize {
                    let button: ObjCId = msg_send![ns_window, standardWindowButton: kind];
                    if button.is_null() {
                        continue;
                    }
                    if placed.is_some() {
                        let _: () = msg_send![button, setHidden: Bool::NO];
                    }
                    if constraints.is_null() {
                        continue;
                    }
                    let _: () = msg_send![button, setWantsLayer: Bool::YES];
                    let (shown_x, shown_y) = in_flight(button);
                    let leading: ObjCId = msg_send![constraints, objectAtIndex: kind * 4];
                    let rest = rest_x + TRAFFIC_LIGHT_SPACING * kind as f64;
                    let target_x = if visible { rest } else { rest - distance };
                    let from_x: f64 = msg_send![leading, constant];
                    let _: () = msg_send![leading, setConstant: target_x];
                    let top: ObjCId = msg_send![constraints, objectAtIndex: kind * 4 + 1];
                    let frame: NSRect = msg_send![button, frame];
                    let rest = rest_y - frame.size.height / 2.0;
                    let target_y = if visible { rest } else { rest - rise };
                    let from_y: f64 = msg_send![top, constant];
                    let _: () = msg_send![top, setConstant: target_y];
                    let holder: ObjCId = msg_send![button, superview];
                    let flipped = if holder.is_null() {
                        false
                    } else {
                        let flag: Bool = msg_send![holder, isFlipped];
                        flag.as_bool()
                    };
                    let drop = from_y - target_y;
                    let delta_y = if flipped { drop } else { -drop };
                    moves.push((button, from_x + shown_x - target_x, delta_y + shown_y));
                }
                let content_view: ObjCId = msg_send![ns_window, contentView];
                if !content_view.is_null() {
                    let root: ObjCId = msg_send![content_view, superview];
                    if !root.is_null() {
                        let _: () = msg_send![root, layoutSubtreeIfNeeded];
                    }
                }
                let curve = NSString::from_str(curve);
                let timing: ObjCId =
                    msg_send![class!(CAMediaTimingFunction), functionWithName: &*curve];
                for (button, delta_x, delta_y) in moves {
                    slide_layer(button, delta_x, delta_y, seconds, timing);
                }
            })
            .map_err(|e| e.to_string())
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, visible, distance, rise, duration_ms);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
const SLIDE_KEYS: [&str; 2] = ["misty-lights-x", "misty-lights-y"];

#[cfg(target_os = "macos")]
const SLIDE_PATHS: [&str; 2] = ["transform.translation.x", "transform.translation.y"];

#[cfg(target_os = "macos")]
unsafe fn in_flight(button: ObjCId) -> (f64, f64) {
    let layer: ObjCId = msg_send![button, layer];
    if layer.is_null() {
        return (0.0, 0.0);
    }
    let presentation: ObjCId = msg_send![layer, presentationLayer];
    if presentation.is_null() {
        return (0.0, 0.0);
    }
    let read = |path: &str| -> f64 {
        let path = NSString::from_str(path);
        let value: ObjCId = msg_send![presentation, valueForKeyPath: &*path];
        if value.is_null() {
            0.0
        } else {
            msg_send![value, doubleValue]
        }
    };
    (read(SLIDE_PATHS[0]), read(SLIDE_PATHS[1]))
}

#[cfg(target_os = "macos")]
unsafe fn slide_layer(button: ObjCId, delta_x: f64, delta_y: f64, seconds: f64, timing: ObjCId) {
    let layer: ObjCId = msg_send![button, layer];
    if layer.is_null() {
        return;
    }
    for (index, delta) in [delta_x, delta_y].into_iter().enumerate() {
        let key = NSString::from_str(SLIDE_KEYS[index]);
        let _: () = msg_send![layer, removeAnimationForKey: &*key];
        if seconds <= 0.0 || delta.abs() < 0.5 {
            continue;
        }
        let path = NSString::from_str(SLIDE_PATHS[index]);
        let animation: ObjCId = msg_send![class!(CABasicAnimation), animationWithKeyPath: &*path];
        let from: ObjCId = msg_send![class!(NSNumber), numberWithDouble: delta];
        let to: ObjCId = msg_send![class!(NSNumber), numberWithDouble: 0.0_f64];
        let _: () = msg_send![animation, setFromValue: from];
        let _: () = msg_send![animation, setToValue: to];
        let _: () = msg_send![animation, setAdditive: Bool::YES];
        let _: () = msg_send![animation, setDuration: seconds];
        let _: () = msg_send![animation, setTimingFunction: timing];
        let _: () = msg_send![layer, addAnimation: animation, forKey: &*key];
    }
}

#[cfg(target_os = "macos")]
unsafe fn stored_pair(stored: ObjCId) -> (f64, f64) {
    let x: ObjCId = msg_send![stored, objectAtIndex: 0_usize];
    let y: ObjCId = msg_send![stored, objectAtIndex: 1_usize];
    (msg_send![x, doubleValue], msg_send![y, doubleValue])
}

#[cfg(target_os = "macos")]
unsafe fn pair_to_store(x: f64, y: f64) -> ObjCId {
    let values: [ObjCId; 2] = [
        msg_send![class!(NSNumber), numberWithDouble: x],
        msg_send![class!(NSNumber), numberWithDouble: y],
    ];
    msg_send![class!(NSArray), arrayWithObjects: values.as_ptr(), count: 2_usize]
}

#[cfg(target_os = "macos")]
unsafe fn away_offset(ns_window: ObjCId) -> Option<(f64, f64)> {
    let key = &TRAFFIC_LIGHT_AWAY_ASSOCIATION_KEY as *const u8 as *const c_void;
    let stored = objc_getAssociatedObject(ns_window, key);
    (!stored.is_null()).then(|| stored_pair(stored))
}

#[cfg(target_os = "macos")]
unsafe fn remember_away(ns_window: ObjCId, offset: Option<(f64, f64)>) {
    let key = &TRAFFIC_LIGHT_AWAY_ASSOCIATION_KEY as *const u8 as *const c_void;
    let stored = match offset {
        Some((x, y)) => pair_to_store(x, y),
        None => std::ptr::null_mut(),
    };
    objc_setAssociatedObject(ns_window, key, stored, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
}

#[cfg(target_os = "macos")]
unsafe fn placement(ns_window: ObjCId) -> Option<(f64, f64)> {
    let key = &TRAFFIC_LIGHT_PLACEMENT_ASSOCIATION_KEY as *const u8 as *const c_void;
    let stored = objc_getAssociatedObject(ns_window, key);
    (!stored.is_null()).then(|| stored_pair(stored))
}

#[cfg(target_os = "macos")]
unsafe fn remember_placement(ns_window: ObjCId, offset_x: f64, offset_y: f64) {
    let key = &TRAFFIC_LIGHT_PLACEMENT_ASSOCIATION_KEY as *const u8 as *const c_void;
    let stored = pair_to_store(offset_x, offset_y);
    objc_setAssociatedObject(ns_window, key, stored, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
}

#[cfg(target_os = "macos")]
unsafe fn hide_buttons(ns_window: ObjCId) {
    for kind in 0..3_usize {
        let button: ObjCId = msg_send![ns_window, standardWindowButton: kind];
        if !button.is_null() {
            let _: () = msg_send![button, setHidden: Bool::YES];
        }
    }
}

#[cfg(target_os = "macos")]
unsafe fn show_buttons(ns_window: ObjCId) {
    for kind in 0..3_usize {
        let button: ObjCId = msg_send![ns_window, standardWindowButton: kind];
        if !button.is_null() {
            let _: () = msg_send![button, setHidden: Bool::NO];
        }
    }
}

#[cfg(target_os = "macos")]
pub unsafe fn hold_traffic_lights(ns_window: ObjCId) -> bool {
    hold_buttons(ns_window)
}

#[cfg(target_os = "macos")]
#[cfg_attr(test, allow(dead_code))]
pub unsafe fn hold_traffic_lights_of(ns_window: *mut c_void) -> bool {
    hold_buttons(ns_window as ObjCId)
}

#[cfg(target_os = "macos")]
unsafe fn hold_buttons(ns_window: ObjCId) -> bool {
    if placement(ns_window).is_some() {
        return false;
    }
    hide_buttons(ns_window);
    true
}

#[cfg(target_os = "macos")]
pub fn release_traffic_lights_later<R: Runtime>(webview: Webview<R>) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(PLACEMENT_WAIT).await;
        if let Ok(ns_window) = webview.window().ns_window() {
            let ns_window = ns_window as usize;
            let _ = webview.run_on_main_thread(move || unsafe {
                let ns_window = ns_window as ObjCId;
                if placement(ns_window).is_none() {
                    position_traffic_lights(ns_window, -1.0, 0.0);
                }
            });
        }
    });
}

#[cfg(target_os = "macos")]
pub fn install() {
    unsafe fn observe(
        center: &NSNotificationCenter,
        name: &str,
        block: &block2::RcBlock<dyn Fn(NonNull<NSNotification>)>,
    ) {
        let name = NSString::from_str(name);
        let token =
            center.addObserverForName_object_queue_usingBlock(Some(&name), None, None, block);
        std::mem::forget(token);
    }
    let leaving = block2::RcBlock::new(|notification: NonNull<NSNotification>| unsafe {
        let Some(window) = notification.as_ref().object() else {
            return;
        };
        let window = Retained::as_ptr(&window) as ObjCId;
        if !window.is_null() && placement(window).is_some() {
            hide_buttons(window);
        }
    });
    let left = block2::RcBlock::new(|notification: NonNull<NSNotification>| unsafe {
        let Some(window) = notification.as_ref().object() else {
            return;
        };
        let window = Retained::as_ptr(&window) as ObjCId;
        if window.is_null() {
            return;
        }
        if let Some((offset_x, offset_y)) = placement(window) {
            position_traffic_lights(window, offset_x, offset_y);
        }
    });
    let stayed = block2::RcBlock::new(|notification: NonNull<NSNotification>| unsafe {
        let Some(window) = notification.as_ref().object() else {
            return;
        };
        let window = Retained::as_ptr(&window) as ObjCId;
        if !window.is_null() && placement(window).is_some() {
            show_buttons(window);
        }
    });
    unsafe {
        let center = NSNotificationCenter::defaultCenter();
        observe(&center, "NSWindowWillExitFullScreenNotification", &leaving);
        observe(&center, "NSWindowDidExitFullScreenNotification", &left);
        observe(
            &center,
            "NSWindowDidFailToExitFullScreenNotification",
            &stayed,
        );
    }
    std::mem::forget((leaving, left, stayed));
}

#[cfg(target_os = "macos")]
pub unsafe fn position_traffic_lights(ns_window: ObjCId, offset_x: f64, offset_y: f64) {
    remember_placement(ns_window, offset_x, offset_y);
    let Some(win) = (ns_window as *const NSWindow).as_ref() else {
        return;
    };
    let style_mask = win.styleMask();
    if style_mask.contains(NSWindowStyleMask::FullScreen) {
        return;
    }

    let close_button: ObjCId = msg_send![ns_window, standardWindowButton: 0_usize];
    let miniaturize_button: ObjCId = msg_send![ns_window, standardWindowButton: 1_usize];
    let zoom_button: ObjCId = msg_send![ns_window, standardWindowButton: 2_usize];

    if close_button.is_null() {
        return;
    }

    let content_view: ObjCId = msg_send![ns_window, contentView];
    if content_view.is_null() {
        return;
    }
    let key = &TRAFFIC_LIGHT_CONSTRAINTS_ASSOCIATION_KEY as *const u8 as *const c_void;
    let previous = objc_getAssociatedObject(ns_window, key);
    if !previous.is_null() {
        let _: () = msg_send![class!(NSLayoutConstraint), deactivateConstraints: previous];
    }
    let (away_x, away_y) = away_offset(ns_window).unwrap_or((0.0, 0.0));
    let leading: ObjCId = msg_send![content_view, leadingAnchor];
    let top: ObjCId = msg_send![content_view, topAnchor];
    let mut constraints: Vec<ObjCId> = Vec::with_capacity(12);
    for (index, button) in [close_button, miniaturize_button, zoom_button]
        .iter()
        .enumerate()
    {
        if button.is_null() {
            continue;
        }
        let button = *button;
        let frame: NSRect = msg_send![button, frame];
        let _: () = msg_send![button, setTranslatesAutoresizingMaskIntoConstraints: Bool::NO];
        let button_leading: ObjCId = msg_send![button, leadingAnchor];
        let button_top: ObjCId = msg_send![button, topAnchor];
        let width: ObjCId = msg_send![button, widthAnchor];
        let height: ObjCId = msg_send![button, heightAnchor];
        constraints.push(msg_send![
            button_leading,
            constraintEqualToAnchor: leading,
            constant: TRAFFIC_LIGHT_DEFAULT_X + offset_x + TRAFFIC_LIGHT_SPACING * index as f64 - away_x
        ]);
        constraints.push(msg_send![
            button_top,
            constraintEqualToAnchor: top,
            constant: TRAFFIC_LIGHT_DEFAULT_Y + offset_y - frame.size.height / 2.0 - away_y
        ]);
        constraints.push(msg_send![width, constraintEqualToConstant: frame.size.width]);
        constraints.push(msg_send![height, constraintEqualToConstant: frame.size.height]);
    }
    let constraints: ObjCId = msg_send![
        class!(NSArray),
        arrayWithObjects: constraints.as_ptr(),
        count: constraints.len()
    ];
    let _: () = msg_send![class!(NSLayoutConstraint), activateConstraints: constraints];
    objc_setAssociatedObject(
        ns_window,
        key,
        constraints,
        OBJC_ASSOCIATION_RETAIN_NONATOMIC,
    );
    let root: ObjCId = msg_send![content_view, superview];
    if !root.is_null() {
        let _: () = msg_send![root, layoutSubtreeIfNeeded];
    }
    show_buttons(ns_window);
}
