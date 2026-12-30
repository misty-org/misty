use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send, sel};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSString};
use tauri::AppHandle;

static FLOATING: AtomicBool = AtomicBool::new(false);

fn is_picture_in_picture(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("pip") || lower.contains("pictureinpicture")
}

fn apply(app: &AppHandle, present: bool) {
    let was = FLOATING.swap(present, Ordering::AcqRel);
    if !was || present {
        return;
    }
    unsafe {
        let shared: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let modern: Bool = msg_send![shared, respondsToSelector: sel!(activate)];
        if modern.as_bool() {
            let _: () = msg_send![shared, activate];
        } else {
            let _: () = msg_send![shared, activateIgnoringOtherApps: Bool::YES];
        }
    }
    if let Some(main) = crate::browser::app_windows::primary(app) {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
}

unsafe fn floating_window_visible(window: *mut AnyObject) -> Option<bool> {
    if window.is_null() {
        return None;
    }
    let class_name: *const NSString = msg_send![window, className];
    let class_name = class_name.as_ref()?;
    let name = class_name.to_string();
    if !is_picture_in_picture(&name) {
        return None;
    }
    let visible: Bool = msg_send![window, isVisible];
    Some(visible.as_bool())
}

pub fn install(app: &AppHandle) {
    let handle = app.clone();
    let block = block2::RcBlock::new(move |notification: NonNull<NSNotification>| unsafe {
        let Some(window) = notification.as_ref().object() else {
            return;
        };
        let window = Retained::as_ptr(&window) as *mut AnyObject;
        if let Some(visible) = floating_window_visible(window) {
            #[cfg(debug_assertions)]
            eprintln!("pip-observer: floating window notification, visible {visible}");
            apply(&handle, visible);
        }
    });
    unsafe {
        let center = NSNotificationCenter::defaultCenter();
        for name in [
            "NSWindowDidChangeOcclusionStateNotification",
            "NSWindowWillCloseNotification",
        ] {
            let name = NSString::from_str(name);
            let token =
                center.addObserverForName_object_queue_usingBlock(Some(&name), None, None, &block);
            std::mem::forget(token);
        }
    }
    std::mem::forget(block);
}
