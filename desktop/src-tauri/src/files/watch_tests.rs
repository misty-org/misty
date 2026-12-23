use std::{
    sync::{Arc, Mutex as StdMutex, OnceLock as StdOnceLock},
    time::Duration,
};

use tauri::{test::MockRuntime, Listener};

use super::*;

type Heard = Arc<StdMutex<Vec<serde_json::Value>>>;

fn app() -> &'static (AppHandle<MockRuntime>, Heard) {
    static APP: StdOnceLock<(AppHandle<MockRuntime>, Heard)> = StdOnceLock::new();
    APP.get_or_init(|| {
        let app = Box::leak(Box::new(tauri::test::mock_app()));
        let handle = app.handle().clone();
        let heard: Heard = Arc::default();
        let into = heard.clone();
        handle.listen_any(EVENT, move |event| {
            let value: serde_json::Value = serde_json::from_str(event.payload()).unwrap();
            into.lock().unwrap().push(value);
        });
        (handle, heard)
    })
}

fn named(change: &serde_json::Value, field: &str) -> Vec<String> {
    change[field]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["name"].as_str().or_else(|| item.as_str()))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    static ONE: StdMutex<()> = StdMutex::new(());
    ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn heard_until(id: &str, found: impl Fn(&serde_json::Value) -> bool) -> bool {
    for _ in 0..100 {
        if app()
            .1
            .lock()
            .unwrap()
            .iter()
            .any(|change| change["id"] == id && found(change))
        {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn scratch() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("misty-watch-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

fn names(entries: &[FileEntry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.name.as_str()).collect()
}

fn subscribed(id: &str) -> bool {
    state().subs.contains_key(id)
}

#[test]
fn an_open_folder_hears_what_was_added_changed_and_removed() {
    let _one = lock();
    let (handle, _) = app();
    let (_dir, root) = scratch();
    std::fs::write(root.join("b.txt"), b"b").unwrap();
    std::fs::write(root.join("a.txt"), b"a").unwrap();
    std::fs::write(root.join(".hidden"), b"h").unwrap();

    let (id, entries) = open(handle, &root, false, "w-one".into(), "w-one".into()).unwrap();
    assert_eq!(names(&entries), vec!["a.txt", "b.txt"]);
    let (second, again) = open(handle, &root, false, "w-two".into(), "w-two".into()).unwrap();
    assert_eq!(names(&again), vec!["a.txt", "b.txt"]);
    let (shown_all, all) = open(handle, &root, true, "w-one".into(), "w-one".into()).unwrap();
    assert_eq!(all.len(), 3);

    std::fs::write(root.join("c.txt"), b"c").unwrap();
    std::fs::write(root.join("a.txt"), b"a longer").unwrap();
    std::fs::remove_file(root.join("b.txt")).unwrap();
    apply(
        handle,
        &[
            Event::changed(root.join("c.txt")),
            Event::changed(root.join("a.txt")),
            Event::changed(root.join("b.txt")),
            Event::changed(root.join("never.txt")),
        ],
    );
    assert!(heard_until(&id, |change| named(change, "added") == ["c.txt"]));
    assert!(heard_until(&id, |change| named(change, "changed") == ["a.txt"]));
    assert!(heard_until(&id, |change| named(change, "removed")
        .iter()
        .any(|path| path.ends_with("b.txt"))));
    assert!(heard_until(&second, |change| named(change, "added") == ["c.txt"]));

    apply(handle, &[Event::rescan(root.clone(), 0)]);
    assert!(heard_until(&id, |change| change["reset"] == true));

    close(&id, Some("someone-else"));
    assert!(subscribed(&id));
    close(&id, Some("w-one"));
    assert!(!subscribed(&id));
    close_window("w-two");
    assert!(!subscribed(&second));
    assert!(subscribed(&shown_all));
    close(&shown_all, None);
    assert!(!state().folders.keys().any(|(real, _)| *real == root));
    close("folder-never", None);
}

#[test]
fn a_folder_that_went_is_emptied_and_a_missing_one_will_not_open() {
    let _one = lock();
    let (handle, _) = app();
    let (_dir, root) = scratch();
    let inner = root.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(inner.join("x.txt"), b"x").unwrap();
    let (id, entries) = open(handle, &inner, false, "w-three".into(), "w-three".into()).unwrap();
    assert_eq!(names(&entries), vec!["x.txt"]);

    std::fs::remove_dir_all(&inner).unwrap();
    apply(handle, &[Event::changed(inner.clone())]);
    assert!(heard_until(&id, |change| change["reset"] == true));
    assert!(state()
        .folders
        .values()
        .filter(|folder| folder.subs.contains(&id))
        .all(|folder| folder.entries.is_empty()));
    close(&id, None);

    assert!(open(
        handle,
        &root.join("nowhere"),
        false,
        "w-three".into(),
        "w-three".into()
    )
    .is_err());
}

#[test]
fn changes_to_a_folder_still_being_read_are_held_and_sent_again() {
    let _one = lock();
    let (handle, _) = app();
    let (_dir, root) = scratch();
    let key: Key = (root.clone(), false);
    state().folders.insert(
        key.clone(),
        Folder {
            shown: root.clone(),
            entries: HashMap::new(),
            ready: false,
            dirty: BTreeSet::new(),
            stale: false,
            subs: Vec::new(),
        },
    );
    refresh(
        handle,
        &key,
        &Work {
            names: [OsString::from("late.txt")].into(),
            reset: false,
            check: true,
        },
    );
    {
        let state = state();
        let folder = &state.folders[&key];
        assert!(folder.dirty.contains(&OsString::from("late.txt")));
        assert!(folder.stale);
    }
    std::fs::write(root.join("late.txt"), b"x").unwrap();
    let (id, entries) = open(handle, &root, false, "w-four".into(), "w-four".into()).unwrap();
    assert_eq!(names(&entries), vec!["late.txt"]);
    {
        let state = state();
        let folder = &state.folders[&key];
        assert!(folder.ready && folder.dirty.is_empty() && !folder.stale);
    }
    close(&id, None);
    assert!(!state().folders.contains_key(&key));
}

#[test]
fn only_events_inside_watched_folders_are_kept() {
    let _one = lock();
    let (handle, _) = app();
    let (_dir, root) = scratch();
    let (id, _) = open(handle, &root, false, "w-five".into(), "w-five".into()).unwrap();
    let kept = wanted(vec![
        Event::changed(root.join("a.txt")),
        Event::changed(root.clone()),
        Event::changed(PathBuf::from("/elsewhere/entirely/b.txt")),
        Event::rescan(PathBuf::from("/elsewhere"), 3),
    ]);
    assert_eq!(kept.len(), 3);
    close(&id, None);
}
