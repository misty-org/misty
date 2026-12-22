use std::{cell::RefCell, collections::HashMap};


use webview2_com::Microsoft::Web::WebView2::Win32::
ICoreWebView2DownloadOperation

;







thread_local! {
    static OPERATIONS: RefCell<HashMap<String, ICoreWebView2DownloadOperation>> =
        RefCell::new(HashMap::new());
}

