//! Which sites the person is signed in to, and the ones they let agents use.
//!
//! Agents browse in a profile of their own. They may always know the names of the sites, never a
//! cookie. For a site the person allowed, its sign-in is carried over just before an agent's page
//! goes there, so it is as fresh as the person's own.

use crate::browser::{AgentPage, BrowserAgentExecuteRequest, BrowserSessionState};
use misty_cef::cookies::{self, SiteCookie};
use misty_cef::CefBrowserManager;
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::Arc;
use tauri::{AppHandle, Manager, Webview};
use url::Url;

const UNAVAILABLE: &str = "Your sign-ins are unavailable.";

#[derive(Debug, Serialize, PartialEq)]
pub struct SignIn {
    site: String,
    /// The person lets agents use it.
    allowed: bool,
}

/// The site a host belongs to: `gist.github.com` is `github.com`.
pub(crate) fn site_of(host: &str) -> Option<String> {
    let host = host.trim_start_matches('.').trim_end_matches('.');
    psl::domain_str(&host.to_ascii_lowercase()).map(str::to_owned)
}

fn signs_in(cookie: &SiteCookie) -> bool {
    cookie.http_only && cookie.secure && cookie.lasts() && names_a_session(&cookie.name)
}

fn names_a_session(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if says(&[
        "csrf", "xsrf", "anon", "guest", "visitor", "rollout", "consent", "device",
    ]) {
        return false;
    }
    matches!(name.as_str(), "xs" | "li_at" | "d")
        || says(&[
            "session", "sess", "sid", "auth", "token", "login", "logged", "jwt", "sso", "identity",
            "remember",
        ])
}

pub(crate) fn valid(store: &str) -> Result<&str, String> {
    let hex = store.len() == 64
        && store
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    hex.then_some(store).ok_or_else(|| UNAVAILABLE.to_owned())
}

/// The agents' profile beside one person's. It lives in memory, so nothing of it stays on disk,
/// and two people on one computer never share it.
pub(crate) fn agents_profile(store: Option<&str>) -> String {
    match store.and_then(|store| valid(store).ok()) {
        Some(store) => format!("{}-{}", misty_cef::profile::AGENTS, &store[..32]),
        None => misty_cef::profile::AGENTS.to_owned(),
    }
}

fn allowed(connection: &Connection, store: &str) -> Result<BTreeSet<String>, String> {
    let mut statement = connection
        .prepare("SELECT site FROM agent_signins WHERE store = ?1")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([store], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    Ok(rows.filter_map(Result::ok).collect())
}

fn allow(connection: &Connection, store: &str, site: &str, yes: bool) -> Result<(), String> {
    let sql = if yes {
        "INSERT OR IGNORE INTO agent_signins (store, site) VALUES (?1, ?2)"
    } else {
        "DELETE FROM agent_signins WHERE store = ?1 AND site = ?2"
    };
    connection
        .execute(sql, params![store, site])
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn chromium() -> Result<Arc<CefBrowserManager>, String> {
    CefBrowserManager::global()
        .filter(|chromium| chromium.is_initialized())
        .ok_or_else(|| UNAVAILABLE.to_owned())
}

/// Starts cookie work on the main thread and waits for its answer.
async fn ask<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(&CefBrowserManager, Box<dyn FnOnce(T) + Send>) -> Result<(), String>
        + Send
        + 'static,
) -> Result<T, String> {
    let chromium = chromium()?;
    let (send, receive) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = work(
            &chromium,
            Box::new(move |answer| {
                let _ = send.send(answer);
            }),
        );
    })
    .map_err(|error| error.to_string())?;
    tokio::time::timeout(std::time::Duration::from_secs(10), receive)
        .await
        .map_err(|_| UNAVAILABLE.to_owned())?
        .map_err(|_| UNAVAILABLE.to_owned())
}

async fn cookies_of(app: &AppHandle, profile: String) -> Result<Vec<SiteCookie>, String> {
    ask(app, move |chromium, done| {
        cookies::read(chromium, &profile, done)
    })
    .await
}

