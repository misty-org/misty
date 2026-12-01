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
fn a_window_queues_foreground_tasks_in_order_until_each_is_acknowledged() {
    let app = app();
    let window = webview(&app, "window-1");
    let state = || app.state::<AgentWorkspaceState>();
    assert_eq!(
        agent_foreground_queue(window.clone(), state(), None, None).unwrap(),
        None
    );
    let first = agent_foreground_queue(window.clone(), state(), Some(json!({ "n": 1 })), None)
        .unwrap()
        .unwrap();
    let id = first["queueId"].as_str().unwrap().to_owned();
    let still = agent_foreground_queue(window.clone(), state(), Some(json!({ "n": 2 })), None)
        .unwrap()
        .unwrap();
    assert_eq!(still["n"], 1);
    let next = agent_foreground_queue(window.clone(), state(), None, Some(id))
        .unwrap()
        .unwrap();
    assert_eq!(next["n"], 2);
    let other = webview(&app, "window-2");
    assert_eq!(
        agent_foreground_queue(other, state(), None, None).unwrap(),
        None
    );
    let unknown = agent_foreground_queue(window, state(), None, Some("nope".into()))
        .unwrap()
        .unwrap();
    assert_eq!(unknown["n"], 2);
}

#[test]
fn a_queue_takes_only_objects_and_at_most_fifty() {
    let app = app();
    let window = webview(&app, "window-1");
    let state = || app.state::<AgentWorkspaceState>();
    assert_eq!(
        agent_foreground_queue(window.clone(), state(), Some(json!("text")), None).unwrap_err(),
        "agent_queue_full_or_invalid"
    );
    let huge = json!({ "text": "x".repeat(1_000_001) });
    assert!(agent_foreground_queue(window.clone(), state(), Some(huge), None).is_err());
    for n in 0..50 {
        agent_foreground_queue(window.clone(), state(), Some(json!({ "n": n })), None).unwrap();
    }
    assert!(agent_foreground_queue(window, state(), Some(json!({ "n": 50 })), None).is_err());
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
