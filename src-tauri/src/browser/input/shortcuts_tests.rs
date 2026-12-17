use super::*;

#[test]
fn general_bindings_skip_private_previews() {
    assert!(!receives_shortcut_bindings("misty-browser-preview-opaque"));
    let profile = crate::browser::app_windows::new_label();
    assert!(!receives_shortcut_bindings(&profile));
    assert!(receives_shortcut_bindings("misty-browser-agent-123"));
    assert!(receives_shortcut_bindings("misty-browser-123"));
}

#[test]
fn a_tab_keeps_one_token_until_it_is_forgotten() {
    let state = BrowserSessionState::default();
    let first = shortcut_token_for(&state, "tab-a").unwrap();
    assert_eq!(first.len(), 32);
    assert_eq!(shortcut_token_for(&state, "tab-a").unwrap(), first);
    assert_ne!(shortcut_token_for(&state, "tab-b").unwrap(), first);
    assert!(shortcut_token_matches(&state, "tab-a", &first));
    forget_shortcut_token(&state, "tab-a");
    assert!(!shortcut_token_matches(&state, "tab-a", &first));
    assert_ne!(shortcut_token_for(&state, "tab-a").unwrap(), first);
}

#[test]
fn an_empty_token_never_matches() {
    let state = BrowserSessionState::default();
    state
        .shortcut_tokens
        .lock()
        .unwrap()
        .insert("tab".to_owned(), String::new());
    assert!(!shortcut_token_matches(&state, "tab", ""));
}

#[test]
fn the_bindings_in_force_are_read_back() {
    let state = BrowserSessionState::default();
    assert!(current_shortcut_bindings(&state).is_empty());
    *state.shortcut_bindings.lock().unwrap() = vec![BrowserShortcutBinding {
        shortcut: "mod+k".to_owned(),
        allow_in_editable: true,
    }];
    let bindings = current_shortcut_bindings(&state);
    assert_eq!(bindings.len(), 1);
    assert_eq!(bindings[0].shortcut, "mod+k");
    assert!(bindings[0].allow_in_editable);
}
