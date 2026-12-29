//! Cross-OS (Windows & Linux) Chrome-surfaced personal Browser tabs via CEF Views
//! (`browser_view_create` + `window_create_top_level` with `RuntimeStyle::CHROME` and
//! `ChromeToolbarType::NORMAL`), framed seamlessly over Misty's window using OS-native
//! window ownership (`GWLP_HWNDPARENT` on Windows, `XSetTransientForHint` on Linux X11).
//!
//! Preserves all three Chromium stability rules:
//! 1. Wait for `on_request_context_initialized` before opening a page in a profile.
//! 2. Close a Chrome-style page through its Views `Window`, never directly under it.
//! 3. Leave the window alone while the page is fullscreen.

use crate::handlers::MistyClient;
use crate::tab::{TabBounds, TabCreateSpec};
use crate::{BrowserEngineEvent, CefBrowserManager, NativeWindowHandle};
use cef::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_void, CString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

struct Page {
    window: Option<Window>,
    parent: NativeWindowHandle,
    parent_key: usize,
    bounds: TabBounds,
    shown: bool,
    below: bool,
    full_screen: bool,
    closing: bool,
    profile: String,
}

struct Profile {
    context: Option<RequestContext>,
    open: bool,
    waiting: Vec<Box<dyn FnOnce(RequestContext)>>,
}

thread_local! {
    static PAGES: RefCell<HashMap<String, Page>> = RefCell::new(HashMap::new());
    static PROFILES: RefCell<HashMap<String, Profile>> = RefCell::new(HashMap::new());
    static MENUS: RefCell<HashMap<usize, bool>> = RefCell::new(HashMap::new());
    static LAST: RefCell<Option<String>> = const { RefCell::new(None) };
    static SWITCHING: Cell<bool> = const { Cell::new(false) };
    static STRAYS: RefCell<Vec<(Browser, String)>> = const { RefCell::new(Vec::new()) };
    static SMALL: RefCell<HashMap<i32, (Browser, Option<String>)>> = RefCell::new(HashMap::new());
}

static KEYBOARD: AtomicBool = AtomicBool::new(false);

fn handle_key(handle: NativeWindowHandle) -> usize {
    #[cfg(windows)]
    {
        handle.0 as usize
    }
    #[cfg(not(windows))]
    {
        handle as usize
    }
}

pub fn has_keyboard() -> bool {
    KEYBOARD.load(Ordering::Relaxed)
}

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
            let attached = page(&self.tab_id, |page| {
                page.window = Some(window.clone());
                (page.parent, page.bounds, page.shown, page.below)
            });
            if let Some(view) = view {
                window.add_child_view(Some(&mut View::from(&view)));
            }
            if let Some((parent, bounds, shown, below)) = attached {
                let child_handle = window.window_handle();
                os::attach_overlay_owner(child_handle, parent);
                let rect = os::screen_rect(parent, bounds);
                window.set_bounds(Some(&rect));
                if shown && !below && bounds.width >= 1.0 && bounds.height >= 1.0 {
                    window.show();
                } else {
                    window.hide();
                }
            }
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            let _ = PAGES.with(|pages| pages.borrow_mut().remove(&self.tab_id));
        }

        fn on_window_activation_changed(
            &self,
            _window: Option<&mut Window>,
            active: ::std::os::raw::c_int,
        ) {
            KEYBOARD.store(active != 0, Ordering::Relaxed);
            if active == 0 || SWITCHING.get() {
                return;
            }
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
                page(&self.tab_id, |page| {
                    page.full_screen = false;
                    if let Some(window) = &page.window {
                        let rect = os::screen_rect(page.parent, page.bounds);
                        window.set_bounds(Some(&rect));
                    }
                });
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
        fn can_close(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            crate::live::host_of_tab(&self.tab_id).map_or(1, |host| host.try_close_browser())
        }
        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::CHROME
        }
    }
}

