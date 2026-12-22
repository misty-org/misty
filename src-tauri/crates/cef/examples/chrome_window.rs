//! Proof for `cef-plan.md`: a Chrome style page with no toolbar, laid over the page area of a
//! window of our own. It never touches Misty or its profiles. `chrome_window.sh` bundles and
//! opens it; with `--check` it measures everything by itself and quits.
#[cfg(not(all(debug_assertions, target_os = "macos")))]
fn main() {}

#[cfg(all(debug_assertions, target_os = "macos"))]
fn main() {
    proof::run();
}

#[cfg(all(debug_assertions, target_os = "macos"))]
mod proof {
    use cef::rc::Rc as _;
    use cef::*;
    use misty_cef::{CefBrowserManager, CefRuntimeConfig};
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::ffi::{c_void, CString};
    use std::io::{Read, Write};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    type Id = *mut AnyObject;
    const SIDEBAR: f64 = 280.0;
    const ABOVE: isize = 1;
    const BELOW: isize = -1;

    thread_local! {
        static HOST: Cell<Id> = const { Cell::new(std::ptr::null_mut()) };
        static MENU: Cell<Id> = const { Cell::new(std::ptr::null_mut()) };
        static TABS: RefCell<BTreeMap<usize, Tab>> = const { RefCell::new(BTreeMap::new()) };
        static ACTIVE: Cell<usize> = const { Cell::new(1) };
        static NEXT: Cell<usize> = const { Cell::new(1) };
        static POPUPS: RefCell<Vec<(usize, String)>> = const { RefCell::new(Vec::new()) };
        static STRAYS: RefCell<(i32, Vec<(Browser, String)>)> = const { RefCell::new((0, Vec::new())) };
        static SWITCHING: Cell<bool> = const { Cell::new(false) };
        static OPENED: Cell<bool> = const { Cell::new(false) };
        static CONTEXT: RefCell<Option<RequestContext>> = const { RefCell::new(None) };
        static KEYS: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
        static COMMANDS: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
        static FULL: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
        static STEPS: RefCell<Vec<(bool, bool)>> = const { RefCell::new(Vec::new()) };
        static FOLLOWED: Cell<bool> = const { Cell::new(true) };
    }

    /// One Chrome page, in a borderless window of its own.
    struct Tab {
        page: Id,
        window: Option<Window>,
        browser: Option<Browser>,
        title: String,
    }

    impl Default for Tab {
        fn default() -> Self {
            Self {
                page: std::ptr::null_mut(),
                window: None,
                browser: None,
                title: String::new(),
            }
        }
    }

    fn tab<T>(id: usize, read: impl FnOnce(&mut Tab) -> T) -> Option<T> {
        TABS.with(|tabs| tabs.borrow_mut().get_mut(&id).map(read))
    }
    fn page_of(id: usize) -> Id {
        tab(id, |t| t.page).unwrap_or(std::ptr::null_mut())
    }
    fn page() -> Id {
        page_of(ACTIVE.get())
    }
    fn title_of(id: usize) -> String {
        tab(id, |t| t.title.clone()).unwrap_or_default()
    }
    fn title() -> String {
        title_of(ACTIVE.get())
    }
    fn browser_of(id: usize) -> Option<Browser> {
        tab(id, |t| t.browser.clone()).flatten()
    }
    fn host_of_page() -> Option<BrowserHost> {
        browser_of(ACTIVE.get()).and_then(|b| b.host())
    }
    fn window_of(id: usize) -> Option<Window> {
        tab(id, |t| t.window.clone()).flatten()
    }
    fn is_page(window: Id) -> bool {
        TABS.with(|tabs| tabs.borrow().values().any(|t| t.page == window))
    }
    /// Drops a tab once Chrome let go of both its page and its window.
    fn forget(id: usize) {
        let gone = tab(id, |t| t.browser.is_none() && t.window.is_none()).unwrap_or(false);
        let _tab = gone.then(|| TABS.with(|tabs| tabs.borrow_mut().remove(&id)));
    }

