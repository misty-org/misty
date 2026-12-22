





use tauri::Webview;
use webview2_com::

Microsoft::Web::WebView2::Win32::{ICoreWebView2, ICoreWebView2Controller}
;






#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CdpError {
    Unavailable,
    Timeout,
    TooLarge,
    Invalid,
}

impl CdpError {
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Unavailable => "The page is not available.",
            Self::Timeout => "The page did not respond in time.",
            Self::TooLarge => "The page's answer was too large.",
            Self::Invalid => "The page returned an unexpected answer.",
        }
    }
}

impl From<windows::core::Error> for CdpError {
    fn from(_: windows::core::Error) -> Self {
        Self::Unavailable
    }
}

impl From<CdpError> for String {
    fn from(error: CdpError) -> Self {
        error.message().to_owned()
    }
}

pub(crate) async fn with_core<T: Send + 'static>(
    view: &Webview,
    body: impl FnOnce(&ICoreWebView2, &ICoreWebView2Controller) -> Result<T, CdpError> + Send + 'static,
) -> Result<T, CdpError> {
    let (send, receive) = tokio::sync::oneshot::channel();
    view.with_webview(move |platform| {
        let controller = platform.controller();
        // SAFETY: the controller is live for the duration of this UI-thread callback.
        let result = unsafe { controller.CoreWebView2() }
            .map_err(|_| CdpError::Unavailable)
            .and_then(|core| body(&core, &controller));
        let _ = send.send(result);
    })
    .map_err(|_| CdpError::Unavailable)?;
    receive.await.map_err(|_| CdpError::Unavailable)?
}

