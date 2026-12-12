use std::sync::{Arc, Mutex as StdMutex};

use tauri::Listener;

use super::*;

static SERIAL: StdMutex<()> = StdMutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn run(name: &str) -> String {
    format!("{name}-{}", uuid::Uuid::new_v4().simple())
}

fn on(run_id: &str) {
    CURRENT_RUN.with(|run| *run.borrow_mut() = run_id.to_owned());
}

#[test]
fn stopping_ends_every_run_on_the_screen_and_says_so() {
    let _serial = serial();
    let app = tauri::test::mock_app();
    let heard = Arc::new(StdMutex::new(Vec::new()));
    let seen = Arc::clone(&heard);
    app.listen_any(STOPPED_EVENT, move |event| {
        seen.lock().unwrap().push(event.payload().to_owned())
    });
    let (first, second) = (run("first"), run("second"));
    active().insert(first.clone());
    active().insert(second.clone());
    assert!(screen_in_use());
    stop_all(app.handle());
    assert!(!screen_in_use());
    assert_eq!(heard.lock().unwrap().len(), 2);
    assert!(heard
        .lock()
        .unwrap()
        .iter()
        .any(|payload| payload.contains(&first)));
    on(&first);
    assert!(stopped());
    on(&second);
    assert!(stopped());
    release(&first);
    release(&second);
    on(&first);
    assert!(!stopped());
    on("");
}

#[test]
fn a_run_that_was_never_stopped_is_not_stopped() {
    let _serial = serial();
    on(&run("fresh"));
    assert!(!stopped());
    on("");
}

#[test]
fn the_screen_stays_in_use_until_its_last_run_lets_go() {
    let _serial = serial();
    let (first, second) = (run("first"), run("second"));
    active().insert(first.clone());
    active().insert(second.clone());
    assert!(!remove_active(&first));
    assert!(screen_in_use());
    release(&first);
    assert!(screen_in_use());
    release(&second);
    assert!(!screen_in_use());
    assert!(!remove_active(&second));
    release(&second);
}

#[test]
fn stopping_with_nothing_on_the_screen_does_nothing() {
    let _serial = serial();
    let app = tauri::test::mock_app();
    let heard = Arc::new(StdMutex::new(0));
    let seen = Arc::clone(&heard);
    app.listen_any(STOPPED_EVENT, move |_| *seen.lock().unwrap() += 1);
    stop_all(app.handle());
    assert_eq!(*heard.lock().unwrap(), 0);
}

#[test]
fn only_known_settings_panes_open() {
    let refused = computer_use_open_permission_settings("camera".into()).unwrap_err();
    if cfg!(target_os = "macos") {
        assert_eq!(refused, "There's no settings pane named camera.");
    } else {
        assert_eq!(refused, "Only macOS asks for these permissions.");
    }
}
