use std::sync::Mutex as StdMutex;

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
fn stopping_ends_every_run_on_the_screen() {
    let _serial = serial();
    let (first, second) = (run("first"), run("second"));
    active().insert(first.clone());
    active().insert(second.clone());
    assert!(screen_in_use());
    buddy_stop();
    assert!(!screen_in_use());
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
    let before = stopped_runs().clone();
    buddy_stop();
    assert!(!screen_in_use());
    assert_eq!(*stopped_runs(), before);
}

#[test]
fn only_known_settings_panes_open() {
    let refused = buddy_open_permission_settings("camera".into()).unwrap_err();
    if cfg!(target_os = "macos") {
        assert_eq!(refused, "There's no settings pane named camera.");
    } else {
        assert_eq!(refused, "Only macOS asks for these permissions.");
    }
}