async fn list(app: &AppHandle, store: &str) -> Result<Vec<SignIn>, String> {
    let allowed = allowed(&*crate::browser::web_history::history()?, store)?;
    let mut sites: BTreeSet<String> = cookies_of(app, store.to_owned())
        .await?
        .iter()
        .filter(|cookie| signs_in(cookie))
        .filter_map(|cookie| site_of(&cookie.domain))
        .collect();
    sites.extend(allowed.iter().cloned());
    Ok(sites
        .into_iter()
        .map(|site| SignIn {
            allowed: allowed.contains(&site),
            site,
        })
        .collect())
}

/// Carries one site's cookies from the person's profile to the agents'.
async fn carry(app: &AppHandle, store: &str, site: String) -> Result<(), String> {
    let cookies: Vec<_> = cookies_of(app, store.to_owned())
        .await?
        .into_iter()
        .filter(|cookie| site_of(&cookie.domain).as_deref() == Some(site.as_str()))
        .collect();
    let profile = agents_profile(Some(store));
    ask(app, move |chromium, done| {
        cookies::write(chromium, &profile, cookies, move |_| done(()))
    })
    .await
}

async fn take_back(app: &AppHandle, store: &str, site: String) -> Result<(), String> {
    let profile = agents_profile(Some(store));
    ask(app, move |chromium, done| {
        cookies::remove(
            chromium,
            &profile,
            move |domain| site_of(domain).as_deref() == Some(site.as_str()),
            move || done(()),
        )
    })
    .await
}

fn store_of_page(app: &AppHandle, id: &str) -> Option<String> {
    app.state::<BrowserSessionState>()
        .sessions
        .lock()
        .ok()?
        .get(id)?
        .person_store
        .clone()
}

/// Before an agent's page goes somewhere: if the person allowed that site, it arrives signed in.
pub(crate) async fn prepare(app: &AppHandle, store: Option<&str>, url: &Url) {
    let Some((store, site)) = store.zip(url.host_str().and_then(site_of)) else {
        return;
    };
    let known = crate::browser::web_history::history()
        .and_then(|connection| allowed(&connection, store))
        .is_ok_and(|sites| sites.contains(&site));
    if known {
        let _ = carry(app, store, site).await;
    }
}

pub(crate) async fn prepare_page(app: &AppHandle, id: &str, url: &Url) {
    let store = store_of_page(app, id);
    prepare(app, store.as_deref(), url).await;
}

/// Says which cookies in an agent's page belong to the person.
pub(crate) fn lent_to(app: &AppHandle, id: &str) -> impl Fn(&str) -> bool {
    let sites = store_of_page(app, id)
        .and_then(|store| {
            let connection = crate::browser::web_history::history().ok()?;
            allowed(&connection, &store).ok()
        })
        .unwrap_or_default();
    move |domain| site_of(domain).is_some_and(|site| sites.contains(&site))
}

fn refused(code: &str, message: String) -> Value {
    json!({"status": "failure", "attempted": false, "tool_error": {"code": code, "message": message}})
}

