use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use objc::rc::StrongPtr;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSString, NSURL};

use super::{original_of, override_method};
use crate::browser::history_downloads::downloads::control;

static DECIDE: OnceLock<usize> = OnceLock::new();
static FINISH: OnceLock<usize> = OnceLock::new();
static FAIL: OnceLock<usize> = OnceLock::new();
static OBSERVER: OnceLock<usize> = OnceLock::new();
static PROGRESS: OnceLock<Mutex<HashMap<usize, String>>> = OnceLock::new();

const PROGRESS_KEY: &str = "completedUnitCount";
const OBSERVER_CLASS: &str = "MistyDownloadProgressObserver";

type Decide =
    unsafe extern "C-unwind" fn(&Object, Sel, *mut Object, *mut Object, *mut Object, *mut Object);
type Finish = unsafe extern "C-unwind" fn(&Object, Sel, *mut Object);
type Fail = unsafe extern "C-unwind" fn(&Object, Sel, *mut Object, *mut Object, *mut Object);

struct Native {
    path: PathBuf,
    download: Option<StrongPtr>,
    progress: Option<StrongPtr>,
    retired: Vec<StrongPtr>,
    ended: bool,
}

thread_local! {
    static PENDING: RefCell<Option<StrongPtr>> = const { RefCell::new(None) };
    static NATIVE: RefCell<HashMap<String, Native>> = RefCell::new(HashMap::new());
}

pub(super) unsafe fn install() {
    let decide: Decide = decide_destination;
    override_method(
        c"WryDownloadDelegate",
        objc2::sel!(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:),
        std::mem::transmute::<Decide, objc2::runtime::Imp>(decide),
        None,
        &DECIDE,
    );
    let finish: Finish = did_finish;
    override_method(
        c"WryDownloadDelegate",
        objc2::sel!(downloadDidFinish:),
        std::mem::transmute::<Finish, objc2::runtime::Imp>(finish),
        None,
        &FINISH,
    );
    let fail: Fail = did_fail;
    override_method(
        c"WryDownloadDelegate",
        objc2::sel!(download:didFailWithError:resumeData:),
        std::mem::transmute::<Fail, objc2::runtime::Imp>(fail),
        None,
        &FAIL,
    );
}

fn progress_ids() -> &'static Mutex<HashMap<usize, String>> {
    PROGRESS.get_or_init(Mutex::default)
}

extern "C" fn observe(
    _observer: &Object,
    _selector: Sel,
    _key: *mut Object,
    object: *mut Object,
    _change: *mut Object,
    _context: *mut c_void,
) {
    let Some(id) = progress_ids()
        .lock()
        .ok()
        .and_then(|ids| ids.get(&(object as usize)).cloned())
    else {
        return;
    };
    let (received, total): (i64, i64) =
        unsafe { (msg_send![object, completedUnitCount], msg_send![object, totalUnitCount]) };
    control::report(
        &id,
        received.max(0) as u64,
        (total > 0).then_some(total as u64),
    );
}

unsafe fn observer() -> *mut Object {
    let pointer = *OBSERVER.get_or_init(|| {
        let class = Class::get(OBSERVER_CLASS).unwrap_or_else(|| {
            let mut declaration = objc::declare::ClassDecl::new(OBSERVER_CLASS, class!(NSObject))
                .expect("unique download progress observer class");
            declaration.add_method(
                sel!(observeValueForKeyPath:ofObject:change:context:),
                observe
                    as extern "C" fn(
                        &Object,
                        Sel,
                        *mut Object,
                        *mut Object,
                        *mut Object,
                        *mut c_void,
                    ),
            );
            declaration.register()
        });
        let instance: *mut Object = msg_send![class, new];
        instance as usize
    });
    pointer as *mut Object
}

fn key() -> Retained<NSString> {
    NSString::from_str(PROGRESS_KEY)
}

unsafe fn attach(id: &str, native: &mut Native, download: StrongPtr) {
    let progress: *mut Object = msg_send![*download, progress];
    if !progress.is_null() {
        let progress = StrongPtr::retain(progress);
        if let Ok(mut ids) = progress_ids().lock() {
            ids.insert(*progress as usize, id.to_owned());
        }
        let key = key();
        let _: () = msg_send![*progress, addObserver: observer()
            forKeyPath: Retained::as_ptr(&key) as *mut Object
            options: 0usize
            context: std::ptr::null_mut::<c_void>()];
        native.progress = Some(progress);
    }
    native.download = Some(download);
}

