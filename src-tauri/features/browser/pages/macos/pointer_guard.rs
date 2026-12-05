use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ffi::{c_char, c_uchar},
    sync::{Mutex, OnceLock},
};

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Method, Sel};
use objc2_app_kit::{NSEvent, NSView};

mod caret;
mod notice_regions;
mod overrides;
pub(crate) use caret::set_caret_rect;
use caret::*;
pub(crate) use notice_regions::set_notice_rects;
use notice_regions::*;
use overrides::*;

static MAIN_WEBVIEW_VIEWS: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
static MAIN_TRACKING_OWNERS: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
static BROWSER_TRACKING_OWNERS: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
static BROWSER_WEBVIEW_VIEWS: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
static LOOK_ONLY_VIEWS: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();
static POINTER_EVENT_IMPLEMENTATIONS: OnceLock<Mutex<HashMap<(usize, Sel), usize>>> =
    OnceLock::new();

thread_local! {
    static POINTER_EVENT_DISPATCH: RefCell<Vec<(usize, Sel, usize)>> = const { RefCell::new(Vec::new()) };
}

fn main_webview_views() -> &'static Mutex<HashSet<usize>> {
    MAIN_WEBVIEW_VIEWS.get_or_init(|| Mutex::new(HashSet::new()))
}

unsafe fn renderer_in(parent: &NSView) -> Option<Retained<NSView>> {
    let renderers = main_webview_views().lock().ok()?;
    let siblings = parent.subviews();
    let renderer = siblings
        .iter()
        .find(|view| renderers.contains(&(&**view as *const NSView as usize)));
    renderer
}

unsafe fn page_and_renderer_order(browser: &NSView) -> Option<(usize, usize)> {
    let parent = browser.superview()?;
    let renderer = renderer_in(&parent)?;
    let siblings = parent.subviews();
    let index = |target: *const NSView| {
        siblings
            .iter()
            .position(|view| std::ptr::eq(&*view as *const NSView, target))
    };
    Some((
        index(browser as *const NSView)?,
        index(&*renderer as *const NSView)?,
    ))
}

fn main_tracking_owners() -> &'static Mutex<HashSet<usize>> {
    MAIN_TRACKING_OWNERS.get_or_init(|| Mutex::new(HashSet::new()))
}

fn browser_webview_views() -> &'static Mutex<HashSet<usize>> {
    BROWSER_WEBVIEW_VIEWS.get_or_init(|| Mutex::new(HashSet::new()))
}

fn look_only_views() -> &'static Mutex<HashSet<usize>> {
    LOOK_ONLY_VIEWS.get_or_init(|| Mutex::new(HashSet::new()))
}

pub(crate) unsafe fn set_look_only(view: &NSView, look_only: bool) {
    let pointer = view as *const NSView as usize;
    if let Ok(mut views) = look_only_views().lock() {
        if look_only {
            views.insert(pointer);
        } else {
            views.remove(&pointer);
        }
    }
    if look_only {
        install_notice_hit_test(view);
        if let Some(window) = view.window() {
            if window
                .firstResponder()
                .is_some_and(|responder| responder_inside(&responder, view))
            {
                if let Some(parent) = view.superview().and_then(|parent| renderer_in(&parent)) {
                    window.makeFirstResponder(Some(&parent));
                }
            }
        }
    }
}

unsafe fn responder_inside(responder: &objc2_app_kit::NSResponder, view: &NSView) -> bool {
    let candidate = responder as *const objc2_app_kit::NSResponder as *const AnyObject;
    let is_view: bool = objc2::msg_send![&*candidate, isKindOfClass: objc2::class!(NSView)];
    if !is_view {
        return false;
    }
    let candidate: &NSView = &*(candidate as *const NSView);
    candidate.isDescendantOf(view)
}

pub(super) unsafe fn passes_look_only(view: &NSView) -> bool {
    let held = look_only_views()
        .lock()
        .is_ok_and(|views| views.contains(&(view as *const NSView as usize)));
    if !held {
        return true;
    }
    let app: *mut AnyObject = objc2::msg_send![objc2::class!(NSApplication), sharedApplication];
    let Some(app) = app.as_ref() else {
        return false;
    };
    let event: *mut NSEvent = objc2::msg_send![app, currentEvent];
    let Some(event) = event.as_ref() else {
        return false;
    };
    match event.r#type() {
        objc2_app_kit::NSEventType::ScrollWheel | objc2_app_kit::NSEventType::Magnify => true,
        objc2_app_kit::NSEventType::LeftMouseDown => {
            give_keys_back(view);
            true
        }
        objc2_app_kit::NSEventType::LeftMouseUp | objc2_app_kit::NSEventType::LeftMouseDragged => {
            true
        }
        _ => false,
    }
}

