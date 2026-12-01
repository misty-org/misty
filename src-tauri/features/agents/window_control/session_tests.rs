use super::*;

fn hold(task: &str, desktop: bool, snapshot: Option<(&str, Duration)>) {
    let mut state = session().lock().unwrap();
    state.task = task.to_owned();
    state.context = json!({"desktopControl": desktop});
    state.snapshot = snapshot.map(|(id, age)| Snapshot {
        id: id.to_owned(),
        captured: Instant::now() - age,
        geometry: json!({"width": 800}),
    });
}

#[test]
fn a_snapshot_is_spent_once_by_the_task_that_took_it_and_goes_stale() {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    hold("task-a", false, Some(("doc-1", Duration::ZERO)));
    assert_eq!(
        take_snapshot("task-b", "doc-1", json!({})).unwrap_err(),
        "agent_task_paused"
    );
    let (desktop, input) = take_snapshot("task-a", "doc-1", json!({"kind": "key"})).unwrap();
    assert!(!desktop);
    assert_eq!(input, json!({"width": 800, "action": {"kind": "key"}}));
    assert_eq!(
        take_snapshot("task-a", "doc-1", json!({})).unwrap_err(),
        "browser_snapshot_stale: inspect before acting"
    );
    hold("task-a", false, Some(("doc-1", Duration::ZERO)));
    assert!(take_snapshot("task-a", "doc-2", json!({})).is_err());
    hold("task-a", false, Some(("doc-1", Duration::from_secs(60))));
    assert!(take_snapshot("task-a", "doc-1", json!({})).is_ok());
    hold("task-a", true, Some(("doc-1", Duration::from_secs(60))));
    assert!(take_snapshot("task-a", "doc-1", json!({})).is_err());
    hold("task-a", true, Some(("doc-1", Duration::from_secs(5))));
    let (desktop, _) = take_snapshot("task-a", "doc-1", json!({})).unwrap();
    assert!(desktop);
    *session().lock().unwrap() = Session::default();
}

static SERIAL: Mutex<()> = Mutex::new(());

#[test]
fn every_kind_of_action_is_checked_against_its_bounds() {
    for action in [
        json!({"kind": "scroll", "x": 0, "y": 1, "deltaX": -2000, "deltaY": 2000}),
        json!({"kind": "key", "key": "Find"}),
        json!({"kind": "type", "text": "x".repeat(16000)}),
    ] {
        assert!(validate_action(&action).is_ok(), "{action}");
    }
    for action in [
        json!({"kind": "scroll", "x": 0.5, "y": 0.5, "deltaX": 1.5, "deltaY": 0}),
        json!({"kind": "scroll", "x": 0.5, "y": 0.5, "deltaY": 0}),
        json!({"kind": "point", "x": -0.1, "y": 0.5}),
        json!({"kind": "point", "x": 0.5}),
        json!({"kind": "type", "text": "x".repeat(16001)}),
        json!({"kind": "type"}),
        json!({"kind": "drag", "x": 0.1, "y": 0.1}),
        json!({}),
    ] {
        assert_eq!(
            validate_action(&action).unwrap_err(),
            "Invalid workspace action",
            "{action}"
        );
    }
}
