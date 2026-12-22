#![allow(unexpected_cfgs)]
use objc::{
    class, msg_send,
    runtime::Object,
    sel, sel_impl,
};
use std::{
    collections::HashMap

,
    sync::{Mutex, OnceLock},
};
use tauri::{AppHandle, Webview};

struct Target {
    app: AppHandle,
    id: String,
    view: usize,
    last: String,
}

fn targets() -> &'static Mutex<HashMap<usize, Target>> {
    static TARGETS: OnceLock<Mutex<HashMap<usize, Target>>> = OnceLock::new();
    TARGETS.get_or_init(Mutex::default)
}

pub(in crate::browser) fn remove(webview: &Webview, id: &str) {
    let id = id.to_owned();
    let _ = webview.with_webview(move |native| unsafe {
        let view = native.inner() as *mut Object;
        let observers: Vec<usize> = targets()
            .lock()
            .map(|targets| {
                targets
                    .iter()
                    .filter(|(_, target)| target.id == id && target.view == view as usize)
                    .map(|(observer, _)| *observer)
                    .collect()
            })
            .unwrap_or_default();
        for observer in observers {
            let key: *mut Object =
                msg_send![class!(NSString), stringWithUTF8String: c"URL".as_ptr()];
            let observer_object = observer as *mut Object;
            let _: () = msg_send![view, removeObserver: observer_object forKeyPath: key];
            if let Ok(mut targets) = targets().lock() {
                targets.remove(&observer);
            }
            let _: () = msg_send![observer_object, release];
        }
    });
}
