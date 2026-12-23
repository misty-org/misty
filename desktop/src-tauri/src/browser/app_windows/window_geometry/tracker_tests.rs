use std::sync::Arc;
#[cfg(target_os = "macos")]
use std::sync::Mutex as StdMutex;

use super::*;

fn label() -> String {
    format!("geometry-test-{}", uuid::Uuid::new_v4().simple())
}

fn tracker(window_id: &str, rect: Rect, dirty: bool, age: Duration) -> Tracker {
    Tracker {
        measure: Arc::new(move || Some((rect, false, false))),
        #[cfg(target_os = "macos")]
        flags: Arc::new(|_| {}),
        window_id: window_id.to_owned(),
        state: SavedGeometry {
            width: 1280,
            height: 820,
            x: 0,
            y: 0,
            maximized: false,
            fullscreen: false,
        },
        dirty,
        last_change: Instant::now().checked_sub(age).unwrap(),
        #[cfg(target_os = "macos")]
        pending: None,
    }
}

fn moved() -> Rect {
    Rect {
        x: 40,
        y: 60,
        width: 900,
        height: 700,
    }
}

#[test]
fn only_a_plausible_geometry_is_remembered() {
    let id = label();
    remember(&id, None);
    assert!(geometry_for(&id).is_none());
    remember(
        &id,
        Some(&SavedGeometry {
            width: 0,
            height: 10,
            ..SavedGeometry::default()
        }),
    );
    assert!(geometry_for(&id).is_none());
    let good = SavedGeometry {
        width: 800,
        height: 600,
        x: 10,
        y: 10,
        maximized: true,
        fullscreen: false,
    };
    remember(&id, Some(&good));
    assert_eq!(geometry_for(&id), Some(good));
}

#[test]
fn a_new_window_opens_at_the_default_size_and_is_kept_when_flushed() {
    let app = tauri::test::mock_app();
    let window_label = label();
    let window = tauri::WindowBuilder::new(&app, &window_label)
        .build()
        .unwrap();
    let id = label();
    apply_and_track(&window, &id);
    assert!(trackers().contains_key(&window_label));
    assert!(geometry_for(&id).is_none());
    mark_dirty(&window_label);
    assert!(trackers()[&window_label].dirty);
    flush(&window_label);
    assert!(!trackers()[&window_label].dirty);
    let kept = geometry_for(&id).unwrap();
    assert_eq!((kept.width, kept.height), (1280, 820));
    assert!(!kept.maximized && !kept.fullscreen);
    forget(&window_label);
    assert!(!trackers().contains_key(&window_label));
    flush(&window_label);
    mark_dirty(&window_label);
}

#[test]
fn with_no_screen_to_check_a_saved_window_keeps_its_size_unmaximized() {
    let app = tauri::test::mock_app();
    let window_label = label();
    let window = tauri::WindowBuilder::new(&app, &window_label)
        .build()
        .unwrap();
    let id = label();
    remember(
        &id,
        Some(&SavedGeometry {
            width: 700,
            height: 500,
            x: 5,
            y: 5,
            maximized: true,
            fullscreen: false,
        }),
    );
    apply_and_track(&window, &id);
    let state = trackers()[&window_label].state.clone();
    assert_eq!(
        (state.width, state.height, state.x, state.y),
        (700, 500, 5, 5)
    );
    assert!(!state.maximized);
    forget(&window_label);
}

#[test]
fn a_window_that_settled_is_measured_and_kept() {
    let window_label = label();
    let id = label();
    trackers().insert(
        window_label.clone(),
        tracker(&id, moved(), true, Duration::from_secs(5)),
    );
    settle();
    let kept = geometry_for(&id).unwrap();
    assert_eq!(
        (kept.width, kept.height, kept.x, kept.y),
        (900, 700, 40, 60)
    );
    assert!(!trackers()[&window_label].dirty);
    forget(&window_label);
}

#[test]
fn a_window_still_moving_waits() {
    let window_label = label();
    let id = label();
    trackers().insert(
        window_label.clone(),
        tracker(&id, moved(), true, Duration::ZERO),
    );
    settle();
    assert!(trackers()[&window_label].dirty);
    assert!(geometry_for(&id).is_none());
    flush_all();
    assert_eq!(geometry_for(&id).unwrap().width, 900);
    forget(&window_label);
}

#[test]
fn a_measurement_that_fails_keeps_what_was_known() {
    let window_label = label();
    let id = label();
    let mut lost = tracker(&id, moved(), true, Duration::from_secs(5));
    lost.measure = Arc::new(|| None);
    trackers().insert(window_label.clone(), lost);
    settle();
    assert!(trackers()[&window_label].dirty);
    flush(&window_label);
    assert_eq!(geometry_for(&id).unwrap().width, 1280);
    forget(&window_label);
}

#[cfg(target_os = "macos")]
#[test]
fn a_maximized_window_is_maximized_once_it_shows() {
    let window_label = label();
    let applied = Arc::new(StdMutex::new(Vec::new()));
    let seen = Arc::clone(&applied);
    let mut waiting = tracker(&label(), moved(), false, Duration::ZERO);
    waiting.flags = Arc::new(move |flags| seen.lock().unwrap().push(flags));
    waiting.pending = Some((true, false));
    trackers().insert(window_label.clone(), waiting);
    shown(&window_label);
    shown(&window_label);
    shown("geometry-test-nobody");
    assert_eq!(*applied.lock().unwrap(), [(true, false)]);
    forget(&window_label);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn flags_are_applied_to_a_window() {
    let app = tauri::test::mock_app();
    let window = tauri::WindowBuilder::new(&app, label()).build().unwrap();
    apply_flags(&window, (true, false));
    apply_flags(&window, (false, true));
    apply_flags(&window, (false, false));
}