unsafe fn detach(native: &mut Native) {
    if let Some(progress) = native.progress.take() {
        let key = key();
        let _: () = msg_send![*progress, removeObserver: observer()
            forKeyPath: Retained::as_ptr(&key) as *mut Object];
        if let Ok(mut ids) = progress_ids().lock() {
            ids.remove(&(*progress as usize));
        }
    }
    if let Some(download) = native.download.take() {
        native.retired.push(download);
    }
}

fn owner_of(download: *mut Object) -> Option<(String, bool)> {
    NATIVE.with(|natives| {
        natives.borrow().iter().find_map(|(id, native)| {
            let current = native
                .download
                .as_ref()
                .is_some_and(|value| **value == download);
            let old = native.retired.iter().any(|value| **value == download);
            (current || old).then(|| (id.clone(), current && !native.ended))
        })
    })
}

fn with_native<T>(id: &str, work: impl FnOnce(&mut Native) -> T) -> Option<T> {
    NATIVE.with(|natives| natives.borrow_mut().get_mut(id).map(work))
}

unsafe fn call_handler(handler: *mut Object, path: Option<&Path>) {
    let block = &*handler.cast::<block2::Block<dyn Fn(*const AnyObject)>>();
    match path {
        Some(path) => {
            let url = NSURL::fileURLWithPath_isDirectory(
                &NSString::from_str(&path.to_string_lossy()),
                false,
            );
            block.call((Retained::as_ptr(&url).cast::<AnyObject>(),));
        }
        None => block.call((std::ptr::null(),)),
    }
}

unsafe extern "C-unwind" fn decide_destination(
    delegate: &Object,
    command: Sel,
    download: *mut Object,
    response: *mut Object,
    filename: *mut Object,
    handler: *mut Object,
) {
    if let Some((id, true)) = owner_of(download) {
        let path = with_native(&id, |native| native.path.clone());
        call_handler(handler, path.as_deref());
        return;
    }
    let Some(implementation) = original_of(&DECIDE) else {
        call_handler(handler, None);
        return;
    };
    let call = std::mem::transmute::<usize, Decide>(implementation);
    PENDING.with(|pending| *pending.borrow_mut() = Some(StrongPtr::retain(download)));
    call(delegate, command, download, response, filename, handler);
    PENDING.with(|pending| pending.borrow_mut().take());
}

unsafe extern "C-unwind" fn did_finish(delegate: &Object, command: Sel, download: *mut Object) {
    match owner_of(download) {
        Some((id, true)) => {
            with_native(&id, |native| {
                detach(native);
                native.ended = true;
            });
            control::ended_natively(&id, true);
        }
        Some((_, false)) => {}
        None => {
            if let Some(implementation) = original_of(&FINISH) {
                std::mem::transmute::<usize, Finish>(implementation)(delegate, command, download);
            }
        }
    }
}

unsafe extern "C-unwind" fn did_fail(
    delegate: &Object,
    command: Sel,
    download: *mut Object,
    error: *mut Object,
    resume_data: *mut Object,
) {
    match owner_of(download) {
        Some((id, true)) => {
            with_native(&id, |native| {
                detach(native);
                native.ended = true;
            });
            control::ended_natively(&id, false);
        }
        Some((_, false)) => {}
        None => {
            if let Some(implementation) = original_of(&FAIL) {
                std::mem::transmute::<usize, Fail>(implementation)(
                    delegate,
                    command,
                    download,
                    error,
                    resume_data,
                );
            }
        }
    }
}

pub(crate) fn claim(id: &str, path: &Path) {
    let Some(download) = PENDING.with(|pending| pending.borrow_mut().take()) else {
        return;
    };
    unsafe {
        let delegate: *mut Object = msg_send![*download, delegate];
        if delegate.is_null() {
            return;
        }
        let mut native = Native {
            path: path.to_path_buf(),
            download: None,
            progress: None,
            retired: Vec::new(),
            ended: false,
        };
        attach(id, &mut native, download);
        NATIVE.with(|natives| natives.borrow_mut().insert(id.to_owned(), native));
    }
}