    wrap_display_handler! {
        struct Shown { id: usize }
        impl DisplayHandler {
            fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
                let title = title.map(|t| t.to_string()).unwrap_or_default();
                tab(self.id, |t| t.title = title);
            }
            fn on_fullscreen_mode_change(
                &self,
                _browser: Option<&mut Browser>,
                fullscreen: ::std::os::raw::c_int,
            ) {
                FULL.with(|f| f.borrow_mut().push(fullscreen));
                if fullscreen != 0 {
                    let_go();
                }
            }
        }
    }

    wrap_keyboard_handler! {
        struct Keys {}
        impl KeyboardHandler {
            fn on_pre_key_event(
                &self,
                _browser: Option<&mut Browser>,
                event: Option<&KeyEvent>,
                _os_event: *mut u8,
                _is_shortcut: Option<&mut ::std::os::raw::c_int>,
            ) -> ::std::os::raw::c_int {
                let Some(event) = event else { return 0 };
                if event.type_ != KeyEventType::RAWKEYDOWN {
                    return 0;
                }
                KEYS.with(|k| k.borrow_mut().push(event.windows_key_code));
                // Command M is the app's own, the way Misty's shortcuts are.
                if event.windows_key_code == 0x4D && event.modifiers & (1 << 7) != 0 {
                    show_menu(!menu_open());
                    return 1;
                }
                0
            }
        }
    }

    wrap_command_handler! {
        struct Commands {}
        impl CommandHandler {
            fn on_chrome_command(
                &self,
                _browser: Option<&mut Browser>,
                command_id: ::std::os::raw::c_int,
                _disposition: WindowOpenDisposition,
            ) -> ::std::os::raw::c_int {
                COMMANDS.with(|c| c.borrow_mut().push(command_id));
                // Chrome must not open windows or tabs of its own.
                i32::from(["IDC_NEW_TAB", "IDC_NEW_WINDOW", "IDC_CLOSE_TAB", "IDC_CLOSE_WINDOW"]
                    .iter()
                    .any(|name| command(name) == command_id))
            }
        }
    }

    wrap_request_context_handler! {
        struct Profile {}
        impl RequestContextHandler {
            fn on_request_context_initialized(&self, _context: Option<&mut RequestContext>) {
                OPENED.set(true);
            }
        }
    }

    wrap_life_span_handler! {
        struct Popups {}
        impl LifeSpanHandler {
            fn on_before_popup(
                &self,
                _browser: Option<&mut Browser>,
                _frame: Option<&mut Frame>,
                _popup_id: ::std::os::raw::c_int,
                _target_url: Option<&CefString>,
                _target_frame_name: Option<&CefString>,
                target_disposition: WindowOpenDisposition,
                _user_gesture: ::std::os::raw::c_int,
                _popup_features: Option<&PopupFeatures>,
                _window_info: Option<&mut WindowInfo>,
                client: Option<&mut Option<Client>>,
                _settings: Option<&mut BrowserSettings>,
                _extra_info: Option<&mut Option<DictionaryValue>>,
                _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
            ) -> ::std::os::raw::c_int {
                let id = next_id();
                POPUPS.with(|p| p.borrow_mut().push((id, format!("{target_disposition:?}"))));
                if let Some(client) = client {
                    *client = Some(PageClient::new(id));
                }
                0
            }
        }
    }

    // Chrome made this window itself. We take its address and let the window go unseen.
    wrap_life_span_handler! {
        struct StrayLife {}
        impl LifeSpanHandler {
            fn on_after_created(&self, browser: Option<&mut Browser>) {
                STRAYS.with(|s| s.borrow_mut().0 += 1);
                let handle = browser.and_then(|b| b.host()).map(|h| h.window_handle());
                if let Some(view) = handle.filter(|view| !view.is_null()) {
                    unsafe {
                        let window: Id = msg_send![view.cast::<AnyObject>(), window];
                        let shown: Bool = msg_send![window, isVisible];
                        println!("     Chrome made a window, already visible: {}", shown.as_bool());
                        let _: () = msg_send![window, setAlphaValue: 0.0f64];
                    }
                }
            }
            fn on_before_close(&self, _browser: Option<&mut Browser>) {
                STRAYS.with(|s| s.borrow_mut().0 -= 1);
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
                let (Some(browser), Some(request)) = (browser, request) else { return 0 };
                if frame.is_some_and(|frame| frame.is_main() == 0) {
                    return 0;
                }
                let url = CefString::from(&request.url()).to_string();
                let normal = browser.host().is_some_and(|host| {
                    host.can_execute_chrome_command(command("IDC_SELECT_NEXT_TAB")) != 0
                });
                println!("     a stray window for {url}, normal {normal}");
                if !normal {
                    return 0;
                }
                STRAYS.with(|s| s.borrow_mut().1.push((browser.clone(), url)));
                1
            }
        }
    }

    wrap_client! {
        struct StrayClient {}
        impl Client {
            fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(StrayLife::new()) }
            fn request_handler(&self) -> Option<RequestHandler> { Some(StrayAddress::new()) }
        }
    }

    /// Opens what a stray window was going to as one of our tabs.
    fn adopt() {
        let found = STRAYS.with(|s| std::mem::take(&mut s.borrow_mut().1));
        for (browser, url) in found {
            if let Some(host) = browser.host() {
                host.close_browser(1);
            }
            show(open_page(&url));
        }
    }

    wrap_client! {
        struct PageClient { id: usize }
        impl Client {
            fn life_span_handler(&self) -> Option<LifeSpanHandler> { Some(Popups::new()) }
            fn display_handler(&self) -> Option<DisplayHandler> { Some(Shown::new(self.id)) }
            fn keyboard_handler(&self) -> Option<KeyboardHandler> { Some(Keys::new()) }
            fn command_handler(&self) -> Option<CommandHandler> { Some(Commands::new()) }
        }
    }

    wrap_browser_view_delegate! {
        struct PageView { id: usize }
        impl ViewDelegate {}
        impl BrowserViewDelegate {
            fn on_browser_created(
                &self,
                _view: Option<&mut BrowserView>,
                browser: Option<&mut Browser>,
            ) {
                tab(self.id, |t| t.browser = browser.cloned());
            }
            fn on_browser_destroyed(
                &self,
                _view: Option<&mut BrowserView>,
                _browser: Option<&mut Browser>,
            ) {
                let _browser = tab(self.id, |t| t.browser.take());
                forget(self.id);
            }
            // A link to a new tab, or a sign-in window: it becomes a tab here, still tied to its
            // opener.
            fn delegate_for_popup_browser_view(
                &self,
                _view: Option<&mut BrowserView>,
                _settings: Option<&BrowserSettings>,
                _client: Option<&mut Client>,
                is_devtools: ::std::os::raw::c_int,
            ) -> Option<BrowserViewDelegate> {
                let id = POPUPS.with(|p| p.borrow().last().map(|(id, _)| *id));
                let id = id.filter(|_| is_devtools == 0).unwrap_or_else(next_id);
                TABS.with(|tabs| tabs.borrow_mut().entry(id).or_default().page = std::ptr::null_mut());
                Some(PageView::new(id))
            }
            fn on_popup_browser_view_created(
                &self,
                _view: Option<&mut BrowserView>,
                popup: Option<&mut BrowserView>,
                _is_devtools: ::std::os::raw::c_int,
            ) -> ::std::os::raw::c_int {
                let Some(id) = POPUPS.with(|p| p.borrow().last().map(|(id, _)| *id)) else {
                    return 0;
                };
                let Some(popup) = popup else { return 0 };
                place(id, popup.clone());
                1
            }
            fn chrome_toolbar_type(&self, _view: Option<&mut BrowserView>) -> ChromeToolbarType {
                // Chrome calls a page without one a popup, and extensions treat those as lesser.
                // It is only drawn if we add it to the window, and we never do.
                if std::env::var_os("NO_TOOLBAR").is_some() {
                    ChromeToolbarType::NONE
                } else {
                    ChromeToolbarType::NORMAL
                }
            }
            fn browser_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::CHROME }
        }
    }

    wrap_window_delegate! {
        struct PageWindow { id: usize, page: RefCell<Option<BrowserView>>, bounds: Rect }
        impl ViewDelegate {}
        impl PanelDelegate {}
        impl WindowDelegate {
            fn on_window_created(&self, window: Option<&mut Window>) {
                let Some(window) = window else { return };
                if let Some(page) = self.page.borrow_mut().take() {
                    window.add_child_view(Some(&mut View::from(&page)));
                }
                tab(self.id, |t| t.window = Some(window.clone()));
            }
            fn on_window_destroyed(&self, _window: Option<&mut Window>) {
                let _window = tab(self.id, |t| {
                    t.page = std::ptr::null_mut();
                    t.window.take()
                });
                forget(self.id);
            }
            // An extension brought this page forward, so it becomes the open tab.
            fn on_window_activation_changed(
                &self,
                _window: Option<&mut Window>,
                active: ::std::os::raw::c_int,
            ) {
                if active != 0 && self.id != ACTIVE.get() && !SWITCHING.get() {
                    show(self.id);
                }
            }
            fn on_window_fullscreen_transition(
                &self,
                window: Option<&mut Window>,
                is_completed: ::std::os::raw::c_int,
            ) {
                let full = window.is_some_and(|window| window.is_fullscreen() != 0);
                STEPS.with(|s| s.borrow_mut().push((is_completed != 0, full)));
                if is_completed != 0 && !full {
                    take_back();
                }
            }
            fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect { self.bounds.clone() }
            fn is_frameless(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 1 }
            fn with_standard_window_buttons(
                &self,
                _window: Option<&mut Window>,
            ) -> ::std::os::raw::c_int { 0 }
            fn accepts_first_mouse(&self, _window: Option<&mut Window>) -> State { State::ENABLED }
            // The window goes only once the page agreed to, or Chromium crashes soon after.
            fn can_close(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
                browser_of(self.id).and_then(|b| b.host())
                    .map_or(1, |host| host.try_close_browser())
            }
            fn can_resize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 0 }
            fn can_maximize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 0 }
            fn can_minimize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int { 0 }
            fn window_runtime_style(&self) -> RuntimeStyle { RuntimeStyle::CHROME }
        }
    }

    fn command(name: &str) -> i32 {
        let name = CString::new(name).unwrap();
        unsafe { cef::sys::cef_id_for_command_id_name(name.as_ptr()) }
    }

    fn ns(text: &str) -> Id {
        let text = CString::new(text).unwrap();
        unsafe { msg_send![class!(NSString), stringWithUTF8String: text.as_ptr()] }
    }

    /// Where the page belongs, in the screen's own coordinates.
    fn page_frame() -> NSRect {
        unsafe {
            let host = HOST.get();
            let content: Id = msg_send![host, contentView];
            let mut area: NSRect = msg_send![content, bounds];
            area.origin.x += SIDEBAR;
            area.size.width = (area.size.width - SIDEBAR).max(1.0);
            msg_send![host, convertRectToScreen: area]
        }
    }

    fn close_to(a: NSRect, b: NSRect) -> bool {
        (a.origin.x - b.origin.x).abs() < 1.5
            && (a.origin.y - b.origin.y).abs() < 1.5
            && (a.size.width - b.size.width).abs() < 1.5
            && (a.size.height - b.size.height).abs() < 1.5
    }

    fn follow() {
        let page = page();
        if page.is_null() || !FOLLOWED.get() {
            return;
        }
        unsafe {
            let want = page_frame();
            let have: NSRect = msg_send![page, frame];
            if !close_to(have, want) {
                let _: () = msg_send![page, setFrame: want, display: Bool::YES];
            }
        }
    }

    /// A page going full screen gets a space of its own, as in Chrome. Held in place, it would stay
    /// halfway there and never close.
    fn let_go() {
        FOLLOWED.set(false);
        unsafe {
            let _: () = msg_send![HOST.get(), removeChildWindow: page()];
            let _: () = msg_send![page(), setCollectionBehavior: 1usize << 7];
        }
    }

    fn take_back() {
        if page().is_null() {
            return;
        }
        unsafe {
            let _: () = msg_send![page(), setCollectionBehavior: 1usize << 8];
            FOLLOWED.set(true);
            follow();
            let _: () = msg_send![HOST.get(), addChildWindow: page(), ordered: ABOVE];
            let _: () = msg_send![page(), makeKeyAndOrderFront: std::ptr::null::<AnyObject>()];
        }
    }

    fn menu_open() -> bool {
        let hidden: Bool = unsafe { msg_send![MENU.get(), isHidden] };
        !hidden.as_bool()
    }

    /// Our window is clear where the page shows, so moving the page behind it puts the menu on top.
    fn show_menu(open: bool) {
        let (host, page) = (HOST.get(), page());
        if page.is_null() {
            return;
        }
        unsafe {
            let _: () = msg_send![MENU.get(), setHidden: Bool::new(!open)];
            let _: () = msg_send![host, removeChildWindow: page];
            let _: () =
                msg_send![host, addChildWindow: page, ordered: if open { BELOW } else { ABOVE }];
            if open {
                let _: () = msg_send![host, makeKeyAndOrderFront: std::ptr::null::<AnyObject>()];
            } else {
                let _: () = msg_send![page, makeKeyAndOrderFront: std::ptr::null::<AnyObject>()];
            }
        }
    }

    type Tick = extern "C" fn(*mut c_void, *mut c_void);
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFRunLoopCommonModes: *const c_void;
        fn CFRunLoopGetMain() -> *mut c_void;
        fn CFAbsoluteTimeGetCurrent() -> f64;
        fn CFRunLoopTimerCreate(
            allocator: *const c_void,
            fire: f64,
            interval: f64,
            flags: usize,
            order: isize,
            tick: Tick,
            context: *mut c_void,
        ) -> *mut c_void;
        fn CFRunLoopAddTimer(run_loop: *mut c_void, timer: *mut c_void, mode: *const c_void);
    }
    extern "C" fn tick(_timer: *mut c_void, _info: *mut c_void) {
        follow();
    }

    fn colored(parent: Id, frame: NSRect, rgb: [f64; 3], autoresize: usize) -> Id {
        unsafe {
            let view: Id = msg_send![class!(NSView), alloc];
            let view: Id = msg_send![view, initWithFrame: frame];
            let _: () = msg_send![view, setWantsLayer: Bool::YES];
            let color: Id = msg_send![class!(NSColor), colorWithSRGBRed: rgb[0], green: rgb[1], blue: rgb[2], alpha: 1.0f64];
            let cg: *mut c_void = {
                let raw: *const cg::CGColor = msg_send![color, CGColor];
                raw.cast_mut().cast()
            };
            let layer: Id = msg_send![view, layer];
            let _: () = msg_send![layer, setBackgroundColor: cg.cast::<cg::CGColor>().cast_const()];
            let _: () = msg_send![view, setAutoresizingMask: autoresize];
            let _: () = msg_send![parent, addSubview: view];
            view
        }
    }

    /// Just enough of these types for the Objective-C runtime to accept the pointer.
    mod cg {
        use objc2::encode::{Encoding, RefEncode};
        #[repr(C)]
        pub struct CGColor([u8; 0]);
        unsafe impl RefEncode for CGColor {
            const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGColor", &[]));
        }
        #[repr(C)]
        pub struct CGImage([u8; 0]);
        unsafe impl RefEncode for CGImage {
            const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGImage", &[]));
        }
    }

    fn label(parent: Id, text: &str, x: f64, y: f64) {
        unsafe {
            let label: Id = msg_send![class!(NSTextField), labelWithString: ns(text)];
            let white: Id = msg_send![class!(NSColor), whiteColor];
            let _: () = msg_send![label, setTextColor: white];
            let _: () = msg_send![label, setFrameOrigin: NSPoint::new(x, y)];
            let _: () = msg_send![label, setAutoresizingMask: 8usize];
            let _: () = msg_send![parent, addSubview: label];
        }
    }

    /// Hands AppKit's events out until `done`, or until the time is up.
    fn turn(ms: u64, done: impl Fn() -> bool) -> bool {
        let until = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < until {
            adopt();
            if done() {
                return true;
            }
            objc2::rc::autoreleasepool(|_| unsafe {
                let app: Id = msg_send![class!(NSApplication), sharedApplication];
                let wait: Id = msg_send![class!(NSDate), dateWithTimeIntervalSinceNow: 0.01f64];
                let event: Id = msg_send![app, nextEventMatchingMask: u64::MAX, untilDate: wait, inMode: ns("kCFRunLoopDefaultMode"), dequeue: Bool::YES];
                if event.is_null() {
                    return;
                }
                let kind: usize = msg_send![event, type];
                let from: Id = msg_send![event, window];
                let flags: usize = msg_send![event, modifierFlags];
                if from == HOST.get() {
                    if kind == 1 {
                        let at: NSPoint = msg_send![event, locationInWindow];
                        if at.x < SIDEBAR && at.y < 500.0 || menu_open() {
                            show_menu(!menu_open());
                        }
                    }
                    if kind == 10 && flags & (1 << 20) != 0 {
                        let code: u16 = msg_send![event, keyCode];
                        if code == 46 {
                            show_menu(!menu_open());
                            return;
                        }
                    }
                }
                let _: () = msg_send![app, sendEvent: event];
            });
        }
        done()
    }

    const PAGE_HTML: &str = r#"<!doctype html><html lang=en><title>ready</title>
