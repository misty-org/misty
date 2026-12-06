#![allow(unexpected_cfgs)]
use objc::{msg_send, sel, sel_impl};
use objc2_foundation::{NSHTTPURLResponse, NSString};
use objc2_web_kit::{WKNavigationResponse, WKNavigationResponsePolicy};
use tauri::Webview;

const DELEGATE_CLASS: &str = "MistyAttachmentNavigationDelegate";

fn is_attachment(value: &str) -> bool {
    value
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("attachment")
}

extern "C" fn response_policy(
    delegate: &objc::runtime::Object,
    _selector: objc::runtime::Sel,
    webview: *mut objc::runtime::Object,
    response: *mut objc::runtime::Object,
    handler: *mut objc::runtime::Object,
) {
    unsafe {
        let navigation = &*response.cast::<WKNavigationResponse>();
        let raw = navigation.response();
        let attachment = raw
            .downcast_ref::<NSHTTPURLResponse>()
            .and_then(|http| {
                http.valueForHTTPHeaderField(&NSString::from_str("Content-Disposition"))
            })
            .is_some_and(|value| is_attachment(&value.to_string()));
        if attachment {
            let block = &*handler.cast::<block2::Block<dyn Fn(WKNavigationResponsePolicy)>>();
            block.call((WKNavigationResponsePolicy::Download,));
            return;
        }
        let superclass = objc::runtime::Class::get(DELEGATE_CLASS)
            .unwrap()
            .superclass()
            .unwrap();
        let _: () = msg_send![super(delegate, superclass), webView: webview
            decidePolicyForNavigationResponse: response decisionHandler: handler];
    }
}

extern "C" fn load_failed(
    delegate: &objc::runtime::Object,
    _selector: objc::runtime::Sel,
    webview: *mut objc::runtime::Object,
    navigation: *mut objc::runtime::Object,
    error: *mut objc::runtime::Object,
) {
    crate::browser::web_tabs::page_failed(webview, error);
    unsafe {
        let loading: objc::runtime::BOOL = msg_send![webview, isLoading];
        if loading != objc::runtime::NO {
            return;
        }
        let _: () = msg_send![delegate, webView: webview didFinishNavigation: navigation];
    }
}

pub(in crate::browser) fn install(webview: &Webview) -> Result<(), String> {
    webview.with_webview(|native| unsafe {
        crate::browser::pages::macos::webkit_hooks::install();
        let view = native.inner() as *mut objc::runtime::Object;
        let delegate: *mut objc::runtime::Object = msg_send![view, navigationDelegate];
        if delegate.is_null() || (*delegate).class().name() == DELEGATE_CLASS { return; }
        let subclass = objc::runtime::Class::get(DELEGATE_CLASS).unwrap_or_else(|| {
            let mut declaration = objc::declare::ClassDecl::new(DELEGATE_CLASS, (*delegate).class())
                .expect("unique attachment delegate class");
            declaration.add_method(sel!(webView:decidePolicyForNavigationResponse:decisionHandler:),
                response_policy as extern "C" fn(&objc::runtime::Object, objc::runtime::Sel,
                    *mut objc::runtime::Object, *mut objc::runtime::Object, *mut objc::runtime::Object));
            for selector in [
                sel!(webView:didFailNavigation:withError:),
                sel!(webView:didFailProvisionalNavigation:withError:),
            ] {
                declaration.add_method(selector,
                    load_failed as extern "C" fn(&objc::runtime::Object, objc::runtime::Sel,
                        *mut objc::runtime::Object, *mut objc::runtime::Object, *mut objc::runtime::Object));
            }
            declaration.register()
        });
        extern "C" {
            fn object_setClass(object: *mut objc::runtime::Object, class: *const objc::runtime::Class) -> *const objc::runtime::Class;
        }
        object_setClass(delegate, subclass);
        let _: () = msg_send![view, setNavigationDelegate: std::ptr::null_mut::<objc::runtime::Object>()];
        let _: () = msg_send![view, setNavigationDelegate: delegate];
    }).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::is_attachment;
    #[test]
    fn requires_attachment_disposition_not_a_filename_substring() {
        assert!(is_attachment("Attachment; filename=\"catalog.pdf\""));
        assert!(is_attachment(" attachment "));
        assert!(!is_attachment("inline; filename=\"attachment.pdf\""));
        assert!(!is_attachment("attachment-preview"));
        assert!(!is_attachment(""));
    }
}
