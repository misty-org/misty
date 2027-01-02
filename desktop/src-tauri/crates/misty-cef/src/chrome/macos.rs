//! The person's own Browser tabs on macOS: Chrome style pages, each in a borderless window laid
//! over the page area of Misty's window.
//!
//! macOS gives a page embedded as a view only Chromium's plain style, without saved passwords,
//! autofill, or real tabs for extensions. A window of its own gets all of Chrome, and Misty draws
//! everything around it. Agents' pages stay embedded views.
//!
//! Everything here runs on the main thread. Three rules keep Chromium from crashing: a page is
//! made only once its profile has opened, it closes through its window, and while it shows itself
//! full screen nothing here may move its window.

use crate::handlers::MistyClient;
use crate::tab::{TabBounds, TabCreateSpec};
use crate::{BrowserEngineEvent, CefBrowserManager};
use cef::rc::Rc as _;
use cef::*;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{class, msg_send, sel};
use objc2_app_kit::NSEventTrackingRunLoopMode;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{CString, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

type Id = *mut AnyObject;

const ABOVE: isize = 1;
const BELOW: isize = -1;
/// Joins Misty's full screen space, and Command ` skips it.
const BESIDE_MISTY: usize = 1 << 8 | 1 << 6;
const OWN_FULL_SCREEN: usize = 1 << 7;

struct Page {
    window: Option<Window>,
    native: Id,
    /// The view of Misty's window its bounds are measured in.
    parent: Id,
    _parent: Option<Retained<AnyObject>>,
    shown: bool,
    resize: Option<ResizeAnchor>,
    below: bool,
    full_screen: bool,
    /// On screen but unseen, until it has drawn something to show.
    waiting: bool,
    /// Chrome's own kind of window, which it needs back to go full screen.
    style: usize,
    closing: bool,
    radii: [f64; 4],
}

struct Profile {
    context: Option<RequestContext>,
    open: bool,
    waiting: Vec<Box<dyn FnOnce(RequestContext)>>,
}

thread_local! {
    static PAGES: RefCell<HashMap<String, Page>> = RefCell::new(HashMap::new());
    static PROFILES: RefCell<HashMap<String, Profile>> = RefCell::new(HashMap::new());
    /// Misty windows with a menu open, by whether pages belong below them.
    static MENUS: RefCell<HashMap<usize, bool>> = RefCell::new(HashMap::new());
    static CLEARED: RefCell<HashMap<usize, Opening>> = RefCell::new(HashMap::new());
    static LAST: RefCell<Option<String>> = const { RefCell::new(None) };
    static SWITCHING: Cell<bool> = const { Cell::new(false) };
    static STRAYS: RefCell<Vec<(Browser, String)>> = const { RefCell::new(Vec::new()) };
    static SWITCH: RefCell<Option<Switch>> = const { RefCell::new(None) };
    /// Pages told that another takes their place, and when they go even if none does.
    static LEAVING: RefCell<HashMap<String, Instant>> = RefCell::new(HashMap::new());
    static POPUP: RefCell<Option<Popup>> = const { RefCell::new(None) };
    /// Small windows an extension asked for, by Chromium's number for each, with the tab that was
    /// open at the time.
    static SMALL: RefCell<HashMap<i32, (Browser, Option<String>)>> = RefCell::new(HashMap::new());
    /// Last window under the pointer and its screen coordinates, for bidirectional hover handoff.
    static LAST_POINTER_WINDOW: Cell<usize> = const { Cell::new(0) };
    static LAST_POINTER_POS: Cell<(f64, f64)> = const { Cell::new((f64::NAN, f64::NAN)) };
}

static KEYBOARD: AtomicBool = AtomicBool::new(false);

/// A page of the Browser has the keyboard, so Misty is in front even though its own window isn't.
pub fn has_keyboard() -> bool {
    KEYBOARD.load(Ordering::Relaxed)
}

/// Whether this tab is one of the person's own pages.
pub(crate) fn takes(spec: &TabCreateSpec) -> bool {
    !spec.is_agent_tab && spec.id.starts_with("page-")
}

pub(crate) fn owns(tab_id: &str) -> bool {
    PAGES.with(|pages| pages.borrow().contains_key(tab_id))
}

pub(crate) fn closing(tab_id: &str) -> bool {
    page(tab_id, |page| page.closing).unwrap_or(false)
}

fn page<T>(tab_id: &str, read: impl FnOnce(&mut Page) -> T) -> Option<T> {
    PAGES.with(|pages| pages.borrow_mut().get_mut(tab_id).map(read))
}

wrap_request_context_handler! {
    struct Opened { profile: String }

    impl RequestContextHandler {
        fn on_request_context_initialized(&self, _context: Option<&mut RequestContext>) {
            let found = PROFILES.with(|profiles| {
                let mut profiles = profiles.borrow_mut();
                let profile = profiles.get_mut(&self.profile)?;
                profile.open = true;
                Some((profile.context.clone(), std::mem::take(&mut profile.waiting)))
            });
            if let Some((Some(context), waiting)) = found {
                for go in waiting {
                    go(context.clone());
                }
            }
        }
    }
}

/// Runs `go` with the profile once Chromium has opened it.
fn with_profile(
    manager: &CefBrowserManager,
    id: &str,
    go: impl FnOnce(RequestContext) + 'static,
) -> Result<(), String> {
    let info = manager
        .profiles
        .ensure_profile(id, None, crate::profile::in_memory(id))?;
    let ready = PROFILES.with(|profiles| {
        profiles
            .borrow()
            .get(id)
            .filter(|profile| profile.open)
            .and_then(|profile| profile.context.clone())
    });
    if let Some(context) = ready {
        go(context);
        return Ok(());
    }
    let known = PROFILES.with(|profiles| {
        let mut profiles = profiles.borrow_mut();
        let known = profiles.contains_key(id);
        profiles
            .entry(id.to_owned())
            .or_insert_with(|| Profile {
                context: None,
                open: false,
                waiting: Vec::new(),
            })
            .waiting
            .push(Box::new(go));
        known
    });
    if known {
        return Ok(());
    }
    let settings = manager.profiles.cef_request_context_settings(&info);
    let mut opened = Opened::new(id.to_owned());
    let Some(context) = request_context_create_context(Some(&settings), Some(&mut opened)) else {
        PROFILES.with(|profiles| profiles.borrow_mut().remove(id));
        return Err("Could not open the browser profile.".to_owned());
    };
    // It may already have opened, before there was a context to hand out.
    let waiting = PROFILES.with(|profiles| {
        let mut profiles = profiles.borrow_mut();
        let profile = profiles.get_mut(id)?;
        profile.context = Some(context.clone());
        profile.open.then(|| std::mem::take(&mut profile.waiting))
    });
    for go in waiting.into_iter().flatten() {
        go(context.clone());
    }
    Ok(())
}

/// The open profile, so that its other uses share the one its pages are in.
pub(crate) fn context(profile: &str) -> Option<RequestContext> {
    PROFILES.with(|profiles| {
        profiles
            .borrow()
            .get(profile)
            .and_then(|profile| profile.context.clone())
    })
}

pub(crate) fn forget_profile(profile: &str) {
    let _profile = PROFILES.with(|profiles| profiles.borrow_mut().remove(profile));
}

wrap_browser_view_delegate! {
    struct PageView {}
    impl ViewDelegate {}
    impl BrowserViewDelegate {
        // Without a toolbar Chrome counts the page as a lesser window, and some of an extension's
        // calls fail. One is only drawn when it is added to the window, which never happens.
        fn chrome_toolbar_type(&self, _view: Option<&mut BrowserView>) -> ChromeToolbarType {
            ChromeToolbarType::NORMAL
        }
        fn browser_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::CHROME
        }
    }
}

wrap_window_delegate! {
    struct PageWindow {
        tab_id: String,
        view: RefCell<Option<BrowserView>>,
        bounds: Rect,
        manager: Arc<CefBrowserManager>,
    }
    impl ViewDelegate {}
    impl PanelDelegate {}
    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else { return };
            let view = self.view.borrow_mut().take();
            page(&self.tab_id, |page| page.window = Some(window.clone()));
            if let Some(view) = view {
                window.add_child_view(Some(&mut View::from(&view)));
            }
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            let gone = PAGES.with(|pages| pages.borrow_mut().remove(&self.tab_id));
            if let Some(page) = &gone {
                settle_menus(page.parent);
            }
        }

        fn on_window_activation_changed(
            &self,
            _window: Option<&mut Window>,
            active: ::std::os::raw::c_int,
        ) {
            KEYBOARD.store(active != 0, Ordering::Relaxed);
            if let Some(native) = page(&self.tab_id, |page| page.native) {
                if active != 0 {
                    keep_host_main(native);
                } else {
                    refresh_host_for_page(native);
                }
            }
            if active == 0 || SWITCHING.get() {
                return;
            }
            // An extension may bring forward a tab that isn't the open one.
            let shown = page(&self.tab_id, |page| page.shown || page.closing).unwrap_or(true);
            let tab_id = self.tab_id.clone();
            self.manager.emit(if shown {
                BrowserEngineEvent::Focused { tab_id }
            } else {
                BrowserEngineEvent::Activated { tab_id }
            });
        }

        fn on_window_fullscreen_transition(
            &self,
            window: Option<&mut Window>,
            is_completed: ::std::os::raw::c_int,
        ) {
            let full = window.is_some_and(|window| window.is_fullscreen() != 0);
            if is_completed != 0 && !full {
                leave_full_screen(&self.tab_id);
            }
        }

        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            self.bounds.clone()
        }
        fn is_frameless(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            1
        }
        fn with_standard_window_buttons(
            &self,
            _window: Option<&mut Window>,
        ) -> ::std::os::raw::c_int {
            0
        }
        // The click that brings the page forward also lands on it.
        fn accepts_first_mouse(&self, _window: Option<&mut Window>) -> State {
            State::ENABLED
        }
        fn can_resize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            0
        }
        fn can_maximize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            0
        }
        fn can_minimize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            0
        }
        // Closing the browser under its window crashes Chromium. The window asks the page first.
        fn can_close(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            crate::live::host_of_tab(&self.tab_id).map_or(1, |host| host.try_close_browser())
        }
        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::CHROME
        }
    }
}