unsafe fn give_keys_back(view: &NSView) {
    let page = view as *const NSView as usize;
    dispatch2::DispatchQueue::main().exec_async(move || unsafe {
        let held = look_only_views()
            .lock()
            .is_ok_and(|views| views.contains(&page));
        if !held {
            return;
        }
        let page: &NSView = &*(page as *const NSView);
        let Some(window) = page.window() else {
            return;
        };
        if let Some(renderer) = page.superview().and_then(|parent| renderer_in(&parent)) {
            window.makeFirstResponder(Some(&renderer));
        }
    });
}

fn pointer_event_implementations() -> &'static Mutex<HashMap<(usize, Sel), usize>> {
    POINTER_EVENT_IMPLEMENTATIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) unsafe fn install_main_webview_guard(view: &NSView) {
    let pointer = view as *const NSView as usize;
    if let Ok(mut renderers) = main_webview_views().lock() {
        renderers.insert(pointer);
    }
    install_notice_hit_test(view);
    if let Ok(mut owners) = main_tracking_owners().lock() {
        owners.insert(pointer);
    }
    install_pointer_event_overrides(AnyObject::class(
        &*std::ptr::from_ref(view).cast::<AnyObject>(),
    ));
    discover_main_tracking_owners(view);
}

pub(crate) unsafe fn refresh_browser_webview_guard(view: &NSView) {
    let pointer = view as *const NSView as usize;
    if let Ok(mut browser_views) = browser_webview_views().lock() {
        browser_views.insert(pointer);
    }
    if let Ok(mut renderers) = main_webview_views().lock() {
        renderers.remove(&pointer);
    }
    if let Ok(mut owners) = browser_tracking_owners().lock() {
        owners.insert(pointer, pointer);
    }
    install_pointer_event_overrides(AnyObject::class(
        &*std::ptr::from_ref(view).cast::<AnyObject>(),
    ));
    install_caret_override(AnyObject::class(
        &*std::ptr::from_ref(view).cast::<AnyObject>(),
    ));
    discover_browser_tracking_owners(view, pointer);
    if let Some(renderer) = view.superview().and_then(|parent| renderer_in(&parent)) {
        discover_main_tracking_owners(&renderer);
    }
    if let Some(window) = view.window() {
        window.discardCursorRects();
        window.resetCursorRects();
    }
}

pub(crate) unsafe fn unregister_browser_webview(view: &NSView) {
    forget_caret(view);
    if let Ok(mut views) = look_only_views().lock() {
        views.remove(&(view as *const NSView as usize));
    }
    if let Ok(mut owners) = browser_tracking_owners().lock() {
        owners.retain(|_, root| *root != view as *const NSView as usize);
    }
    if let Ok(mut browser_views) = browser_webview_views().lock() {
        browser_views.remove(&(view as *const NSView as usize));
    }
    if let Some(window) = view.window() {
        window.discardCursorRects();
        window.resetCursorRects();
    }
}

fn browser_tracking_owners() -> &'static Mutex<HashMap<usize, usize>> {
    BROWSER_TRACKING_OWNERS.get_or_init(|| Mutex::new(HashMap::new()))
}

unsafe fn discover_browser_tracking_owners(view: &NSView, root: usize) {
    for area in view.trackingAreas().iter() {
        let Some(owner) = area.owner() else {
            continue;
        };
        if let Ok(mut owners) = browser_tracking_owners().lock() {
            owners.insert(&*owner as *const AnyObject as usize, root);
        }
        install_pointer_event_overrides(AnyObject::class(&owner));
    }
    for child in view.subviews().iter() {
        discover_browser_tracking_owners(&child, root);
    }
}

fn browser_tracking_is_blocked(hidden: bool, browser_index: usize, main_index: usize) -> bool {
    hidden || browser_index < main_index
}

unsafe fn browser_is_below_renderer(pointer: usize) -> bool {
    let browser = &*(pointer as *const NSView);
    if browser.isHidden() {
        return true;
    }
    page_and_renderer_order(browser).is_some_and(|(browser_index, main_index)| {
        browser_tracking_is_blocked(false, browser_index, main_index)
    })
}

unsafe fn discover_main_tracking_owners(view: &NSView) {
    for area in view.trackingAreas().iter() {
        let Some(owner) = area.owner() else {
            continue;
        };
        if let Ok(mut owners) = main_tracking_owners().lock() {
            owners.insert(&*owner as *const AnyObject as usize);
        }
        install_pointer_event_overrides(AnyObject::class(&owner));
    }
    for child in view.subviews().iter() {
        discover_main_tracking_owners(&child);
    }
}

#[cfg(test)]
mod tests;
