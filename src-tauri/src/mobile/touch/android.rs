use super::super::jni_util;
use super::{Frame, Haptic};
use jni::{
    objects::{JObject, JValue},
    JNIEnv,
};

// Android HapticFeedbackConstants
const HAPTIC_CLOCK_TICK: i32 = 4;
const HAPTIC_CONTEXT_CLICK: i32 = 6;
const HAPTIC_LONG_PRESS: i32 = 0;
const HAPTIC_CONFIRM: i32 = 16;
const HAPTIC_REJECT: i32 = 17;
const HAPTIC_TOGGLE_ON: i32 = 21;
const HAPTIC_TOGGLE_OFF: i32 = 22;
const HAPTIC_GESTURE_START: i32 = 12;
const FLAG_IGNORE_VIEW_SETTING: i32 = 1;

// Android WindowInsetsController appearance flags (API 30+)
const APPEARANCE_LIGHT_STATUS_BARS: i32 = 8;
const APPEARANCE_LIGHT_NAVIGATION_BARS: i32 = 16;

pub fn initial_frame(frame: &mut Frame) {
    let _ = jni_util::with_env(|env| {
        if let Ok(sdk) = env
            .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")
            .and_then(|v| v.i())
        {
            if sdk > 0 {
                frame.os_major = sdk as u32;
            }
        }
        if let Ok(timeout) = env
            .call_static_method(
                "android/view/ViewConfiguration",
                "getLongPressTimeout",
                "()I",
                &[],
            )
            .and_then(|v| v.i())
        {
            if timeout > 0 {
                frame.long_press_ms = timeout as f64;
            }
        }
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        Ok(())
    });
}

pub fn attach(env: &mut JNIEnv, activity: &JObject, _webview: &JObject) {
    // Enable edge-to-edge drawing on the activity window where supported.
    if let Ok(window) = env
        .call_method(activity, "getWindow", "()Landroid/view/Window;", &[])
        .and_then(|v| v.l())
    {
        let _ = env.call_method(
            &window,
            "setDecorFitsSystemWindows",
            "(Z)V",
            &[JValue::Bool(0)],
        );
    }
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

pub fn haptic(env: &mut JNIEnv, webview: &JObject, kind: Haptic) {
    let constant = match kind {
        Haptic::Detent => HAPTIC_CLOCK_TICK,
        Haptic::Threshold => HAPTIC_CONTEXT_CLICK,
        Haptic::ThresholdOff => HAPTIC_CLOCK_TICK,
        Haptic::Lift => HAPTIC_LONG_PRESS,
        Haptic::DragStart => HAPTIC_GESTURE_START,
        Haptic::ToggleOn => HAPTIC_TOGGLE_ON,
        Haptic::ToggleOff => HAPTIC_TOGGLE_OFF,
        Haptic::Success => HAPTIC_CONFIRM,
        Haptic::Warning => HAPTIC_REJECT,
        Haptic::Error => HAPTIC_REJECT,
    };
    let _ = env.call_method(
        webview,
        "performHapticFeedback",
        "(II)Z",
        &[JValue::Int(constant), JValue::Int(FLAG_IGNORE_VIEW_SETTING)],
    );
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

pub fn prepare_haptic(_kind: Haptic) {}

pub fn set_theme(env: &mut JNIEnv, activity: &JObject, _webview: &JObject, dark: bool) {
    if let Ok(window) = env
        .call_method(activity, "getWindow", "()Landroid/view/Window;", &[])
        .and_then(|v| v.l())
    {
        if let Ok(controller) = env
            .call_method(
                &window,
                "getInsetsController",
                "()Landroid/view/WindowInsetsController;",
                &[],
            )
            .and_then(|v| v.l())
        {
            if !controller.is_null() {
                let mask = APPEARANCE_LIGHT_STATUS_BARS | APPEARANCE_LIGHT_NAVIGATION_BARS;
                let appearance = if dark { 0 } else { mask };
                let _ = env.call_method(
                    &controller,
                    "setSystemBarsAppearance",
                    "(II)V",
                    &[JValue::Int(appearance), JValue::Int(mask)],
                );
            }
        }
    }
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

pub fn open_url(env: &mut JNIEnv, activity: &JObject, url: &str) -> bool {
    let run = (|| -> Result<bool, String> {
        let jurl =
            crate::mobile::jni_util::cleared_after!(env, env.new_string(url), "URL string error")?;
        let uri = crate::mobile::jni_util::cleared_after!(
            env,
            env.call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&jurl)],
            )
            .and_then(|v| v.l()),
            "Uri.parse failed",
        )?;
        let action = crate::mobile::jni_util::cleared_after!(
            env,
            env.new_string("android.intent.action.VIEW"),
            "Action error"
        )?;
        let intent = crate::mobile::jni_util::cleared_after!(
            env,
            env.new_object(
                "android/content/Intent",
                "(Ljava/lang/String;Landroid/net/Uri;)V",
                &[JValue::Object(&action), JValue::Object(&uri)],
            ),
            "Intent error",
        )?;
        crate::mobile::jni_util::cleared_after!(
            env,
            env.call_method(
                activity,
                "startActivity",
                "(Landroid/content/Intent;)V",
                &[JValue::Object(&intent)],
            ),
            "startActivity failed",
        )?;
        Ok(true)
    })();
    run.unwrap_or(false)
}
