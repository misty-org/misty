//! Cookies read from another browser on this computer.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SameSite {
    Unset,
    None,
    Lax,
    Strict,
}

/// A cookie read from another browser. `expires` is in seconds since 1970.
#[derive(Debug, Clone)]
pub struct OutsideCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub expires: Option<i64>,
    pub same_site: SameSite,
}