/// Makes the tab's page, out of sight until it is placed. The tab is already registered, and what
/// is asked of it meanwhile is kept with the other pages that are still opening.
pub(crate) fn open(
    manager: Arc<CefBrowserManager>,
    parent: crate::NativeWindowHandle,
    spec: TabCreateSpec,
    downloads_dir: PathBuf,
) -> Result<(), String> {
    let parent: Id = parent.cast();
    let keeper = manager.clone();
    // Misty's window may close while the page is still around.
    let kept = unsafe { Retained::retain(parent) };
    let profile = spec.profile_id.clone();
    with_profile(&keeper, &profile, move |mut context| {
        let tab_id = spec.id.clone();
        let placement = crate::live::pending_placement(&tab_id);
        if placement.is_none() {
            // Closed while its profile was opening.
            crate::live::on_browser_closed(&tab_id);
            manager.tabs.close(&tab_id);
            return;
        }
        let mut client = MistyClient::new(tab_id.clone(), false, downloads_dir, manager.clone());
        let mut delegate = PageView::new();
        let view = browser_view_create(
            Some(&mut client),
            Some(&CefString::from(spec.url.as_str())),
            Some(&BrowserSettings::default()),
            None,
            Some(&mut context),
            Some(&mut delegate),
        );
        let frame = frame_on_screen(parent, spec.bounds).map(|(frame, _)| frame);
        let size = frame.map_or(NSSize::new(1024.0, 768.0), |frame| frame.size);
        PAGES.with(|pages| {
            pages.borrow_mut().insert(
                tab_id.clone(),
                Page {
                    window: None,
                    native: std::ptr::null_mut(),
                    parent,
                    _parent: kept,
                    shown: false,
                    resize: None,
                    below: false,
                    full_screen: false,
                    waiting: false,
                    style: 0,
                    closing: false,
                    radii: [0.0; 4],
                },
            )
        });
        let window = view.and_then(|view| {
            let bounds = Rect {
                x: 0,
                y: 0,
                width: size.width.max(1.0) as i32,
                height: size.height.max(1.0) as i32,
            };
            let mut delegate = PageWindow::new(
                tab_id.clone(),
                RefCell::new(Some(view)),
                bounds,
                manager.clone(),
            );
            window_create_top_level(Some(&mut delegate))
        });
        let Some(window) = window else {
            PAGES.with(|pages| pages.borrow_mut().remove(&tab_id));
            crate::live::on_browser_closed(&tab_id);
            manager.tabs.close(&tab_id);
            manager.emit(BrowserEngineEvent::Closed {
                tab_id,
                by_itself: false,
            });
            return;
        };
        unsafe {
            let view = window.window_handle().cast::<AnyObject>();
            let native: Id = msg_send![view, window];
            let style: usize = msg_send![native, styleMask];
            page(&tab_id, |page| page.style = style);
            make_bare(native);
            let _: () = msg_send![native, setExcludedFromWindowsMenu: Bool::YES];
            let _: () = msg_send![native, setCollectionBehavior: BESIDE_MISTY];
            let _: () = msg_send![native, setAcceptsMouseMovedEvents: Bool::YES];
            page(&tab_id, |page| page.native = native);
        }
        if let Some((bounds, visible, corners)) = crate::live::placement(&tab_id) {
            round(&tab_id, corners);
            place(&tab_id, bounds, visible);
        }
    })
}

/// Where bounds measured from the top left of Misty's view are on the screen, kept inside it.
fn frame_on_screen(parent: Id, bounds: TabBounds) -> Option<(NSRect, Id)> {
    if parent.is_null() {
        return None;
    }
    unsafe {
        let host: Id = msg_send![parent, window];
        if host.is_null() {
            return None;
        }
        let area: NSRect = msg_send![parent, bounds];
        let x = bounds.x.clamp(0.0, area.size.width);
        let top = bounds.y.clamp(0.0, area.size.height);
        let width = (bounds.x + bounds.width).clamp(x, area.size.width) - x;
        let height = (bounds.y + bounds.height).clamp(top, area.size.height) - top;
        if width < 1.0 || height < 1.0 {
            return None;
        }
        let flipped: Bool = msg_send![parent, isFlipped];
        let y = if flipped.as_bool() {
            top
        } else {
            area.size.height - top - height
        };
        let inside = NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
        let inside: NSRect =
            msg_send![parent, convertRect: inside, toView: std::ptr::null::<AnyObject>()];
        Some((msg_send![host, convertRectToScreen: inside], host))
    }
}

type FrameFor = unsafe extern "C-unwind" fn(*const AnyClass, Sel, usize) -> *const AnyClass;
type CanBecomeMain = unsafe extern "C-unwind" fn(Id, Sel) -> Bool;

static CEF_FRAME: OnceLock<FrameFor> = OnceLock::new();
static PLAIN_FRAME: OnceLock<FrameFor> = OnceLock::new();
static CEF_CAN_BECOME_MAIN: OnceLock<CanBecomeMain> = OnceLock::new();

const TITLED: usize = 1;

/// Attached browser pages share their parent Misty window instead of stealing
/// main-window status when clicked. Detached/fullscreen pages behave normally.
unsafe extern "C-unwind" fn page_can_become_main(native: Id, name: Sel) -> Bool {
    let owner: Id = msg_send![native, parentWindow];
    if !owner.is_null() {
        return Bool::NO;
    }
    CEF_CAN_BECOME_MAIN
        .get()
        .map_or(Bool::NO, |original| unsafe { original(native, name) })
}

/// CEF draws every one of its windows with a title bar's frame, also those without one, and that
/// frame has round corners and a light edge. Without a title bar, Chrome's own plain frame is used.
unsafe extern "C-unwind" fn frame_for(
    class: *const AnyClass,
    name: Sel,
    style: usize,
) -> *const AnyClass {
    let frame = if style & TITLED == 0 {
        PLAIN_FRAME.get()
    } else {
        CEF_FRAME.get()
    };
    frame.map_or(std::ptr::null(), |frame| unsafe {
        frame(class, name, style)
    })
}

unsafe fn use_plain_frames() {
    unsafe {
        use objc2::ffi::{
            class_getClassMethod, class_getInstanceMethod, class_getSuperclass,
            class_replaceMethod, method_getImplementation, method_getTypeEncoding, object_getClass,
        };
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let Some(class) = AnyClass::get(c"CefNSWindow") else {
                return;
            };
            let name = sel!(frameViewClassForStyleMask:);
            let own = class_getClassMethod(class, name);
            let plain = class_getClassMethod(class_getSuperclass(class), name);
            if own.is_null() || plain.is_null() {
                return;
            }
            let (Some(own_code), Some(plain_code)) = (
                method_getImplementation(own),
                method_getImplementation(plain),
            ) else {
                return;
            };
            let _ = CEF_FRAME.set(std::mem::transmute::<Imp, FrameFor>(own_code));
            let _ = PLAIN_FRAME.set(std::mem::transmute::<Imp, FrameFor>(plain_code));
            let metaclass = object_getClass((class as *const AnyClass).cast());
            class_replaceMethod(
                metaclass.cast_mut(),
                name,
                std::mem::transmute::<FrameFor, Imp>(frame_for),
                method_getTypeEncoding(own),
            );
            let main_sel = sel!(canBecomeMainWindow);
            let main_method = class_getInstanceMethod(class, main_sel);
            if !main_method.is_null() {
                if let Some(original) = method_getImplementation(main_method) {
                    let _ = CEF_CAN_BECOME_MAIN
                        .set(std::mem::transmute::<Imp, CanBecomeMain>(original));
                    class_replaceMethod(
                        (class as *const AnyClass).cast_mut(),
                        main_sel,
                        std::mem::transmute::<CanBecomeMain, Imp>(page_can_become_main),
                        method_getTypeEncoding(main_method),
                    );
                }
            }
        });
    }
}

/// A page's window is the page and nothing else: no rim, no round corners of its own, no shadow.
unsafe fn make_bare(native: Id) {
    unsafe {
        const CONTROLS: usize = 1 << 1 | 1 << 2 | 1 << 3;
        const UNDER_TITLE: usize = 1 << 15;
        use_plain_frames();
        let style: usize = msg_send![native, styleMask];
        let bare = style & !(TITLED | CONTROLS | UNDER_TITLE);
        let frame: NSRect = msg_send![native, frame];
        // AppKit picks the frame again only when the style changes, and it may be bare already.
        if bare == style {
            let _: () = msg_send![native, setStyleMask: bare | TITLED];
        }
        let _: () = msg_send![native, setStyleMask: bare];
        let _: () = msg_send![native, setFrame: frame, display: Bool::NO];
        let _: () = msg_send![native, setHasShadow: Bool::NO];
    }
}

