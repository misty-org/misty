// Selection lifecycle and element-present checks adapted from Orca
// main/browser/element-grab and runtime/rpc/methods/browser/browser-grab.
// MIT, Copyright (c) 2026 Lovecast Inc. See NOTICE.
use crate::browser::*;

const UNAVAILABLE: &str = "Choose an element again on the current page.";

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Operation {
    Start,
    Verify,
    Cancel,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PickRequest {
    id: String,
    scope_id: String,
    token: String,
    operation: Operation,
}

fn valid_id(value: &str, prefix: &str) -> bool {
    value
        .strip_prefix(prefix)
        .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok_and(|uuid| uuid.to_string() == id))
}

fn eligible(
    request: &PickRequest,
    owner: &app_windows::WindowState,
    session: &BrowserSession,
) -> bool {
    valid_id(&request.id, "agent-")
        && valid_id(&request.scope_id, "person-")
        && valid_id(&request.token, "")
        && session
            .origin_space_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .is_none_or(|space| Some(space) == owner.space.as_deref())
        && session.snapshot_generation > 0
        && session.popup_parent.is_none()
        && super::find::eligible_page(
            &request.id,
            Some(&request.scope_id),
            &owner.profile,
            Some(session),
        )
}

// Only this opaque nonce crosses into the isolated document world. The URL,
// account, Space and page generation stay native, with no logs or persistence.
fn nonce(
    request: &PickRequest,
    account: &str,
    owner: &app_windows::WindowState,
    generation: u64,
    url: &str,
) -> String {
    let stamp = serde_json::to_vec(&(
        &request.token,
        &request.id,
        &request.scope_id,
        account,
        &owner.profile,
        &owner.window_id,
        &owner.space,
        generation,
        url,
    ))
    .expect("serializable command identity");
    blake3::hash(&stamp).to_hex().to_string()
}

#[cfg(target_os = "macos")]
fn target(app: &AppHandle, owner: &str, request: &PickRequest) -> Option<(Webview, String)> {
    let window = app_windows::window_state(owner)?;
    let view = app.get_webview(&webview_label(&request.id).ok()?)?;
    if !app_windows::is_person_window(owner) || view.window().label() != owner {
        return None;
    }
    let url = view.url().ok()?;
    if !matches!(url.scheme(), "https" | "http") {
        return None;
    }
    let account = app_windows::current_scope();
    let state = app.state::<BrowserSessionState>();
    let sessions = state.sessions.lock().ok()?;
    let session = sessions.get(&request.id)?;
    if !eligible(request, &window, session) {
        return None;
    }
    let key = nonce(
        request,
        &account,
        &window,
        session.snapshot_generation,
        url.as_str(),
    );
    Some((view, key))
}

// The renderer can receive a bounded positional selector, never page strings,
// identifiers, HTML, titles, element attributes, form values or screenshots.
fn selector(result: &str) -> Result<Option<String>, String> {
    if result == "null" {
        return Ok(None);
    }
    if result.len() > 256 {
        return Err(UNAVAILABLE.into());
    }
    let path: Vec<u16> = serde_json::from_str(result).map_err(|_| UNAVAILABLE)?;
    if path.is_empty() || path.len() > 32 || path.iter().any(|n| !(1..=4096).contains(n)) {
        return Err(UNAVAILABLE.into());
    }
    let mut selector = String::from("body");
    for position in path {
        selector.push_str(&format!(" > :nth-child({position})"));
    }
    Ok(Some(selector))
}

