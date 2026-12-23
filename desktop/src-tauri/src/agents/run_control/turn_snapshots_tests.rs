use super::*;

fn names(root: &Path, folder: &Path, tree: Oid) -> Vec<String> {
    let repository = repository(root, folder).unwrap();
    let tree = repository.find_tree(tree).unwrap();
    let mut found = Vec::new();
    tree.walk(git2::TreeWalkMode::PreOrder, |parent, entry| {
        if entry.kind() == Some(git2::ObjectType::Blob) {
            found.push(format!("{parent}{}", entry.name().unwrap()));
        }
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    found.sort();
    found
}

fn record(run: &str, folder: &Path, started_at: i64) -> Record {
    Record {
        run_id: run.to_owned(),
        account: "a".to_owned(),
        conversation: "c".to_owned(),
        folder: folder.to_string_lossy().into_owned(),
        before: Some("b".to_owned()),
        after: None,
        started_at,
    }
}

#[test]
fn keys_are_stable_hex_of_the_asked_length() {
    assert_eq!(hex_key("abc", 8), "ba7816bf");
    assert_eq!(hex_key("abc", 100).len(), 64);
}

#[test]
fn a_snapshot_saves_the_folder_but_not_what_is_always_ignored() {
    let root = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("a.txt"), "one").unwrap();
    std::fs::create_dir_all(folder.path().join("src")).unwrap();
    std::fs::write(folder.path().join("src/b.rs"), "fn b() {}").unwrap();
    std::fs::create_dir_all(folder.path().join("node_modules/x")).unwrap();
    std::fs::write(folder.path().join("node_modules/x/i.js"), "x").unwrap();
    std::fs::write(folder.path().join(".DS_Store"), "x").unwrap();
    let huge = std::fs::File::create(folder.path().join("huge.bin")).unwrap();
    huge.set_len(MAX_FILE_BYTES + 1).unwrap();
    let first = snapshot(root.path(), folder.path()).unwrap();
    assert_eq!(
        names(root.path(), folder.path(), first),
        ["a.txt", "src/b.rs"]
    );
    assert_eq!(snapshot(root.path(), folder.path()).unwrap(), first);
    std::fs::write(folder.path().join("a.txt"), "two").unwrap();
    let second = snapshot(root.path(), folder.path()).unwrap();
    assert_ne!(second, first);
    std::fs::remove_file(folder.path().join("src/b.rs")).unwrap();
    let third = snapshot(root.path(), folder.path()).unwrap();
    assert_eq!(names(root.path(), folder.path(), third), ["a.txt"]);
    assert!(store_dir(root.path(), folder.path())
        .join("info/exclude")
        .exists());
}

#[test]
fn a_folder_that_is_not_there_cannot_be_saved() {
    let root = tempfile::tempdir().unwrap();
    assert!(snapshot(root.path(), &root.path().join("missing")).is_err());
}

#[test]
fn a_record_is_written_whole_and_read_back() {
    let root = tempfile::tempdir().unwrap();
    assert!(read_record(root.path(), "run-1").is_none());
    let saved = record("run-1", Path::new("/work"), 5);
    write_record(root.path(), &saved).unwrap();
    assert_eq!(read_record(root.path(), "run-1"), Some(saved));
    assert!(!record_path(root.path(), "run-1")
        .with_extension("json.partial")
        .exists());
    std::fs::write(record_path(root.path(), "run-2"), "{").unwrap();
    assert!(read_record(root.path(), "run-2").is_none());
}

#[test]
fn pruning_drops_old_records_and_the_stores_only_they_kept() {
    let root = tempfile::tempdir().unwrap();
    let old_folder = tempfile::tempdir().unwrap();
    let new_folder = tempfile::tempdir().unwrap();
    snapshot(root.path(), old_folder.path()).unwrap();
    snapshot(root.path(), new_folder.path()).unwrap();
    write_record(root.path(), &record("old", old_folder.path(), 10)).unwrap();
    write_record(root.path(), &record("new", new_folder.path(), 100)).unwrap();
    std::fs::write(root.path().join("runs/broken.json"), "nope").unwrap();
    prune(root.path(), 50);
    assert!(read_record(root.path(), "old").is_none());
    assert!(read_record(root.path(), "new").is_some());
    assert!(!root.path().join("runs/broken.json").exists());
    assert!(!store_dir(root.path(), old_folder.path()).exists());
    assert!(store_dir(root.path(), new_folder.path()).exists());
}

#[test]
fn pruning_an_empty_root_does_nothing() {
    let root = tempfile::tempdir().unwrap();
    prune(root.path(), 0);
    assert!(std::fs::read_dir(root.path()).unwrap().next().is_none());
}