/// Whether `host` owns the currently focused attached Chrome page (or a child popup of it)
/// while Misty is the active application.
unsafe fn host_has_active_page(host: Id) -> bool {
    unsafe {
        let app: Id = msg_send![class!(NSApplication), sharedApplication];
        let active: Bool = msg_send![app, isActive];
        let mut candidate: Id = msg_send![app, keyWindow];
        if !active.as_bool() || candidate.is_null() || candidate == host {
            return false;
        }
        // Walk up parentWindow so nested Chrome popups (e.g. <select>, autofill) also keep Misty active.
        for _ in 0..4 {
            let owner: Id = msg_send![candidate, parentWindow];
            if owner.is_null() {
                return false;
            }
            if owner == host {
                return PAGES.with(|pages| {
                    pages.try_borrow().is_ok_and(|pages| {
                        pages.values().any(|page| {
                            page.native == candidate
                                && page.shown
                                && !page.full_screen
                                && !page.closing
                        })
                    })
                });
            }
            candidate = owner;
        }
        false
    }
}

/// AppKit decides whether the window chrome, shadow, controls, and traffic lights render as
/// active by querying `hasKeyAppearanceIncludingSheets:` (and `_hasActiveAppearanceForStandardWindowButton:`
/// on older macOS). Extend both only when an attached Chrome page in this window owns key focus.
type ButtonAppearance = unsafe extern "C-unwind" fn(Id, Sel, usize) -> Bool;
type KeyAppearanceSheets = unsafe extern "C-unwind" fn(Id, Sel, Bool) -> Bool;
type AllowsInteriorShadow = unsafe extern "C-unwind" fn(Id, Sel) -> Bool;
type ShadowParameters = unsafe extern "C-unwind" fn(Id, Sel) -> Id;
static BUTTON_APPEARANCE: OnceLock<ButtonAppearance> = OnceLock::new();
static KEY_APPEARANCE_SHEETS: OnceLock<KeyAppearanceSheets> = OnceLock::new();
static ALLOWS_INTERIOR_SHADOW: OnceLock<AllowsInteriorShadow> = OnceLock::new();
static SHADOW_PARAMETERS: OnceLock<ShadowParameters> = OnceLock::new();

fn host_has_opening(host: Id) -> bool {
    CLEARED.with(|cleared| {
        cleared
            .try_borrow()
            .is_ok_and(|c| c.contains_key(&(host as usize)))
    })
}

unsafe extern "C-unwind" fn button_appearance(host: Id, name: Sel, button: usize) -> Bool {
    unsafe {
        let original = BUTTON_APPEARANCE.get().unwrap()(host, name, button);
        if original.as_bool() || !host_has_active_page(host) {
            return original;
        }
        Bool::YES
    }
}

unsafe extern "C-unwind" fn key_appearance_sheets(host: Id, name: Sel, sheets: Bool) -> Bool {
    unsafe {
        let original = KEY_APPEARANCE_SHEETS.get().unwrap()(host, name, sheets);
        if original.as_bool() || !host_has_active_page(host) {
            return original;
        }
        Bool::YES
    }
}

/// While Misty punches a transparent hole over a CEF page (menu open or sidebar resize),
/// stop WindowServer from deriving an interior shadow / bright rim outline along that hole
/// while keeping Misty's outer window shadow intact.
unsafe extern "C-unwind" fn host_allows_interior_shadow(host: Id, name: Sel) -> Bool {
    if host_has_opening(host) {
        return Bool::NO;
    }
    unsafe { ALLOWS_INTERIOR_SHADOW.get().unwrap()(host, name) }
}

unsafe extern "C-unwind" fn host_shadow_parameters(host: Id, name: Sel) -> Id {
    let original = unsafe { SHADOW_PARAMETERS.get().unwrap()(host, name) };
    if original.is_null() || !host_has_opening(host) {
        return original;
    }
    let copy: Id = msg_send![original, mutableCopy];
    if copy.is_null() {
        return original;
    }
    let zero: Id = msg_send![class!(NSNumber), numberWithInt: 0i32];
    for key in [
        c"com.apple.WindowShadowContentAwareActive",
        // Apple's own key spelling on macOS 26.
        c"com.apple.WindowShadowContentAwareInctive",
        c"com.apple.WindowShadowContentAwareInactive",
    ] {
        let ns_key: Id = msg_send![class!(NSString), stringWithUTF8String: key.as_ptr()];
        let existing: Id = msg_send![copy, objectForKey: ns_key];
        if !existing.is_null() {
            let _: () = msg_send![copy, setObject: zero, forKey: ns_key];
        }
    }
    msg_send![copy, autorelease]
}

unsafe fn install_host_appearance(host: Id) {
    unsafe {
        use objc2::ffi::{
            class_addMethod, class_getInstanceMethod, method_getImplementation,
            method_getTypeEncoding, object_getClass,
        };
        static INSTALL: std::sync::Once = std::sync::Once::new();
        INSTALL.call_once(|| {
            let class = object_getClass(host.cast()).cast_mut();
            if class == (class!(NSWindow) as *const AnyClass).cast_mut() {
                return;
            }
            let key_sel = sel!(hasKeyAppearanceIncludingSheets:);
            let key_method = class_getInstanceMethod(class, key_sel);
            if !key_method.is_null() {
                let encoding = method_getTypeEncoding(key_method);
                if !encoding.is_null()
                    && matches!(
                        std::ffi::CStr::from_ptr(encoding).to_bytes(),
                        b"B20@0:8B16" | b"c20@0:8c16"
                    )
                {
                    if let Some(original) = method_getImplementation(key_method) {
                        let _ = KEY_APPEARANCE_SHEETS
                            .set(std::mem::transmute::<Imp, KeyAppearanceSheets>(original));
                        // Add only to the host subclass. Never replace NSWindow's implementation.
                        class_addMethod(
                            class,
                            key_sel,
                            std::mem::transmute::<KeyAppearanceSheets, Imp>(key_appearance_sheets),
                            encoding,
                        );
                    }
                }
            }
            let name = sel!(_hasActiveAppearanceForStandardWindowButton:);
            let method = class_getInstanceMethod(class, name);
            if !method.is_null() {
                // This is private AppKit API. Leave other signatures and OS versions alone.
                let encoding = method_getTypeEncoding(method);
                if !encoding.is_null()
                    && matches!(
                        std::ffi::CStr::from_ptr(encoding).to_bytes(),
                        b"B24@0:8Q16" | b"c24@0:8Q16"
                    )
                {
                    if let Some(original) = method_getImplementation(method) {
                        let _ = BUTTON_APPEARANCE
                            .set(std::mem::transmute::<Imp, ButtonAppearance>(original));
                        class_addMethod(
                            class,
                            name,
                            std::mem::transmute::<ButtonAppearance, Imp>(button_appearance),
                            encoding,
                        );
                    }
                }
            }
            let interior_sel = sel!(allowsInteriorShadow);
            let interior_method = class_getInstanceMethod(class, interior_sel);
            if !interior_method.is_null() {
                let encoding = method_getTypeEncoding(interior_method);
                if !encoding.is_null()
                    && matches!(
                        std::ffi::CStr::from_ptr(encoding).to_bytes(),
                        b"B16@0:8" | b"c16@0:8"
                    )
                {
                    if let Some(original) = method_getImplementation(interior_method) {
                        let _ = ALLOWS_INTERIOR_SHADOW
                            .set(std::mem::transmute::<Imp, AllowsInteriorShadow>(original));
                        class_addMethod(
                            class,
                            interior_sel,
                            std::mem::transmute::<AllowsInteriorShadow, Imp>(
                                host_allows_interior_shadow,
                            ),
                            encoding,
                        );
                    }
                }
            }
            let shadow_sel = sel!(shadowParameters);
            let shadow_method = class_getInstanceMethod(class, shadow_sel);
            if !shadow_method.is_null() {
                let encoding = method_getTypeEncoding(shadow_method);
                if !encoding.is_null()
                    && std::ffi::CStr::from_ptr(encoding).to_bytes() == b"@16@0:8"
                {
                    if let Some(original) = method_getImplementation(shadow_method) {
                        let _ = SHADOW_PARAMETERS
                            .set(std::mem::transmute::<Imp, ShadowParameters>(original));
                        class_addMethod(
                            class,
                            shadow_sel,
                            std::mem::transmute::<ShadowParameters, Imp>(host_shadow_parameters),
                            encoding,
                        );
                    }
                }
            }
        });
    }
}

/// Snapshot the page's four margins once. AppKit can then place the child
/// during event tracking without waiting for a WebKit layout and IPC round trip.
#[derive(Clone, Copy)]
struct ResizeAnchor {
    host: NSRect,
    child: NSRect,
}

