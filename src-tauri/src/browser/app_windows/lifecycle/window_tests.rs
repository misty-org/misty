use std::sync::{Arc, Mutex as StdMutex};

use tauri::test::MockRuntime;
use tauri::Listener;

use super::*;

use crate::browser::app_windows::serial_windows as serial;

fn app() -> tauri::App<MockRuntime> {
    let mut context = tauri::test::mock_context(tauri::test::noop_assets());
    context
        .config_mut()
        .app
        .windows
        .push(tauri::utils::config::WindowConfig::default());
    tauri::test::mock_builder().build(context).unwrap()
}

fn bare_app() -> tauri::App<MockRuntime> {
    tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap()
}

fn new_profile(name: &str) -> String {
    let key = format!("test-{}", uuid::Uuid::new_v4().simple());
    lock_registry().unwrap().current().insert(
        key.clone(),
        ProfileEntry {
            id: key.clone(),
            name: name.into(),
            order: 1.0,
        },
    );
    key
}

fn windows_of(profile: &str) -> Vec<(String, WindowState)> {
    current_windows()
        .into_iter()
        .filter(|(_, window)| window.profile == profile)
        .collect()
}

fn heard(app: &tauri::App<MockRuntime>, event: &str) -> Arc<StdMutex<usize>> {
    let count = Arc::new(StdMutex::new(0));
    let seen = Arc::clone(&count);
    app.listen_any(event, move |_| *seen.lock().unwrap() += 1);
    count
}

#[test]
fn a_window_opens_only_for_a_profile_that_exists() {
    let _serial = serial();
    let app = app();
    let handle = app.handle();
    assert_eq!(
        open_profile_window(handle, "not a key").unwrap_err(),
        "Unknown profile."
    );
    assert_eq!(
        open_profile_window(handle, "test-nobody-here").unwrap_err(),
        "Unknown profile."
    );
    assert!(windows_of("test-nobody-here").is_empty());
}

#[test]
fn a_profile_window_opens_with_its_title_and_is_tracked() {
    let _serial = serial();
    let app = app();
    let handle = app.handle();
    let key = new_profile("Work");
    open_profile_window(handle, &key).unwrap();
    let open = windows_of(&key);
    assert_eq!(open.len(), 1);
    let (label, state) = &open[0];
    assert!(is_person_window(label));
    assert_eq!(profile_for_window(label).as_deref(), Some(key.as_str()));
    assert!(state.space.is_none());
    assert!(app.get_window(label).is_some());
    assert!(windows_for_profile(handle, &key)
        .iter()
        .any(|window| window.label() == label));
    assert!(person_windows(handle)
        .iter()
        .any(|window| window.label() == label));
    assert_eq!(
        open_window_ids(&key).into_iter().collect::<Vec<_>>(),
        std::slice::from_ref(&state.window_id)
    );
    assert_eq!(first_window_of(&key).as_deref(), Some(label.as_str()));
    assert_eq!(window_title(&entry(&key).unwrap()), "Work".to_owned());
    note_closed(handle, label, &key);
}

#[test]
fn without_a_window_configuration_nothing_is_left_behind() {
    let _serial = serial();
    let app = bare_app();
    let key = new_profile("Broken");
    assert_eq!(
        open_profile_window(app.handle(), &key).unwrap_err(),
        "Misty has no window configuration."
    );
    assert!(windows_of(&key).is_empty());
}

#[test]
fn a_closed_window_leaves_its_id_for_the_next_one_of_its_profile() {
    let _serial = serial();
    let app = app();
    let handle = app.handle();
    let key = new_profile("Home");
    let orphans = heard(&app, ORPHANS_EVENT);
    open_profile_window(handle, &key).unwrap();
    let (label, state) = windows_of(&key).remove(0);
    note_focused(&label);
    assert_eq!(last_person_window().as_deref(), Some(label.as_str()));
    note_closed(handle, &label, &key);
    assert!(windows_of(&key).is_empty());
    assert_ne!(last_person_window().as_deref(), Some(label.as_str()));
    assert_eq!(
        lock_registry()
            .unwrap()
            .orphans
            .get(&key)
            .cloned()
            .unwrap_or_default(),
        std::slice::from_ref(&state.window_id)
    );
    assert_eq!(*orphans.lock().unwrap(), 1);

    open_profile_window(handle, &key).unwrap();
    let (next, reopened) = windows_of(&key).remove(0);
    assert_ne!(next, label);
    assert_eq!(reopened.window_id, state.window_id);
    assert!(lock_registry()
        .unwrap()
        .orphans
        .get(&key)
        .is_none_or(Vec::is_empty));
    note_closed(handle, &next, &key);
}

