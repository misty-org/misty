use tauri::{plugin::TauriPlugin, Manager, Runtime};
use url::Url;

pub fn allows(url: &Url, dev_origin: Option<&str>) -> bool {
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost"),
        "http" | "https"
            if matches!(
                url.host_str(),
                Some("tauri.localhost") | Some("misty-view.localhost")
            ) =>
        {
            url.port().is_none() && url.username().is_empty() && url.password().is_none()
        }
        "misty-view" => url.host_str() == Some("localhost"),
        "http" | "https" => {
            dev_origin.is_some_and(|origin| url.origin().ascii_serialization() == origin)
        }
        "blob" => Url::parse(url.path()).is_ok_and(|inner| allows(&inner, dev_origin)),
        "about" => url.as_str() == "about:blank" || url.as_str() == "about:srcdoc",
        _ => false,
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    tauri::plugin::Builder::new("misty-navigation-guard")
        .on_navigation(|webview, url| {
            let dev_origin = cfg!(debug_assertions)
                .then(|| webview.app_handle().config().build.dev_url.as_ref())
                .flatten()
                .map(|dev| dev.origin().ascii_serialization());
            allows(url, dev_origin.as_deref())
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(value: &str) -> Url {
        Url::parse(value).unwrap()
    }

    #[test]
    fn privileged_views_load_only_the_bundled_app() {
        assert!(allows(&url("tauri://localhost/index.html"), None));
        assert!(allows(&url("http://tauri.localhost/settings"), None));
        assert!(allows(&url("https://tauri.localhost/"), None));
        assert!(allows(&url("about:blank"), None));
        assert!(allows(
            &url("blob:tauri://localhost/3f1c0f7e-2c4b-4a6e-9a55-0b1f5f0f8f10"),
            None
        ));
        for denied in [
            "asset://localhost/%2FUsers%2Fme%2FDownloads%2Fpage.html",
            "http://asset.localhost/%2FUsers%2Fme%2FDownloads%2Fpage.html",
            "https://example.com/",
            "http://127.0.0.1:5173/",
            "http://tauri.localhost:8080/",
            "tauri://evil.example/",
            "file:///Users/me/Downloads/page.html",
            "data:text/html,<script>alert(1)</script>",
            "blob:https://example.com/3f1c0f7e-2c4b-4a6e-9a55-0b1f5f0f8f10",
            "ipc://localhost/",
            "javascript:alert(1)",
        ] {
            assert!(!allows(&url(denied), None), "{denied}");
        }
    }

    #[test]
    fn the_dev_server_is_allowed_only_when_configured() {
        let dev = Some("http://127.0.0.1:5173");
        assert!(allows(&url("http://127.0.0.1:5173/"), dev));
        assert!(!allows(&url("http://127.0.0.1:5174/"), dev));
        assert!(!allows(&url("http://localhost:5173/"), dev));
    }
}
