// BrowserFind request lifecycle and query limit adapted from Orca
// components/browser-pane/assemble-chrome/find and lib/text-search/find-query-bounds.
// MIT, Copyright (c) 2026 Lovecast Inc. The native implementation never
// evaluates the query, asks for a page snapshot, or returns document content.
use crate::browser::*;

const UNAVAILABLE: &str = "Find is unavailable on this page.";

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Operation {
    Start,
    Next,
    Previous,
    Stop,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FindRequest {
    id: String,
    scope_id: Option<String>,
    query: String,
    operation: Operation,
}

fn valid(request: &FindRequest) -> bool {
    request.query.len() <= 2 * 1024
        && !request.query.contains('\0')
        && request.query.is_empty() == (request.operation == Operation::Stop)
        && request
            .scope_id
            .as_ref()
            .is_none_or(|scope| scope.len() <= 128)
}

pub(super) fn eligible_page(
    id: &str,
    scope_id: Option<&str>,
    profile: &str,
    session: Option<&BrowserSession>,
) -> bool {
    if let Some(key) = id.strip_prefix("preview-") {
        // Only a necessary condition. `permitted` also checks whose terminal it is.
        return session.is_none() && scope_id.is_none() && uuid::Uuid::parse_str(key).is_ok();
    }
    // A tab in the Browser belongs to the person, never to an agent.
    if id.starts_with("page-") {
        return session.is_some_and(|s| {
            scope_id == Some(&s.scope_id)
                && s.profile.as_deref() == Some(profile)
                && !agent_controls_page(s)
        });
    }
    is_agent_page(id)
        && session.is_some_and(|s| {
            s.scope_id.starts_with("person-")
                && scope_id == Some(&s.scope_id)
                && s.profile.as_deref() == Some(profile)
                && s.agent_run_id.as_deref().is_none_or(str::is_empty)
                && !agent_controls_page(s)
        })
}

fn permitted(app: &AppHandle, owner: &str, request: &FindRequest) -> bool {
    let Some(profile) = app_windows::profile_for_owner(owner) else {
        return false;
    };
    let state = app.state::<BrowserSessionState>();
    let Ok(sessions) = state.sessions.lock() else {
        return false;
    };
    eligible_page(
        &request.id,
        request.scope_id.as_deref(),
        &profile,
        sessions.get(&request.id),
    ) && (!misty_cef::previews::is(&request.id)
        || pages::create::preview_belongs_to(&request.id, owner))
}

#[tauri::command]
pub async fn browser_webview_find(
    caller: Webview,
    app: AppHandle,
    request: FindRequest,
) -> Result<Option<bool>, String> {
    let owner = caller.label().to_owned();
    if !app_windows::is_person_window(&owner) || !valid(&request) {
        return Err(UNAVAILABLE.into());
    }
    if !permitted(&app, &owner, &request) {
        return Err(UNAVAILABLE.into());
    }
    let forward = !matches!(request.operation, Operation::Previous);
    let find_next = matches!(request.operation, Operation::Next | Operation::Previous);
    let stop = matches!(request.operation, Operation::Stop);
    let ok =
        crate::browser::cef_bridge::find(&app, request.id, request.query, forward, find_next, stop)
            .await?;
    Ok(if ok { Some(true) } else { None })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROFILE: &str = "ec27495a-cf4b-4b29-aa47-8f34678ad7a6";
    const OTHER_PROFILE: &str = "016fa00d-32c2-4036-a513-31e1a42b5799";

    fn eligible(request: &FindRequest, profile: &str, session: Option<&BrowserSession>) -> bool {
        eligible_page(&request.id, request.scope_id.as_deref(), profile, session)
    }

    fn request() -> FindRequest {
        FindRequest {
            id: "agent-example".to_owned(),
            scope_id: Some("person-1".to_owned()),
            query: "test".to_owned(),
            operation: Operation::Start,
        }
    }

    #[test]
    fn only_queries_the_exact_person_profile_and_scope_without_active_tasks() {
        let r = request();
        let mut page = BrowserSession {
            profile: Some(PROFILE.to_owned()),
            scope_id: "person-1".to_owned(),
            ..BrowserSession::default()
        };
        assert!(eligible(&r, PROFILE, Some(&page)));
        assert!(!eligible(&r, OTHER_PROFILE, Some(&page)));
        assert!(!eligible(&r, PROFILE, None));
        page.agent_input_locked = true;
        assert!(!eligible(&r, PROFILE, Some(&page)));
        page.agent_input_locked = false;
        page.agent_run_id = Some("active".to_owned());
        assert!(!eligible(&r, PROFILE, Some(&page)));
        page.agent_run_id = None;
        page.scope_id = "person-2".to_owned();
        assert!(!eligible(&r, PROFILE, Some(&page)));
        page.scope_id = "task".to_owned();
        assert!(!eligible(
            &FindRequest {
                scope_id: Some("task".to_owned()),
                ..r
            },
            PROFILE,
            Some(&page)
        ));
    }

    #[test]
    fn preview_requires_a_real_identifier_and_cannot_alias_a_profile_tab() {
        let mut r = request();
        r.id = format!("preview-{}", uuid::Uuid::new_v4());
        assert!(!eligible(&r, PROFILE, None));
        r.scope_id = None;
        assert!(eligible(&r, PROFILE, None));
        assert!(!eligible(&r, PROFILE, Some(&BrowserSession::default())));
        r.id = "preview-malformed".to_owned();
        assert!(!eligible(&r, PROFILE, None));
    }

    #[test]
    fn validates_bytes_stop_and_closed_actions() {
        let mut r = request();
        r.query = "é".repeat(1024);
        assert!(valid(&r));
        r.query.push('a');
        assert!(!valid(&r));
        r.query = "bad\0query".to_owned();
        assert!(!valid(&r));
        r.query.clear();
        assert!(!valid(&r));
        r.operation = Operation::Stop;
        assert!(valid(&r));
        for bad in [
            json!({"id":"x","query":"test","operation":"arbitrary"}),
            json!({"id":"x","query":"test","operation":"start","frame":42}),
            json!({"id":"x","query":"test","operation":"start","script":"x"}),
        ] {
            assert!(serde_json::from_value::<FindRequest>(bad).is_err());
        }
    }
}
