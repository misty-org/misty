use std::{cell::RefCell, collections::HashMap, path::Path};

use tauri::Webview;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2DownloadOperation, ICoreWebView2_4, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED, COREWEBVIEW2_DOWNLOAD_STATE,
    COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED,
};
use webview2_com::{
    BytesReceivedChangedEventHandler, DownloadStartingEventHandler, StateChangedEventHandler,
};
use windows::core::{Interface, BOOL};

use super::control;
use crate::browser::pages::windows::webview2::owned_string;

thread_local! {
    static OPERATIONS: RefCell<HashMap<String, ICoreWebView2DownloadOperation>> =
        RefCell::new(HashMap::new());
}

pub(in crate::browser) fn install(webview: &Webview) -> Result<(), String> {
    webview
        .with_webview(|platform| {
            // SAFETY: the controller is live during this UI-thread callback.
            let Ok(core) = (unsafe { platform.controller().CoreWebView2() }) else {
                return;
            };
            let Ok(core) = core.cast::<ICoreWebView2_4>() else {
                return;
            };
            let handler = DownloadStartingEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut cancel = BOOL(0);
                // SAFETY: event arguments are valid for the handler's duration.
                unsafe { args.Cancel(&mut cancel)? };
                if cancel.as_bool() {
                    return Ok(());
                }
                // SAFETY: as above.
                let operation = unsafe { args.DownloadOperation()? };
                watch(&operation);
                let _ = claim(&operation);
                Ok(())
            }));
            let mut token = Default::default();
            // SAFETY: the WebView is live during this UI-thread callback.
            let _ = unsafe { core.add_DownloadStarting(&handler, &mut token) };
        })
        .map_err(|error| error.to_string())
}

fn claim(operation: &ICoreWebView2DownloadOperation) -> Option<String> {
    let known = OPERATIONS.with(|operations| {
        operations
            .borrow()
            .iter()
            .find(|(_, value)| *value == operation)
            .map(|(id, _)| id.clone())
    });
    if known.is_some() {
        return known;
    }
    // SAFETY: the operation is live on the UI thread.
    let path = unsafe { owned_string(|value| operation.ResultFilePath(value)) }?;
    let id = control::id_for_path(Path::new(&path))?;
    OPERATIONS.with(|operations| {
        operations
            .borrow_mut()
            .insert(id.clone(), operation.clone())
    });
    Some(id)
}

fn watch(operation: &ICoreWebView2DownloadOperation) {
    let bytes = BytesReceivedChangedEventHandler::create(Box::new(move |operation, _| {
        let Some(operation) = operation else {
            return Ok(());
        };
        let Some(target) = claim(&operation) else {
            return Ok(());
        };
        let (mut received, mut total) = (0i64, 0i64);
        // SAFETY: the operation is valid for the handler's duration.
        unsafe {
            operation.BytesReceived(&mut received)?;
            operation.TotalBytesToReceive(&mut total)?;
        }
        control::report(
            &target,
            received.max(0) as u64,
            (total > 0).then_some(total as u64),
        );
        Ok(())
    }));
    let state = StateChangedEventHandler::create(Box::new(move |operation, _| {
        let Some(operation) = operation else {
            return Ok(());
        };
        let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
        let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
        // SAFETY: as above.
        unsafe {
            operation.State(&mut state)?;
            operation.InterruptReason(&mut reason)?;
        }
        let paused = state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED
            && reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED;
        if state != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS && !paused {
            OPERATIONS.with(|operations| {
                operations
                    .borrow_mut()
                    .retain(|_, value| *value != operation)
            });
        }
        Ok(())
    }));
    let mut token = Default::default();
    // SAFETY: the operation is live on the UI thread.
    unsafe {
        let _ = operation.add_BytesReceivedChanged(&bytes, &mut token);
        let _ = operation.add_StateChanged(&state, &mut token);
    }
}

fn operation(id: &str) -> Result<ICoreWebView2DownloadOperation, String> {
    OPERATIONS
        .with(|operations| operations.borrow().get(id).cloned())
        .ok_or_else(|| "This download has already ended.".to_owned())
}

pub(crate) fn pause(id: &str) -> Result<(), String> {
    // SAFETY: called on the UI thread that owns the operation.
    unsafe { operation(id)?.Pause() }.map_err(|error| error.to_string())
}

pub(crate) fn resume(id: &str) -> Result<(), String> {
    let operation = operation(id)?;
    let mut can = BOOL(0);
    // SAFETY: as above.
    unsafe { operation.CanResume(&mut can) }.map_err(|error| error.to_string())?;
    if !can.as_bool() {
        return Err("This download can't carry on. Start it again.".to_owned());
    }
    // SAFETY: as above.
    unsafe { operation.Resume() }.map_err(|error| error.to_string())
}

pub(crate) fn stop(id: &str, _paused: bool) -> Result<(), String> {
    let operation = operation(id)?;
    // SAFETY: as above.
    unsafe { operation.Cancel() }.map_err(|error| error.to_string())?;
    OPERATIONS.with(|operations| operations.borrow_mut().remove(id));
    Ok(())
}
