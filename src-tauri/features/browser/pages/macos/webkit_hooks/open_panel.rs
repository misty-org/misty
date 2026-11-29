use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        OnceLock,
    },
};

use block2::{Block, RcBlock};
use objc::runtime::{Object, Sel, BOOL, YES};
use objc::{msg_send, sel, sel_impl};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSArray, NSString, NSURL};
use tauri::{AppHandle, Manager, Webview};

use super::{original_of, override_method, text_of};
use crate::files::pick::Pick;

type Picked = Block<dyn Fn(*mut AnyObject)>;
type OpenPanel = unsafe extern "C-unwind" fn(
    &Object,
    Sel,
    *mut Object,
    *mut Object,
    *mut Object,
    *mut Object,
);

static APP: OnceLock<AppHandle> = OnceLock::new();
static ORIGINAL: OnceLock<usize> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static WAITING: RefCell<HashMap<u64, RcBlock<dyn Fn(*mut AnyObject)>>> =
        RefCell::new(HashMap::new());
}

pub(crate) fn set_app(app: AppHandle) {
    let _ = APP.set(app);
}

pub(super) unsafe fn install() {
    let replacement: OpenPanel = run_open_panel;
    override_method(
        c"WryWebViewUIDelegate",
        objc2::sel!(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:),
        std::mem::transmute::<OpenPanel, objc2::runtime::Imp>(replacement),
        Some(c"v@:@@@@?"),
        &ORIGINAL,
    );
}

unsafe fn person_webview(app: &AppHandle, page: *mut Object) -> Option<Webview> {
    let window: *mut Object = msg_send![page, window];
    if window.is_null() {
        return None;
    }
    app.webviews().into_values().find(|webview| {
        crate::browser::app_windows::is_person_window(webview.label())
            && webview
                .window()
                .ns_window()
                .is_ok_and(|ns_window| ns_window as *mut Object == window)
    })
}

unsafe fn strings(parameters: *mut Object, selector: Sel) -> Vec<String> {
    let responds: BOOL = msg_send![parameters, respondsToSelector: selector];
    if responds != YES {
        return Vec::new();
    }
    let list: *mut Object = msg_send![parameters, performSelector: selector];
    if list.is_null() {
        return Vec::new();
    }
    let count: usize = msg_send![list, count];
    (0..count)
        .filter_map(|index| {
            let item: *mut Object = msg_send![list, objectAtIndex: index];
            text_of(item)
        })
        .collect()
}

unsafe fn pick_of(parameters: *mut Object) -> Pick {
    let mut pick = Pick::file("Open");
    if parameters.is_null() {
        return pick;
    }
    let multiple: BOOL = msg_send![parameters, allowsMultipleSelection];
    pick.multiple = multiple == YES;
    let knows_folders: BOOL =
        msg_send![parameters, respondsToSelector: sel!(allowsDirectories)];
    if knows_folders == YES {
        let folders: BOOL = msg_send![parameters, allowsDirectories];
        pick.folders = folders == YES;
    }
    pick.accept = strings(parameters, sel!(_acceptedFileExtensions))
        .into_iter()
        .map(|extension| format!(".{}", extension.trim_start_matches('.')))
        .chain(strings(parameters, sel!(_acceptedMIMETypes)))
        .collect();
    pick
}

fn finish(id: u64, paths: Vec<PathBuf>) {
    let Some(handler) = WAITING.with_borrow_mut(|waiting| waiting.remove(&id)) else {
        return;
    };
    if paths.is_empty() {
        handler.call((std::ptr::null_mut(),));
        return;
    }
    let urls: Vec<Retained<NSURL>> = paths
        .iter()
        .map(|path| {
            #[allow(unused_unsafe)]
            unsafe {
                NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
            }
        })
        .collect();
    let list = NSArray::from_retained_slice(&urls);
    handler.call((Retained::as_ptr(&list) as *mut AnyObject,));
}

unsafe extern "C-unwind" fn run_open_panel(
    delegate: &Object,
    command: Sel,
    page: *mut Object,
    parameters: *mut Object,
    frame: *mut Object,
    handler: *mut Object,
) {
    let Some(handler) = (handler as *const Picked).as_ref() else {
        return;
    };
    let asked = APP
        .get()
        .and_then(|app| person_webview(app, page).map(|webview| (app.clone(), webview)));
    let Some((app, webview)) = asked else {
        match original_of(&ORIGINAL) {
            Some(original) => {
                let original = std::mem::transmute::<usize, OpenPanel>(original);
                original(
                    delegate,
                    command,
                    page,
                    parameters,
                    frame,
                    handler as *const Picked as *mut Object,
                );
            }
            None => handler.call((std::ptr::null_mut(),)),
        }
        return;
    };
    let pick = pick_of(parameters);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    WAITING.with_borrow_mut(|waiting| waiting.insert(id, handler.copy()));
    tauri::async_runtime::spawn(async move {
        let paths = crate::files::pick::pick(&webview, pick)
            .await
            .unwrap_or_default();
        let _ = app.run_on_main_thread(move || finish(id, paths));
    });
}
