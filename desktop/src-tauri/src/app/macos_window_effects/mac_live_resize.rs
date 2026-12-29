use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

use misty_cef::chrome::{resize_pages_on_ui_thread, ResizePhase};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView, NSWindow};
use objc2_foundation::{NSSize, NSString};
use tauri::{AppHandle, Emitter};

const PARKED_X: f64 = -10_000.0;

struct SatOut {
    old_size: NSSize,
    pages: Vec<String>,
    views: Vec<(Retained<NSView>, NSAutoresizingMaskOptions)>,
}

unsafe fn sit_out(window: *mut AnyObject) -> Option<SatOut> {
    let window: &NSWindow = (window as *const NSWindow).as_ref()?;
    let parent = window.contentView()?;
    let mut views = Vec::new();
    for view in parent.subviews().iter() {
        let mask = view.autoresizingMask();
        let out_of_sight = view.isHidden() || view.frame().origin.x <= PARKED_X;
        if out_of_sight && mask != NSAutoresizingMaskOptions::ViewNotSizable {
            view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewNotSizable);
            views.push((view, mask));
        }
    }
    Some(SatOut {
        old_size: parent.bounds().size,
        pages: Vec::new(),
        views,
    })
}

unsafe fn catch_up(out: SatOut) {
    for (view, mask) in out.views {
        view.setAutoresizingMask(mask);
        if view.superview().is_some() {
            view.resizeWithOldSuperviewSize(out.old_size);
        }
    }
}

fn notify(app: &AppHandle, pages: &[String], resizing: bool) {
    for id in pages {
        let _ = app.emit(
            "misty://browser-live-resize",
            serde_json::json!({ "id": id, "resizing": resizing }),
        );
    }
}

pub fn install(app: &AppHandle) {
    let begin_app = app.clone();
    let end_app = app.clone();
    let current: Rc<RefCell<Option<SatOut>>> = Rc::default();
    let started = current.clone();
    let tracking = Rc::new(Cell::new(0usize));
    let start_window = tracking.clone();
    let resizing_window = tracking.clone();
    let start = block2::RcBlock::new(move |notification: *mut c_void| unsafe {
        let window: *mut AnyObject = msg_send![notification as *mut AnyObject, object];
        let Some(mut out) = sit_out(window) else {
            return;
        };
        out.pages = resize_pages_on_ui_thread(window as usize, ResizePhase::Begin);
        if !out.pages.is_empty() {
            notify(&begin_app, &out.pages, true);
        }
        *started.borrow_mut() = Some(out);
        start_window.set(window as usize);
    });
    let resize = block2::RcBlock::new(move |notification: *mut c_void| unsafe {
        if resizing_window.get() == 0 {
            return;
        }
        let window: *mut AnyObject = msg_send![notification as *mut AnyObject, object];
        if resizing_window.get() == window as usize {
            let _ = resize_pages_on_ui_thread(window as usize, ResizePhase::Update);
        }
    });
    let end = block2::RcBlock::new(move |notification: *mut c_void| unsafe {
        let window: *mut AnyObject = msg_send![notification as *mut AnyObject, object];
        if tracking.get() != window as usize {
            return;
        }
        tracking.set(0);
        let _ = resize_pages_on_ui_thread(window as usize, ResizePhase::End);
        let out = current.borrow_mut().take();
        if let Some(out) = out {
            notify(&end_app, &out.pages, false);
            catch_up(out);
        }
    });
    unsafe {
        let center: *mut AnyObject = msg_send![class!(NSNotificationCenter), defaultCenter];
        let nil: *mut AnyObject = std::ptr::null_mut();
        for (name, block) in [
            (
                "NSWindowWillStartLiveResizeNotification",
                &*start as *const _ as *const c_void,
            ),
            (
                "NSWindowDidResizeNotification",
                &*resize as *const _ as *const c_void,
            ),
            (
                "NSWindowDidEndLiveResizeNotification",
                &*end as *const _ as *const c_void,
            ),
        ] {
            let name = NSString::from_str(name);
            let _: *mut AnyObject = msg_send![
                center,
                addObserverForName: &*name,
                object: nil,
                queue: nil,
                usingBlock: block
            ];
        }
    }
    std::mem::forget(start);
    std::mem::forget(resize);
    std::mem::forget(end);
}
