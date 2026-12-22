#![allow(dead_code)]

use super::super::activity::{TurnAttributes, TurnContent};
use super::super::jni_util;
use super::{Capability, Target};
use jni::{
    objects::{JObject, JValue},
    JNIEnv,
};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Runtime};

static HAS_ENDPOINT: AtomicBool = AtomicBool::new(false);

pub(super) fn capability() -> Capability {
    if HAS_ENDPOINT.load(Ordering::Relaxed) {
        Capability::Ready
    } else {
        Capability::NeedsDistributor
    }
}

pub(super) async fn request<R: Runtime>(app: &AppHandle<R>) -> Capability {
    let _ = app;
    capability()
}

pub(super) fn remove_delivered(thread: &str) {
    let tag = thread.to_owned();
    let _ = jni_util::with_env(|env| {
        let ctx = ndk_context::android_context();
        let raw = unsafe { JObject::from_raw(ctx.context().cast()) };
        if raw.is_null() {
            return Ok(());
        }
        let context = crate::mobile::jni_util::cleared_after!(env, env.new_local_ref(&raw), "Context unavailable")?;
        let service_name = crate::mobile::jni_util::cleared_after!(env, env.new_string("notification"), "String error")?;
        let mgr = crate::mobile::jni_util::cleared_after!(
            env,
            env.call_method(
                &context,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&service_name)],
            )
            .and_then(|v| v.l()),
            "NotificationManager unavailable",
        )?;
        if !mgr.is_null() {
            let jtag = crate::mobile::jni_util::cleared_after!(env, env.new_string(&tag), "Tag error")?;
            let _ = env.call_method(
                &mgr,
                "cancel",
                "(Ljava/lang/String;I)V",
                &[JValue::Object(&jtag), JValue::Int(0)],
            );
        }
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        Ok(())
    });
}

pub fn on_endpoint(
    _env: &mut JNIEnv,
    _context: &JObject,
    endpoint: String,
    p256dh: String,
    auth: String,
) -> Result<(), String> {
    if endpoint.trim().is_empty() {
        return Err("Empty push endpoint".into());
    }
    super::learned(Target::Webpush {
        endpoint,
        p256dh,
        auth,
    });
    HAS_ENDPOINT.store(true, Ordering::Relaxed);
    Ok(())
}

pub fn on_message(_env: &mut JNIEnv, _context: &JObject, message: &[u8]) -> Result<(), String> {
    if let Ok(text) = std::str::from_utf8(message) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(text) {
            if let Some(route) = value.get("route").and_then(|v| v.as_str()) {
                super::opened(route);
            }
        }
    }
    Ok(())
}

pub fn on_unregistered(_env: &mut JNIEnv, _context: &JObject) -> Result<(), String> {
    HAS_ENDPOINT.store(false, Ordering::Relaxed);
    super::forgotten(&Target::Webpush {
        endpoint: String::new(),
        p256dh: String::new(),
        auth: String::new(),
    });
    Ok(())
}

pub(crate) fn ongoing(
    _env: &mut JNIEnv,
    _context: &JObject,
    attributes: &TurnAttributes,
    content: &TurnContent,
) -> Result<(), String> {
    super::super::activity::start(attributes, content)
}

pub(crate) fn ongoing_end(
    _env: &mut JNIEnv,
    _context: &JObject,
    thread: &str,
    content: &TurnContent,
) -> Result<(), String> {
    super::super::activity::end(thread, content, std::time::Duration::from_secs(0))
}
