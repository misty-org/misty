//! The person's own tabs, signed in as they are. An agent works in one only where their permit lets it, which the
//! background program checked before it asked. A private tab is never given, and of a page that asks for a sign-in only
//! its address is. What would take a tab away, or look at what the website keeps in it, isn't done here.

use misty_agents::tools::{BrowserHostAction as Act, PageStep as P};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager as _};

use super::Step;
use crate::agents::run_control::windows;
use crate::browser::agent_pages::page::AgentPage;
use crate::browser::bot_pages::sign_in;
use crate::browser::session::{BrowserSession, BrowserSessionState};

/// How the person's own tabs are called, beside the pages of chats.
pub(super) const PREFIX: &str = misty_agents::permits::person::OWN_TAB;
const MOST: usize = 100;

/// A tab the person opened, in a profile that is kept, in a window of this account.
fn is_theirs(id: &str, session: &BrowserSession, own_windows: &[String]) -> bool {
    id.starts_with(PREFIX)
        && session.store_id.is_some()
        && session.agent_run_id.as_deref().is_none_or(str::is_empty)
        && own_windows.contains(&session.window)
}

/// What can be done in the person's own tab.
fn serves(action: Act) -> bool {
    match action {
        Act::Open
        | Act::Read
        | Act::Snapshot
        | Act::Find
        | Act::Visual
        | Act::Scroll
        | Act::Click
        | Act::Type
        | Act::Wait => true,
        Act::Step(step) => matches!(
            step,
            P::Goto
                | P::Back
                | P::Forward
                | P::Reload
                | P::Get
                | P::Is
                | P::ScrollTo
                | P::DoubleClick
                | P::RightClick
                | P::Hover
                | P::Focus
                | P::Check
                | P::Uncheck
                | P::Select
                | P::Clear
                | P::SelectAll
                | P::Press
                | P::InsertText
                | P::Drag
                | P::Mouse
        ),
        _ => false,
    }
}

/// Makes sure the tab a step names is the person's to give, and that this can be done in it.
pub(super) fn may(app: &AppHandle, step: &Step, action: Act) -> Result<(), String> {
    if !serves(action) {
        return Err(format!(
            "“{}” works only on pages you opened, not in the person's own tabs.",
            step.action
        ));
    }
    let own = windows::labels_of(&step.account);
    let state = app.state::<BrowserSessionState>();
    let sessions = state.sessions.lock().map_err(|_| super::CLOSED)?;
    let tab = step.text("tabId");
    sessions
        .get(tab)
        .filter(|session| is_theirs(tab, session, &own))
        .map(|_| ())
        .ok_or_else(|| {
            "That tab isn't open, or isn't one you can use. browser_pages with `mine` lists them."
                .to_owned()
        })
}

pub(super) fn list(app: &AppHandle, step: &Step) -> Result<Value, String> {
    let own = windows::labels_of(&step.account);
    let ids: Vec<String> = {
        let state = app.state::<BrowserSessionState>();
        let sessions = state.sessions.lock().map_err(|_| super::CLOSED)?;
        let mut ids: Vec<String> = sessions
            .iter()
            .filter(|(id, session)| is_theirs(id, session, &own))
            .map(|(id, _)| id.clone())
            .collect();
        ids.sort();
        ids
    };
    let rows: Vec<Value> = ids
        .iter()
        .filter_map(|id| {
            let page = AgentPage::open(app, id).ok()?;
            let url = page.url().ok()?;
            matches!(url.scheme(), "http" | "https").then(|| {
                json!({ "tabId": id, "url": sign_in::clean(&url).to_string(), "title": page.title() })
            })
        })
        .take(MOST)
        .collect();
    Ok(json!({ "pages": rows }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_kept_tab_of_this_account_is_given() {
        let own = vec!["window-1".to_owned()];
        let theirs = || BrowserSession {
            store_id: Some("a".repeat(64)),
            window: "window-1".to_owned(),
            ..BrowserSession::default()
        };
        assert!(is_theirs("page-1", &theirs(), &own));
        assert!(!is_theirs("agent-1", &theirs(), &own));
        // A private tab is kept nowhere.
        let private = BrowserSession {
            store_id: None,
            ..theirs()
        };
        assert!(!is_theirs("page-1", &private, &own));
        let elsewhere = BrowserSession {
            window: "window-2".to_owned(),
            ..theirs()
        };
        assert!(!is_theirs("page-1", &elsewhere, &own));
        let agents = BrowserSession {
            agent_run_id: Some("run".to_owned()),
            ..theirs()
        };
        assert!(!is_theirs("page-1", &agents, &own));
    }

    #[test]
    fn what_a_website_keeps_in_it_stays_out_of_reach() {
        for step in [
            P::Cookies,
            P::Storage,
            P::Eval,
            P::Network,
            P::Console,
            P::Intercept,
            P::Upload,
        ] {
            assert!(!serves(Act::Step(step)));
        }
        assert!(!serves(Act::Close) && !serves(Act::Pdf));
        assert!(serves(Act::Read) && serves(Act::Click));
    }
}
