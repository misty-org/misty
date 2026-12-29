//! macOS AppKit integration for CEF:
//! 1. Dynamically installs `CrAppProtocol` (`isHandlingSendEvent`) and
//!    `CrAppControlProtocol` (`setHandlingSendEvent:`) on Tauri/winit's
//!    `NSApplication` subclass so `cef::initialize()` succeeds on macOS.
//! 2. Synchronizes CEF child `NSView` frames & visibility with Tauri's
//!    top-left logical coordinates.

#![cfg(target_os = "macos")]

use crate::tab::TabBounds;
use objc2::ffi::{class_addMethod, class_addProtocol, objc_getProtocol, object_getClass};
use objc2::runtime::{AnyObject, Bool};
use objc2::{msg_send, sel};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::ffi::{c_char, c_void, CStr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Once;

static HANDLING_SEND_EVENT: AtomicBool = AtomicBool::new(false);
static INSTALL_ONCE: Once = Once::new();

extern "C" fn is_handling_send_event(_this: *mut AnyObject, _cmd: *mut c_void) -> Bool {
    Bool::new(HANDLING_SEND_EVENT.load(Ordering::SeqCst))
}

extern "C" fn set_handling_send_event(_this: *mut AnyObject, _cmd: *mut c_void, handling: Bool) {
    HANDLING_SEND_EVENT.store(handling.as_bool(), Ordering::SeqCst);
}

/// Install `CrAppProtocol` / `CrAppControlProtocol` methods on the active
/// `NSApplication` class so Chromium/CEF can initialize inside Tauri 2 on macOS.
///
/// Must be called on the macOS main thread before `cef::initialize()`.
pub fn ensure_cr_app_protocol() {
    INSTALL_ONCE.call_once(|| unsafe {
        let Some(ns_app_cls) = objc2::runtime::AnyClass::get(c"NSApplication") else {
            return;
        };
        let app: *mut AnyObject = msg_send![ns_app_cls, sharedApplication];
        if app.is_null() {
            return;
        }
        let cls = object_getClass(app.cast()).cast_mut();
        if cls.is_null() {
            return;
        }

        let getter_types = CStr::from_bytes_with_nul(b"B@:\0").unwrap();
        let setter_types = CStr::from_bytes_with_nul(b"v@:B\0").unwrap();

        let _ = class_addMethod(
            cls,
            sel!(isHandlingSendEvent),
            std::mem::transmute::<
                extern "C" fn(*mut AnyObject, *mut c_void) -> Bool,
                unsafe extern "C-unwind" fn(),
            >(is_handling_send_event),
            getter_types.as_ptr() as *const c_char,
        );
        let _ = class_addMethod(
            cls,
            sel!(setHandlingSendEvent:),
            std::mem::transmute::<
                extern "C" fn(*mut AnyObject, *mut c_void, Bool),
                unsafe extern "C-unwind" fn(),
            >(set_handling_send_event),
            setter_types.as_ptr() as *const c_char,
        );

        for proto_name in [c"CrAppProtocol", c"CrAppControlProtocol", c"CefAppProtocol"] {
            let proto = objc_getProtocol(proto_name.as_ptr());
            if !proto.is_null() {
                let _ = class_addProtocol(cls, proto);
            }
        }
    });
}

/// Position and show/hide a CEF child `NSView` inside its parent Tauri `NSView`,
/// converting Tauri's top-left logical coordinates into AppKit's bottom-left
/// (or flipped) coordinate system and clamping strictly within the parent view.
pub fn position_child_ns_view(child_handle: *mut c_void, bounds: TabBounds, visible: bool) {
    if child_handle.is_null() {
        return;
    }
    unsafe {
        let child: *mut AnyObject = child_handle.cast();
        if !visible {
            // Parked pages start far offscreen. Clamping them to the window
            // would make the page lay itself out at 1x1 until first selection.
            let _: () = msg_send![child, setHidden: Bool::YES];
            return;
        }
        let superview: *mut AnyObject = msg_send![child, superview];
        let (x, y, width, height, fits) = if !superview.is_null() {
            let parent_bounds: NSRect = msg_send![superview, bounds];
            let parent_w = parent_bounds.size.width.max(0.0);
            let parent_h = parent_bounds.size.height.max(0.0);
            let x = bounds.x.clamp(0.0, parent_w);
            let top = bounds.y.clamp(0.0, parent_h);
            let right = (bounds.x + bounds.width).clamp(x, parent_w);
            let bottom = (bounds.y + bounds.height).clamp(top, parent_h);
            let width = right - x;
            let height = bottom - top;
            let is_flipped: Bool = msg_send![superview, isFlipped];
            let y = if is_flipped.as_bool() {
                top
            } else {
                (parent_h - top - height).max(0.0)
            };
            (x, y, width, height, width >= 1.0 && height >= 1.0)
        } else {
            (
                bounds.x.max(0.0),
                bounds.y.max(0.0),
                bounds.width.max(0.0),
                bounds.height.max(0.0),
                bounds.width >= 1.0 && bounds.height >= 1.0,
            )
        };

        let frame = NSRect::new(
            NSPoint::new(x, y),
            NSSize::new(width.max(1.0), height.max(1.0)),
        );
        let _: () = msg_send![child, setFrame: frame];
        let _: () = msg_send![child, setWantsLayer: Bool::YES];
        let layer: *mut AnyObject = msg_send![child, layer];
        if !layer.is_null() {
            let _: () = msg_send![layer, setMasksToBounds: Bool::YES];
        }
        let _: () = msg_send![child, setHidden: Bool::new(!fits)];
    }
}

type TimerCallback = extern "C" fn(*mut c_void, *mut c_void);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopCommonModes: *const c_void;
    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopWakeUp(run_loop: *mut c_void);
    fn CFAbsoluteTimeGetCurrent() -> f64;
    fn CFRunLoopTimerCreate(
        allocator: *const c_void,
        fire_date: f64,
        interval: f64,
        flags: usize,
        order: isize,
        callout: TimerCallback,
        context: *mut c_void,
    ) -> *mut c_void;
    fn CFRunLoopAddTimer(run_loop: *mut c_void, timer: *mut c_void, mode: *const c_void);
    fn CFRunLoopTimerSetNextFireDate(timer: *mut c_void, fire_date: f64);
}

