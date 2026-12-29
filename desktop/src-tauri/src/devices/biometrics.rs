//! Platform biometric / owner-presence verification for raising Bot powers and
//! signing security-critical records (Milestone 2).
//!
//! - **macOS**: invokes `LocalAuthentication.framework` (`LAContext` with
//!   `LAPolicyDeviceOwnerAuthentication`, supporting Touch ID, Apple Watch,
//!   and macOS login password fallback).
//! - **Windows / Linux**: reports `can_raise_bot_powers: false` with a clear
//!   explanation and refuses step-up authentication. Lowering powers and running
//!   Bots remain fully supported.

use serde::{Deserialize, Serialize};

#[cfg_attr(target_os = "macos", allow(dead_code))]
pub const NON_APPLE_REASON: &str = "Only a Mac or iPhone can raise a Bot's powers right now. \
This computer can still run Bots and lower powers.";

#[cfg(target_os = "macos")]
const LA_POLICY_BIOMETRICS: isize = 1;
#[cfg(target_os = "macos")]
const LA_POLICY_DEVICE_OWNER_AUTH: isize = 2;

#[cfg(target_os = "macos")]
#[link(name = "LocalAuthentication", kind = "framework")]
extern "C" {}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BiometricAvailability {
    pub available: bool,
    pub platform: String,
    pub can_raise_bot_powers: bool,
    pub reason: String,
}

/// Checks whether this computer can perform owner-presence step-up verification
/// (Touch ID / macOS login password on Mac; unavailable on Windows/Linux).
pub fn status() -> BiometricAvailability {
    #[cfg(target_os = "macos")]
    {
        macos_status()
    }
    #[cfg(not(target_os = "macos"))]
    {
        BiometricAvailability {
            available: false,
            platform: std::env::consts::OS.to_owned(),
            can_raise_bot_powers: false,
            reason: NON_APPLE_REASON.to_owned(),
        }
    }
}

#[cfg(target_os = "macos")]
fn macos_status() -> BiometricAvailability {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::NSError;

    let Some(cls) = AnyClass::get(c"LAContext") else {
        return BiometricAvailability {
            available: false,
            platform: "macos".to_owned(),
            can_raise_bot_powers: false,
            reason: "macOS LocalAuthentication framework is unavailable.".to_owned(),
        };
    };

    // SAFETY: `LAContext` is a standard AppKit/LocalAuthentication Objective-C class.
    let context: Option<Retained<AnyObject>> = unsafe { msg_send![cls, new] };
    let Some(context) = context else {
        return BiometricAvailability {
            available: false,
            platform: "macos".to_owned(),
            can_raise_bot_powers: false,
            reason: "Could not initialize macOS LocalAuthentication context.".to_owned(),
        };
    };

    let mut owner_err: *mut NSError = std::ptr::null_mut();
    // SAFETY: `canEvaluatePolicy:error:` writes an autoreleased `NSError*` on failure.
    let can_owner: Bool = unsafe {
        msg_send![
            &*context,
            canEvaluatePolicy: LA_POLICY_DEVICE_OWNER_AUTH,
            error: &mut owner_err
        ]
    };

    let mut bio_err: *mut NSError = std::ptr::null_mut();
    let can_biometrics: Bool = unsafe {
        msg_send![
            &*context,
            canEvaluatePolicy: LA_POLICY_BIOMETRICS,
            error: &mut bio_err
        ]
    };

    let reason = if can_owner.as_bool() {
        if can_biometrics.as_bool() {
            "Touch ID or macOS login password is available to verify power changes.".to_owned()
        } else {
            "macOS login password is available to verify power changes.".to_owned()
        }
    } else if !owner_err.is_null() {
        // SAFETY: `owner_err` is non-null and points to a valid `NSError`.
        unsafe { (&*owner_err).localizedDescription().to_string() }
    } else {
        "macOS device owner authentication is unavailable on this Mac.".to_owned()
    };

    // SAFETY: invalidate releases any OS auth handles associated with this context.
    let _: () = unsafe { msg_send![&*context, invalidate] };

    BiometricAvailability {
        available: can_owner.as_bool(),
        platform: "macos".to_owned(),
        can_raise_bot_powers: can_owner.as_bool(),
        reason,
    }
}

/// Prompts the device owner for Touch ID / macOS login password authentication.
///
/// Always invokes macOS `LAContext` at runtime. Under `#[cfg(test)]`, consults a
/// headless test hook so automated unit tests never block on a GUI sheet.
pub async fn authenticate(reason: &str) -> Result<(), String> {
    let prompt = reason.trim();
    let prompt = if prompt.is_empty() {
        "Confirm this Misty security change"
    } else {
        prompt
    };

    #[cfg(test)]
    {
        test_authenticate(prompt)
    }

    #[cfg(all(target_os = "macos", not(test)))]
    {
        let owned = prompt.to_owned();
        tokio::task::spawn_blocking(move || macos_authenticate_blocking(&owned))
            .await
            .map_err(|err| format!("Biometric verification task failed: {err}"))?
    }

    #[cfg(all(not(target_os = "macos"), not(test)))]
    {
        let _ = prompt;
        Err(NON_APPLE_REASON.to_owned())
    }
}