<body style="font:16px system-ui;background:#fff;margin:40px">
<h1>Chrome page</h1><p>Click here, type, and press Command M for the menu.</p>
<input id=typed placeholder="Type here">
<form id=login action=/done method=post><p><input name=username id=user autocomplete=username value=sam>
<input type=password id=pass autocomplete=current-password><button id=go>Sign in</button></form>
<p><button id=full onclick="document.documentElement.requestFullscreen().then(()=>window.fs='in',e=>window.fs=String(e))">Full screen</button>
<a id=link href="/?link" target=_blank>Link</a>
<button id=popup onclick="window.onmessage=e=>{if(typeof e.data=='string')window.said=e.data};window.open('/?popup','signin','width=500,height=600')">Pop up</button>
<button id=share onclick="navigator.mediaDevices.getDisplayMedia({video:true}).then(()=>window.sh='shared',e=>window.sh=String(e))">Share screen</button>
<button id=ask onclick="window.geo='waiting';navigator.geolocation.getCurrentPosition(()=>window.geo='shared',e=>window.geo=e.message)">Location</button>"#;

    const FRENCH_HTML: &str = r#"<!doctype html><html lang=fr><meta charset=utf-8><title>bonjour</title>
<h1>Le jardin de ma grand-mère</h1><p>Chaque été, nous allions passer les vacances dans la maison de ma
grand-mère. Le matin, elle préparait du pain et du café, puis nous partions cueillir des légumes dans le
jardin. Il y avait des tomates, des haricots et de grandes fleurs jaunes qui suivaient le soleil.</p>
<p>Le soir, toute la famille se retrouvait autour de la table pour raconter les histoires de la journée.</p>"#;

    fn serve() -> String {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://localhost:{}/", server.local_addr().unwrap().port());
        std::thread::spawn(move || {
            for stream in server.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let mut seen = [0u8; 8192];
                    let read = stream.read(&mut seen).unwrap_or(0);
                    let page = if seen[..read].windows(5).any(|w| w == b"/done") {
                        "<!doctype html><title>signed in</title><h1>Signed in</h1>"
                    } else if seen[..read].windows(7).any(|w| w == b"/french") {
                        FRENCH_HTML
                    } else {
                        PAGE_HTML
                    };
                    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
                });
            }
        });
        address
    }

    /// Runs a script as if the person had just clicked, and reports through the title.
    fn script(code: &str) {
        script_in(ACTIVE.get(), code);
    }

    fn script_in(id: usize, code: &str) {
        let Some(host) = browser_of(id).and_then(|b| b.host()) else {
            return;
        };
        thread_local!(static CALL: Cell<i32> = const { Cell::new(1) });
        let call = CALL.get();
        CALL.set(call + 1);
        let message = serde_json::json!({"id": call, "method": "Runtime.evaluate",
            "params": {"expression": code, "userGesture": true}});
        host.send_dev_tools_message(Some(&serde_json::to_vec(&message).unwrap()));
    }

    fn ask(expression: &str) -> String {
        ask_in(ACTIVE.get(), expression)
    }

    fn ask_in(id: usize, expression: &str) -> String {
        heard(id, &format!("document.title='~'+({expression})"))
    }

    /// What the extension answers when the page in a tab passes it a question.
    fn extension(id: usize, question: &str, with: serde_json::Value) -> serde_json::Value {
        let message = serde_json::json!({"misty": question, "arg": with});
        let answer = heard(id, &format!("window.postMessage({message},'*')"));
        serde_json::from_str(&answer).unwrap_or(serde_json::Value::String(answer))
    }

    fn heard(id: usize, code: &str) -> String {
        script_in(id, code);
        turn(5000, || title_of(id).starts_with('~'));
        let answer = title_of(id).trim_start_matches('~').to_owned();
        script_in(id, "document.title='ready'");
        turn(1500, || title_of(id) == "ready");
        answer
    }

    /// Every window of this app on screen, front first.
    fn windows() -> Vec<(Id, String, NSRect)> {
        unsafe {
            let app: Id = msg_send![class!(NSApplication), sharedApplication];
            let list: Id = msg_send![app, orderedWindows];
            let all: Id = msg_send![app, windows];
            let mut found: Vec<(Id, String, NSRect)> = Vec::new();
            for list in [list, all] {
                let count: usize = msg_send![list, count];
                for i in 0..count {
                    let window: Id = msg_send![list, objectAtIndex: i];
                    let visible: Bool = msg_send![window, isVisible];
                    if !visible.as_bool() || found.iter().any(|(known, ..)| *known == window) {
                        continue;
                    }
                    let frame: NSRect = msg_send![window, frame];
                    let name = (*window).class().name().to_string_lossy().into_owned();
                    found.push((window, name, frame));
                }
            }
            found
        }
    }

    fn extra() -> Vec<String> {
        windows()
            .into_iter()
            .filter(|(id, ..)| *id != HOST.get() && !is_page(*id))
            .map(|(id, _, f)| unsafe {
                let title: Id = msg_send![id, accessibilityTitle];
                let title = if title.is_null() {
                    String::new()
                } else {
                    let text: *const std::ffi::c_char = msg_send![title, UTF8String];
                    std::ffi::CStr::from_ptr(text)
                        .to_string_lossy()
                        .into_owned()
                };
                format!(
                    "{title:?} {}x{} at {},{}",
                    f.size.width, f.size.height, f.origin.x, f.origin.y
                )
            })
            .collect()
    }

    fn key_window() -> &'static str {
        let app: Id = unsafe { msg_send![class!(NSApplication), sharedApplication] };
        let key: Id = unsafe { msg_send![app, keyWindow] };
        if key.is_null() {
            "none"
        } else if key == HOST.get() {
            "host"
        } else if key == page() {
            "page"
        } else {
            "other"
        }
    }

    fn press(window: Id, letter: &str, code: u16, flags: usize) {
        unsafe {
            let number: isize = msg_send![window, windowNumber];
            let app: Id = msg_send![class!(NSApplication), sharedApplication];
            for kind in [10usize, 11] {
                let event: Id = msg_send![class!(NSEvent), keyEventWithType: kind, location: NSPoint::new(0.0, 0.0), modifierFlags: flags, timestamp: 0.0f64, windowNumber: number, context: std::ptr::null_mut::<AnyObject>(), characters: ns(letter), charactersIgnoringModifiers: ns(letter), isARepeat: Bool::NO, keyCode: code];
                let _: () = msg_send![app, postEvent: event, atStart: Bool::NO];
            }
        }
        turn(300, || false);
    }

    fn click(window: Id, at: NSPoint) {
        unsafe {
            let number: isize = msg_send![window, windowNumber];
            let app: Id = msg_send![class!(NSApplication), sharedApplication];
            for kind in [1usize, 2] {
                let event: Id = msg_send![class!(NSEvent), mouseEventWithType: kind, location: at, modifierFlags: 0usize, timestamp: 0.0f64, windowNumber: number, context: std::ptr::null_mut::<AnyObject>(), eventNumber: 1isize, clickCount: 1isize, pressure: 1.0f32];
                let _: () = msg_send![app, postEvent: event, atStart: Bool::NO];
            }
        }
        turn(400, || false);
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGImageRelease(image: *const c_void);
    }
    extern "C" {
        fn dlsym(handle: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
    }

    /// A real click on a real element, the way a person lets a page act.
    fn click_on(id: &str) {
        let at = ask(&format!(
            "(r=>(r.x+r.width/2)+' '+(r.y+r.height/2))(document.getElementById('{id}').getBoundingClientRect())"
        ));
        let mut parts = at.split(' ').filter_map(|part| part.parse::<f64>().ok());
        let (Some(x), Some(y)) = (parts.next(), parts.next()) else {
            println!("     couldn't find {id}: {at:?}");
            return;
        };
        let frame: NSRect = unsafe { msg_send![page(), frame] };
        click(page(), NSPoint::new(x, frame.size.height - y));
    }

    /// Pictures this app's own windows, which macOS allows without the screen recording permission.
    fn shoot(name: &str) {
        let Ok(folder) = std::env::var("SHOTS") else {
            return;
        };
        type Capture = extern "C" fn(NSRect, u32, u32, u32) -> *const c_void;
        for (index, (window, ..)) in windows().into_iter().enumerate() {
            unsafe {
                let found = dlsym(-2isize as *mut c_void, c"CGWindowListCreateImage".as_ptr());
                if found.is_null() {
                    return;
                }
                let capture: Capture = std::mem::transmute(found);
                let number: isize = msg_send![window, windowNumber];
                let null = NSRect::new(
                    NSPoint::new(f64::INFINITY, f64::INFINITY),
                    NSSize::new(0.0, 0.0),
                );
                let image = capture(null, 1 << 3, number as u32, 1 | 1 << 4);
                if image.is_null() {
                    println!("     no picture of window {index}");
                    continue;
                }
                let picture: Id = msg_send![class!(NSBitmapImageRep), alloc];
                let picture: Id = msg_send![picture, initWithCGImage: image.cast::<cg::CGImage>()];
                let empty: Id = msg_send![class!(NSDictionary), dictionary];
                let data: Id =
                    msg_send![picture, representationUsingType: 4usize, properties: empty];
                let _: Bool = msg_send![data, writeToFile: ns(&format!("{folder}/{name}-{index}.png")), atomically: Bool::YES];
                let _: () = msg_send![picture, release];
                CGImageRelease(image);
            }
        }
    }

    fn say(check: &str, passed: bool, detail: impl std::fmt::Display) {
        println!("{} {check}: {detail}", if passed { "PASS" } else { "FAIL" });
    }

    fn order() -> Vec<&'static str> {
        windows()
            .iter()
            .filter_map(|(id, ..)| {
                (*id == HOST.get())
                    .then_some("host")
                    .or((*id == page()).then_some("page"))
            })
            .collect()
    }

    fn followed() -> bool {
        let have: NSRect = unsafe { msg_send![page(), frame] };
        close_to(have, page_frame())
    }

    /// One step on its own, to see what it leaves behind when the page closes.
    fn part(name: &str) {
        turn(1000, || false);
        match name {
            "menu" => {
                show_menu(true);
                turn(500, || false);
                show_menu(false);
            }
            "location" => {
                click_on("ask");
                turn(3000, || !extra().is_empty());
                turn(700, || false);
                for (window, ..) in windows() {
                    if window != HOST.get() && !is_page(window) {
                        press(window, "\u{1b}", 53, 0);
                    }
                }
            }
            "share" => {
                click_on("share");
                turn(3000, || !extra().is_empty());
                turn(1500, || false);
                for (window, ..) in windows() {
                    if window != HOST.get() && !is_page(window) {
                        press(window, "\u{1b}", 53, 0);
                    }
                }
            }
            "full" => {
                for _ in 0..2 {
                    unsafe {
                        let _: () =
                            msg_send![HOST.get(), toggleFullScreen: std::ptr::null::<AnyObject>()];
                    }
                    turn(2500, || false);
                }
            }
            "pagefull" => {
                click_on("full");
                turn(3500, || false);
                let frame: NSRect = unsafe { msg_send![page(), frame] };
                println!(
                    "window {}x{}, page {}",
                    frame.size.width,
                    frame.size.height,
                    ask("innerWidth+'x'+innerHeight+' '+!!document.fullscreenElement")
                );
                script("document.exitFullscreen()");
                turn(3500, || false);
                println!(
                    "in place {}, {:?}, steps {:?}",
                    followed(),
                    order(),
                    STEPS.with(|s| s.borrow().clone())
                );
            }
            _ => {}
        }
        turn(1000, || false);
        println!("{name}: windows left {:?}", extra());
    }

    fn check() {
        let host = HOST.get();
        turn(1200, || false);
        // macOS won't let an app push itself in front of one the person is using.
        if !turn(20_000, || key_window() != "none") {
            println!("Click the test window and run this again: it needs the keyboard.");
            return;
        }
        let style = host_of_page().is_some_and(|h| h.runtime_style() == RuntimeStyle::CHROME);
        say("chrome style", style, style);
        let frame = page_frame();
        let inner = ask("innerWidth+'x'+innerHeight");
        say(
            "no toolbar or tab strip",
            inner == format!("{}x{}", frame.size.width, frame.size.height),
            format!(
                "page is {inner}, its area is {}x{}",
                frame.size.width, frame.size.height
            ),
        );
        shoot("1-page");

        // The window server moves a child with its parent; only resizing needs our help.
        FOLLOWED.set(false);
        unsafe {
            let _: () = msg_send![host, setFrameOrigin: NSPoint::new(180.0, 160.0)];
        }
        turn(300, || false);
        say("moves by itself", followed(), followed());
        FOLLOWED.set(true);
        unsafe {
            let f = NSRect::new(NSPoint::new(120.0, 120.0), NSSize::new(1150.0, 720.0));
            let _: () = msg_send![host, setFrame: f, display: Bool::YES];
        }
        turn(600, || false);
        let frame = page_frame();
        let inner = ask("innerWidth+'x'+innerHeight");
        say(
            "resizes",
            followed() && inner == format!("{}x{}", frame.size.width, frame.size.height),
            &inner,
        );

        say(
            "page above",
            order() == ["page", "host"],
            format!("{:?}", order()),
        );
        show_menu(true);
        turn(500, || false);
        say(
            "menu above page",
            order() == ["host", "page"],
            format!("{:?}", order()),
        );
        say(
            "page stays visible",
            ask("document.visibilityState") == "visible",
            "",
        );
        shoot("2-menu");
        show_menu(false);
        turn(400, || false);
        say(
            "page back on top",
            order() == ["page", "host"],
            format!("{:?}", order()),
        );

        script("document.getElementById('typed').focus()");
        turn(300, || false);
        say(
            "page takes the keyboard",
            key_window() == "page",
            key_window(),
        );
        press(page(), "a", 0, 0);
        let typed = ask("document.getElementById('typed').value");
        say(
            "typing reaches the page",
            typed == "a",
            format!("{typed:?}"),
        );
        KEYS.with(|k| k.borrow_mut().clear());
        press(page(), "m", 46, 1 << 20);
        let seen = KEYS.with(|k| k.borrow().clone());
        say(
            "our shortcut works in the page",
            menu_open(),
            format!("keys seen {seen:?}"),
        );
        if menu_open() {
            say(
                "menu takes the keyboard",
                key_window() == "host",
                key_window(),
            );
            show_menu(false);
        }
        turn(300, || false);
        let before = windows().len();
        COMMANDS.with(|c| c.borrow_mut().clear());
        press(page(), "t", 17, 1 << 20);
        turn(500, || false);
        say(
            "Chrome's own new tab is held back",
            windows().len() == before,
            format!(
                "windows {before} to {}, commands {:?}",
                windows().len(),
                COMMANDS.with(|c| c.borrow().clone())
            ),
        );
        unsafe {
            let _: () = msg_send![host, makeKeyWindow];
        }
        turn(300, || false);
        say(
            "our window can take it back",
            key_window() == "host",
            key_window(),
        );
        let middle = {
            let f = page_frame();
            NSPoint::new(f.size.width / 2.0, f.size.height - 60.0)
        };
        click(page(), middle);
        say(
            "one click returns to the page",
            key_window() == "page",
            key_window(),
        );

        for name in [
            "IDC_SHOW_TRANSLATE",
            "IDC_MANAGE_PASSWORDS_FOR_PAGE",
            "IDC_FIND",
            "IDC_PRINT",
            "IDC_SAVE_PAGE",
            "IDC_SHOW_HISTORY",
            "IDC_SHOW_DOWNLOADS",
        ] {
            let id = command(name);
            let can = host_of_page().is_some_and(|h| h.can_execute_chrome_command(id) != 0);
            say(name, can, if can { "available" } else { "not available" });
        }

        let dismiss = || {
            for (window, ..) in windows() {
                if window != host && !is_page(window) {
                    press(window, "\u{1b}", 53, 0);
                }
            }
            turn(3000, || extra().is_empty());
        };
        let load = |address: String, wanted: &str| {
            browser_of(ACTIVE.get())
                .and_then(|b| b.main_frame())
                .unwrap()
                .load_url(Some(&CefString::from(address.as_str())));
            turn(4000, || title() == wanted);
            turn(800, || false);
        };
        let url = URL.with(|u| u.borrow().clone());

        click_on("ask");
        let mic = turn(6000, || !extra().is_empty());
        turn(600, || false);
        say("permission prompt", mic, format!("{:?}", extra()));
        shoot("3-permission");
        dismiss();
        println!(
            "     location answered {:?}, windows left {:?}",
            ask("window.geo"),
            extra()
        );

        load(url.clone(), "ready");
        click_on("share");
        let share = turn(6000, || !extra().is_empty());
        turn(1500, || false);
        say("screen share picker", share, format!("{:?}", extra()));
        shoot("4-share");
        dismiss();
        println!(
            "     share answered {:?}, windows left {:?}",
            ask("window.sh"),
            extra()
        );

        // Typed, not set: Chrome only offers to save what a person typed.
        load(url.clone(), "ready");
        click_on("pass");
        turn(300, || false);
        for (letter, code) in [
            ("h", 4u16),
            ("u", 32),
            ("n", 45),
            ("t", 17),
            ("e", 14),
            ("r", 15),
            ("2", 19),
        ] {
            press(page(), letter, code, 0);
        }
        println!(
            "     typed {} letters, windows {:?}",
            ask("document.getElementById('pass').value.length"),
            extra()
        );
        click_on("go");
        turn(3000, || title() == "signed in");
        let save = turn(6000, || !extra().is_empty());
        turn(800, || false);
        say("save password prompt", save, format!("{:?}", extra()));
        shoot("5-password");
        if let Some((prompt, ..)) = windows()
            .into_iter()
            .find(|(id, ..)| *id != host && !is_page(*id))
        {
            // Its Save button.
            click(prompt, NSPoint::new(378.0, 84.0));
            turn(3000, || extra().is_empty());
            println!("     after Save, windows {:?}", extra());
            dismiss();
        }
        load(url.clone(), "ready");
        let filled = ask("document.getElementById('pass').matches(':autofill')");
        say("password filled in next time", filled == "true", &filled);

        load(format!("{url}french"), "bonjour");
        let translate = turn(6000, || !extra().is_empty());
        let can = host_of_page()
            .is_some_and(|h| h.can_execute_chrome_command(command("IDC_SHOW_TRANSLATE")) != 0);
        let translate = translate && extra().iter().any(|name| name.contains("ranslate"));
        say(
            "translate offer",
            translate,
            format!("{:?}, command available {can}", extra()),
        );
        if can && !translate {
            if let Some(h) = host_of_page() {
                h.execute_chrome_command(
                    command("IDC_SHOW_TRANSLATE"),
                    WindowOpenDisposition::CURRENT_TAB,
                );
            }
            let shown = turn(4000, || !extra().is_empty());
            say("translate when asked", shown, format!("{:?}", extra()));
        }
        shoot("6-translate");
        dismiss();
        load(url, "ready");

        unsafe {
            let _: () = msg_send![host, toggleFullScreen: std::ptr::null::<AnyObject>()];
        }
        turn(2500, || false);
        let same: Bool = unsafe { msg_send![page(), isOnActiveSpace] };
        let visible: Bool = unsafe { msg_send![page(), isVisible] };
        say(
            "follows into full screen",
            same.as_bool() && visible.as_bool() && followed() && order() == ["page", "host"],
            format!(
                "on this space {}, in place {}, {:?}",
                same.as_bool(),
                followed(),
                order()
            ),
        );
        shoot("7-full-screen");
        unsafe {
            let _: () = msg_send![host, toggleFullScreen: std::ptr::null::<AnyObject>()];
        }
        turn(2500, || false);
        say(
            "and back out",
            followed() && order() == ["page", "host"],
            format!("{:?}", order()),
        );

        FULL.with(|f| f.borrow_mut().clear());
        click_on("full");
        turn(3500, || false);
        let frame: NSRect = unsafe { msg_send![page(), frame] };
        let screen: NSRect = unsafe {
            let screen: Id = msg_send![page(), screen];
            msg_send![screen, frame]
        };
        let inner = ask("innerWidth+'x'+innerHeight");
        say(
            "a page's own full screen",
            frame.size.width == screen.size.width
                && inner.starts_with(&format!("{}x", screen.size.width)),
            format!(
                "window {}x{}, page {inner}",
                frame.size.width, frame.size.height
            ),
        );
        shoot("8-page-full-screen");
        script("document.exitFullscreen()");
        turn(3500, || false);
        say(
            "page returns to its place",
            followed() && order() == ["page", "host"],
            format!("{:?}", order()),
        );
    }

    fn ready(id: usize) -> bool {
        let loaded = turn(8000, || title_of(id) == "ready");
        turn(200, || false);
        loaded
    }

    fn tabs() -> Vec<usize> {
        TABS.with(|tabs| tabs.borrow().keys().copied().collect())
    }

    fn on_screen() -> usize {
        windows().iter().filter(|(id, ..)| is_page(*id)).count()
    }

    fn check_tabs() {
        let url = URL.with(|u| u.borrow().clone());
        let a = ACTIVE.get();
        script_in(a, "window.ticks=0;setInterval(()=>window.ticks++,100);document.getElementById('typed').value='kept'");
        let b = open_page(&format!("{url}?b"));
        let c = open_page(&format!("{url}?c"));
        let loaded = ready(b) && ready(c);
        say(
            "pages load before they are shown",
            loaded && on_screen() == 1,
            format!("{} on screen", on_screen()),
        );
        show(b);
        turn(500, || false);
        say(
            "only the open tab is on screen",
            on_screen() == 1 && order() == ["page", "host"],
            format!("{:?}", order()),
        );
        say(
            "the hidden tab knows",
            ask_in(a, "document.visibilityState") == "hidden"
                && ask_in(b, "document.visibilityState") == "visible",
            "",
        );
        let before: f64 = ask_in(a, "window.ticks").parse().unwrap_or(0.0);
        turn(2500, || false);
        let after: f64 = ask_in(a, "window.ticks").parse().unwrap_or(0.0);
        say(
            "a hidden tab keeps running",
            after > before,
            format!("{before} to {after} ticks"),
        );

        unsafe {
            let f = NSRect::new(NSPoint::new(120.0, 120.0), NSSize::new(1080.0, 700.0));
            let _: () = msg_send![HOST.get(), setFrame: f, display: Bool::YES];
        }
        turn(300, || false);
        show(a);
        turn(500, || false);
        let want = page_frame().size;
        let inner = ask("innerWidth+'x'+innerHeight");
        say(
            "a tab resized while hidden fits when shown",
            inner == format!("{}x{}", want.width, want.height),
            &inner,
        );
        say(
            "and keeps what was typed",
            ask("document.getElementById('typed').value") == "kept",
            "",
        );
        let mut slowest = Duration::ZERO;
        let mut held = true;
        for step in 0..30 {
            let start = Instant::now();
            show([a, b, c][step % 3]);
            slowest = slowest.max(start.elapsed());
            turn(60, || false);
            held &= followed() && on_screen() == 1;
        }
        say("switches 30 times", held, format!("slowest {slowest:?}"));

        show(b);
        turn(300, || false);
        press(page(), "x", 7, 0);
        show(c);
        turn(300, || false);
        script("document.getElementById('typed').focus()");
        press(page(), "c", 8, 0);
        let typed = ask_in(c, "document.getElementById('typed').value+' '+document.activeElement.id+' '+document.hasFocus()");
        say(
            "the keyboard follows the open tab",
            typed == "c typed true",
            format!("{typed}, {}", key_window()),
        );
        show_menu(true);
        turn(300, || false);
        say(
            "menu above, with several tabs",
            order() == ["host", "page"],
            format!("{:?}", order()),
        );
        show_menu(false);
        turn(300, || false);

        let count = tabs().len();
        click_on("link");
        turn(5000, || tabs().len() > count);
        let link = *tabs().last().unwrap();
        let opened = link != c && ready(link);
        say(
            "a link opens as our tab",
            opened && on_screen() == 1,
            format!(
                "{:?}, {} on screen",
                POPUPS.with(|p| p.borrow().last().cloned()),
                on_screen()
            ),
        );
        show(c);
        turn(300, || false);
        let count = tabs().len();
        click_on("popup");
        turn(5000, || tabs().len() > count);
        let popup = *tabs().last().unwrap();
        let opened = popup != link && ready(popup);
        say(
            "a sign-in window opens as our tab",
            opened,
            format!("{:?}", POPUPS.with(|p| p.borrow().last().cloned())),
        );
        show(popup);
        turn(300, || false);
        say(
            "and fits the page area",
            followed(),
            ask("innerWidth+'x'+innerHeight"),
        );
        script_in(popup, "window.opener.postMessage('signed in','*')");
        turn(500, || false);
        say(
            "and can answer its opener",
            ask_in(c, "window.said") == "signed in",
            "",
        );
        show(c);
        script_in(popup, "window.close()");
        let closed = turn(5000, || !tabs().contains(&popup));
        say("and closes itself", closed, format!("{:?}", tabs()));
        say("a link's tab closes", close_tab(link), "");

        let closed = close_tab(b);
        say(
            "a middle tab closes",
            closed && ask_in(a, "'fine'") == "fine" && ask_in(c, "'fine'") == "fine",
            format!("{:?}", tabs()),
        );
        let mut more = Vec::new();
        for n in 0..8 {
            more.push(open_page(&format!("{url}?{n}")));
        }
        let all = more.iter().all(|id| ready(*id));
        say(
            "ten tabs load",
            all && tabs().len() == 10,
            format!("{:?}", tabs()),
        );
        show(more[3]);
        unsafe {
            let _: () = msg_send![HOST.get(), toggleFullScreen: std::ptr::null::<AnyObject>()];
        }
        turn(2500, || false);
        show(more[4]);
        turn(700, || false);
        say(
            "switches in full screen",
            followed() && on_screen() == 1 && order() == ["page", "host"],
            format!("{:?}, page {}", order(), ask("innerWidth+'x'+innerHeight")),
        );
        unsafe {
            let _: () = msg_send![HOST.get(), toggleFullScreen: std::ptr::null::<AnyObject>()];
        }
        turn(2500, || false);
        show(a);
        let mut closed = true;
        for id in more {
            closed &= close_tab(id);
        }
        closed &= close_tab(c);
        say(
            "they all close",
            closed && tabs() == [a],
            format!("{:?}", tabs()),
        );
        turn(500, || false);
    }

    fn check_extension() {
        use serde_json::{json, Value};
        let url = URL.with(|u| u.borrow().clone());
        let a = ACTIVE.get();
        let none = Value::Null;
        let mark = {
            turn(500, || false);
            ask_in(a, "document.documentElement.dataset.extension")
        };
        say("content script runs", mark == "here", &mark);
        say("storage", extension(a, "store", none.clone()) == 7, "");
        let blocked = {
            script_in(a, "window.b='waiting';fetch('/blocked').then(()=>window.b='loaded',()=>window.b='blocked')");
            turn(700, || false);
            ask_in(a, "window.b")
        };
        say("blocks a request", blocked == "blocked", &blocked);
        say(
            "runs a script in the page",
            extension(a, "inject", none.clone())
                .as_str()
                .is_some_and(|h| h.starts_with("localhost")),
            "",
        );
        let b = open_page(&format!("{url}?b"));
        let c = open_page(&format!("{url}?c"));
        ready(b);
        ready(c);
        show(b);
        turn(500, || false);
        let all = extension(b, "all", none.clone());
        say(
            "sees every tab",
            all.as_array().is_some_and(|t| t.len() == 3),
            &all,
        );
        let mine = |answer: &Value, end: &str| {
            answer.as_array().is_some_and(|t| {
                t.len() == 1 && t[0]["url"].as_str().is_some_and(|u| u.ends_with(end))
            })
        };
        let front = extension(b, "front", none.clone());
        say("knows the open tab", mine(&front, "?b"), &front);
        show(c);
        turn(500, || false);
        let front = extension(c, "front", none.clone());
        say("and follows a switch", mine(&front, "?c"), &front);
        println!(
            "     background's current window: {}",
            extension(c, "current", none.clone())
        );
        println!("     windows: {}", extension(c, "windows", none.clone()));
        println!("     events: {}", extension(c, "events", none.clone()));
        let size = extension(c, "capture", none.clone());
        say(
            "pictures the open tab",
            size.as_u64().is_some_and(|n| n > 5000),
            &size,
        );
        say("badge", extension(c, "badge", none.clone()) == "3", "");

        // With no toolbar, is there any way to open its popup?
        let opened = extension(c, "popup", none.clone());
        let shown = turn(3000, || !extra().is_empty());
        println!("     openPopup says {opened}, windows {:?}", extra());
        say("popup opens by itself", shown, extra().join(", "));
        shoot("9-extension-popup");
        for (window, ..) in windows() {
            if window != HOST.get() && !is_page(window) {
                press(window, "\u{1b}", 53, 0);
            }
        }
        turn(2000, || extra().is_empty());
        click_on("typed");
        press(page(), "y", 16, 1 << 20 | 1 << 17);
        let shown = turn(3000, || !extra().is_empty());
        turn(1500, || false);
        say("popup opens by its shortcut", shown, extra().join(", "));
        shoot("11-popup-by-shortcut");
        println!(
            "     the popup saw {}",
            extension(c, "popupSaw", none.clone())
        );
        for (window, ..) in windows() {
            if window != HOST.get() && !is_page(window) {
                press(window, "\u{1b}", 53, 0);
            }
        }
        turn(2000, || extra().is_empty());

        let id_of = |answer: &Value| answer["id"].clone();
        let me = id_of(&extension(b, "me", none.clone()));
        let answer = extension(c, "activate", me.clone());
        turn(700, || false);
        println!(
            "     activate says {answer}; on screen {}, open tab is still {}",
            on_screen(),
            ACTIVE.get()
        );
        let window = extension(b, "me", none.clone())["windowId"].clone();
        let answer = extension(c, "focus", window);
        turn(700, || false);
        say(
            "an extension can switch tabs",
            ACTIVE.get() == b && on_screen() == 1,
            format!("{answer}, on screen {}, key {}", on_screen(), key_window()),
        );
        show(c);
        turn(400, || false);

        let count = tabs().len();
        let made = extension(c, "create", json!(format!("{url}?made")));
        turn(3000, || tabs().len() > count);
        turn(1500, || false);
        say(
            "a tab it opens becomes ours",
            tabs().len() == count + 1,
            format!(
                "{made}, ours {:?}, last {:?}, on screen {}",
                tabs(),
                POPUPS.with(|p| p.borrow().last().cloned()),
                on_screen()
            ),
        );
        println!("     the page here is now {}", ask_in(c, "location.search"));
        println!("     every tab: {}", extension(b, "all", none.clone()));
        say(
            "the stray window is gone",
            STRAYS.with(|s| s.borrow().0) == 0,
            STRAYS.with(|s| s.borrow().0),
        );
        println!(
            "     on screen {}, open tab {}",
            on_screen(),
            ask("location.search")
        );
        shoot("10-extension-tab");
        let count = tabs().len();
        let options = extension(c, "options", none.clone());
        turn(3000, || tabs().len() > count);
        turn(1200, || false);
        let here = ask("location.href");
        say(
            "its settings page opens as our tab",
            tabs().len() == count + 1 && here.ends_with("options.html"),
            format!("{options}, {here}"),
        );
        let before = (tabs().len(), extra().len());
        let small = extension(c, "small", json!(format!("{url}?small")));
        turn(2000, || false);
        say(
            "a small window it opens stays one",
            tabs().len() == before.0 && extra().len() == before.1 + 1,
            format!("{small}, {:?}", extra()),
        );
        shoot("12-small-window");
        let gone = extension(b, "remove", me);
        let closed = turn(5000, || !tabs().contains(&b));
        say(
            "a tab it closes goes away",
            closed,
            format!("{gone}, {:?}", tabs()),
        );
        for id in tabs() {
            if id != a {
                say("closes", close_tab(id), id);
            }
        }
        show(a);
        turn(500, || false);
    }

    thread_local!(static URL: RefCell<String> = const { RefCell::new(String::new()) });

    fn next_id() -> usize {
        let id = NEXT.get();
        NEXT.set(id + 1);
        id
    }

    /// Opens a page out of sight. `show` puts it on screen.
    fn open_page(url: &str) -> usize {
        let id = next_id();
        TABS.with(|tabs| tabs.borrow_mut().insert(id, Tab::default()));
        let mut client = PageClient::new(id);
        let mut view = PageView::new(id);
        let mut context = CONTEXT.with(|c| c.borrow().clone());
        let page = browser_view_create(
            Some(&mut client),
            Some(&CefString::from(url)),
            Some(&BrowserSettings::default()),
            None,
            context.as_mut(),
            Some(&mut view),
        )
        .expect("Chrome didn't make the page");
        place(id, page);
        id
    }

    /// Gives a page its window, in the page area and not shown yet.
    fn place(id: usize, page: BrowserView) {
        TABS.with(|tabs| {
            tabs.borrow_mut().entry(id).or_default();
        });
        let area = page_frame().size;
        let bounds = Rect {
            x: 420,
            y: 140,
            width: area.width as i32,
            height: area.height as i32,
        };
        let mut delegate = PageWindow::new(id, RefCell::new(Some(page)), bounds);
        let window =
            window_create_top_level(Some(&mut delegate)).expect("Chrome didn't make a window");
        unsafe {
            let view = window.window_handle().cast::<AnyObject>();
            let page: Id = msg_send![view, window];
            tab(id, |t| t.page = page);
            let _: () = msg_send![page, setHasShadow: Bool::NO];
            // Joins the host in full screen instead of getting a space of its own.
            let _: () = msg_send![page, setCollectionBehavior: 1usize << 8];
            let _: () = msg_send![page, setFrame: page_frame(), display: Bool::NO];
        }
    }

    /// Switches to a tab: the new page goes on top first, then the old one leaves.
    fn show(id: usize) {
        SWITCHING.set(true);
        switch_to(id);
        SWITCHING.set(false);
    }

    fn switch_to(id: usize) {
        let old = ACTIVE.get();
        ACTIVE.set(id);
        let next = page();
        if next.is_null() {
            return;
        }
        follow();
        if let Some(window) = window_of(id) {
            window.show();
        }
        unsafe {
            let _: () = msg_send![HOST.get(), addChildWindow: next, ordered: ABOVE];
            let _: () = msg_send![next, makeKeyAndOrderFront: std::ptr::null::<AnyObject>()];
        }
        if old != id && !page_of(old).is_null() {
            unsafe {
                let _: () = msg_send![HOST.get(), removeChildWindow: page_of(old)];
            }
            if let Some(window) = window_of(old) {
                window.hide();
            }
        }
    }

    fn close_tab(id: usize) -> bool {
        if !page_of(id).is_null() {
            unsafe {
                let _: () = msg_send![HOST.get(), removeChildWindow: page_of(id)];
            }
        }
        if let Some(window) = window_of(id) {
            window.close();
        }
        let gone = || TABS.with(|tabs| !tabs.borrow().contains_key(&id));
        let closed = turn(5000, gone);
        if !closed {
            println!(
                "     tab {id} is still there: page {}, window {}, others {:?}",
                browser_of(id).is_some(),
                window_of(id).is_some(),
                extra()
            );
        }
        closed
    }

    fn close_page() -> bool {
        close_tab(ACTIVE.get())
    }

    pub fn run() {
        let temp = tempfile::Builder::new()
            .prefix("misty-cef-test-")
            .tempdir()
            .unwrap();
        let root = temp.path().canonicalize().unwrap();
        let manager = Arc::new(CefBrowserManager::new(CefRuntimeConfig::desktop(root)));
        CefBrowserManager::install_global(manager.clone());
        let checking = std::env::args().any(|arg| arg == "--check");
        unsafe {
            let app: Id = msg_send![class!(NSApplication), sharedApplication];
            let _: Bool = msg_send![app, setActivationPolicy: 0isize];
        }
        let added = std::env::var("EXTENSION")
            .ok()
            .filter(|folder| !folder.is_empty());
        if let Some(folder) = &added {
            let extension = manager
                .extensions
                .install_unpacked("person", std::path::Path::new(folder))
                .expect("the test extension didn't install");
            manager.extensions.set_owner("person").unwrap();
            manager
                .extensions
                .set_enabled("person", &extension.id, true)
                .unwrap();
        }
        misty_cef::app::watch_stray_windows(|| StrayClient::new());
        assert!(
            manager.initialize_smoke_test().unwrap(),
            "Chromium isn't in this bundle"
        );
        misty_cef::macos_app::start_pump_timer();

        unsafe {
            let app: Id = msg_send![class!(NSApplication), sharedApplication];
            let _: () = msg_send![app, finishLaunching];
            let rect = NSRect::new(NSPoint::new(140.0, 140.0), NSSize::new(1200.0, 760.0));
            let host: Id = msg_send![class!(NSWindow), alloc];
            let host: Id = msg_send![host, initWithContentRect: rect, styleMask: 15usize, backing: 2usize, defer: Bool::NO];
            let _: () = msg_send![host, setReleasedWhenClosed: Bool::NO];
            let _: () = msg_send![host, setTitle: ns("Chrome window test")];
            let _: () = msg_send![host, setOpaque: Bool::NO];
            let clear: Id = msg_send![class!(NSColor), clearColor];
            let _: () = msg_send![host, setBackgroundColor: clear];
            let _: () = msg_send![host, setIgnoresMouseEvents: Bool::NO];
            let _: () = msg_send![host, setCollectionBehavior: 1usize << 7];
            let content: Id = msg_send![host, contentView];
            let size: NSRect = msg_send![content, bounds];
            let side = colored(
                content,
                NSRect::new(
                    NSPoint::new(0.0, 0.0),
                    NSSize::new(SIDEBAR, size.size.height),
                ),
                [0.06, 0.06, 0.07],
                16,
            );
            label(side, "Our own sidebar", 20.0, size.size.height - 40.0);
            label(
                side,
                "Click here, or Command M: menu",
                20.0,
                size.size.height - 70.0,
            );
            let menu = colored(
                content,
                NSRect::new(
                    NSPoint::new(200.0, size.size.height - 420.0),
                    NSSize::new(360.0, 300.0),
                ),
                [0.13, 0.13, 0.16],
                8,
            );
            label(menu, "Our menu, above the Chrome page", 20.0, 260.0);
            let _: () = msg_send![menu, setHidden: Bool::YES];
            HOST.set(host);
            MENU.set(menu);
            let _: () = msg_send![host, makeKeyAndOrderFront: std::ptr::null::<AnyObject>()];
            let _: () = msg_send![app, activateIgnoringOtherApps: Bool::YES];
            let timer = CFRunLoopTimerCreate(
                std::ptr::null(),
                CFAbsoluteTimeGetCurrent(),
                1.0 / 120.0,
                0,
                0,
                tick,
                std::ptr::null_mut(),
            );
            CFRunLoopAddTimer(CFRunLoopGetMain(), timer, kCFRunLoopCommonModes);
        }

        if added.is_some() {
            let person = manager
                .profiles
                .ensure_profile("person", None, false)
                .unwrap();
            let settings = manager.profiles.cef_request_context_settings(&person);
            let mut handler = Profile::new();
            let context = request_context_create_context(Some(&settings), Some(&mut handler));
            CONTEXT.with(|c| *c.borrow_mut() = context);
            // Chrome makes no page in a profile that is still opening.
            assert!(turn(10_000, || OPENED.get()), "the profile didn't open");
        }
        let url = serve();
        URL.with(|u| *u.borrow_mut() = url.clone());
        show(open_page(&url));
        turn(6000, || title() == "ready");

        let only = std::env::args().find_map(|arg| arg.strip_prefix("--only=").map(str::to_owned));
        if let Some(only) = only.filter(|_| checking) {
            match only.as_str() {
                "tabs" => check_tabs(),
                "extension" => check_extension(),
                _ => part(&only),
            }
        } else if checking {
            check();
        } else {
            while unsafe {
                let visible: Bool = msg_send![HOST.get(), isVisible];
                let small: Bool = msg_send![HOST.get(), isMiniaturized];
                visible.as_bool() || small.as_bool()
            } {
                turn(250, || false);
            }
        }

        if checking {
            let closed = close_page();
            say("last page closes", closed, closed);
            turn(3000, || false);
            say(
                "our window outlives it",
                order() == ["host"],
                format!("{:?}", order()),
            );
            show(open_page(&url));
            let again = turn(6000, || title() == "ready");
            say(
                "another page opens",
                again && followed(),
                format!("{:?}", order()),
            );
        }
        if !checking {
            for id in tabs() {
                close_tab(id);
            }
        }
        let closed = close_page();
        if checking {
            say("closes for quitting", closed, closed);
        }
        turn(1500, || false);
        println!("     shutting down");
        CONTEXT.with(|c| c.borrow_mut().take());
        manager.shutdown();
        println!("PASS quits without a crash: true");
    }
}
