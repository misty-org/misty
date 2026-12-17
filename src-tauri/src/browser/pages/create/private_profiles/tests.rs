use super::*;

fn owner() -> Owner {
    Owner {
        window: "window-40819".into(),
        epoch: 0,
        scope: Scope(
            "person".into(),
            "profile".into(),
            "window".into(),
            Some("space".into()),
            "chat".into(),
        ),
    }
}

#[test]
fn isolated_registry_rejects_foreign_access_reuse_and_live_removal() {
    let ours = owner();
    let mut entries = Vec::new();
    let create = || ProfileAction::Create { name: "QA".into() };
    let first = manage(&mut entries, ours.clone(), create(), |_| false, || Ok(7u8)).unwrap();
    let id = &first[0].id;
    assert_eq!(find(&entries, &ours, id), Ok(&7));
    assert!(manage(&mut entries, ours.clone(), create(), |_| false, || Ok(8)).is_err());
    for n in 0..7 {
        let mut other = ours.clone();
        match n {
            0 => other.epoch += 1,
            1 => other.window.push('1'),
            2 => other.scope.0.push('1'),
            3 => other.scope.1.push('1'),
            4 => other.scope.2.push('1'),
            5 => other.scope.3 = None,
            _ => other.scope.4.push('1'),
        }
        assert!(find(&entries, &other, id).is_err());
        assert!(manage(
            &mut entries,
            other.clone(),
            ProfileAction::List,
            |_| false,
            || Ok(8)
        )
        .unwrap()
        .is_empty());
        assert!(manage(
            &mut entries,
            other,
            ProfileAction::Remove { id: id.clone() },
            |_| false,
            || Ok(8)
        )
        .is_err());
    }
    assert!(manage(
        &mut entries,
        ours.clone(),
        ProfileAction::Remove { id: id.clone() },
        |_| true,
        || Ok(8)
    )
    .is_err());
    assert!(manage(
        &mut entries,
        ours.clone(),
        ProfileAction::Remove { id: id.clone() },
        |_| false,
        || Ok(8)
    )
    .unwrap()
    .is_empty());
    let fresh = manage(&mut entries, ours.clone(), create(), |_| false, || Ok(8)).unwrap();
    assert_ne!(fresh[0].id, *id);
    assert!(find(&entries, &ours, id).is_err());
}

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

#[test]
fn only_the_current_person_window_can_name_a_store() {
    let _serial = app_windows::serial_windows();
    let label = "window-40819";
    crate::agents::run_control::windows::note_window(label, "reviewer");
    app_windows::set_current(
        label,
        app_windows::WindowState {
            profile: "work".into(),
            window_id: "window".into(),
            space: Some("a".into()),
        },
    );
    let scope = json!(["reviewer", "work", "window", "a", "chat"]).to_string();
    assert!(Owner::checked(label, &scope).is_ok());
    assert!(Owner::checked(label, &scope.replace("reviewer", "other")).is_err());
    assert!(Owner::checked("misty-browser-a", &scope).is_err());
    app_windows::forget_current(label);
    assert!(Owner::checked(label, &scope).is_err());
}
