//! Chrome owns toolbar actions and dispatches their user gesture. An Alloy
//! child has no toolbar. Use a top-level Chrome browser in the same profile.
use crate::{handlers::MistyRequestHandler, CefBrowserManager};
use cef::*;
use std::{cell::RefCell, collections::HashMap, sync::Arc};

thread_local! {
    // Never retain a CEF object across callbacks or shutdown.
    static WINDOWS: RefCell<HashMap<String, Option<i32>>> = RefCell::new(HashMap::new());
}

wrap_life_span_handler! {
    struct ToolbarLife {
        profile: String,
    }
    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            WINDOWS.with(|windows| {
                if let Some(entry @ None) = windows.borrow_mut().get_mut(&self.profile) {
                    *entry = browser.map(|b| b.identifier());
                }
            });
        }
        fn on_before_close(&self, browser: Option<&mut Browser>) {
            WINDOWS.with(|windows| {
                let mut windows = windows.borrow_mut();
                if windows.get(&self.profile).copied() == Some(browser.map(|b| b.identifier())) {
                    windows.remove(&self.profile);
                }
            });
        }
    }
}

wrap_client! {
    struct ToolbarClient {
        profile: String,
        manager: Arc<CefBrowserManager>,
    }
    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(ToolbarLife::new(self.profile.clone()))
        }
        fn request_handler(&self) -> Option<RequestHandler> {
            Some(MistyRequestHandler::new(
                format!("toolbar-{}", self.profile), false, self.manager.clone(),
            ))
        }
    }
}

pub fn open_on_ui_thread(manager: Arc<CefBrowserManager>, profile: &str) -> Result<(), String> {
    if !manager.is_initialized() || crate::profile::in_memory(profile) {
        return Err("The personal Browser is unavailable.".into());
    }
    let info = manager
        .profiles
        .get(profile)
        .filter(|p| !p.incognito)
        .ok_or("Open a personal Browser tab first.")?;
    let current = WINDOWS.with(|windows| windows.borrow().get(profile).copied());
    if let Some(id) = current {
        let Some(id) = id else { return Ok(()) };
        if let Some(host) = browser_host_get_browser_by_identifier(id).and_then(|b| b.host()) {
            #[cfg(target_os = "macos")]
            unsafe {
                use objc2::{msg_send, runtime::AnyObject};
                let view = host.window_handle().cast::<AnyObject>();
                if !view.is_null() {
                    let window: *mut AnyObject = msg_send![view, window];
                    if !window.is_null() {
                        let _: () =
                            msg_send![window, makeKeyAndOrderFront: std::ptr::null::<AnyObject>()];
                    }
                }
            }
            host.set_focus(1);
            return Ok(());
        }
    }
    let mut context =
        crate::live::context_of(&manager, &info).ok_or("Cannot open this profile.")?;
    let mut client = ToolbarClient::new(profile.to_owned(), manager);
    let window = WindowInfo {
        runtime_style: RuntimeStyle::CHROME,
        bounds: Rect {
            x: 100,
            y: 100,
            width: 960,
            height: 680,
        },
        ..Default::default()
    };
    WINDOWS.with(|windows| windows.borrow_mut().insert(profile.to_owned(), None));
    // No copy of the person's active URL, credentials or page contents.
    if browser_host_create_browser(
        Some(&window),
        Some(&mut client),
        Some(&CefString::from("about:blank")),
        Some(&BrowserSettings::default()),
        None,
        Some(&mut context),
    ) != 1
    {
        WINDOWS.with(|windows| windows.borrow_mut().remove(profile));
        return Err("Couldn't open the Chromium toolbar.".into());
    }
    Ok(())
}