#[tauri::command]
pub async fn browser_webview_pick_element(
    caller: Webview,
    app: AppHandle,
    request: PickRequest,
) -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    {
        let owner = caller.label();
        let (view, before) = target(&app, owner, &request).ok_or(UNAVAILABLE)?;
        let action = match request.operation {
            Operation::Start => "start",
            Operation::Verify => "verify",
            Operation::Cancel => "cancel",
        };
        // Only fixed operation strings and a native hex digest enter this code.
        let script = include_str!("pick_element.js");
        let body = format!("return (await ({script})('{action}','{before}')) ?? \"null\";");
        let result = pages::content_world::evaluate_in_content_world(
            view,
            "misty.person.element-picker.v1",
            body,
        )
        .await
        .map_err(|_| UNAVAILABLE)?;
        let (_, after) = target(&app, owner, &request).ok_or(UNAVAILABLE)?;
        if before != after {
            return Err(UNAVAILABLE.into());
        }
        selector(&result)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (caller, app, request);
        Err(UNAVAILABLE.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (PickRequest, app_windows::WindowState, BrowserSession) {
        let request = PickRequest {
            id: format!("agent-{}", uuid::Uuid::new_v4()),
            scope_id: format!("person-{}", uuid::Uuid::new_v4()),
            token: uuid::Uuid::new_v4().to_string(),
            operation: Operation::Start,
        };
        let owner = app_windows::WindowState {
            profile: "alice-profile".into(),
            window_id: "one".into(),
            space: Some("alpha".into()),
        };
        let page = BrowserSession {
            profile: Some(owner.profile.clone()),
            scope_id: request.scope_id.clone(),
            origin_space_id: owner.space.clone(),
            snapshot_generation: 2,
            ..BrowserSession::default()
        };
        (request, owner, page)
    }

    #[test]
    fn only_current_person_page_allowed() {
        let (mut request, mut owner, mut page) = fixture();
        assert!(eligible(&request, &owner, &page));
        page.agent_input_locked = true;
        assert!(!eligible(&request, &owner, &page));
        page.agent_input_locked = false;
        page.agent_run_id = Some("agent".into());
        assert!(!eligible(&request, &owner, &page));
        page.agent_run_id = None;
        owner.space = Some("beta".into());
        assert!(!eligible(&request, &owner, &page));
        owner.space = page.origin_space_id.clone();
        owner.profile.push_str("other");
        assert!(!eligible(&request, &owner, &page));
        owner.profile = page.profile.clone().unwrap();
        request.id = format!("preview-{}", uuid::Uuid::new_v4());
        assert!(!eligible(&request, &owner, &page));
    }

    #[test]
    fn nonce_changes_on_replacement_navigation_or_owner_change() {
        let (mut request, owner, _) = fixture();
        let before = nonce(&request, "alice", &owner, 2, "https://example.invalid/a");
        assert_ne!(
            before,
            nonce(&request, "alice", &owner, 3, "https://example.invalid/a")
        );
        assert_ne!(
            before,
            nonce(&request, "alice", &owner, 2, "https://example.invalid/b")
        );
        assert_ne!(
            before,
            nonce(&request, "bob", &owner, 2, "https://example.invalid/a")
        );
        request.id = format!("agent-{}", uuid::Uuid::new_v4());
        assert_ne!(
            before,
            nonce(&request, "alice", &owner, 2, "https://example.invalid/a")
        );
        assert!(!before.contains("example"));
    }

    #[test]
    fn only_bounded_child_positions_can_cross_the_boundary() {
        assert_eq!(
            selector("[1,42]").unwrap().as_deref(),
            Some("body > :nth-child(1) > :nth-child(42)")
        );
        assert_eq!(selector("null").unwrap(), None);
        for payload in [
            "[]",
            "[0]",
            "[4097]",
            "[-1]",
            "[1.4]",
            "[\"private\"]",
            "{\"url\":\"x\"}",
        ] {
            assert!(selector(payload).is_err());
        }
        assert!(selector(&serde_json::to_string(&vec![1; 33]).unwrap()).is_err());
        assert!(serde_json::from_value::<PickRequest>(json!({
            "id":"agent-x","scopeId":"person-y","operation":"start","token":"x","script":"forbidden"
        }))
        .is_err());
    }
}
