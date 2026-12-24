//! Reading one profile's cookies and carrying a site's into another. Values stay in this process.
//! Everything here runs on Chromium's UI thread.

use crate::live::cookies_on_ui_thread;
pub use crate::outside_cookies::{OutsideCookie, SameSite};
use crate::CefBrowserManager;
use cef::rc::Rc;
use cef::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct SiteCookie {
    pub name: String,
    value: String,
    /// Starts with a dot when subdomains get it too.
    pub domain: String,
    path: String,
    pub secure: bool,
    pub http_only: bool,
    expires: Option<i64>,
    same_site: CookieSameSite,
}

/// Seconds between 1601, where Chromium's clock starts, and 1970.
const CHROMIUM_EPOCH: i64 = 11_644_473_600;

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
            expires: cookie.expires.map(|seconds| {
                seconds
                    .saturating_add(CHROMIUM_EPOCH)
                    .saturating_mul(1_000_000)
            }),
            same_site: match cookie.same_site {
                // Chromium refuses a cookie open to every site unless it is secure.
                SameSite::None if cookie.secure => CookieSameSite::NO_RESTRICTION,
                SameSite::None | SameSite::Unset => CookieSameSite::UNSPECIFIED,
                SameSite::Lax => CookieSameSite::LAX_MODE,
                SameSite::Strict => CookieSameSite::STRICT_MODE,
            },
        }
    }
}

impl SiteCookie {
    /// Kept after the browser quits, as a lasting sign-in is.
    pub fn lasts(&self) -> bool {
        self.expires.is_some()
    }

    /// Converts a live Chromium cookie back into an `OutsideCookie` so it can be
    /// sealed in `BotProfileVault` and hydrated again across restarts.
    pub fn to_outside_cookie(&self) -> OutsideCookie {
        let expires = self
            .expires
            .map(|micros| micros.div_euclid(1_000_000).saturating_sub(CHROMIUM_EPOCH));
        let same_site = if self.same_site == CookieSameSite::NO_RESTRICTION {
            SameSite::None
        } else if self.same_site == CookieSameSite::LAX_MODE {
            SameSite::Lax
        } else if self.same_site == CookieSameSite::STRICT_MODE {
            SameSite::Strict
        } else {
            SameSite::Unset
        };
        OutsideCookie {
            name: self.name.clone(),
            value: self.value.clone(),
            domain: self.domain.clone(),
            path: if self.path.starts_with('/') {
                self.path.clone()
            } else {
                "/".to_owned()
            },
            secure: self.secure,
            http_only: self.http_only,
            expires,
            same_site,
        }
    }
}

type Done = Box<dyn FnOnce(Vec<SiteCookie>) + Send>;

/// Chromium lets go of the visitor when it has seen every cookie, and at once when there are none.
struct Found {
    cookies: Mutex<Vec<SiteCookie>>,
    done: Mutex<Option<Done>>,
}

impl Drop for Found {
    fn drop(&mut self) {
        let cookies = self
            .cookies
            .get_mut()
            .map(std::mem::take)
            .unwrap_or_default();
        if let Some(done) = self.done.get_mut().ok().and_then(Option::take) {
            done(cookies);
        }
    }
}

type Picks = Arc<dyn Fn(&str) -> bool + Send + Sync>;

wrap_cookie_visitor! {
    struct Visitor {
        found: Arc<Found>,
        picks: Picks,
        remove: bool,
    }

    impl CookieVisitor {
        fn visit(
            &self,
            cookie: Option<&Cookie>,
            _count: ::std::os::raw::c_int,
            _total: ::std::os::raw::c_int,
            delete_cookie: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let Some(cookie) = cookie else {
                return 1;
            };
            let domain = cookie.domain.to_string();
            if !(self.picks)(&domain) {
                return 1;
            }
            if let Some(delete) = delete_cookie.filter(|_| self.remove) {
                *delete = 1;
            }
            if let Ok(mut found) = self.found.cookies.lock() {
                found.push(SiteCookie {
                    name: cookie.name.to_string(),
                    value: cookie.value.to_string(),
                    domain,
                    path: cookie.path.to_string(),
                    secure: cookie.secure != 0,
                    http_only: cookie.httponly != 0,
                    expires: (cookie.has_expires != 0).then_some(cookie.expires.val),
                    same_site: cookie.same_site,
                });
            }
            1
        }
    }
}

