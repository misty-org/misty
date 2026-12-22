


use tauri::Webview;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
use windows as platform;

#[cfg(not(any(target_os = "macos", windows)))]
const NOT_HERE: &str = "This system's browser can't do that.";

pub(crate) fn set_zoom(view: &Webview, zoom: f64) -> Result<(), String> {
    #[cfg(any(target_os = "macos", windows))]
    {
        platform::set_zoom(view, zoom)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (view, zoom);
        Err(NOT_HERE.into())
    }
}

#[cfg(test)]
#[cfg(windows)]
mod tests {
    use serde_json::json;

    #[test]
    fn cookies_are_picked_by_name_path_and_domain() {
        let cookie = json!({"name": "a", "path": "/", "domain": ".shop.example.com"});
        assert!(super::cookie_applies(&cookie, &json!({"name": "a"}), false));
        assert!(!super::cookie_applies(
            &cookie,
            &json!({"name": "b"}),
            false
        ));
        assert!(super::cookie_applies(&cookie, &json!({"name": "b"}), true));
        assert!(super::cookie_applies(
            &cookie,
            &json!({"domain": "www.shop.example.com"}),
            false
        ));
        assert!(!super::cookie_applies(
            &cookie,
            &json!({"domain": "example.com"}),
            false
        ));
    }
}
