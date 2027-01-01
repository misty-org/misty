//! Whether a page asks someone to sign in. Such a page is for the owner alone: no step reads, pictures
//! or clicks it.

use misty_cef::bot_network_lock::detect_auth_required;
use serde_json::{json, Value};
use tauri::AppHandle;
use url::Url;

use super::{BotPage, Step};
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::agent_pages::page_agent::call;
use crate::browser::bot_browser;

pub(in crate::browser) const STILL_LOADING: &str =
    "The page is still loading. Use browser_wait, then try again.";

/// Finds a password or one-time code field that shows, also inside shadow roots and frames of the same
/// site. It answers with "true" or "false".
const SECRET_FIELDS: &str = r#"
const SECRET = 'input[type="password" i], input[autocomplete~="one-time-code" i], input[autocomplete~="current-password" i], input[autocomplete~="new-password" i]';
const shows = (field) => {
    const box = field.getBoundingClientRect();
    const style = getComputedStyle(field);
    return box.width > 0 && box.height > 0 && style.visibility !== "hidden" && style.display !== "none";
};
const asks = (root, depth) => {
    if (depth > 12) return true;
    for (const field of root.querySelectorAll(SECRET)) if (shows(field)) return true;
    for (const el of root.querySelectorAll("*")) {
        if (el.shadowRoot && asks(el.shadowRoot, depth + 1)) return true;
        if (el.tagName === "IFRAME" || el.tagName === "FRAME") {
            let inside = null;
            try { inside = el.contentDocument; } catch { inside = null; }
            if (inside && asks(inside, depth + 1)) return true;
        }
    }
    return false;
};
return JSON.stringify(asks(document, 0));
"#;

/// Whether the page, or a frame in it, shows a password or one-time code field. A page that can't be
/// asked is an error, never a "no".
pub(crate) async fn shows_secret_field(view: &AgentPage) -> Result<bool, String> {
    if view.beside(None, SECRET_FIELDS.to_owned()).await? == "true" {
        return Ok(true);
    }
    for frame in view.frames().await {
        // A frame can go away while it is asked. Its text is never read either way.
        let asked = view
            .beside(Some(frame.id), SECRET_FIELDS.to_owned())
            .await
            .unwrap_or_default();
        if asked == "true" {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(in crate::browser) async fn asks(view: &AgentPage, url: &Url) -> Result<bool, String> {
    if by_address(url) {
        return Ok(true);
    }
    let unsure = |_: String| STILL_LOADING.to_owned();
    if shows_secret_field(view).await.map_err(unsure)? {
        return Ok(true);
    }
    // Direct CDP check for password/OTP/sign-in forms without the removed page runtime.
    let found = view
        .evaluate(
            "(() => ({ hasPass: Boolean(document.querySelector('input[type=\"password\"], input[autocomplete=\"current-password\"], input[autocomplete=\"one-time-code\"]')) }))()"
                .to_owned(),
        )
        .await
        .map_err(unsure)?;
    Ok(found["hasPass"] == true)
}

/// Whether the address alone is a sign-in page's: a sign-in service, or a path that ends in one.
/// Words elsewhere in it, such as a project called "login-form", say nothing.
pub(super) fn by_address(url: &Url) -> bool {
    let address = clean(url).to_string();
    let host = url.host_str().unwrap_or("");
    let last = url
        .path_segments()
        .and_then(|mut parts| parts.rfind(|part| !part.is_empty()))
        .unwrap_or("")
        .to_ascii_lowercase();
    detect_auth_required(host, &address, &address, None, false).is_some()
        || matches!(
            last.as_str(),
            "login" | "log-in" | "signin" | "sign-in" | "sign_in" | "sso" | "mfa" | "2fa" | "otp"
        )
}

/// An address without the parts that can hold a sign-in's secrets.
pub(in crate::browser) fn clean(url: &Url) -> Url {
    let mut clean = url.clone();
    clean.set_query(None);
    clean.set_fragment(None);
    clean
}

/// Tells the agent to ask for a sign-in, and marks the Bot's website as waiting for its owner.
pub(super) async fn answer(
    app: &AppHandle,
    step: &Step,
    view: &AgentPage,
    page: &BotPage,
    url: &Url,
) -> Value {
    if !page.site.is_empty() {
        bot_browser::mark_needs_you(app, &step.account, &step.bot_id, &page.site).await;
    }
    describe(view.id(), page, url)
}

pub(super) fn describe(tab: &str, page: &BotPage, url: &Url) -> Value {
    let message = if page.site.is_empty() {
        "This page asks someone to sign in, and pages on the open web are signed out. You can't read it. Use another page.".to_owned()
    } else {
        format!(
            "This page asks someone to sign in, so you can't read, picture or click it. Call browser_sign_in with {}, then open the page again.",
            page.site
        )
    };
    json!({
        "tabId": tab,
        "url": clean(url).to_string(),
        "title": "Sign-in needed",
        "needsSignIn": true,
        "message": message,
    })
}