const FAR_FUTURE: f64 = 1.0e10;

struct PumpWake {
    run_loop: usize,
    timer: usize,
    next_fire: f64,
}

static PUMP_WAKE: std::sync::Mutex<PumpWake> = std::sync::Mutex::new(PumpWake {
    run_loop: 0,
    timer: 0,
    next_fire: f64::INFINITY,
});

extern "C" fn wake_pump(_timer: *mut c_void, _info: *mut c_void) {
    if let Ok(mut wake) = PUMP_WAKE.lock() {
        wake.next_fire = f64::INFINITY;
    }
    if let Some(manager) = crate::CefBrowserManager::global() {
        manager.pump_message_loop();
    }
}

/// Wakes Chromium's external message pump promptly when CEF reports pending work,
/// instead of waiting for the next 60 Hz timer tick (which stalls resize and input).
pub fn schedule_pump_work(delay_ms: i64) {
    const MAX_DELAY_SECS: f64 = 0.05;
    const COALESCE_EPSILON: f64 = 0.00025;
    let delay_secs = if delay_ms <= 0 {
        0.0
    } else {
        (delay_ms as f64 / 1000.0).min(MAX_DELAY_SECS)
    };
    let fire_at = unsafe { CFAbsoluteTimeGetCurrent() } + delay_secs;
    let Ok(mut wake) = PUMP_WAKE.lock() else {
        return;
    };
    if wake.timer == 0 || wake.run_loop == 0 {
        return;
    }
    if fire_at + COALESCE_EPSILON >= wake.next_fire {
        return;
    }
    wake.next_fire = fire_at;
    let timer = wake.timer as *mut c_void;
    let run_loop = wake.run_loop as *mut c_void;
    drop(wake);
    unsafe {
        CFRunLoopTimerSetNextFireDate(timer, fire_at);
        CFRunLoopWakeUp(run_loop);
    }
}

extern "C" fn pump(_timer: *mut c_void, _info: *mut c_void) {
    if let Some(manager) = crate::CefBrowserManager::global() {
        manager.pump_message_loop();
    }
    crate::chrome::return_to_misty_on_leave();
    return_to_misty_from_embedded();
}

unsafe fn is_inside_view(view: *mut AnyObject, other: *mut AnyObject) -> bool {
    let inside: Bool = unsafe { msg_send![other, isDescendantOf: view] };
    inside.as_bool()
}