#[cfg(all(target_os = "macos", not(test)))]
fn macos_authenticate_blocking(reason: &str) -> Result<(), String> {
    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::{NSError, NSString};
    use std::time::Duration;

    let cls = AnyClass::get(c"LAContext")
        .ok_or_else(|| "macOS LocalAuthentication framework is unavailable.".to_owned())?;
    // SAFETY: `LAContext` is a standard Objective-C class from LocalAuthentication.framework.
    let context: Option<Retained<AnyObject>> = unsafe { msg_send![cls, new] };
    let context = context
        .ok_or_else(|| "Could not initialize macOS LocalAuthentication context.".to_owned())?;

    let mut check_err: *mut NSError = std::ptr::null_mut();
    let can_auth: Bool = unsafe {
        msg_send![
            &*context,
            canEvaluatePolicy: LA_POLICY_DEVICE_OWNER_AUTH,
            error: &mut check_err
        ]
    };
    if !can_auth.as_bool() {
        let message = if !check_err.is_null() {
            // SAFETY: `check_err` is non-null when `canEvaluatePolicy:error:` returns NO.
            unsafe { (&*check_err).localizedDescription().to_string() }
        } else {
            "Touch ID and macOS login password authentication are unavailable.".to_owned()
        };
        let _: () = unsafe { msg_send![&*context, invalidate] };
        return Err(message);
    }

    let ns_reason = NSString::from_str(reason);
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    let reply = RcBlock::new(move |success: Bool, err: *mut NSError| {
        let outcome = if success.as_bool() {
            Ok(())
        } else if !err.is_null() {
            // SAFETY: `err` is provided by LocalAuthentication on failure.
            let desc = unsafe { (&*err).localizedDescription().to_string() };
            Err(format!("Authentication was not completed: {desc}"))
        } else {
            Err("Authentication was cancelled.".to_owned())
        };
        let _ = tx.try_send(outcome);
    });

    // SAFETY: `reply` block is heap-retained by `RcBlock` and thread-safe (`SyncSender`).
    let _: () = unsafe {
        msg_send![
            &*context,
            evaluatePolicy: LA_POLICY_DEVICE_OWNER_AUTH,
            localizedReason: &*ns_reason,
            reply: &*reply
        ]
    };

    let result = match rx.recv_timeout(Duration::from_secs(120)) {
        Ok(outcome) => outcome,
        Err(_) => Err("Authentication timed out before confirmation was received.".to_owned()),
    };

    let _: () = unsafe { msg_send![&*context, invalidate] };
    result
}

#[cfg(test)]
mod test_hooks {
    use std::sync::{LazyLock, Mutex};

    pub(super) static TEST_AUTH_RESULT: LazyLock<Mutex<Option<Result<(), String>>>> =
        LazyLock::new(|| Mutex::new(None));

    pub(crate) fn set_test_auth_outcome(outcome: Option<Result<(), String>>) {
        if let Ok(mut slot) = TEST_AUTH_RESULT.lock() {
            *slot = outcome;
        }
    }
}

#[cfg(test)]
pub(crate) use test_hooks::set_test_auth_outcome;

#[cfg(test)]
fn test_authenticate(_reason: &str) -> Result<(), String> {
    if let Ok(slot) = test_hooks::TEST_AUTH_RESULT.lock() {
        if let Some(outcome) = slot.as_ref() {
            return outcome.clone();
        }
    }
    #[cfg(target_os = "macos")]
    {
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err(NON_APPLE_REASON.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biometric_status_matches_host_platform() {
        let avail = status();
        #[cfg(target_os = "macos")]
        {
            assert_eq!(avail.platform, "macos");
            assert!(!avail.reason.is_empty());
        }
        #[cfg(not(target_os = "macos"))]
        {
            assert!(!avail.available);
            assert!(!avail.can_raise_bot_powers);
            assert_eq!(avail.reason, NON_APPLE_REASON);
        }
    }

    #[tokio::test]
    async fn authenticate_respects_outcome_and_non_empty_reasons() {
        set_test_auth_outcome(Some(Ok(())));
        assert!(authenticate("Raise Study Bot powers").await.is_ok());

        set_test_auth_outcome(Some(Err("User cancelled Touch ID".into())));
        let err = authenticate("Raise Study Bot powers").await.unwrap_err();
        assert!(err.contains("cancelled"), "{err}");

        set_test_auth_outcome(None);
    }
}
