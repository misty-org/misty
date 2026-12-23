//! Cookies, where Misty has no Chromium to keep them.

pub use crate::outside_cookies::{OutsideCookie, SameSite};
use crate::CefBrowserManager;

#[derive(Clone)]
pub struct SiteCookie {
    pub name: String,
    pub domain: String,
    pub secure: bool,
    pub http_only: bool,
    lasts: bool,
}

impl From<OutsideCookie> for SiteCookie {
    fn from(cookie: OutsideCookie) -> Self {
        Self {
            name: cookie.name,
            domain: cookie.domain,
            secure: cookie.secure,
            http_only: cookie.http_only,
            lasts: cookie.expires.is_some(),
        }
    }
}

impl SiteCookie {
    /// Kept after the browser quits, as a lasting sign-in is.
    pub fn lasts(&self) -> bool {
        self.lasts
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
