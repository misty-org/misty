#![allow(dead_code)]

use super::{Capability, Target};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSError, NSString};
use objc2_ui_kit::UIApplication;
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNNotificationSettings, UNUserNotificationCenter,
};
use std::{
    ffi::{c_char, CStr},
    sync::atomic::{AtomicU8, Ordering},
};
use tauri::{AppHandle, Runtime};

const CAP_NOT_ASKED: u8 = 0;
const CAP_READY: u8 = 1;
const CAP_DENIED: u8 = 2;

static CAPABILITY: AtomicU8 = AtomicU8::new(CAP_NOT_ASKED);

fn from_status(status: UNAuthorizationStatus) -> Capability {
    match status {
        UNAuthorizationStatus::Authorized
        | UNAuthorizationStatus::Provisional
        | UNAuthorizationStatus::Ephemeral => Capability::Ready,
        UNAuthorizationStatus::Denied => Capability::Denied,
        _ => Capability::NotAsked,
    }
}

fn store_capability(cap: Capability) {
    let code = match cap {
        Capability::Ready => CAP_READY,
        Capability::Denied => CAP_DENIED,
        _ => CAP_NOT_ASKED,
    };
    CAPABILITY.store(code, Ordering::Relaxed);
}

fn refresh_status() {
    let center = UNUserNotificationCenter::currentNotificationCenter();
    let block = RcBlock::new(|settings: std::ptr::NonNull<UNNotificationSettings>| {
        let status = unsafe { settings.as_ref().authorizationStatus() };
        store_capability(from_status(status));
    });
    center.getNotificationSettingsWithCompletionHandler(&block);
}

pub(super) fn install() -> Result<(), String> {
    refresh_status();
    Ok(())
}

pub(super) fn capability() -> Capability {
    match CAPABILITY.load(Ordering::Relaxed) {
        CAP_READY => Capability::Ready,
        CAP_DENIED => Capability::Denied,
        _ => Capability::NotAsked,
    }
}

pub(super) async fn request<R: Runtime>(app: &AppHandle<R>) -> Capability {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let tx = std::sync::Arc::new(std::sync::Mutex::new(Some(tx)));
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let center = UNUserNotificationCenter::currentNotificationCenter();
        let options = UNAuthorizationOptions::Alert
            | UNAuthorizationOptions::Badge
            | UNAuthorizationOptions::Sound;
        let tx_done = tx.clone();
        let block = RcBlock::new(move |granted: objc2::runtime::Bool, _err: *mut NSError| {
            let cap = if granted.as_bool() {
                let _ = app_handle.run_on_main_thread(|| {
                    if let Some(marker) = objc2::MainThreadMarker::new() {
                        UIApplication::sharedApplication(marker).registerForRemoteNotifications();
                    }
                });
                Capability::Ready
            } else {
                Capability::Denied
            };
            store_capability(cap);
            if let Ok(mut guard) = tx_done.lock() {
                if let Some(sender) = guard.take() {
                    let _ = sender.send(cap);
                }
            }
        });
        center.requestAuthorizationWithOptions_completionHandler(options, &block);
    });
    rx.await.unwrap_or_else(|_| capability())
}

pub(super) fn set_badge(count: u32) {
    let center = UNUserNotificationCenter::currentNotificationCenter();
    center.setBadgeCount_withCompletionHandler(count as isize, None);
}

pub(super) fn remove_delivered(thread: &str) {
    let center = UNUserNotificationCenter::currentNotificationCenter();
    let id: Retained<NSString> = NSString::from_str(thread);
    let ids = NSArray::from_retained_slice(&[id]);
    center.removeDeliveredNotificationsWithIdentifiers(&ids);
}

#[no_mangle]
pub extern "C" fn misty_ios_apns_token(hex: *const c_char) {
    if hex.is_null() {
        return;
    }
    let Ok(raw) = unsafe { CStr::from_ptr(hex) }.to_str() else {
        return;
    };
    let token = raw.trim().to_owned();
    if token.is_empty() {
        return;
    }
    super::learned(Target::Apns {
        environment: super::environment(),
        token,
    });
}

#[no_mangle]
pub extern "C" fn misty_ios_activity_token(thread: *const c_char, token: *const c_char) {
    if thread.is_null() || token.is_null() {
        return;
    }
    let (Ok(thread), Ok(token)) = (
        unsafe { CStr::from_ptr(thread) }.to_str(),
        unsafe { CStr::from_ptr(token) }.to_str(),
    ) else {
        return;
    };
    if thread.is_empty()
        || token.is_empty()
        || !super::super::activity::active()
            .iter()
            .any(|(a, _)| a.thread_id == thread)
    {
        return;
    }
    super::learned(Target::ApnsActivity {
        environment: super::environment(),
        thread: thread.to_owned(),
        token: token.to_owned(),
    });
}

#[no_mangle]
pub extern "C" fn misty_ios_push_opened(route: *const c_char) {
    if route.is_null() {
        return;
    }
    let Ok(raw) = unsafe { CStr::from_ptr(route) }.to_str() else {
        return;
    };
    super::opened(raw);
}
