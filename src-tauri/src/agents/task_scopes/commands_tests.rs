use serde_json::json;
use tauri::test::MockRuntime;
use tauri::Manager;

use super::*;

fn app() -> tauri::App<MockRuntime> {
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    app.manage(AgentWorkspaceState::default());
    app
}

fn webview(app: &tauri::App<MockRuntime>, label: &str) -> Webview<MockRuntime> {
    let window = tauri::WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let webview: &Webview<MockRuntime> = window.as_ref();
    webview.clone()
}

#[test]
fn only_the_window_holding_a_task_releases_it() {
    let app = app();
    let window = webview(&app, "window-1");
    let other = webview(&app, "window-2");
    let state = || app.state::<AgentWorkspaceState>();
    let request: LeaseRequest = serde_json::from_value(json!({
        "accountId": "acct", "agentId": "scout", "taskId": "release-task-1"
    }))
    .unwrap();
    acquire_lease(&mut state().0.lock().unwrap(), "window-1", request).unwrap();
    assert_eq!(
        agent_workspace_release(other, state(), "release-task-1".into()).unwrap_err(),
        "agent_task_mismatch"
    );
    assert!(state()
        .0
        .lock()
        .unwrap()
        .leases
        .contains_key("release-task-1"));
    agent_workspace_release(window.clone(), state(), "release-task-1".into()).unwrap();
    assert!(state().0.lock().unwrap().leases.is_empty());
    agent_workspace_release(window, state(), "release-task-unknown".into()).unwrap();
}
