//! What the phone's native module calls: one function that takes a request as JSON and answers later.

use crate::{approval, archive, code_ai, device, keys, storage, tokens, transport, Problem};
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    ffi::{c_char, c_void, CStr, CString},
    path::PathBuf,
    sync::{Mutex, OnceLock},
};
use tokio::{runtime::Runtime, sync::oneshot};

type Done = extern "C" fn(*mut c_void, *const c_char);

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
enum Task {
    Request(transport::Ask),
    /// Waits for a computer to let this phone in.
    Approval {
        base: String,
        device: String,
        seconds: u64,
    },
    /// Whether this phone holds a session with a server.
    SignedIn {
        base: String,
        account: String,
    },
    /// Ends one account's session. The others here keep theirs.
    SignOut {
        base: String,
        account: String,
    },
    /// AI in code, which goes to OpenRouter and not to a Misty server.
    CodeAi {
        account: String,
        #[serde(flatten)]
        ask: code_ai::CodeAi,
    },
    /// What a web page says about itself, asked for by this phone and not through a server.
    LinkPreview {
        url: String,
    },
    /// Files' storage accounts, each reached straight from this phone.
    Storage(storage::Storage),
    /// Zip archives and checksums of files in the app's own folders.
    Archive(archive::Archive),
    /// Returns this phone's device ID, JWK, and thumbprint for a server.
    DeviceIdentity {
        base: String,
    },
    /// Signs a `misty-host+jwt` proof for a remote computer call.
    #[serde(rename_all = "camelCase")]
    HostProof {
        base: String,
        request_id: String,
        target_device_id: String,
        op: String,
        args: String,
    },
    /// Signs a `misty-record+jwt` domain-separated record.
    SignRecord {
        base: String,
        domain: String,
        payload: String,
        version: i64,
    },
    /// Reads the next batch of SSE account events from `/me/events`.
    PollEvents {
        base: String,
        account: String,
        seconds: u64,
    },
}

#[derive(Deserialize)]
struct Asked {
    /// The app's own name for it, to give up on it by. No two at once share one. What is asked for has
    /// fields beside this one, such as the `id` of something in a storage's trash.
    request: String,
    #[serde(flatten)]
    task: Task,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct About {
    version: String,
    name: String,
    /// The app was just installed. The keychain outlives an app that was deleted, so it is emptied.
    fresh: bool,
    /// The app's own folder, which no other app can read.
    storage_dir: Option<String>,
    /// The 32 bytes that seal what is kept there, on systems without a keychain. The system's own key store opened them.
    master_key_base64: Option<String>,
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
        Task::Approval {
            base,
            device,
            seconds,
        } => approval::wait(&base, &device, seconds)
            .await
            .map(|(result, account)| json!({ "result": result, "account": account })),
        Task::SignedIn { base, account } => transport::address(&base, "/me")
            .and_then(|(_, origin)| tokens::of(&tokens::slot(&origin, &account)))
            .map(|pair| json!({ "result": pair.is_some() })),
        Task::CodeAi { account, ask } => Ok(code_ai::told(&account, ask).await),
        Task::LinkPreview { url } => {
            transport::prepare_tls();
            Ok(json!({ "result": link_preview::preview(&url).await }))
        }
        Task::Storage(ask) => Ok(storage::told(ask).await),
        Task::Archive(ask) => Ok(archive::told(ask).await),
        Task::SignOut { base, account } => transport::sign_out(&base, &account)
            .await
            .map(|()| json!({ "result": true })),
        Task::DeviceIdentity { base } => {
            transport::address(&base, "/me").and_then(|(_, origin)| {
                let (jwk, jkt) = keys::public_identity(&origin)?;
                let device_id = device::id().ok_or(Problem::Locked)?;
                Ok(json!({ "deviceId": device_id, "jkt": jkt, "jwk": jwk }))
            })
        }
        Task::HostProof {
            base,
            request_id,
            target_device_id,
            op,
            args,
        } => transport::address(&base, "/me").and_then(|(_, origin)| {
            let proof = keys::host_proof(
                &origin,
                &request_id,
                &target_device_id,
                &op,
                args.as_bytes(),
            )?;
            Ok(json!({ "proof": proof }))
        }),
        Task::SignRecord {
            base,
            domain,
            payload,
            version,
        } => transport::address(&base, "/me").and_then(|(_, origin)| {
            let (signature, signer_jkt, issued_at) =
                keys::sign_record(&origin, &domain, payload.as_bytes(), version)?;
            let signer_device_id = device::id().ok_or(Problem::Locked)?;
            Ok(json!({
                "signature": signature,
                "signerDeviceId": signer_device_id,
                "signerJkt": signer_jkt,
                "issuedAt": issued_at,
            }))
        }),
        Task::PollEvents {
            base,
            account,
            seconds,
        } => transport::poll_events(&base, &account, seconds).await,
    };
    told.unwrap_or_else(|problem| problem.told())
}

/// # Safety
/// `text` is null or a string that ends with a zero.
unsafe fn read(text: *const c_char) -> Option<String> {
    (!text.is_null()).then(|| {
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned()
    })
}

/// Says which app this is. Call it once, before anything else.
///
/// # Safety
/// `about` is a string that ends with a zero.
#[no_mangle]
pub unsafe extern "C" fn misty_session_set_up(about: *const c_char) {
    let about = unsafe { read(about) }.and_then(|text| serde_json::from_str::<About>(&text).ok());
    let Some(about) = about else { return };
    if let Some(folder) = about.storage_dir.filter(|folder| !folder.trim().is_empty()) {
        storage::set_folder(std::path::Path::new(&folder));
        keys::set_storage_dir(PathBuf::from(folder));
    }
    if let Some(raw) = about
        .master_key_base64
        .and_then(|encoded| BASE64_STANDARD.decode(encoded.trim()).ok())
        .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
    {
        keys::set_master_key(raw);
    }
    if about.fresh {
        tokens::forget_all();
        device::forget();
        code_ai::forget();
        storage::forget();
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
    let (Some(Asked { request: id, task }), Some(runtime)) = (asked, runtime()) else {
        return tell(
            context,
            Problem::Invalid("That request can't be read").told(),
        );
    };
    let (stop, stopped) = oneshot::channel();
    running().insert(id.clone(), stop);
    runtime.spawn(async move {
        let answer = tokio::select! {
            answer = self::done(task) => answer,
            // Only when it was asked to, and not when the other half of this is gone.
            Ok(()) = stopped => Problem::Aborted.told(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_keeps_the_id_of_what_it_is_about() {
        let text = json!({
            "request": "r-1", "account": "", "do": "storage",
            "ask": "untrash", "place": "p", "id": "in-trash", "to": "a.md",
        });
        let asked: Asked = serde_json::from_value(text).unwrap();
        assert_eq!(asked.request, "r-1");
        let Task::Storage(storage::Storage::Untrash { id, .. }) = asked.task else {
            panic!("it was read as something else");
        };
        assert_eq!(id, "in-trash");
    }
}
