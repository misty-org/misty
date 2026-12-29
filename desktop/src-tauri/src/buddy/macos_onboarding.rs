//! macOS permission diagnostics, native `.app` drag-to-Settings support, and guided onboarding
//! helpers for Buddy.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager, Webview};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppIdentity {
    pub app_name: String,
    pub app_path: String,
    pub executable_path: String,
    pub bundle_id: Option<String>,
    pub is_app_bundle: bool,
    pub icon_data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenRecordingCheck {
    pub preflight: bool,
    pub capture_ok: bool,
    pub error: Option<String>,
    pub hint: String,
}

fn check_allowed_window(webview: &Webview) -> Result<(), String> {
    let label = webview.label();
    if label == super::bar::LABEL
        || super::annotations::is_annotation_label(label)
        || label == super::rich_card::LABEL
        || crate::browser::app_windows::is_person_window(label)
    {
        Ok(())
    } else {
        Err("Only Misty windows can manage Buddy permissions.".into())
    }
}

fn enclosing_app_bundle(exe: &Path) -> Option<PathBuf> {
    exe.ancestors()
        .find(|ancestor| ancestor.extension().and_then(|ext| ext.to_str()) == Some("app"))
        .map(Path::to_path_buf)
}

#[cfg(target_os = "macos")]
fn bundle_identifier() -> Option<String> {
    use objc2_foundation::NSBundle;
    NSBundle::mainBundle()
        .bundleIdentifier()
        .map(|id| id.to_string())
        .filter(|id| !id.trim().is_empty())
}

#[cfg(not(target_os = "macos"))]
fn bundle_identifier() -> Option<String> {
    None
}

#[cfg(target_os = "macos")]
pub(crate) fn microphone_status() -> String {
    use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};

    // SAFETY: AVFoundation's own media-type constant, valid for process lifetime.
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else {
        return "unknown".into();
    };
    // SAFETY: audio is AVMediaTypeAudio, accepted by authorizationStatusForMediaType:.
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) } {
        AVAuthorizationStatus::Authorized => "granted".into(),
        AVAuthorizationStatus::Denied => "denied".into(),
        AVAuthorizationStatus::Restricted => "restricted".into(),
        AVAuthorizationStatus::NotDetermined => "not_determined".into(),
        _ => "unknown".into(),
    }
}

/// Settings > Privacy & security > Microphone, first for the person and then for desktop apps.
#[cfg(windows)]
pub(crate) fn microphone_status() -> String {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};

    const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let denied = [STORE.to_owned(), format!(r"{STORE}\NonPackaged")]
        .iter()
        .any(|key| {
            let (key, name) = (wide(key), wide("Value"));
            let mut value = [0u16; 16];
            let mut bytes = std::mem::size_of_val(&value) as u32;
            // SAFETY: both strings end with a zero and `bytes` is the buffer's size.
            let result = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    RRF_RT_REG_SZ,
                    std::ptr::null_mut(),
                    value.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            result == 0 && value.starts_with(&wide("Deny"))
        });
    if denied { "denied" } else { "granted" }.into()
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) fn microphone_status() -> String {
    "granted".into()
}

pub(crate) fn app_identity() -> AppIdentity {
    let exe_path = std::env::current_exe().unwrap_or_default();
    let bundle = enclosing_app_bundle(&exe_path);
    let is_app_bundle = bundle.is_some();
    let target = bundle.as_deref().unwrap_or(exe_path.as_path());
    let app_name = target
        .file_stem()
        .or_else(|| target.file_name())
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Misty")
        .to_string();

    AppIdentity {
        app_name,
        app_path: target.to_string_lossy().into_owned(),
        executable_path: exe_path.to_string_lossy().into_owned(),
        bundle_id: bundle_identifier(),
        is_app_bundle,
        icon_data_url: None,
    }
}

