use super::*;

fn grant(agent: &str, capabilities: &[&str], minutes: i64) -> BrowserGrant {
    BrowserGrant {
        agent_id: agent.to_owned(),
        capabilities: capabilities
            .iter()
            .map(|value| (*value).to_owned())
            .collect(),
        expires_at: Utc::now() + chrono::Duration::minutes(minutes),
    }
}

fn request(grant: &str, agent: &str, operation: &str) -> BrowserAgentExecuteRequest {
    BrowserAgentExecuteRequest {
        scope_id: "scope".to_owned(),
        grant_id: grant.to_owned(),
        agent_id: agent.to_owned(),
        operation: operation.to_owned(),
        input: Value::Null,
        policy_call: None,
        policy: Default::default(),
    }
}

#[test]
fn a_page_shows_an_agent_at_work_only_while_one_may_act_or_holds_it() {
    let mut session = BrowserSession::default();
    assert!(!agent_controls_page(&session));

    session
        .grants
        .insert("act".to_owned(), grant("scout", &["browser.steps"], 5));
    assert!(agent_controls_page(&session));

    session.grants.remove("act");
    session.agent_input_locked = true;
    assert!(agent_controls_page(&session));

    session.agent_input_locked = false;
    session.agent_ring = true;
    assert!(agent_controls_page(&session));
}

#[test]
fn only_the_known_browser_operation_can_be_granted() {
    assert!(is_browser_capability("browser.steps"));
    for unknown in [
        "",
        "browser",
        "browser.*",
        "Browser.steps",
        "browser.steps ",
        "browser.eval",
        "browser.tab.use",
        "files.write",
    ] {
        assert!(!is_browser_capability(unknown), "{unknown}");
    }
}

#[test]
fn expired_grants_are_dropped_while_live_ones_stay() {
    let mut session = BrowserSession::default();
    session
        .grants
        .insert("old".to_owned(), grant("scout", &["browser.inspect"], -1));
    session
        .grants
        .insert("live".to_owned(), grant("scout", &["browser.inspect"], 5));

    assert!(
        validate_browser_grant(&mut session, &request("old", "scout", "browser.inspect")).is_err()
    );
    assert!(!session.grants.contains_key("old"));
    assert_eq!(
        validate_browser_grant(&mut session, &request("live", "scout", "browser.inspect")),
        Ok("scout".to_owned())
    );
}

#[test]
fn a_grant_is_used_only_by_its_own_id() {
    let mut session = BrowserSession::default();
    session
        .grants
        .insert("scouts".to_owned(), grant("scout", &["browser.click"], 5));
    session.grants.insert(
        "writers".to_owned(),
        grant("writer", &["browser.inspect"], 5),
    );

    assert_eq!(
        validate_browser_grant(&mut session, &request("writers", "scout", "browser.click")),
        Err("Browser agent access is not active for this operation.".to_owned())
    );
    assert!(
        validate_browser_grant(&mut session, &request("missing", "scout", "browser.click"))
            .is_err()
    );
    assert!(
        validate_browser_grant(&mut session, &request("scouts", "scout", "browser.click")).is_ok()
    );
}