/// Gives the keyboard back to Misty's own view when the pointer leaves an embedded page that has
/// it, so Misty answers again without a click.
pub(crate) fn return_to_misty_from_embedded() {
    let views = crate::live::embedded_views_on_ui_thread();
    if views.is_empty() {
        return;
    }
    unsafe {
        let pressed: usize = msg_send![objc2::class!(NSEvent), pressedMouseButtons];
        if pressed != 0 {
            return;
        }
        for handle in views {
            let child: *mut AnyObject = handle.cast();
            let window: *mut AnyObject = msg_send![child, window];
            if window.is_null() {
                continue;
            }
            let responder: *mut AnyObject = msg_send![window, firstResponder];
            if responder.is_null() {
                continue;
            }
            let responder_is_view: Bool =
                msg_send![responder, isKindOfClass: objc2::class!(NSView)];
            if !responder_is_view.as_bool() || !is_inside_view(child, responder) {
                continue;
            }
            let hidden: Bool = msg_send![child, isHiddenOrHasHiddenAncestor];
            if hidden.as_bool() {
                continue;
            }
            let content: *mut AnyObject = msg_send![window, contentView];
            let in_window: NSPoint = msg_send![window, mouseLocationOutsideOfEventStream];
            let content_bounds: NSRect = msg_send![content, bounds];
            let in_content = in_window.x >= 0.0
                && in_window.y >= 0.0
                && in_window.x < content_bounds.size.width
                && in_window.y < content_bounds.size.height;
            if !in_content {
                continue;
            }
            let local: NSPoint =
                msg_send![child, convertPoint: in_window, fromView: std::ptr::null::<AnyObject>()];
            let bounds: NSRect = msg_send![child, bounds];
            let over = local.x >= 0.0
                && local.y >= 0.0
                && local.x < bounds.size.width
                && local.y < bounds.size.height;
            if over {
                continue;
            }
            let Some(webview) = misty_view(content) else {
                continue;
            };
            let _: Bool = msg_send![window, makeFirstResponder: webview];
        }
    }
}

thread_local! {
    static SHELL_VIEWS: std::cell::RefCell<std::collections::HashSet<usize>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
}

/// Records the native `NSView*` backing Misty's main Tauri/CEF shell webview so focus
/// handoff can return first-responder status without relying on `WKWebView`.
pub fn remember_shell_view(view: *mut c_void) {
    if !view.is_null() {
        SHELL_VIEWS.with(|views| {
            views.borrow_mut().insert(view as usize);
        });
    }
}

unsafe fn misty_view(content: *mut AnyObject) -> Option<*mut AnyObject> {
    let subviews: *mut AnyObject = unsafe { msg_send![content, subviews] };
    let count: usize = unsafe { msg_send![subviews, count] };
    // Prefer a registered Tauri/CEF shell view that is a direct subview of `content`.
    let known = (0..count).find_map(|index| {
        let view: *mut AnyObject = unsafe { msg_send![subviews, objectAtIndex: index] };
        let is_shell = SHELL_VIEWS.with(|views| views.borrow().contains(&(view as usize)));
        is_shell.then_some(view)
    });
    if known.is_some() {
        return known;
    }
    // Fallback: first non-embedded subview inside `content`.
    let embedded = crate::live::embedded_views_on_ui_thread();
    (0..count).find_map(|index| {
        let view: *mut AnyObject = unsafe { msg_send![subviews, objectAtIndex: index] };
        let is_embedded = embedded.iter().any(|&handle| handle.cast::<AnyObject>() == view);
        (!is_embedded).then_some(view)
    })
}

/// Run Chromium's work from a timer on the main run loop. The timer lives as long as the
/// app, and keeps pages moving while a menu is open or the window is being resized.
pub fn start_pump_timer() {
    static STARTED: Once = Once::new();
    const INTERVAL: f64 = 1.0 / 60.0;
    STARTED.call_once(|| unsafe {
        let main_loop = CFRunLoopGetMain();
        let now = CFAbsoluteTimeGetCurrent();
        let timer = CFRunLoopTimerCreate(
            std::ptr::null(),
            now + INTERVAL,
            INTERVAL,
            0,
            0,
            pump,
            std::ptr::null_mut(),
        );
        CFRunLoopAddTimer(main_loop, timer, kCFRunLoopCommonModes);
        let wake_timer = CFRunLoopTimerCreate(
            std::ptr::null(),
            now + FAR_FUTURE,
            FAR_FUTURE,
            0,
            0,
            wake_pump,
            std::ptr::null_mut(),
        );
        CFRunLoopAddTimer(main_loop, wake_timer, kCFRunLoopCommonModes);
        if let Ok(mut wake) = PUMP_WAKE.lock() {
            wake.run_loop = main_loop as usize;
            wake.timer = wake_timer as usize;
            wake.next_fire = f64::INFINITY;
        }
    });
}