#[test]
fn a_window_takes_its_profiles_orphans_once() {
    let _serial = serial();
    let app = app();
    let handle = app.handle();
    let key = new_profile("Orphans");
    open_profile_window(handle, &key).unwrap();
    let (label, _) = windows_of(&key).remove(0);
    lock_registry()
        .unwrap()
        .orphans
        .insert(key.clone(), vec!["left-a".into(), "left-b".into()]);
    assert_eq!(take_orphans(&label), ["left-a", "left-b"]);
    assert!(take_orphans(&label).is_empty());
    assert!(take_orphans("window-999999").is_empty());
    note_closed(handle, &label, &key);
}

#[test]
fn a_window_keeps_the_space_it_shows() {
    let _serial = serial();
    let app = app();
    let handle = app.handle();
    let key = new_profile("Spaces");
    open_profile_window(handle, &key).unwrap();
    let (label, _) = windows_of(&key).remove(0);
    set_window_space(&label, Some("space-1".into()));
    assert_eq!(
        window_state(&label).unwrap().space.as_deref(),
        Some("space-1")
    );
    set_window_space(&label, None);
    assert!(window_state(&label).unwrap().space.is_none());
    set_window_space("window-999998", Some("space-2".into()));
    assert!(window_state("window-999998").is_none());
    note_closed(handle, &label, &key);
}

#[test]
fn switching_accounts_moves_windows_of_unknown_profiles_to_personal() {
    let _serial = serial();
    let app = app();
    let handle = app.handle();
    let before = current_scope();
    let key = new_profile("Elsewhere");
    open_profile_window(handle, &key).unwrap();
    let (label, _) = windows_of(&key).remove(0);
    let changed = heard(&app, PROFILES_CHANGED_EVENT);
    set_scope(&before);
    assert_eq!(window_state(&label).unwrap().profile, key);
    set_scope("https://test.example|someone-else");
    assert_eq!(current_scope(), "https://test.example|someone-else");
    assert_eq!(window_state(&label).unwrap().profile, PERSONAL);
    assert!(entry(PERSONAL).is_some());
    assert!(entry(&key).is_none());
    profiles_changed(handle);
    set_scope(&before);
    assert_eq!(current_scope(), before);
    assert_eq!(*changed.lock().unwrap(), 1);
    note_closed(handle, &label, PERSONAL);
}

#[test]
fn restoring_opens_a_window_and_the_primary_one_is_found() {
    let _serial = serial();
    let app = app();
    let handle = app.handle();
    restore(handle).unwrap();
    let primary = primary_label(handle).unwrap();
    assert!(is_person_window(&primary));
    assert!(primary_webview(handle).is_none() || is_person_window(&primary));
    let hosts = heard(&app, "test-primary");
    emit_to_primary(handle, "test-primary", ());
    emit(handle, "test-primary", ());
    assert!(*hosts.lock().unwrap() >= 1);
    for window in person_windows(handle) {
        let label = window.label().to_owned();
        let profile = profile_for_window(&label).unwrap_or_default();
        note_closed(handle, &label, &profile);
    }
}

#[test]
fn events_reach_only_the_windows_they_are_for() {
    let window = tauri::EventTarget::Window {
        label: "window-3".into(),
    };
    assert!(targets(&window, is_person_window));
    assert!(!targets(
        &tauri::EventTarget::Window {
            label: "main".into()
        },
        is_person_window
    ));
    assert!(!targets(&tauri::EventTarget::App, |_| true));
    assert!(targets(
        &tauri::EventTarget::AnyLabel { label: "x".into() },
        |label| label == "x"
    ));
}

