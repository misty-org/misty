//! Manual macOS smoke test. Run as misty-desktop in an isolated copy of the
//! bundled app to give the sandboxed helpers their expected paths.
#[cfg(not(all(debug_assertions, target_os = "macos")))]
fn main() {}

#[cfg(all(debug_assertions, target_os = "macos"))]
fn main() {
    use misty_cef::{
        live,
        tab::{TabBounds, TabCreateSpec},
        CefBrowserManager, CefRuntimeConfig,
    };
    use objc2::{
        class, msg_send,
        runtime::{AnyObject, Bool},
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };
    let temp = tempfile::Builder::new()
        .prefix("misty-cef-test-")
        .tempdir()
        .unwrap();
    let manager = Arc::new(CefBrowserManager::new(CefRuntimeConfig::desktop(
        temp.path().canonicalize().unwrap(),
    )));
    CefBrowserManager::install_global(manager.clone());
    let _pool: *mut AnyObject = unsafe { msg_send![class!(NSAutoreleasePool), new] };
    let app: *mut AnyObject = unsafe { msg_send![class!(NSApplication), sharedApplication] };
    let src = temp.path().join("dummy");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("manifest.json"), br#"{"manifest_version":3,"name":"Toolbar Test","version":"1","action":{},"background":{"service_worker":"action.js"}}"#).unwrap();
    std::fs::write(
        src.join("action.js"),
        "chrome.action.onClicked.addListener(()=>chrome.tabs.create({url:'ok.html'}))",
    )
    .unwrap();
    std::fs::write(src.join("ok.html"), "<title>Loaded</title>").unwrap();
    let ext = manager
        .extensions
        .install_unpacked("toolbar", &src)
        .unwrap();
    manager.extensions.set_owner("toolbar").unwrap();
    manager
        .extensions
        .set_enabled("toolbar", &ext.id, true)
        .unwrap();
    assert!(manager.initialize_smoke_test().unwrap());
    let (window, parent) = unsafe {
        let _: () = msg_send![app, finishLaunching];
        let win: *mut AnyObject = msg_send![class!(NSWindow), alloc];
        let rect = NSRect::new(NSPoint::new(0., 0.), NSSize::new(900., 600.));
        let win: *mut AnyObject = msg_send![win, initWithContentRect:rect, styleMask:3usize, backing:2usize, defer:Bool::NO];
        let _: () = msg_send![win, setReleasedWhenClosed:Bool::NO];
        let parent: *mut AnyObject = msg_send![win, contentView];
        (win, parent)
    };
    let pump = |ms| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            objc2::rc::autoreleasepool(|_| manager.pump_message_loop());
            std::thread::sleep(Duration::from_millis(6));
        }
    };
    let bounds = TabBounds {
        x: 20.,
        y: 20.,
        width: 750.,
        height: 500.,
    };
    let create = |id: &str| {
        let spec = TabCreateSpec {
            id: id.into(),
            url: "about:blank".into(),
            bounds,
            profile_id: "private-test".into(),
            scope_id: id.into(),
            headless: true,
            is_agent_tab: false,
            start_script: String::new(),
        };
        assert!(live::create_child_browser_on_ui_thread(
            manager.clone(),
            parent.cast(),
            spec,
            temp.path().canonicalize().unwrap()
        )
        .unwrap());
    };
    let count = || {
        objc2::rc::autoreleasepool(|_| unsafe {
            let subviews: *mut AnyObject = msg_send![parent, subviews];
            let n: usize = msg_send![subviews, count];
            let shown = (0..n)
                .filter(|i| {
                    let v: *mut AnyObject = msg_send![subviews,objectAtIndex:*i];
                    let hidden: Bool = msg_send![v, isHidden];
                    !hidden.as_bool()
                })
                .count();
            (n, shown)
        })
    };
    objc2::rc::autoreleasepool(|_| {
        create("page-a");
        create("page-b");
        create("page-c");
        assert!(live::close_on_ui_thread("page-c"));
        assert!(live::reconcile_bounds_on_ui_thread("page-a", bounds, true));
        pump(1500);
        eprintln!(
            "after creation {:?}, tabs {}",
            count(),
            manager.tabs.list().len()
        );
        assert_eq!(count(), (2, 1));
        assert!(manager.tabs.get("page-c").is_none());
        let first = live::identifier_on_ui_thread("page-a").unwrap();
        // Use a sibling as the Tauri renderer. Opening a menu should only
        // change the order, never hide, replace or tear down the page.
        let renderer: *mut AnyObject = unsafe {
            let view: *mut AnyObject = msg_send![class!(NSView), new];
            let _: () = msg_send![parent, addSubview: view];
            view
        };
        for below in [true, false, true, false] {
            live::stack_on_ui_thread(renderer as usize, below);
            pump(50);
            assert_eq!(count(), (3, 2));
            assert_eq!(live::identifier_on_ui_thread("page-a"), Some(first));
            unsafe {
                let siblings: *mut AnyObject = msg_send![parent, subviews];
                let main: usize = msg_send![siblings, indexOfObject: renderer];
                let page = (0..3usize)
                    .find(|&i| {
                        let v: *mut AnyObject = msg_send![siblings, objectAtIndex: i];
                        let hidden: Bool = msg_send![v, isHidden];
                        v != renderer && !hidden.as_bool()
                    })
                    .unwrap();
                assert_eq!(page < main, below);
            }
        }
        unsafe {
            let _: () = msg_send![renderer, removeFromSuperview];
            let _: () = msg_send![renderer, release];
        }
        for _ in 0..10 {
            for id in ["page-b", "page-a"] {
                assert!(live::reconcile_bounds_on_ui_thread(id, bounds, true));
                pump(20);
                assert_eq!(count(), (2, 1));
            }
        }
        assert_eq!(live::identifier_on_ui_thread("page-a"), Some(first));
        assert!(live::close_on_ui_thread("page-a"));
        assert!(live::close_on_ui_thread("page-b"));
    });
    pump(700);
    eprintln!(
        "after close {:?}, tabs {}",
        count(),
        manager.tabs.list().len()
    );
    assert_eq!(count(), (0, 0));
    assert_eq!(manager.tabs.list().len(), 0);
    let content: *mut AnyObject = unsafe { msg_send![window, contentView] };
    assert_eq!(parent, content);
    {
        use cef::*;
        manager
            .profiles
            .ensure_profile("toolbar", None, false)
            .unwrap();
        misty_cef::toolbar::open_on_ui_thread(manager.clone(), "toolbar").unwrap();
        pump(1000);
        let browser = (1..20)
            .find_map(browser_host_get_browser_by_identifier)
            .unwrap();
        let host = browser.host().unwrap();
        assert!(host.runtime_style() == RuntimeStyle::CHROME);
        misty_cef::toolbar::open_on_ui_thread(manager.clone(), "toolbar").unwrap();
        browser
            .main_frame()
            .unwrap()
            .load_url(Some(&CefString::from(
                format!("chrome-extension://{}/ok.html", ext.id).as_str(),
            )));
        pump(1400);

        eprintln!(
            "chrome style {} url {} valid {}",
            host.runtime_style() == RuntimeStyle::CHROME,
            CefString::from(&browser.main_frame().unwrap().url()),
            browser.is_valid()
        );
        let nav = host.visible_navigation_entry().unwrap();
        eprintln!(
            "title {} status {}",
            CefString::from(&nav.title()),
            nav.http_status_code()
        );
        assert_eq!(nav.http_status_code(), 200);
        assert_eq!(CefString::from(&nav.title()).to_string(), "Loaded");
        drop(nav);
        host.close_browser(1);
        drop(host);

        for _ in 0..50 {
            unsafe {
                let run: *mut AnyObject = msg_send![class!(NSRunLoop), currentRunLoop];
                let until: *mut AnyObject =
                    msg_send![class!(NSDate),dateWithTimeIntervalSinceNow:0.01f64];
                let _: () = msg_send![run,runUntilDate:until];
            }
            pump(20);
            if browser.is_valid() == 0 {
                break;
            }
        }
        assert_eq!(browser.is_valid(), 0);
    }
    manager.shutdown();
    eprintln!("PASS");
}