/// Put a page above Misty's own view, or below it while a menu or dialog is
/// open over the page. Misty's view is clear where the page shows through.
pub fn stack_child_ns_view(child_handle: *mut c_void, renderer: *mut c_void, below: bool) {
    if child_handle.is_null() || renderer.is_null() {
        return;
    }
    unsafe {
        let child: *mut AnyObject = child_handle.cast();
        let renderer: *mut AnyObject = renderer.cast();
        let parent: *mut AnyObject = msg_send![child, superview];
        let beside: *mut AnyObject = msg_send![renderer, superview];
        if parent.is_null() || parent != beside {
            return;
        }
        let siblings: *mut AnyObject = msg_send![parent, subviews];
        let page: usize = msg_send![siblings, indexOfObject: child];
        let main: usize = msg_send![siblings, indexOfObject: renderer];
        if (page < main) == below {
            return;
        }
        // Re-adding an existing subview detaches it first. A CEF child can
        // interpret removal as teardown. Reorder siblings in place instead.
        let count: usize = msg_send![siblings, count];
        if page >= count || main >= count {
            return;
        }
        let mut order: Vec<*mut AnyObject> = (0..count)
            .map(|i| msg_send![siblings, objectAtIndex: i])
            .collect();
        order.remove(page);
        // Moving from above to below inserts before the renderer. Moving
        // from below to above shifts it left one place, so the index is equal.
        order.insert(main, child);
        let parent = &*parent.cast::<objc2_app_kit::NSView>();
        parent.sortSubviewsUsingFunction_context(
            compare_subviews,
            std::ptr::from_mut(&mut order).cast(),
        );
    }
}

// AppKit calls this synchronously while the order vector is alive.
unsafe extern "C-unwind" fn compare_subviews(
    a: std::ptr::NonNull<objc2_app_kit::NSView>,
    b: std::ptr::NonNull<objc2_app_kit::NSView>,
    context: *mut c_void,
) -> objc2_foundation::NSComparisonResult {
    let order = unsafe { &*context.cast::<Vec<*mut AnyObject>>() };
    let index = |view: std::ptr::NonNull<objc2_app_kit::NSView>| {
        order.iter().position(|&item| item == view.as_ptr().cast())
    };
    index(a).cmp(&index(b)).into()
}

/// Cut the page's corners to the pane it fills: top left, top right, bottom
/// right, bottom left.
pub fn round_child_ns_view(child_handle: *mut c_void, radii: [f64; 4]) {
    if child_handle.is_null() {
        return;
    }
    unsafe {
        let child: *mut AnyObject = child_handle.cast();
        let _: () = msg_send![child, setWantsLayer: Bool::YES];
        let layer: *mut AnyObject = msg_send![child, layer];
        if layer.is_null() {
            return;
        }
        let flipped: Bool = msg_send![layer, contentsAreFlipped];
        let (top, bottom) = if flipped.as_bool() {
            (0usize, 2usize)
        } else {
            (2, 0)
        };
        let mut mask = 0usize;
        for (radius, bit) in [
            (radii[0], 1usize << top),
            (radii[1], 2usize << top),
            (radii[2], 2usize << bottom),
            (radii[3], 1usize << bottom),
        ] {
            if radius > 0.0 {
                mask |= bit;
            }
        }
        let radius = radii.into_iter().fold(0.0_f64, f64::max);
        let _: () = msg_send![layer, setCornerRadius: radius];
        let _: () = msg_send![layer, setMaskedCorners: mask];
        let _: () = msg_send![layer, setMasksToBounds: Bool::YES];
    }
}

/// Remove a CEF child `NSView` from its parent superview on tab close.
pub fn remove_child_ns_view(child_handle: *mut c_void) {
    if child_handle.is_null() {
        return;
    }
    unsafe {
        let child: *mut AnyObject = child_handle.cast();
        let _: () = msg_send![child, removeFromSuperview];
    }
}

/// Convert top-left logical bounds to CEF `Rect` using the parent `NSView`'s
/// coordinate space (AppKit bottom-left unless flipped).
pub fn cef_rect_for_parent_ns_view(parent_view: *mut c_void, bounds: TabBounds) -> cef::Rect {
    let mut y = bounds.y;
    if !parent_view.is_null() {
        unsafe {
            let parent: *mut AnyObject = parent_view.cast();
            let is_flipped: Bool = msg_send![parent, isFlipped];
            if !is_flipped.as_bool() {
                let parent_bounds: NSRect = msg_send![parent, bounds];
                y = (parent_bounds.size.height - bounds.y - bounds.height).max(0.0);
            }
        }
    }
    cef::Rect {
        x: bounds.x.round() as i32,
        y: y.round() as i32,
        width: bounds.width.max(1.0).round() as i32,
        height: bounds.height.max(1.0).round() as i32,
    }
}