impl ResizeAnchor {
    fn frame(self, host: NSRect) -> NSRect {
        let mut frame = self.child;
        frame.origin.x += host.origin.x - self.host.origin.x;
        frame.origin.y += host.origin.y - self.host.origin.y;
        frame.size.width = (frame.size.width + host.size.width - self.host.size.width).max(1.0);
        frame.size.height = (frame.size.height + host.size.height - self.host.size.height).max(1.0);
        frame
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum ResizePhase {
    Begin,
    Update,
    End,
}

/// Called by the main-thread NSWindow live resize observers. A child frame
/// change also emits didResize, so never hold a registry borrow across AppKit.
pub fn resize_pages_on_ui_thread(window: usize, phase: ResizePhase) -> Vec<String> {
    let mut started = Vec::new();
    let host = window as Id;
    if host.is_null() {
        return started;
    }
    let pages = PAGES.with(|pages| {
        let Ok(pages) = pages.try_borrow() else {
            return Vec::new();
        };
        pages
            .iter()
            .filter(|(_, p)| {
                p.shown
                    && !p.closing
                    && !p.full_screen
                    && !p.native.is_null()
                    && (phase == ResizePhase::Begin || p.resize.is_some())
            })
            .map(|(id, p)| (id.clone(), p.native, p.below))
            .collect::<Vec<_>>()
    });
    for (id, native, below) in pages {
        unsafe {
            let owner: Id = msg_send![native, parentWindow];
            if owner != host {
                continue;
            }
            let outer: NSRect = msg_send![host, frame];
            let child: NSRect = msg_send![native, frame];
            if phase == ResizePhase::Begin {
                page(&id, |p| {
                    p.resize = Some(ResizeAnchor { host: outer, child })
                });
                started.push(id);
                continue;
            }
            let Some(anchor) = page(&id, |p| {
                if phase == ResizePhase::End {
                    p.resize.take()
                } else {
                    p.resize
                }
            })
            .flatten() else {
                continue;
            };
            let target = anchor.frame(outer);
            if child != target {
                let _: () = msg_send![native, setFrame: target, display: Bool::NO];
            }
            if below {
                fit_opening(host);
            }
        }
    }
    started
}

#[cfg(test)]
mod resize_tests {
    use super::*;

    #[test]
    fn drag_from_either_side_preserves_margins_without_accumulating_rounding() {
        let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        let anchor = ResizeAnchor {
            host: rect(10., 20., 1000., 800.),
            child: rect(310., 60., 690., 720.),
        };
        assert_eq!(
            anchor.frame(rect(-30., 10., 1040., 810.)),
            rect(270., 50., 730., 730.)
        );
        assert_eq!(
            anchor.frame(rect(10., 20., 920., 700.)),
            rect(310., 60., 610., 620.)
        );
        assert_eq!(anchor.frame(anchor.host), anchor.child);
    }
}

/// The child stays key for Chromium input. The document window owns the
/// traffic lights and active frame appearance. Detached popups and full-screen pages have no parent.
fn keep_host_main(native: Id) {
    if native.is_null() {
        return;
    }
    unsafe {
        let host: Id = msg_send![native, parentWindow];
        if host.is_null() {
            return;
        }
        let key: Bool = msg_send![native, isKeyWindow];
        let main: Bool = msg_send![host, isMainWindow];
        if !key.as_bool() {
            return;
        }
        if !main.as_bool() {
            let _: () = msg_send![host, makeMainWindow];
        }
        refresh_host_appearance(host);
    }
}

fn refresh_host_for_page(native: Id) {
    if native.is_null() {
        return;
    }
    unsafe {
        let host: Id = msg_send![native, parentWindow];
        if !host.is_null() {
            refresh_host_appearance(host);
        }
    }
}

/// Ask AppKit to re-evaluate key appearance across the titlebar, layer-backed traffic lights,
/// and window shadow after focus moves between the host window and an attached Chrome page.
unsafe fn refresh_host_appearance(host: Id) {
    unsafe {
        thread_local! {
            static REFRESHING: Cell<bool> = const { Cell::new(false) };
        }
        if REFRESHING.replace(true) {
            return;
        }
        let forced = sel!(_sendForcedWindowChangedKeyState);
        let supported: Bool = msg_send![host, respondsToSelector: forced];
        if supported.as_bool() {
            let _: () = msg_send![host, _sendForcedWindowChangedKeyState];
        }
        let _: () = msg_send![host, invalidateShadow];
        for button in 0..3usize {
            let control: Id = msg_send![host, standardWindowButton: button];
            if !control.is_null() {
                let _: () = msg_send![control, setNeedsDisplay: Bool::YES];
            }
        }
        REFRESHING.set(false);
    }
}

/// Puts a page where Misty wants it, or takes it off the screen.
pub(crate) fn place(tab_id: &str, bounds: TabBounds, visible: bool) {
    let Some((native, parent, shown, full_screen, window)) = page(tab_id, |page| {
        (
            page.native,
            page.parent,
            page.shown,
            page.full_screen,
            page.window.clone(),
        )
    }) else {
        return;
    };
    let Some(window) = window.filter(|_| !native.is_null() && !full_screen) else {
        return;
    };
    if shown && visible && page(tab_id, |p| p.resize.is_some()).unwrap_or(false) {
        return;
    }
    let target = visible.then(|| frame_on_screen(parent, bounds)).flatten();
    let Some((frame, host)) = target else {
        if shown {
            page(tab_id, |page| {
                page.resize = None;
                page.shown = false;
                page.waiting = false;
            });
            LEAVING.with(|leaving| leaving.borrow_mut().remove(tab_id));
            detach(parent, native);
            window.hide();
            let _: () = unsafe { msg_send![native, setAlphaValue: 1.0f64] };
            settle_menus(parent);
        }
        return;
    };
    LEAVING.with(|leaving| leaving.borrow_mut().remove(tab_id));
    let resized = unsafe {
        let now: NSRect = msg_send![native, frame];
        let changed = now != frame;
        if changed {
            let _: () = msg_send![native, setFrame: frame, display: Bool::NO];
        }
        changed
    };
    if shown {
        if resized {
            settle_menus(parent);
        }
        return;
    }
    // Around the page's rounded corners, its window looks like Misty's.
    if let Some(color) = unsafe { color_of(host) } {
        let _: () = unsafe { msg_send![native, setBackgroundColor: &*color] };
    }
    let below = MENUS.with(|menus| menus.borrow().get(&(host as usize)).copied());
    let below = below.unwrap_or(false);
    // A page that was hidden has nothing drawn yet. It waits on top, unseen, over the old one.
    let waiting = PAGES.with(|pages| {
        pages.borrow().values().any(|page| {
            let of: Id = unsafe { msg_send![page.parent, window] };
            page.shown && !page.full_screen && of == host
        })
    });
    page(tab_id, |page| {
        page.shown = true;
        page.below = below;
        page.waiting = waiting;
    });
    LAST.with(|last| *last.borrow_mut() = Some(tab_id.to_owned()));
    if below {
        settle_menus(parent);
    }
    unsafe {
        install_host_appearance(host);
        let _: () = msg_send![host, setAcceptsMouseMovedEvents: Bool::YES];
        // Showing a window takes the keyboard from whatever is being typed in Misty.
        let app: Id = msg_send![class!(NSApplication), sharedApplication];
        let typing: Id = msg_send![app, keyWindow];
        // Fully clear would count as hidden, and Chrome would draw nothing.
        let alpha = if waiting { 0.01f64 } else { 1.0 };
        let _: () = msg_send![native, setAlphaValue: alpha];
        SWITCHING.set(true);
        window.show();
        let _: () = msg_send![native, setHasShadow: Bool::NO];
        let _: () =
            msg_send![host, addChildWindow: native, ordered: if below { BELOW } else { ABOVE }];
        if !typing.is_null() && typing != native {
            // A page that just left can't take it back. The one replacing it carries on.
            let visible: Bool = msg_send![typing, isVisible];
            let old = PAGES.with(|pages| pages.borrow().values().any(|page| page.native == typing));
            let next = if visible.as_bool() && !old {
                typing
            } else {
                native
            };
            let _: () = msg_send![next, makeKeyWindow];
        }
        // show() can activate the page before addChildWindow attaches it.
        keep_host_main(native);
        SWITCHING.set(false);
    }
}

/// Two frames in a page, which only come once it is drawing again.
const DRAWN: &str =
    "new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(()=>done(1))))";

/// The old pages stay under the new one until it has drawn, or for this long at most.
const LONGEST: Duration = Duration::from_millis(250);

type Answer = tokio::sync::oneshot::Receiver<Result<serde_json::Value, String>>;

struct Switch {
    to: String,
    from: Vec<String>,
    drawn: Option<Answer>,
    until: Instant,
}

/// Starts a change from some tabs to another. Returns the ones that can go right away.
pub(crate) fn hand_over(to: &str, from: Vec<String>) -> Vec<String> {
    let Some((shown, waiting)) = page(to, |page| (page.shown, page.waiting)) else {
        return from;
    };
    let last = SWITCH.with(|switch| switch.borrow_mut().take());
    if !shown || !waiting {
        return from;
    }
    let switch = match last {
        Some(mut same) if same.to == to => {
            for id in from {
                if !same.from.contains(&id) {
                    same.from.push(id);
                }
            }
            same
        }
        _ => Switch {
            to: to.to_owned(),
            from,
            drawn: crate::live::send_cdp_on_ui_thread(
                to,
                None,
                "Runtime.evaluate",
                &serde_json::json!({ "expression": DRAWN, "awaitPromise": true }),
            ),
            until: Instant::now() + LONGEST,
        },
    };
    SWITCH.with(|slot| *slot.borrow_mut() = Some(switch));
    Vec::new()
}

/// The page's place is being taken. Answers whether it stays until that happens.
pub fn leave_soon_on_ui_thread(tab_id: &str) -> bool {
    let shown = page(tab_id, |page| page.shown && !page.full_screen).unwrap_or(false);
    if shown {
        LEAVING.with(|leaving| {
            leaving
                .borrow_mut()
                .insert(tab_id.to_owned(), Instant::now() + 2 * LONGEST)
        });
    }
    shown
}

/// Shows the new page once it has drawn, then hides the old. Runs after Chromium's turns.
pub(crate) fn finish_switch() {
    use tokio::sync::oneshot::error::TryRecvError;
    let now = Instant::now();
    let done = SWITCH.with(|slot| {
        let mut slot = slot.borrow_mut();
        let switch = slot.as_mut()?;
        let waiting = switch
            .drawn
            .as_mut()
            .is_some_and(|drawn| matches!(drawn.try_recv(), Err(TryRecvError::Empty)));
        (!waiting || now > switch.until)
            .then(|| slot.take())
            .flatten()
    });
    if let Some(switch) = done {
        let native = page(&switch.to, |page| {
            page.waiting = false;
            page.native
        });
        if let Some(native) = native.filter(|native| !native.is_null()) {
            let _: () = unsafe { msg_send![native, setAlphaValue: 1.0f64] };
        }
        for id in switch.from.iter().filter(|id| **id != switch.to) {
            crate::live::hide_on_ui_thread(id);
        }
    }
    let late: Vec<String> = LEAVING.with(|leaving| {
        leaving
            .borrow()
            .iter()
            .filter(|(_, until)| now > **until)
            .map(|(id, _)| id.clone())
            .collect()
    });
    for id in late {
        LEAVING.with(|leaving| leaving.borrow_mut().remove(&id));
        crate::live::hide_on_ui_thread(&id);
    }
}

fn detach(parent: Id, native: Id) {
    unsafe {
        let host: Id = msg_send![parent, window];
        let above: Id = msg_send![native, parentWindow];
        if !host.is_null() && above == host {
            let _: () = msg_send![host, removeChildWindow: native];
        }
    }
}

/// While a menu or dialog is open in a Misty window, its pages go behind it.
pub(crate) fn stack(view: usize, below: bool) {
    let view = view as Id;
    if view.is_null() {
        return;
    }
    let host: Id = unsafe { msg_send![view, window] };
    if host.is_null() {
        return;
    }
    let previous = MENUS.with(|menus| menus.borrow_mut().insert(host as usize, below));
    let moved: Vec<Id> = PAGES.with(|pages| {
        pages
            .borrow_mut()
            .values_mut()
            .filter(|page| page.shown && !page.full_screen && page.below != below)
            .filter(|page| unsafe {
                let of: Id = msg_send![page.parent, window];
                of == host
            })
            .map(|page| {
                page.below = below;
                page.native
            })
            .collect()
    });
    let cleared = CLEARED.with(|cleared| cleared.borrow().contains_key(&(host as usize)));
    if previous == Some(below) && moved.is_empty() && (below == cleared) {
        return;
    }
    // Clear first when the page goes behind, and last when it comes back, so nothing flashes.
    if below {
        unsafe { clear_renderer_layers(view) };
        settle_host(host);
    }
    for &native in &moved {
        unsafe {
            let keyboard: Bool = msg_send![native, isKeyWindow];
            let _: () = msg_send![host, removeChildWindow: native];
            let _: () =
                msg_send![host, addChildWindow: native, ordered: if below { BELOW } else { ABOVE }];
            if below && keyboard.as_bool() {
                let _: () = msg_send![host, makeKeyWindow];
            }
        }
    }
    if !below {
        settle_host(host);
        // Immediately refresh cursor & hover on the returned page if the pointer is already over it.
        unsafe {
            let mouse: NSPoint = msg_send![class!(NSEvent), mouseLocation];
            for native in moved {
                let frame: NSRect = msg_send![native, frame];
                if inside(frame, mouse) {
                    send_mouse_moved(native, mouse);
                }
            }
        }
    }
}

fn settle_menus(parent: Id) {
    if parent.is_null() {
        return;
    }
    let host: Id = unsafe { msg_send![parent, window] };
    if !host.is_null() {
        settle_host(host);
    }
}

/// Ensures Misty's main CEF renderer `NSView` and its immediate Chromium subviews keep
/// non-opaque transparent layers so alpha-0 cutout regions reveal pages stacked below.
unsafe fn clear_renderer_layers(view: Id) {
    unsafe {
        if view.is_null() {
            return;
        }
        let clear: Retained<AnyObject> = msg_send![class!(NSColor), clearColor];
        let clear_cg: Id = msg_send![&*clear, performSelector: sel!(CGColor)];
        let clear_one = |nsview: Id| {
            let layer: Id = msg_send![nsview, layer];
            if !layer.is_null() {
                let _: () = msg_send![layer, setOpaque: Bool::NO];
                let name: Id =
                    msg_send![class!(NSString), stringWithUTF8String: c"backgroundColor".as_ptr()];
                let _: () = msg_send![layer, setValue: clear_cg, forKey: name];
            }
        };
        clear_one(view);
        let subviews: Id = msg_send![view, subviews];
        let count: usize = msg_send![subviews, count];
        for i in 0..count {
            let child: Id = msg_send![subviews, objectAtIndex: i];
            clear_one(child);
            let grand: Id = msg_send![child, subviews];
            let gcount: usize = msg_send![grand, count];
            for j in 0..gcount {
                let grandchild: Id = msg_send![grand, objectAtIndex: j];
                clear_one(grandchild);
            }
        }
    }
}

/// A Misty window that one or more pages show through. A single even-odd `CAShapeLayer`
/// paints the window's opaque color everywhere outside the live page holes.
struct Opening {
    color: Retained<AnyObject>,
    backdrop: Retained<AnyObject>,
}

#[repr(C)]
struct CGPath {
    _private: [u8; 0],
}

unsafe impl objc2::RefEncode for CGPath {
    const ENCODING_REF: objc2::Encoding =
        objc2::Encoding::Pointer(&objc2::Encoding::Struct("CGPath", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPathCreateMutable() -> *mut CGPath;
    fn CGPathAddRect(path: *mut CGPath, transform: *const c_void, rect: NSRect);
    fn CGPathRelease(path: *const CGPath);
}

unsafe fn apply_shadow_parameters(host: Id) {
    unsafe {
        let apply = sel!(_setShadowParameters);
        let supported: Bool = msg_send![host, respondsToSelector: apply];
        if supported.as_bool() {
            let _: () = msg_send![host, _setShadowParameters];
        }
        let _: () = msg_send![host, invalidateShadow];
    }
}

fn pages_below_host(host: Id) -> Vec<Id> {
    PAGES.with(|pages| {
        pages
            .borrow()
            .values()
            .filter(|page| {
                let of: Id = unsafe { msg_send![page.parent, window] };
                page.shown
                    && page.below
                    && !page.full_screen
                    && !page.native.is_null()
                    && of == host
            })
            .map(|page| page.native)
            .collect()
    })
}

/// Misty's window is clear only where live pages have to show through it, and only while they do.
fn settle_host(host: Id) {
    let through = pages_below_host(host);
    let key = host as usize;
    let cleared = CLEARED.with(|cleared| cleared.borrow().contains_key(&key));
    unsafe {
        if !through.is_empty() {
            if !cleared {
                let _ = make_opening(host, &through);
            } else {
                fit_opening_for(host, &through);
            }
        } else {
            let opening = CLEARED.with(|cleared| cleared.borrow_mut().remove(&key));
            if let Some(opening) = opening {
                let _: () = msg_send![class!(CATransaction), begin];
                let _: () = msg_send![class!(CATransaction), setDisableActions: Bool::YES];
                paint(host, &opening.color, true);
                let _: () = msg_send![host, setOpaque: Bool::YES];
                let _: () = msg_send![&*opening.backdrop, removeFromSuperlayer];
                let _: () = msg_send![class!(CATransaction), commit];
                apply_shadow_parameters(host);
            }
        }
    }
}

/// Builds an even-odd `CGPath` covering `content.bounds` minus every `shown && below` page hole.
unsafe fn update_opening_shape(host: Id, content: Id, backdrop: &AnyObject, natives: &[Id]) {
    unsafe {
        let area: NSRect = msg_send![content, bounds];
        let _: () = msg_send![backdrop, setFrame: area];
        let path = CGPathCreateMutable();
        if path.is_null() {
            return;
        }
        CGPathAddRect(path, std::ptr::null(), area);
        for &native in natives {
            let frame: NSRect = msg_send![native, frame];
            let frame: NSRect = msg_send![host, convertRectFromScreen: frame];
            let hole: NSRect =
                msg_send![content, convertRect: frame, fromView: std::ptr::null::<AnyObject>()];
            if hole.size.width > 0.0 && hole.size.height > 0.0 {
                CGPathAddRect(path, std::ptr::null(), hole);
            }
        }
        let _: () = msg_send![backdrop, setPath: path as *const CGPath];
        CGPathRelease(path);
    }
}

unsafe fn set_shape_fill(backdrop: &AnyObject, color: &AnyObject) {
    unsafe {
        let name: Id = msg_send![class!(NSString), stringWithUTF8String: c"fillColor".as_ptr()];
        let cg: Id = msg_send![color, performSelector: sel!(CGColor)];
        let _: () = msg_send![backdrop, setValue: cg, forKey: name];
    }
}

unsafe fn make_opening(host: Id, natives: &[Id]) -> bool {
    unsafe {
        let color: Option<Retained<AnyObject>> = msg_send![host, backgroundColor];
        let content: Id = msg_send![host, contentView];
        let layer: Id = msg_send![content, layer];
        let Some(color) = color.filter(|_| !layer.is_null()) else {
            return false;
        };
        let _: () = msg_send![class!(CATransaction), begin];
        let _: () = msg_send![class!(CATransaction), setDisableActions: Bool::YES];
        let backdrop: Retained<AnyObject> = msg_send![class!(CAShapeLayer), layer];
        let even_odd: Id = msg_send![class!(NSString), stringWithUTF8String: c"even-odd".as_ptr()];
        let _: () = msg_send![&*backdrop, setFillRule: even_odd];
        set_shape_fill(&backdrop, &color);
        update_opening_shape(host, content, &backdrop, natives);
        let _: () = msg_send![layer, insertSublayer: &*backdrop, atIndex: 0u32];
        let clear: Retained<AnyObject> = msg_send![class!(NSColor), clearColor];
        CLEARED.with(|cleared| {
            cleared
                .borrow_mut()
                .insert(host as usize, Opening { color, backdrop })
        });
        let _: () = msg_send![host, setOpaque: Bool::NO];
        paint(host, &clear, false);
        let _: () = msg_send![class!(CATransaction), commit];
        apply_shadow_parameters(host);
        true
    }
}

/// Refits Misty's opaque surround around every page currently stacked behind `host`.
unsafe fn fit_opening(host: Id) {
    let natives = pages_below_host(host);
    if !natives.is_empty() {
        unsafe { fit_opening_for(host, &natives) };
    }
}

unsafe fn fit_opening_for(host: Id, natives: &[Id]) {
    unsafe {
        let content: Id = msg_send![host, contentView];
        CLEARED.with(|cleared| {
            if let Some(opening) = cleared.borrow().get(&(host as usize)) {
                let _: () = msg_send![class!(CATransaction), begin];
                let _: () = msg_send![class!(CATransaction), setDisableActions: Bool::YES];
                update_opening_shape(host, content, &opening.backdrop, natives);
                let _: () = msg_send![class!(CATransaction), commit];
            }
        });
    }
}

/// Misty's color, also while its window is clear.
unsafe fn color_of(host: Id) -> Option<Retained<AnyObject>> {
    unsafe {
        CLEARED
            .with(|cleared| {
                cleared
                    .borrow()
                    .get(&(host as usize))
                    .map(|opening| opening.color.clone())
            })
            .or_else(|| msg_send![host, backgroundColor])
    }
}

unsafe fn fill(layer: Id, color: &AnyObject) {
    unsafe {
        let name: Id =
            msg_send![class!(NSString), stringWithUTF8String: c"backgroundColor".as_ptr()];
        let value: Id = msg_send![color, performSelector: sel!(CGColor)];
        let _: () = msg_send![layer, setValue: value, forKey: name];
    }
}

unsafe fn paint(host: Id, color: &AnyObject, opaque: bool) {
    unsafe {
        let _: () = msg_send![host, setBackgroundColor: color];
        let content: Id = msg_send![host, contentView];
        let layer: Id = msg_send![content, layer];
        if !layer.is_null() {
            let _: () = msg_send![layer, setOpaque: Bool::new(opaque)];
            fill(layer, color);
        }
    }
}

/// Misty's window was painted in a new color. Updates the cutout fill in place without flashing.
pub fn repainted(host: *mut c_void) {
    let host: Id = host.cast();
    if host.is_null() {
        return;
    }
    let key = host as usize;
    unsafe {
        let new_color: Option<Retained<AnyObject>> = msg_send![host, backgroundColor];
        let updated = CLEARED.with(|cleared| {
            let mut cleared = cleared.borrow_mut();
            let Some(opening) = cleared.get_mut(&key) else {
                return false;
            };
            if let Some(color) = new_color {
                opening.color = color;
                let clear: Retained<AnyObject> = msg_send![class!(NSColor), clearColor];
                let _: () = msg_send![class!(CATransaction), begin];
                let _: () = msg_send![class!(CATransaction), setDisableActions: Bool::YES];
                set_shape_fill(&opening.backdrop, &opening.color);
                let _: () = msg_send![host, setOpaque: Bool::NO];
                paint(host, &clear, false);
                let _: () = msg_send![class!(CATransaction), commit];
            }
            true
        });
        if updated {
            apply_shadow_parameters(host);
        }
    }
}

pub(crate) fn round(tab_id: &str, radii: [f64; 4]) {
    let native = page(tab_id, |page| {
        if page.radii == radii {
            return std::ptr::null_mut();
        }
        page.radii = radii;
        page.native
    })
    .unwrap_or(std::ptr::null_mut());
    if !native.is_null() {
        let content: Id = unsafe { msg_send![native, contentView] };
        crate::macos_app::round_child_ns_view(content.cast(), radii);
    }
}

/// The page asked for the whole screen. It gets a space of its own, as in Chrome.
pub(crate) fn enter_full_screen(tab_id: &str) {
    let Some((native, parent, style)) = page(tab_id, |page| {
        page.resize = None;
        page.full_screen = true;
        (page.native, page.parent, page.style)
    }) else {
        return;
    };
    if native.is_null() {
        return;
    }
    round(tab_id, [0.0; 4]);
    detach(parent, native);
    unsafe {
        let _: () = msg_send![native, setStyleMask: style];
        let _: () = msg_send![native, setCollectionBehavior: OWN_FULL_SCREEN];
    }
}

fn leave_full_screen(tab_id: &str) {
    let was = page(tab_id, |page| {
        let was = page.full_screen;
        page.full_screen = false;
        // Off Misty's window, so placing it again puts it back there.
        page.shown &= !was;
        was.then_some(page.native)
    })
    .flatten();
    let Some(native) = was.filter(|native| !native.is_null()) else {
        return;
    };
    unsafe {
        let _: () = msg_send![native, setCollectionBehavior: BESIDE_MISTY];
        make_bare(native);
    }
    if let Some((bounds, visible, corners)) = crate::live::placement(tab_id) {
        round(tab_id, corners);
        if visible {
            place(tab_id, bounds, true);
        } else if let Some(window) = page(tab_id, |page| page.window.clone()).flatten() {
            window.hide();
        }
    }
}

fn inside(frame: NSRect, point: NSPoint) -> bool {
    point.x >= frame.origin.x
        && point.x < frame.origin.x + frame.size.width
        && point.y >= frame.origin.y
        && point.y < frame.origin.y + frame.size.height
}

/// Delivers a `mouseMoved` event at screen coordinates `mouse` so AppKit / WebKit / Chromium
/// immediately update hover state and the actual cursor (e.g. pointing hand on buttons) after a
/// focus or boundary transition.
unsafe fn send_mouse_moved(window: Id, mouse: NSPoint) {
    unsafe {
        let location: NSPoint = msg_send![window, convertPointFromScreen: mouse];
        let number: isize = msg_send![window, windowNumber];
        let modifiers: usize = msg_send![class!(NSEvent), modifierFlags];
        let event: Id = msg_send![
            class!(NSEvent),
            mouseEventWithType: 5usize, // NSEventTypeMouseMoved
            location: location,
            modifierFlags: modifiers,
            timestamp: 0.0f64,
            windowNumber: number,
            context: std::ptr::null_mut::<AnyObject>(),
            eventNumber: 0isize,
            clickCount: 0isize,
            pressure: 0.0f32
        ];
        if !event.is_null() {
            let _: () = msg_send![window, sendEvent: event];
        }
    }
}

/// Whether `key` is a child popup belonging to `native` (e.g. `<select>` dropdown or autofill).
unsafe fn is_descendant_window(key: Id, native: Id) -> bool {
    unsafe {
        let mut candidate = key;
        for _ in 0..4 {
            if candidate.is_null() {
                return false;
            }
            if candidate == native {
                return true;
            }
            candidate = msg_send![candidate, parentWindow];
        }
        false
    }
}

/// Keeps keyboard focus and cursor ownership in sync with whichever window (Misty or an attached
/// Chrome page) is under the pointer.
///
/// - Moving from the browser onto Misty returns `keyWindow` to Misty and refreshes its cursor.
/// - Moving from Misty onto an unobstructed browser page hands `keyWindow` to the page and
///   refreshes its cursor so button/link pointers appear immediately.
/// - Only a cursor that moves does either. When a page grows, shrinks or is given the keyboard under
///   a still one, whoever is being typed in keeps it until the cursor moves.
/// - If a user keeps the cursor parked over the page while typing in Misty (e.g. after `Cmd+L`),
///   we do not steal `keyWindow` back, only forwarding `mouseMoved` when the pointer moves so
///   the cursor still tracks elements under it.
pub fn return_to_misty_on_leave() {
    if SWITCHING.get() {
        return;
    }
    unsafe {
        let app: Id = msg_send![class!(NSApplication), sharedApplication];
        let active: Bool = msg_send![app, isActive];
        if !active.as_bool() {
            LAST_POINTER_WINDOW.set(0);
            return;
        }
        let pressed: usize = msg_send![class!(NSEvent), pressedMouseButtons];
        if pressed != 0 {
            return;
        }
        let key: Id = msg_send![app, keyWindow];
        if key.is_null() {
            LAST_POINTER_WINDOW.set(0);
            return;
        }
        let mouse: NSPoint = msg_send![class!(NSEvent), mouseLocation];
        let last_pos = LAST_POINTER_POS.get();
        let moved = last_pos.0.is_nan()
            || (mouse.x - last_pos.0).abs() > 0.25
            || (mouse.y - last_pos.1).abs() > 0.25;
        LAST_POINTER_POS.set((mouse.x, mouse.y));

        let candidates: Vec<(Id, Id, bool, bool, bool)> = PAGES.with(|pages| {
            let Ok(pages) = pages.try_borrow() else {
                return Vec::new();
            };
            pages
                .values()
                .filter(|page| {
                    page.shown
                        && !page.full_screen
                        && !page.closing
                        && !page.native.is_null()
                        && !page.parent.is_null()
                })
                .map(|page| {
                    (
                        page.native,
                        page.parent,
                        page.below,
                        page.waiting,
                        page.resize.is_some(),
                    )
                })
                .collect()
        });
        if candidates.is_empty() {
            LAST_POINTER_WINDOW.set(0);
            return;
        }

        let top: isize = msg_send![
            class!(NSWindow),
            windowNumberAtPoint: mouse,
            belowWindowWithWindowNumber: 0isize
        ];
        let previous = LAST_POINTER_WINDOW.get();

        // Check if the pointer is over an attached page or its Misty host window.
        for (native, parent, below, waiting, resizing) in candidates {
            if resizing {
                continue;
            }
            let misty: Id = msg_send![parent, window];
            if misty.is_null() {
                continue;
            }
            let owner: Id = msg_send![native, parentWindow];
            if owner != misty {
                continue;
            }
            // Only manage focus when keyWindow is this Misty window, this page, or a child popup of it.
            let page_has_key = key == native || is_descendant_window(key, native);
            let misty_has_key = key == misty;
            if !page_has_key && !misty_has_key {
                continue;
            }
            // Never pull focus away from an open Chrome child popup (<select>, autofill, etc.).
            if page_has_key && key != native {
                LAST_POINTER_WINDOW.set(native as usize);
                return;
            }

            let page_frame: NSRect = msg_send![native, frame];
            let misty_frame: NSRect = msg_send![misty, frame];
            let page_num: isize = msg_send![native, windowNumber];
            let misty_num: isize = msg_send![misty, windowNumber];

            if !inside(page_frame, mouse) && inside(misty_frame, mouse) && top == misty_num {
                let target = misty as usize;
                let crossed = previous != target;
                LAST_POINTER_WINDOW.set(target);
                if page_has_key && moved {
                    let _: () = msg_send![misty, makeKeyWindow];
                    send_mouse_moved(misty, mouse);
                } else if crossed {
                    send_mouse_moved(misty, mouse);
                }
                return;
            }

            if !below && !waiting && inside(page_frame, mouse) && top == page_num {
                let crossed_from_misty = previous == misty as usize;
                if misty_has_key && crossed_from_misty && !moved {
                    // The page came to the cursor. It still counts as crossing once it moves.
                    return;
                }
                LAST_POINTER_WINDOW.set(native as usize);
                if misty_has_key && crossed_from_misty {
                    let _: () = msg_send![native, makeKeyWindow];
                    send_mouse_moved(native, mouse);
                } else if misty_has_key && moved {
                    // Cursor moved inside the page while Misty keeps keyboard focus (e.g. Cmd+L):
                    // still update Chromium's hover/cursor without stealing typing focus.
                    send_mouse_moved(native, mouse);
                }
                return;
            }
        }
        LAST_POINTER_WINDOW.set(0);
    }
}

pub(crate) fn focus(tab_id: &str) {
    let native = page(tab_id, |page| page.native).unwrap_or(std::ptr::null_mut());
    if !native.is_null() {
        unsafe {
            let _: () = msg_send![native, makeKeyWindow];
        }
    }
}

pub(crate) fn close(tab_id: &str) {
    let found = page(tab_id, |page| {
        page.closing = true;
        page.shown = false;
        // Taken, so that closing a page twice asks its window only once.
        (page.window.take(), page.native, page.parent)
    });
    if let Some((Some(window), native, parent)) = found {
        if !native.is_null() {
            detach(parent, native);
            settle_menus(parent);
        }
        window.hide();
        window.close();
    }
}

fn close_small(picks: impl Fn(Option<&str>) -> bool) {
    let hosts: Vec<BrowserHost> = SMALL.with(|small| {
        small
            .borrow()
            .values()
            .filter(|(_, source)| picks(source.as_deref()))
            .filter_map(|(browser, _)| browser.host())
            .collect()
    });
    for host in hosts {
        host.close_browser(1);
    }
}

/// Closes the small windows that came from these tabs, or from one that is already gone.
pub fn close_small_windows_on_ui_thread(tabs: &[String]) {
    close_small(|source| {
        source.is_none_or(|source| tabs.iter().any(|tab| tab == source) || !owns(source))
    });
    let _popup = POPUP.with(|popup| popup.borrow_mut().take());
}

/// Closes every page and waits for Chromium to let go. Quitting with one open crashes it.
///
/// Misty quits from inside one of the window library's events. That library keeps the events that come meanwhile for the
/// default mode of the run loop and panics if one arrives before the first is done, so the wait uses another mode.
/// Chromium works in all of them.
pub(crate) fn close_all() -> bool {
    let ids: Vec<String> = PAGES.with(|pages| pages.borrow().keys().cloned().collect());
    for id in ids {
        close(&id);
    }
    close_small(|_| true);
    let gone = || {
        PAGES.with(|pages| pages.borrow().is_empty())
            && SMALL.with(|small| small.borrow().is_empty())
    };
    let until = Instant::now() + Duration::from_secs(3);
    while !gone() && Instant::now() < until {
        objc2::rc::autoreleasepool(|_| unsafe {
            do_message_loop_work();
            let run: Id = msg_send![class!(NSRunLoop), currentRunLoop];
            let soon: Id = msg_send![class!(NSDate), dateWithTimeIntervalSinceNow: 0.01f64];
            let _: bool = msg_send![run, runMode: NSEventTrackingRunLoopMode, beforeDate: soon];
        });
    }
    let _popup = POPUP.with(|popup| popup.borrow_mut().take());
    STRAYS.with(|strays| strays.borrow_mut().clear());
    PROFILES.with(|profiles| profiles.borrow_mut().clear());
    gone()
}

fn command(name: &str) -> i32 {
    let name = CString::new(name).unwrap_or_default();
    unsafe { cef::sys::cef_id_for_command_id_name(name.as_ptr()) }
}

/// Everything Chrome would open a window or panel of its own for. Misty has its own of each.
const MISTYS: [&str; 41] = [
    "IDC_NEW_TAB",
    "IDC_NEW_WINDOW",
    "IDC_NEW_INCOGNITO_WINDOW",
    "IDC_CLOSE_TAB",
    "IDC_CLOSE_WINDOW",
    "IDC_RESTORE_TAB",
    "IDC_DUPLICATE_TAB",
    "IDC_SELECT_NEXT_TAB",
    "IDC_SELECT_PREVIOUS_TAB",
    "IDC_SELECT_LAST_TAB",
    "IDC_MOVE_TAB_NEXT",
    "IDC_MOVE_TAB_PREVIOUS",
    "IDC_HOME",
    "IDC_FULLSCREEN",
    "IDC_EXIT",
    "IDC_NAME_WINDOW",
    "IDC_BOOKMARK_THIS_TAB",
    "IDC_BOOKMARK_ALL_TABS",
    "IDC_SHOW_BOOKMARK_MANAGER",
    "IDC_SHOW_HISTORY",
    "IDC_SHOW_DOWNLOADS",
    "IDC_CLEAR_BROWSING_DATA",
    "IDC_OPTIONS",
    "IDC_ABOUT",
    "IDC_MANAGE_EXTENSIONS",
    "IDC_HELP_PAGE_VIA_KEYBOARD",
    "IDC_HELP_PAGE_VIA_MENU",
    "IDC_SHOW_APP_MENU",
    "IDC_SHOW_AVATAR_MENU",
    "IDC_TAB_SEARCH",
    "IDC_TASK_MANAGER",
    "IDC_TASK_MANAGER_SHORTCUT",
    "IDC_FOCUS_LOCATION",
    "IDC_FOCUS_SEARCH",
    "IDC_FIND",
    "IDC_FIND_NEXT",
    "IDC_FIND_PREVIOUS",
    "IDC_OPEN_FILE",
    "IDC_SELECT_TAB_0",
    "IDC_SELECT_TAB_1",
    "IDC_SELECT_TAB_2",
];

wrap_command_handler! {
    pub(crate) struct Commands {}

    impl CommandHandler {
        fn on_chrome_command(
            &self,
            _browser: Option<&mut Browser>,
            command_id: ::std::os::raw::c_int,
            _disposition: WindowOpenDisposition,
        ) -> ::std::os::raw::c_int {
            static HELD: OnceLock<Vec<i32>> = OnceLock::new();
            let held = HELD.get_or_init(|| MISTYS.iter().map(|name| command(name)).collect());
            i32::from(held.contains(&command_id))
        }
    }
}

/// What Misty does for a row of Chrome's own right-click menu.
pub(crate) enum MenuRow {
    OpenLink,
    OpenLinkPrivately,
    Search,
}

pub(crate) fn menu_row(command_id: i32) -> Option<MenuRow> {
    static ROWS: OnceLock<[i32; 5]> = OnceLock::new();
    let rows = ROWS.get_or_init(|| {
        [
            "IDC_CONTENT_CONTEXT_OPENLINKNEWTAB",
            "IDC_CONTENT_CONTEXT_OPENLINKNEWWINDOW",
            "IDC_CONTENT_CONTEXT_OPENLINKOFFTHERECORD",
            "IDC_CONTENT_CONTEXT_SEARCHWEBFOR",
            "IDC_CONTENT_CONTEXT_SEARCHWEBFORNEWTAB",
        ]
        .map(command)
    });
    match rows.iter().position(|row| *row == command_id)? {
        0 | 1 => Some(MenuRow::OpenLink),
        2 => Some(MenuRow::OpenLinkPrivately),
        _ => Some(MenuRow::Search),
    }
}

pub(crate) fn toggle_dev_tools(host: &BrowserHost, open: Option<bool>) {
    let shown = host.has_dev_tools() != 0;
    if open.is_none_or(|open| open != shown) {
        host.execute_chrome_command(
            command("IDC_DEV_TOOLS_TOGGLE"),
            WindowOpenDisposition::CURRENT_TAB,
        );
    }
}

// Chrome opens a window by itself when an extension asks for a tab or a window. A small window, such
// as a game or a sign-in, stays one. For a tab, Misty takes the address for one of its own and lets
// the window go before anyone sees it.
fn set_alpha(host: Option<BrowserHost>, alpha: f64) {
    let view = host
        .map(|host| host.window_handle().cast::<AnyObject>())
        .filter(|view| !view.is_null());
    if let Some(view) = view {
        unsafe {
            let window: Id = msg_send![view, window];
            let _: () = msg_send![window, setAlphaValue: alpha];
        }
    }
}

wrap_life_span_handler! {
    struct StrayLife {}
    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            set_alpha(browser.and_then(|browser| browser.host()), 0.0);
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            let id = browser.map(|browser| browser.identifier());
            let _small = id.and_then(|id| SMALL.with(|small| small.borrow_mut().remove(&id)));
        }
    }
}

wrap_request_handler! {
    struct StrayAddress {}
    impl RequestHandler {
        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: ::std::os::raw::c_int,
            _is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let (Some(browser), Some(request)) = (browser, request) else {
                return 0;
            };
            if frame.is_some_and(|frame| frame.is_main() == 0) {
                return 0;
            }
            let id = browser.identifier();
            if SMALL.with(|small| small.borrow().contains_key(&id)) {
                return 0;
            }
            // Only a full window has tabs to move between.
            let host = browser.host();
            let full = host.as_ref().is_some_and(|host| {
                host.can_execute_chrome_command(command("IDC_SELECT_NEXT_TAB")) != 0
            });
            if !full {
                let source = LAST.with(|last| last.borrow().clone());
                SMALL.with(|small| small.borrow_mut().insert(id, (browser.clone(), source)));
                set_alpha(host, 1.0);
                return 0;
            }
            let url = CefString::from(&request.url()).to_string();
            STRAYS.with(|strays| strays.borrow_mut().push((browser.clone(), url)));
            1
        }
    }
}

wrap_client! {
    struct StrayClient {}
    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(StrayLife::new())
        }
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(StrayAddress::new())
        }
    }
}

