//! Cookies, where Misty has no Chromium to keep them.

pub use crate::outside_cookies::{OutsideCookie, SameSite};
use crate::CefBrowserManager;

#[derive(Clone)]
pub struct SiteCookie {
    pub name: String,
    value: String,
    pub domain: String,
    path: String,
    pub secure: bool,
    pub http_only: bool,
    expires: Option<i64>,
    same_site: SameSite,
}

impl From<OutsideCookie> for SiteCookie {
    fn from(cookie: OutsideCookie) -> Self {
        Self {
            name: cookie.name,
            value: cookie.value,
            domain: cookie.domain,
            path: if cookie.path.starts_with('/') {
                cookie.path
            } else {
                "/".to_owned()
            },
            secure: cookie.secure,
            http_only: cookie.http_only,
            expires: cookie.expires,
            same_site: cookie.same_site,
        }
    }
}

impl SiteCookie {
    /// Kept after the browser quits, as a lasting sign-in is.
    pub fn lasts(&self) -> bool {
        self.expires.is_some()
    }

    pub fn to_outside_cookie(&self) -> OutsideCookie {
        OutsideCookie {
            name: self.name.clone(),
            value: self.value.clone(),
            domain: self.domain.clone(),
            path: self.path.clone(),
            secure: self.secure,
            http_only: self.http_only,
            expires: self.expires,
            same_site: self.same_site,
        }
    }
}

pub fn read(
    _manager: &CefBrowserManager,
    _profile: &str,
    _done: impl FnOnce(Vec<SiteCookie>) + Send + 'static,
) -> Result<(), String> {
    Err(crate::UNAVAILABLE.to_owned())
}

pub fn remove(
    _manager: &CefBrowserManager,
    _profile: &str,
    _picks: impl Fn(&str) -> bool + Send + Sync + 'static,
    _done: impl FnOnce() + Send + 'static,
) -> Result<(), String> {
    Err(crate::UNAVAILABLE.to_owned())
}

pub fn write(
    _manager: &CefBrowserManager,
    _profile: &str,
    _cookies: Vec<SiteCookie>,
    _done: impl FnOnce(usize) + Send + 'static,
) -> Result<(), String> {
    Err(crate::UNAVAILABLE.to_owned())
}
