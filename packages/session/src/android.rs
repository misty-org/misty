//! Android's own check of a server's certificate, which is only reached through Java.

use jni::{objects::JObject, EnvUnowned, Outcome};
use std::ffi::c_void;

/// Has every connection checked with the phone's own list of authorities. Call it once, before the
/// first request.
///
/// # Safety
/// `env` is the current thread's `JNIEnv`, and `context` is a reference to the app's `Context`.
#[no_mangle]
pub unsafe extern "C" fn misty_session_trust(env: *mut c_void, context: *mut c_void) {
    let mut env = unsafe { EnvUnowned::from_raw(env.cast()) };
    let told = env.with_env(|env| {
        let context = unsafe { JObject::from_raw(env, context.cast()) };
        rustls_platform_verifier::android::init_with_env(env, context)
    });
    // Without it no certificate is trusted, and requests say that the server can't be reached.
    let Outcome::Ok(()) = told.into_outcome() else {
        eprintln!("Android's certificate check couldn't be reached");
        return;
    };
}