/// Call before Chromium starts.
pub(crate) fn watch_strays() {
    crate::app::watch_stray_windows(StrayClient::new);
}

/// Turns the windows Chrome opened by itself into tabs. Runs between Chromium's own work.
pub(crate) fn adopt_strays(manager: &CefBrowserManager) {
    let strays = STRAYS.with(|strays| std::mem::take(&mut *strays.borrow_mut()));
    for (browser, url) in strays {
        if let Some(host) = browser.host() {
            host.close_browser(1);
        }
        let source = LAST
            .with(|last| last.borrow().clone())
            .filter(|id| owns(id));
        if let Some(source_tab_id) = source {
            manager.emit(BrowserEngineEvent::PopupRequested {
                source_tab_id,
                target_url: url,
                disposition: "NEW_FOREGROUND_TAB".to_owned(),
            });
        }
    }
}

fn windows_on_screen() -> Vec<Id> {
    unsafe {
        let app: Id = msg_send![class!(NSApplication), sharedApplication];
        let windows: Id = msg_send![app, windows];
        let count: usize = msg_send![windows, count];
        (0..count)
            .map(|index| -> Id { msg_send![windows, objectAtIndex: index] })
            .filter(|window| {
                let visible: Bool = msg_send![*window, isVisible];
                visible.as_bool()
            })
            .collect()
    }
}