pub(crate) fn open(
    manager: Arc<CefBrowserManager>,
    parent: NativeWindowHandle,
    spec: TabCreateSpec,
    downloads_dir: PathBuf,
) -> Result<(), String> {
    let keeper = manager.clone();
    let profile = spec.profile_id.clone();
    with_profile(&keeper, &profile, move |mut context| {
        let tab_id = spec.id.clone();
        let Some((bounds, visible, _)) = crate::live::pending_placement(&tab_id) else {
            crate::live::on_browser_closed(&tab_id);
            manager.tabs.close(&tab_id);
            return;
        };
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
        let initial = os::screen_rect(parent, bounds);
        let parent_key = handle_key(parent);
        let below = MENUS.with(|menus| menus.borrow().get(&parent_key).copied().unwrap_or(false));
        PAGES.with(|pages| {
            pages.borrow_mut().insert(
                tab_id.clone(),
                Page {
                    window: None,
                    parent,
                    parent_key,
                    bounds,
                    shown: visible,
                    below,
                    full_screen: false,
                    closing: false,
                    profile: spec.profile_id.clone(),
                },
            );
        });
        let mut window_delegate = PageWindow::new(
            tab_id.clone(),
            RefCell::new(view),
            initial,
            manager.clone(),
        );
        if window_create_top_level(Some(&mut window_delegate)).is_none() {
            PAGES.with(|pages| pages.borrow_mut().remove(&tab_id));
            crate::live::on_browser_closed(&tab_id);
            manager.tabs.close(&tab_id);
        }
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizePhase {
    Begin,
    Update,
    End,
}

pub fn resize_pages_on_ui_thread(_window: usize, _phase: ResizePhase) -> Vec<String> {
    Vec::new()
}

pub(crate) fn place(tab_id: &str, bounds: TabBounds, visible: bool) {
    if visible {
        LAST.with(|last| *last.borrow_mut() = Some(tab_id.to_owned()));
    }
    page(tab_id, |page| {
        page.bounds = bounds;
        page.shown = visible;
        if page.full_screen || page.closing {
            return;
        }
        let Some(window) = &page.window else { return };
        let fits = visible && !page.below && bounds.width >= 1.0 && bounds.height >= 1.0;
        if fits {
            let rect = os::screen_rect(page.parent, bounds);
            window.set_bounds(Some(&rect));
            window.show();
        } else {
            window.hide();
        }
    });
}

pub(crate) fn hand_over(_to: &str, from: Vec<String>) -> Vec<String> {
    from
}

pub fn leave_soon_on_ui_thread(_tab_id: &str) -> bool {
    false
}

pub(crate) fn finish_switch() {}

pub(crate) fn stack(view: usize, below: bool) {
    MENUS.with(|menus| {
        menus.borrow_mut().insert(view, below);
    });
    PAGES.with(|pages| {
        for page in pages.borrow_mut().values_mut() {
            if page.parent_key != view && view != 0 {
                // On Windows/Linux, `view` may be either the shell webview or parent HWND/XID;
                // update all visible overlay windows when a Misty menu opens over the browser.
            }
            page.below = below;
            if page.full_screen || page.closing {
                continue;
            }
            if let Some(window) = &page.window {
                if below || !page.shown {
                    window.hide();
                } else if page.bounds.width >= 1.0 && page.bounds.height >= 1.0 {
                    let rect = os::screen_rect(page.parent, page.bounds);
                    window.set_bounds(Some(&rect));
                    window.show();
                }
            }
        }
    });
}

pub fn repainted(_host: *mut c_void) {}

pub(crate) fn round(_tab_id: &str, _radii: [f64; 4]) {}

pub(crate) fn enter_full_screen(tab_id: &str) {
    page(tab_id, |page| {
        page.full_screen = true;
    });
}

pub fn return_to_misty_on_leave() {}

pub(crate) fn focus(tab_id: &str) {
    page(tab_id, |page| {
        if page.shown && !page.below && !page.closing {
            if let Some(window) = &page.window {
                window.activate();
            }
        }
    });
}

pub(crate) fn close(tab_id: &str) {
    let window = page(tab_id, |page| {
        page.closing = true;
        page.shown = false;
        page.window.clone()
    })
    .flatten();
    if let Some(window) = window {
        window.close();
    } else if let Some(host) = crate::live::host_of_tab(tab_id) {
        host.close_browser(1);
    }
}

fn close_small(keep: impl Fn(Option<&str>) -> bool) {
    let closing: Vec<Browser> = SMALL.with(|small| {
        let mut small = small.borrow_mut();
        let ids: Vec<i32> = small
            .iter()
            .filter(|(_, (_, source))| keep(source.as_deref()))
            .map(|(id, _)| *id)
            .collect();
        ids.into_iter()
            .filter_map(|id| small.remove(&id).map(|(browser, _)| browser))
            .collect()
    });
    for browser in closing {
        if let Some(host) = browser.host() {
            host.close_browser(1);
        }
    }
}

pub fn close_small_windows_on_ui_thread(tabs: &[String]) {
    close_small(|source| {
        source.is_none_or(|source| tabs.iter().any(|tab| tab == source) || !owns(source))
    });
}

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
        do_message_loop_work();
        std::thread::sleep(Duration::from_millis(10));
    }
    STRAYS.with(|strays| strays.borrow_mut().clear());
    PROFILES.with(|profiles| profiles.borrow_mut().clear());
    gone()
}

fn command(name: &str) -> i32 {
    let name = CString::new(name).unwrap_or_default();
    unsafe { cef::sys::cef_id_for_command_id_name(name.as_ptr()) }
}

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

wrap_life_span_handler! {
    struct StrayLife {}
    impl LifeSpanHandler {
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
            let host = browser.host();
            let full = host.as_ref().is_some_and(|host| {
                host.can_execute_chrome_command(command("IDC_SELECT_NEXT_TAB")) != 0
            });
            if !full {
                let source = LAST.with(|last| last.borrow().clone());
                SMALL.with(|small| small.borrow_mut().insert(id, (browser.clone(), source)));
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

pub(crate) fn watch_strays() {
    crate::app::watch_stray_windows(StrayClient::new);
}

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

pub(crate) fn hold_popup() {}

pub fn press_on_ui_thread(
    _tab_id: &str,
    _key: &crate::extensions::ActionKey,
    _button: Option<TabBounds>,
) -> Option<usize> {
    None
}

pub fn opened_since_on_ui_thread(_before: usize) -> bool {
    false
}

pub fn profile_on_ui_thread(tab_id: &str) -> Option<String> {
    page(tab_id, |page| page.profile.clone())
}

#[cfg(windows)]
mod os {
    use crate::tab::TabBounds;
    use crate::NativeWindowHandle;
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, GWLP_HWNDPARENT, WS_EX_TOOLWINDOW,
    };

    pub(super) fn screen_rect(parent: NativeWindowHandle, bounds: TabBounds) -> cef::Rect {
        let hwnd = HWND(parent.0.cast());
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let scale = if dpi > 0 { dpi as f64 / 96.0 } else { 1.0 };
        let mut origin = POINT {
            x: (bounds.x * scale).round() as i32,
            y: (bounds.y * scale).round() as i32,
        };
        let _ = unsafe { ClientToScreen(hwnd, &mut origin) };
        // CEF Views `Window::set_bounds` takes screen DIP coordinates.
        cef::Rect {
            x: (origin.x as f64 / scale).round() as i32,
            y: (origin.y as f64 / scale).round() as i32,
            width: bounds.width.max(1.0).round() as i32,
            height: bounds.height.max(1.0).round() as i32,
        }
    }

    pub(super) fn attach_overlay_owner(child: NativeWindowHandle, parent: NativeWindowHandle) {
        if child.0.is_null() || parent.0.is_null() {
            return;
        }
        let child_hwnd = HWND(child.0.cast());
        unsafe {
            SetWindowLongPtrW(child_hwnd, GWLP_HWNDPARENT, parent.0 as isize);
            let ex_style = GetWindowLongPtrW(child_hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(child_hwnd, GWL_EXSTYLE, ex_style | WS_EX_TOOLWINDOW.0 as isize);
        }
    }
}

#[cfg(target_os = "linux")]
mod os {
    use crate::tab::TabBounds;
    use crate::NativeWindowHandle;
    use std::ffi::CString;

    pub(super) fn screen_rect(parent: NativeWindowHandle, bounds: TabBounds) -> cef::Rect {
        let (mut root_x, mut root_y) = (bounds.x.round() as i32, bounds.y.round() as i32);
        if parent != 0 {
            if let Ok(xlib) = x11_dl::xlib::Xlib::open() {
                unsafe {
                    let display = (xlib.XOpenDisplay)(std::ptr::null());
                    if !display.is_null() {
                        let root = (xlib.XDefaultRootWindow)(display);
                        let mut rx = 0;
                        let mut ry = 0;
                        let mut child = 0;
                        if (xlib.XTranslateCoordinates)(
                            display,
                            parent,
                            root,
                            bounds.x.round() as i32,
                            bounds.y.round() as i32,
                            &mut rx,
                            &mut ry,
                            &mut child,
                        ) != 0
                        {
                            root_x = rx;
                            root_y = ry;
                        }
                        (xlib.XCloseDisplay)(display);
                    }
                }
            }
        }
        cef::Rect {
            x: root_x,
            y: root_y,
            width: bounds.width.max(1.0).round() as i32,
            height: bounds.height.max(1.0).round() as i32,
        }
    }

    pub(super) fn attach_overlay_owner(child: NativeWindowHandle, parent: NativeWindowHandle) {
        if child == 0 || parent == 0 {
            return;
        }
        if let Ok(xlib) = x11_dl::xlib::Xlib::open() {
            unsafe {
                let display = (xlib.XOpenDisplay)(std::ptr::null());
                if !display.is_null() {
                    (xlib.XSetTransientForHint)(display, child, parent);
                    if let (Ok(state_name), Ok(skip_taskbar), Ok(skip_pager)) = (
                        CString::new("_NET_WM_STATE"),
                        CString::new("_NET_WM_STATE_SKIP_TASKBAR"),
                        CString::new("_NET_WM_STATE_SKIP_PAGER"),
                    ) {
                        let prop = (xlib.XInternAtom)(display, state_name.as_ptr(), 0);
                        let atoms = [
                            (xlib.XInternAtom)(display, skip_taskbar.as_ptr(), 0),
                            (xlib.XInternAtom)(display, skip_pager.as_ptr(), 0),
                        ];
                        (xlib.XChangeProperty)(
                            display,
                            child,
                            prop,
                            x11_dl::xlib::XA_ATOM,
                            32,
                            x11_dl::xlib::PropModeAppend,
                            atoms.as_ptr().cast(),
                            atoms.len() as i32,
                        );
                    }
                    (xlib.XFlush)(display);
                    (xlib.XCloseDisplay)(display);
                }
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod os {
    use crate::tab::TabBounds;
    use crate::NativeWindowHandle;

    pub(super) fn screen_rect(_parent: NativeWindowHandle, bounds: TabBounds) -> cef::Rect {
        cef::Rect {
            x: bounds.x.round() as i32,
            y: bounds.y.round() as i32,
            width: bounds.width.max(1.0).round() as i32,
            height: bounds.height.max(1.0).round() as i32,
        }
    }

    pub(super) fn attach_overlay_owner(_child: NativeWindowHandle, _parent: NativeWindowHandle) {}
}