#[tauri::command]
pub fn buddy_reveal_app(webview: Webview) -> Result<(), String> {
    check_allowed_window(&webview)?;
    #[cfg(target_os = "macos")]
    {
        let identity = app_identity();
        if identity.app_path.is_empty() {
            return Err("Couldn't locate the running Misty app.".into());
        }
        std::process::Command::new("open")
            .args(["-R", &identity.app_path])
            .spawn()
            .map_err(|err| format!("Couldn't reveal Misty in Finder: {err}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Revealing the app bundle is only needed on macOS.".into())
    }
}

#[tauri::command]
pub async fn buddy_request_microphone_permission(
    webview: Webview,
) -> Result<super::PermissionStatus, String> {
    check_allowed_window(&webview)?;
    #[cfg(target_os = "macos")]
    {
        use block2::RcBlock;
        use objc2::runtime::Bool;
        use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};

        let status = tokio::task::spawn_blocking(|| {
            // SAFETY: AVFoundation's own constant.
            let Some(audio) = (unsafe { AVMediaTypeAudio }) else {
                return "unknown".to_string();
            };
            // SAFETY: audio is AVMediaTypeAudio.
            let current = unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) };
            match current {
                AVAuthorizationStatus::Authorized => "granted".to_string(),
                AVAuthorizationStatus::NotDetermined => {
                    let (tx, rx) = std::sync::mpsc::sync_channel(1);
                    let handler = RcBlock::new(move |allowed: Bool| {
                        let _ = tx.try_send(allowed.as_bool());
                    });
                    // SAFETY: completion block only sends on a channel (thread-safe from any queue).
                    unsafe {
                        AVCaptureDevice::requestAccessForMediaType_completionHandler(
                            audio, &handler,
                        );
                    }
                    let allowed = rx
                        .recv_timeout(std::time::Duration::from_secs(60))
                        .unwrap_or(false);
                    if allowed { "granted" } else { "denied" }.to_string()
                }
                _ => "denied".to_string(),
            }
        })
        .await
        .map_err(|err| err.to_string())?;

        if status == "denied" {
            let _ = std::process::Command::new("open")
                .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
                .spawn();
        }
    }
    Ok(super::permission_status())
}

#[tauri::command]
pub async fn buddy_verify_screen_recording(
    webview: Webview,
) -> Result<ScreenRecordingCheck, String> {
    check_allowed_window(&webview)?;
    let identity = app_identity();
    let preflight = super::driver::screen_recording_granted();
    if !preflight {
        return Ok(ScreenRecordingCheck {
            preflight: false,
            capture_ok: false,
            error: Some(format!(
                "macOS reports Screen Recording is still off for {}.",
                identity.app_name
            )),
            hint: if identity.is_app_bundle {
                format!(
                    "If {} is already toggled ON in System Settings, macOS needs a restart — click Restart Misty. If it stays off after restarting, click Reset stale entry and drag {} back into the list.",
                    identity.app_name, identity.app_name
                )
            } else {
                format!(
                    "Misty is running as an unbundled dev binary ({}). macOS permissions attach to the exact binary or .app bundle that runs — drag this binary in, or run a bundled .app.",
                    identity.app_name
                )
            },
        });
    }

    let check = tokio::task::spawn_blocking(|| super::driver::capture_frame(None))
        .await
        .map_err(|err| err.to_string())?;
    match check {
        Ok(frame) => Ok(ScreenRecordingCheck {
            preflight: true,
            capture_ok: true,
            error: None,
            hint: format!(
                "Screen capture verified ({}×{}).",
                frame.width, frame.height
            ),
        }),
        Err(err) => Ok(ScreenRecordingCheck {
            preflight: true,
            capture_ok: false,
            error: Some(err),
            hint: format!(
                "macOS says {} has permission, but capturing a frame failed. Try Restart Misty.",
                identity.app_name
            ),
        }),
    }
}

#[tauri::command]
pub fn buddy_reset_permission(webview: Webview, kind: String) -> Result<(), String> {
    check_allowed_window(&webview)?;
    #[cfg(target_os = "macos")]
    {
        let (service, settings_url) = match kind.as_str() {
            "screenRecording" => (
                "ScreenCapture",
                "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
            ),
            "accessibility" => (
                "Accessibility",
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
            ),
            other => return Err(format!("Cannot reset unknown permission \"{other}\".")),
        };
        let Some(bundle_id) = bundle_identifier() else {
            return Err(
                "Resetting requires a bundled Misty app with a bundle identifier. Remove the stale entry manually with the minus (−) button in System Settings."
                    .into(),
            );
        };
        let output = std::process::Command::new("tccutil")
            .args(["reset", service, &bundle_id])
            .output()
            .map_err(|err| format!("Couldn't run tccutil: {err}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Couldn't reset {service} entry: {}", stderr.trim()));
        }
        let _ = std::process::Command::new("open").arg(settings_url).spawn();
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = kind;
        Err("Only macOS resets TCC permissions.".into())
    }
}

#[tauri::command]
pub fn buddy_relaunch(app: AppHandle, webview: Webview) -> Result<(), String> {
    check_allowed_window(&webview)?;
    app.request_restart();
    Ok(())
}

/// Start a native macOS drag session carrying the running Misty `.app` bundle (or executable) as
/// a real `file://` URL so users can drag Misty straight into System Settings → Privacy & Security.
#[tauri::command]
pub fn buddy_start_app_drag(app: AppHandle, webview: Webview) -> Result<(), String> {
    check_allowed_window(&webview)?;
    #[cfg(target_os = "macos")]
    {
        let identity = app_identity();
        if identity.app_path.is_empty() {
            return Err("Couldn't locate the running Misty app to drag.".into());
        }
        let label = webview.label().to_string();
        let path_str = identity.app_path;
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = app.clone();
        app.run_on_main_thread(move || {
            let result = macos_drag::begin(&label, &path_str, &handle);
            let _ = tx.send(result);
        })
        .map_err(|err| err.to_string())?;
        rx.recv()
            .map_err(|_| "Native drag session didn't respond.".to_string())?
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Err("Dragging Misty into System Settings is only supported on macOS.".into())
    }
}