/// An extension's popup, kept beside the button that opened it.
struct Popup {
    tab_id: String,
    button: TabBounds,
    before: Vec<usize>,
    window: Option<Retained<AnyObject>>,
    until: Instant,
}

/// Chrome puts a popup at the corner of the page, and again each time it changes size. This runs
/// after each of Chromium's turns, before the screen is drawn.
pub(crate) fn hold_popup() {
    let Some(mut popup) = POPUP.with(|popup| popup.borrow_mut().take()) else {
        return;
    };
    if popup.window.is_none() {
        let found = windows_on_screen().into_iter().find(|window| {
            let is_page =
                PAGES.with(|pages| pages.borrow().values().any(|page| page.native == *window));
            !is_page && !popup.before.contains(&(*window as usize))
        });
        match found {
            Some(window) => popup.window = unsafe { Retained::retain(window) },
            None if Instant::now() > popup.until => return,
            None => {}
        }
    }
    if let Some(window) = popup.window.as_deref() {
        let visible: Bool = unsafe { msg_send![window, isVisible] };
        if !visible.as_bool() {
            return;
        }
        let parent = page(&popup.tab_id, |page| page.parent);
        if let Some((button, host)) =
            parent.and_then(|parent| frame_on_screen(parent, popup.button))
        {
            put_beside(window, button, host);
        }
    }
    POPUP.with(|slot| *slot.borrow_mut() = Some(popup));
}