/// The agents' tool: the names of the sites, and asking to use one.
pub(crate) async fn tool(
    app: &AppHandle,
    page: &AgentPage,
    request: &BrowserAgentExecuteRequest,
) -> Result<Value, String> {
    let Some(store) = store_of_page(app, page.id()) else {
        return Ok(json!({"sites": []}));
    };
    let sites = list(app, &store).await?;
    if request.input["action"] != "use" {
        return Ok(json!({ "sites": sites }));
    }
    let asked = request.input["site"].as_str().unwrap_or("").trim();
    let Some(site) = site_of(asked) else {
        return Ok(refused(
            "browser_signin_invalid",
            "Give the site's name, such as github.com.".to_owned(),
        ));
    };
    let Some(found) = sites.iter().find(|known| known.site == site) else {
        return Ok(refused(
            "browser_signin_missing",
            format!("The person doesn't look signed in to {site} in Misty's Browser."),
        ));
    };
    if !found.allowed {
        use crate::browser::agent_pages::action_confirm as confirm;
        let question = confirm::ToolAsk {
            account: request
                .policy
                .call
                .as_ref()
                .map_or("", |call| call.facts.account.as_str()),
            kind: "account",
            control: "",
            reason: "Your agents can then use this sign-in until you turn it off.",
            site: &site,
            agent_id: &request.agent_id,
            task_id: request.input["__mistyTaskId"].as_str().unwrap_or(""),
            conversation_id: request
                .policy
                .call
                .as_ref()
                .map_or("", |call| call.facts.conversation_id.as_str()),
        };
        match confirm::ask_tool(app, question).await {
            confirm::Answer::Allowed => {
                allow(
                    &*crate::browser::web_history::history()?,
                    &store,
                    &site,
                    true,
                )?;
                tell(app, &store);
            }
            confirm::Answer::Refused => {
                return Ok(refused(
                    "browser_signin_declined",
                    format!("The person said no to using their {site} sign-in. Don't ask again."),
                ))
            }
            confirm::Answer::Unanswered => {
                return Ok(refused(
                    "browser_signin_unanswered",
                    format!("The person hasn't answered about their {site} sign-in yet."),
                ))
            }
        }
    }
    carry(app, &store, site.clone()).await?;
    Ok(json!({"ok": true, "site": site, "next": "Open or reload the page to be signed in."}))
}

fn tell(app: &AppHandle, store: &str) {
    use tauri::Emitter;
    let _ = app.emit("misty://browser-signins", json!({ "store": store }));
}

#[tauri::command]
pub async fn browser_signins(
    caller: Webview,
    app: AppHandle,
    store: String,
) -> Result<Vec<SignIn>, String> {
    crate::project::person_window(&caller)?;
    list(&app, valid(&store)?).await
}

#[tauri::command]
pub async fn browser_signin_allow(
    caller: Webview,
    app: AppHandle,
    store: String,
    site: String,
    allowed: bool,
) -> Result<(), String> {
    crate::project::person_window(&caller)?;
    let store = valid(&store)?;
    let site = site_of(&site).ok_or("That isn't a site.")?;
    allow(
        &*crate::browser::web_history::history()?,
        store,
        &site,
        allowed,
    )?;
    if allowed {
        carry(&app, store, site).await?;
    } else {
        take_back(&app, store, site).await?;
    }
    tell(&app, store);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_what_was_registered() {
        for (host, site) in [
            (".gist.github.com", Some("github.com")),
            ("www.BBC.co.uk", Some("bbc.co.uk")),
            ("someone.github.io", Some("someone.github.io")),
            ("co.uk", None),
            ("", None),
        ] {
            assert_eq!(site_of(host).as_deref(), site, "{host}");
        }
    }

    #[test]
    fn session_cookies_are_told_from_the_rest() {
        for name in [
            "user_session",
            "__Secure-1PSID",
            "auth_token",
            "li_at",
            "JSESSIONID",
        ] {
            assert!(names_a_session(name), "{name}");
        }
        for name in [
            "_ga",
            "csrf_token",
            "__Secure-ROLLOUT_TOKEN",
            "VISITOR_INFO1_LIVE",
            "theme",
        ] {
            assert!(!names_a_session(name), "{name}");
        }
    }

    #[test]
    fn each_person_allows_their_own_sites() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE agent_signins (store TEXT, site TEXT, PRIMARY KEY (store, site))",
            )
            .unwrap();
        let (one, two) = ("1".repeat(64), "2".repeat(64));
        allow(&connection, &one, "github.com", true).unwrap();
        allow(&connection, &one, "github.com", true).unwrap();
        assert!(allowed(&connection, &one).unwrap().contains("github.com"));
        assert!(allowed(&connection, &two).unwrap().is_empty());
        allow(&connection, &one, "github.com", false).unwrap();
        assert!(allowed(&connection, &one).unwrap().is_empty());
        assert_ne!(agents_profile(Some(&one)), agents_profile(Some(&two)));
        assert!(misty_cef::profile::in_memory(&agents_profile(Some(&one))));
        assert!(
            misty_cef::profile::ProfileRegistry::validate_id(&agents_profile(Some(&one))).is_ok()
        );
    }
}