#[test]
fn the_host_moves_to_the_next_window_when_it_closes() {
    let _serial = serial();
    let app = app();
    let handle = app.handle();
    let key = new_profile("Host");
    open_profile_window(handle, &key).unwrap();
    open_profile_window(handle, &key).unwrap();
    let open = windows_of(&key);
    assert_eq!(open.len(), 2);
    let moved = heard(&app, HOST_EVENT);
    let host = host_window().unwrap();
    note_closed(
        handle,
        &host,
        &profile_for_window(&host).unwrap_or_default(),
    );
    assert_ne!(host_window().as_deref(), Some(host.as_str()));
    assert_eq!(*moved.lock().unwrap(), 1);
    for (label, _) in windows_of(&key) {
        note_closed(handle, &label, &key);
    }
}

struct ScopeGuard(String);
impl ScopeGuard {
    fn enter(scope: &str) -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let reset = Self(current_scope());
        set_scope(scope);
        reset
    }
}
impl Drop for ScopeGuard {
    fn drop(&mut self) {
        set_scope(&self.0);
    }
}

#[test]
fn thread_popout_binds_origin_once_and_rejects_changed_windows() {
    let _serial = serial();
    let app = app();
    let handle = app.handle();
    let _scope = ScopeGuard::enter("https://thread-popout.test.invalid|me");
    let url = url::Url::parse("https://thread-popout.test.invalid").unwrap();
    crate::account::session::sign_in_for_tests(&url, "me");
    let key = new_profile("Scoped thread");
    open_profile_window(handle, &key).unwrap();
    let (source, window) = windows_of(&key).remove(0);
    set_window_space(&source, Some("space".into()));
    let request =
        |caller: &str, id: &str, returning: bool, account: &str, space: &str, thread: &str| {
            let body = serde_json::json!({
                "windowId":id,"ticket":"opaque-ticket","returning":returning,
                "route":{"profile":key,"account":account,"spaceId":space,"projectId":"project",
                         "agentId":"agent","channelId":"channel","threadId":thread}
            });
            thread_window::request(handle, caller, serde_json::from_value(body).unwrap())
        };
    for (id, account, space, thread) in [
        ("other", "me", "space", "thread"),
        (&*window.window_id, "other", "space", "thread"),
        (&*window.window_id, "me", "other", "thread"),
        (&*window.window_id, "me", "space", "../secret"),
    ] {
        assert!(request(&source, id, false, account, space, thread).is_err());
    }
    assert_eq!(windows_of(&key).len(), 1);
    request(&source, &window.window_id, false, "me", "space", "thread").unwrap();
    let (child, opened) = windows_of(&key)
        .into_iter()
        .find(|(label, _)| *label != source)
        .unwrap();
    assert_ne!(opened.window_id, window.window_id);
    assert_eq!(opened.space.as_deref(), Some("space"));
    assert!(thread_window::take(&source).is_none());
    assert!(thread_window::take(&child).is_some());
    assert!(thread_window::take(&child).is_none());
    assert!(request(&child, &opened.window_id, true, "me", "space", "different").is_err());
    request(&child, &opened.window_id, true, "me", "space", "thread").unwrap();
    set_window_space(&source, Some("other".into()));
    set_window_space(&source, Some("space".into()));
    assert!(request(&child, &opened.window_id, true, "me", "space", "thread").is_err());
    note_closed(handle, &child, &key);
    note_closed(handle, &source, &key);
}

#[test]
fn thread_popout_never_accepts_content_or_unverified_accounts() {
    let _serial = serial();
    let mut body = serde_json::json!({
         "windowId":"window","ticket":"ticket","returning":false,
         "route":{"profile":"profile","account":"unverified","spaceId":"space","projectId":"project",
         "agentId":"agent","channelId":"channel","threadId":"thread"}
    });
    let app = app();
    let _scope = ScopeGuard::enter("https://thread-popout-signed-out.test.invalid|unverified");
    let label = new_label();
    set_current(
        &label,
        WindowState {
            window_id: "window".into(),
            profile: "profile".into(),
            space: Some("space".into()),
        },
    );
    assert!(thread_window::request(
        app.handle(),
        &label,
        serde_json::from_value(body.clone()).unwrap()
    )
    .is_err());
    forget_current(&label);
    body["route"]["prompt"] = serde_json::json!("unsent draft");
    assert!(serde_json::from_value::<thread_window::ThreadWindowRequest>(body).is_err());
}
