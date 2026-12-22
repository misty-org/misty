
use super::*;

#[test]
fn person_only_pages_cannot_be_adopted_or_launched_on_behalf_of_an_agent() {
    let mut r:BrowserWebviewCreateRequest=serde_json::from_value(json!({
        "id":format!("agent-private-{}",Uuid::new_v4()), "scopeId":format!("person-{}",Uuid::new_v4()),
        "url":"https://example.invalid","x":0,"y":0,"width":10,"height":10,
        "privateProfile":{"scope":"owner","id":"example"}
    })).unwrap();
    assert_eq!(verify(&r).is_ok(), cfg!(target_os = "macos"));
    let state = BrowserSessionState::default();
    let binding = r.private_profile.as_ref().unwrap();
    assert!(reserve(&state, &r, binding).is_ok());
    assert!(reserve(&state, &r, binding).is_err());
    r.id = format!("agent-private-{}", Uuid::new_v4());
    assert!(reserve(&state, &r, binding).is_err());
    r.agent_run_id = Some("run".into());
    assert!(verify(&r).is_err());
    r.agent_run_id = None;
    r.scope_id = "worker-1".into();
    assert!(verify(&r).is_err());
    r.scope_id = format!("person-{}", Uuid::new_v4());
    r.private_profile = None;
    assert!(verify(&r).is_err());
    r.id = format!("agent-{}", Uuid::new_v4());
    assert!(verify(&r).is_ok());
}

