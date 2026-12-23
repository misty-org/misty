use tauri::{Runtime, Webview};

pub fn page_process_ended<R: Runtime>(webview: &Webview<R>) {
    let label = webview.label();
    eprintln!("[misty] the engine ended the content process of {label}; reloading it");
    if let Err(error) = webview.reload() {
        eprintln!("[misty] could not reload {label}: {error}");
    }
}

#[cfg(windows)]
pub fn watch_page_process<R: Runtime>(webview: &Webview<R>) {
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PROCESS_FAILED_KIND,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
        },
        ProcessFailedEventHandler,
    };
    let target = webview.clone();
    let _ = webview.with_webview(move |platform| {
        let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if let Some(args) = args {
                // SAFETY: event arguments are valid for the handler's duration.
                let _ = unsafe { args.ProcessFailedKind(&mut kind) };
            }
            if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
            {
                page_process_ended(&target);
            }
            Ok(())
        }));
        // SAFETY: the controller is live during this UI-thread callback.
        let _ = unsafe {
            platform.controller().CoreWebView2().and_then(|core| {
                let mut token = Default::default();
                core.add_ProcessFailed(&handler, &mut token)
            })
        };
    });
}

#[cfg(target_os = "linux")]
pub fn watch_page_process<R: Runtime>(webview: &Webview<R>) {
    use webkit2gtk::{WebProcessTerminationReason, WebViewExt as _};
    let target = webview.clone();
    let _ = webview.with_webview(move |platform| {
        platform
            .inner()
            .connect_web_process_terminated(move |_, reason| {
                if reason != WebProcessTerminationReason::TerminatedByApi {
                    page_process_ended(&target);
                }
            });
    });
}