/// Under the button, or above it where there is no room below, and always whole on the screen.
fn put_beside(window: &AnyObject, button: NSRect, host: Id) {
    const GAP: f64 = 6.0;
    unsafe {
        let screen: Id = msg_send![host, screen];
        if screen.is_null() {
            return;
        }
        let room: NSRect = msg_send![screen, visibleFrame];
        let now: NSRect = msg_send![window, frame];
        let left = room.origin.x + GAP;
        let right = room.origin.x + room.size.width - now.size.width - GAP;
        let bottom = room.origin.y + GAP;
        let top = room.origin.y + room.size.height - now.size.height - GAP;
        let below = button.origin.y - GAP - now.size.height;
        let y = if below >= bottom {
            below
        } else {
            (button.origin.y + button.size.height + GAP).min(top)
        };
        let to = NSPoint::new(button.origin.x.min(right).max(left), y.max(bottom));
        if (now.origin.x - to.x).abs() > 0.5 || (now.origin.y - to.y).abs() > 0.5 {
            let _: () = msg_send![window, setFrameOrigin: to];
        }
    }
}

/// Presses an extension's own shortcut in a page, which is how Chrome opens its popup without a
/// toolbar. Answers how many windows were open before, to tell when the popup shows.
pub fn press_on_ui_thread(
    tab_id: &str,
    key: &crate::extensions::ActionKey,
    button: Option<TabBounds>,
) -> Option<usize> {
    let native = page(tab_id, |page| page.shown.then_some(page.native)).flatten()?;
    let before = windows_on_screen();
    let popup = button.map(|button| Popup {
        tab_id: tab_id.to_owned(),
        button,
        before: before.iter().map(|window| *window as usize).collect(),
        window: None,
        until: Instant::now() + Duration::from_secs(2),
    });
    let _last = POPUP.with(|slot| slot.replace(popup));
    let before = before.len();
    let letter = CString::new(key.letter.to_string()).ok()?;
    unsafe {
        let app: Id = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![native, makeKeyWindow];
        if let Some(host) = crate::live::host_of_tab(tab_id) {
            host.set_focus(1);
        }
        let number: isize = msg_send![native, windowNumber];
        let letter: Id = msg_send![class!(NSString), stringWithUTF8String: letter.as_ptr()];
        for kind in [10usize, 11] {
            let event: Id = msg_send![
                class!(NSEvent),
                keyEventWithType: kind,
                location: NSPoint::new(0.0, 0.0),
                modifierFlags: key.modifiers,
                timestamp: 0.0f64,
                windowNumber: number,
                context: std::ptr::null_mut::<AnyObject>(),
                characters: letter,
                charactersIgnoringModifiers: letter,
                isARepeat: Bool::NO,
                keyCode: key.code
            ];
            let _: () = msg_send![app, postEvent: event, atStart: Bool::NO];
        }
    }
    Some(before)
}

pub fn opened_since_on_ui_thread(before: usize) -> bool {
    windows_on_screen().len() > before
}