fn visit(
    manager: &CefBrowserManager,
    profile: &str,
    picks: Picks,
    remove: bool,
    done: Done,
) -> Result<(), String> {
    let cookies = cookies_on_ui_thread(manager, profile)?;
    let found = Arc::new(Found {
        cookies: Mutex::new(Vec::new()),
        done: Mutex::new(Some(done)),
    });
    let mut visitor = Visitor::new(found, picks, remove);
    cookies.visit_all_cookies(Some(&mut visitor));
    Ok(())
}

/// Every cookie of a profile, for telling which sites it is signed in to.
pub fn read(
    manager: &CefBrowserManager,
    profile: &str,
    done: impl FnOnce(Vec<SiteCookie>) + Send + 'static,
) -> Result<(), String> {
    visit(manager, profile, Arc::new(|_| true), false, Box::new(done))
}

/// Forgets the cookies of the domains `picks` names.
pub fn remove(
    manager: &CefBrowserManager,
    profile: &str,
    picks: impl Fn(&str) -> bool + Send + Sync + 'static,
    done: impl FnOnce() + Send + 'static,
) -> Result<(), String> {
    visit(
        manager,
        profile,
        Arc::new(picks),
        true,
        Box::new(move |_| done()),
    )
}

type KeptDone = Box<dyn FnOnce(usize) + Send>;

/// Every cookie's answer holds this, so it ends once Chromium has answered them all.
struct Kept {
    count: AtomicUsize,
    done: Mutex<Option<KeptDone>>,
}

impl Drop for Kept {
    fn drop(&mut self) {
        let count = *self.count.get_mut();
        if let Some(done) = self.done.get_mut().ok().and_then(Option::take) {
            done(count);
        }
    }
}

wrap_set_cookie_callback! {
    struct Answered {
        kept: Arc<Kept>,
    }

    impl SetCookieCallback {
        fn on_complete(&self, success: ::std::os::raw::c_int) {
            if success != 0 {
                self.kept.count.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// Puts cookies from elsewhere into this profile. `done` learns how many Chromium kept.
pub fn write(
    manager: &CefBrowserManager,
    profile: &str,
    cookies: Vec<SiteCookie>,
    done: impl FnOnce(usize) + Send + 'static,
) -> Result<(), String> {
    let target = cookies_on_ui_thread(manager, profile)?;
    let kept = Arc::new(Kept {
        count: AtomicUsize::new(0),
        done: Mutex::new(Some(Box::new(done))),
    });
    for cookie in cookies {
        let host = cookie.domain.trim_start_matches('.');
        let scheme = if cookie.secure { "https" } else { "http" };
        let url = format!("{scheme}://{host}{}", cookie.path);
        // Without a domain of its own, a cookie stays with this exact host.
        let domain = if cookie.domain.starts_with('.') {
            cookie.domain.as_str()
        } else {
            ""
        };
        let made = Cookie {
            name: CefString::from(cookie.name.as_str()),
            value: CefString::from(cookie.value.as_str()),
            domain: CefString::from(domain),
            path: CefString::from(cookie.path.as_str()),
            secure: i32::from(cookie.secure),
            httponly: i32::from(cookie.http_only),
            has_expires: i32::from(cookie.expires.is_some()),
            expires: Basetime {
                val: cookie.expires.unwrap_or_default(),
            },
            same_site: cookie.same_site,
            ..Default::default()
        };
        let mut answered = Answered::new(kept.clone());
        target.set_cookie(
            Some(&CefString::from(url.as_str())),
            Some(&made),
            Some(&mut answered),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outside(secure: bool, same_site: SameSite) -> SiteCookie {
        OutsideCookie {
            name: "sid".into(),
            value: "1".into(),
            domain: ".example.com".into(),
            path: String::new(),
            secure,
            http_only: true,
            expires: Some(0),
            same_site,
        }
        .into()
    }

    #[test]
    fn outside_cookies_take_chromiums_clock_and_rules() {
        let cookie = outside(true, SameSite::None);
        assert_eq!(cookie.expires, Some(11_644_473_600_000_000));
        assert_eq!(cookie.path, "/");
        assert!(cookie.same_site == CookieSameSite::NO_RESTRICTION);
        assert!(outside(false, SameSite::None).same_site == CookieSameSite::UNSPECIFIED);

        let round_trip = cookie.to_outside_cookie();
        assert_eq!(round_trip.name, "sid");
        assert_eq!(round_trip.value, "1");
        assert_eq!(round_trip.domain, ".example.com");
        assert_eq!(round_trip.path, "/");
        assert_eq!(round_trip.expires, Some(0));
        assert!(matches!(round_trip.same_site, SameSite::None));
    }
}