#[cfg(target_os = "macos")]
mod macos_drag {
    use std::cell::RefCell;

    use objc2::{
        define_class,
        rc::Retained,
        runtime::{NSObject, ProtocolObject},
        AnyThread, MainThreadMarker, MainThreadOnly,
    };
    use objc2_app_kit::{
        NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession,
        NSDraggingSource, NSEvent, NSEventModifierFlags, NSEventType, NSView, NSWindow,
        NSWorkspace,
    };
    use objc2_foundation::{NSArray, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL};
    use tauri::{AppHandle, Manager};

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        struct MistyAppDragSource;

        unsafe impl NSObjectProtocol for MistyAppDragSource {}

        unsafe impl NSDraggingSource for MistyAppDragSource {
            #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
            fn source_operation_mask(
                &self,
                _session: &NSDraggingSession,
                context: NSDraggingContext,
            ) -> NSDragOperation {
                match context {
                    NSDraggingContext::OutsideApplication => {
                        NSDragOperation::Copy | NSDragOperation::Link
                    }
                    _ => NSDragOperation::Copy,
                }
            }

            #[unsafe(method(draggingSession:endedAtPoint:operation:))]
            fn ended_at_point(
                &self,
                _session: &NSDraggingSession,
                _screen_point: NSPoint,
                _operation: NSDragOperation,
            ) {
                ACTIVE_SOURCE.with(|slot| *slot.borrow_mut() = None);
            }
        }
    );

    impl MistyAppDragSource {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            unsafe { objc2::msg_send![MistyAppDragSource::alloc(mtm), init] }
        }
    }

    thread_local! {
        static ACTIVE_SOURCE: RefCell<Option<Retained<MistyAppDragSource>>> = const { RefCell::new(None) };
    }

    pub(super) fn begin(label: &str, app_path: &str, app: &AppHandle) -> Result<(), String> {
        let mtm = MainThreadMarker::new().ok_or("Drag must start on the main thread.")?;
        let window = app
            .get_webview_window(label)
            .ok_or("Window not found for drag.")?;
        let raw_window = window
            .ns_window()
            .map_err(|err| format!("Couldn't get native window: {err}"))?;
        if raw_window.is_null() {
            return Err("Native window handle was null.".into());
        }
        // SAFETY: we are on the main thread and Tauri guarantees ns_window() returns an NSWindow.
        let ns_window: &NSWindow = unsafe { &*(raw_window as *const NSWindow) };
        let content_view: Retained<NSView> = ns_window
            .contentView()
            .ok_or("Window has no content view.")?;

        let ns_path = NSString::from_str(app_path);
        let file_url = NSURL::fileURLWithPath(&ns_path);
        let writer = ProtocolObject::from_ref(&*file_url);

        let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), writer);
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&ns_path);
        let icon_size = NSSize::new(56.0, 56.0);
        icon.setSize(icon_size);

        let loc_in_window = ns_window.mouseLocationOutsideOfEventStream();
        let loc_in_view = content_view.convertPoint_fromView(loc_in_window, None);
        let frame = NSRect::new(
            NSPoint::new(
                loc_in_view.x - icon_size.width * 0.5,
                loc_in_view.y - icon_size.height * 0.5,
            ),
            icon_size,
        );
        // SAFETY: NSImage is the documented contents type for NSDraggingItem::setDraggingFrame:contents:.
        unsafe {
            item.setDraggingFrame_contents(frame, Some(&icon));
        }

        let ns_app = NSApplication::sharedApplication(mtm);
        let drag_event = ns_app
            .currentEvent()
            .filter(|event| {
                matches!(
                    event.r#type(),
                    NSEventType::LeftMouseDown | NSEventType::LeftMouseDragged
                )
            })
            .or_else(|| {
                NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                    NSEventType::LeftMouseDown,
                    loc_in_window,
                    NSEventModifierFlags::empty(),
                    0.0,
                    ns_window.windowNumber(),
                    None,
                    0,
                    1,
                    1.0,
                )
            })
            .ok_or("Couldn't prepare drag event.")?;

        let source = MistyAppDragSource::new(mtm);
        let source_proto = ProtocolObject::from_ref(&*source);
        ACTIVE_SOURCE.with(|slot| *slot.borrow_mut() = Some(source.clone()));

        let items = NSArray::from_retained_slice(&[item]);
        let session = content_view.beginDraggingSessionWithItems_event_source(
            &items,
            &drag_event,
            source_proto,
        );
        session.setAnimatesToStartingPositionsOnCancelOrFail(true);
        Ok(())
    }
}
