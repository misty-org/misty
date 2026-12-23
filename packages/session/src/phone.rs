//! What the phone's native module calls: one function that takes a request as JSON and answers later.

use crate::{approval, device, tokens, transport, Problem};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    ffi::{c_char, c_void, CStr, CString},
    sync::{Mutex, OnceLock},
};
use tokio::{runtime::Runtime, sync::oneshot};

type Done = extern "C" fn(*mut c_void, *const c_char);

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
enum Task {
    Request(transport::Ask),
    /// Waits for a computer to let this phone in.
    Approval { base: String, device: String, seconds: u64 },
    /// Whether this phone holds a session with a server.
    SignedIn { base: String },
    SignOut { base: String },
}

#[derive(Deserialize)]
struct Asked {
    /// The app's own name for it, to give up on it by. No two at once share one.
    id: String,
    #[serde(flatten)]
    task: Task,
}

#[derive(Deserialize)]
struct About {
    version: String,
    name: String,
    /// The app was just installed. The keychain outlives an app that was deleted, so it is emptied.
    fresh: bool,
}

/// The app's own box for the answer. It is only passed back.
struct Context(*mut c_void);
unsafe impl Send for Context {}

static RUNTIME: OnceLock<Option<Runtime>> = OnceLock::new();
static RUNNING: OnceLock<Mutex<HashMap<String, oneshot::Sender<()>>>> = OnceLock::new();

fn runtime() -> Option<&'static Runtime> {
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .ok()
        })
        .as_ref()
}

fn running() -> std::sync::MutexGuard<'static, HashMap<String, oneshot::Sender<()>>> {
    RUNNING
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|running| running.into_inner())
}

async fn done(task: Task) -> Value {
    let told = match task {
        Task::Request(ask) => transport::request(ask).await.map(transport::Answer::told),
        Task::Approval { base, device, seconds } => approval::wait(&base, &device, seconds)
            .await
            .map(|result| json!({ "result": result })),
        Task::SignedIn { base } => transport::address(&base, "/me")
            .and_then(|(_, origin)| tokens::of(&origin))
            .map(|pair| json!({ "result": pair.is_some() })),
        Task::SignOut { base } => transport::sign_out(&base).await.map(|()| json!({ "result": true })),
    };
    told.unwrap_or_else(|problem| problem.told())
}

/// # Safety
/// `text` is null or a string that ends with a zero.
unsafe fn read(text: *const c_char) -> Option<String> {
    (!text.is_null()).then(|| unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned())
}

/// Says which app this is. Call it once, before anything else.
///
/// # Safety
/// `about` is a string that ends with a zero.
#[no_mangle]
pub unsafe extern "C" fn misty_session_set_up(about: *const c_char) {
    let about = unsafe { read(about) }.and_then(|text| serde_json::from_str::<About>(&text).ok());
    let Some(about) = about else { return };
    if about.fresh {
        tokens::forget_all();
        device::forget();
    }
    device::set(&about.version, &about.name);
}

/// Starts a request and returns at once. `done` is called exactly once, on another thread, with the
/// answer, which is only there during the call.
///
/// # Safety
/// `ask` is a string that ends with a zero, and `done` may be called with `context` from any thread.
#[no_mangle]
pub unsafe extern "C" fn misty_session_start(ask: *const c_char, context: *mut c_void, done: Done) {
    let context = Context(context);
    let tell = move |context: Context, answer: Value| {
        let text = CString::new(answer.to_string()).unwrap_or_default();
        done(context.0, text.as_ptr());
    };
    let asked = unsafe { read(ask) }.and_then(|text| serde_json::from_str::<Asked>(&text).ok());
    let (Some(Asked { id, task }), Some(runtime)) = (asked, runtime()) else {
        return tell(context, Problem::Invalid("That request can't be read").told());
    };
    let (stop, stopped) = oneshot::channel();
    running().insert(id.clone(), stop);
    runtime.spawn(async move {
        let answer = tokio::select! {
            answer = self::done(task) => answer,
            _ = stopped => Problem::Aborted.told(),
        };
        running().remove(&id);
        tell(context, answer);
    });
}

/// Gives up on a request. It answers "aborted", unless it had already finished.
///
/// # Safety
/// `id` is a string that ends with a zero.
#[no_mangle]
pub unsafe extern "C" fn misty_session_stop(id: *const c_char) {
    if let Some(stop) = unsafe { read(id) }.and_then(|id| running().remove(&id)) {
        let _ = stop.send(());
    }
}
