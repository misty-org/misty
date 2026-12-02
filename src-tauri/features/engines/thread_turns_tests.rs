use super::*;

fn tree(repository: &git2::Repository, files: &[(&str, &str)]) -> String {
    let mut index = git2::Index::new().unwrap();
    for (path, text) in files {
        let blob = repository.blob(text.as_bytes()).unwrap();
        let entry = git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: text.len() as u32,
            id: blob,
            flags: 0,
            flags_extended: 0,
            path: path.as_bytes().to_vec(),
        };
        index.add(&entry).unwrap();
    }
    index.write_tree_to(repository).unwrap().to_string()
}

fn turn(dir: &Path, n: u64, record: &TurnRecord) {
    write_json(&dir.join(n.to_string()).join(TURN), record).unwrap();
}

#[test]
fn only_plain_relative_paths_are_kept() {
    assert_eq!(plain("src/main.rs"), Some(PathBuf::from("src/main.rs")));
    assert!(plain("").is_none());
    assert!(plain("../escape").is_none());
    assert!(plain("/abs/path").is_none());
    assert!(plain("a/./b").is_some_and(|path| path == Path::new("a/b")));
}

#[test]
fn json_files_are_written_whole_and_read_back_or_defaulted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deep/state.json");
    write_json(
        &path,
        &Progress {
            current: 2,
            last: 3,
        },
    )
    .unwrap();
    let read: Progress = read_json(&path);
    assert_eq!((read.current, read.last), (2, 3));
    let leftovers: Vec<_> = std::fs::read_dir(dir.path().join("deep"))
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name() != "state.json")
        .collect();
    assert!(leftovers.is_empty());

    std::fs::write(&path, "broken").unwrap();
    let broken: Progress = read_json(&path);
    assert_eq!((broken.current, broken.last), (0, 0));
}

#[test]
fn threads_live_in_the_data_folder_by_their_id() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::at(dir.path().join("misty/misty.db"));
    assert_eq!(root(&db), Some(dir.path().join("threads")));
    assert_eq!(
        work_folder(&db, "chat-1").unwrap(),
        dir.path().join("threads/chat-1/work")
    );
    assert!(work_folder(&db, "../escape").is_err());

    let turns = turns_dir(&db, "chat-1").unwrap();
    std::fs::create_dir_all(&turns).unwrap();
    forget(&db, "chat-1");
    assert!(!dir.path().join("threads/chat-1").exists());
}

#[test]
fn a_turns_changes_keep_each_files_before_and_after() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("snapshots");
    let folder = dir.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let repository = turn_rewind::snapshot_repository(&root, &folder).unwrap();
    let before = tree(
        &repository,
        &[
            ("kept.txt", "same"),
            ("edited.txt", "old"),
            ("gone.txt", "bye"),
        ],
    );
    let after = tree(
        &repository,
        &[
            ("kept.txt", "same"),
            ("edited.txt", "new"),
            ("src/new.txt", "hi"),
        ],
    );
    let turn_dir = dir.path().join("turn");
    let mut record = TurnRecord {
        folder: folder.to_string_lossy().into_owned(),
        before: Some(before),
        after: Some(after),
        ..TurnRecord::default()
    };
    record_changes(&root, &mut record, &turn_dir).unwrap();

    let mut files: Vec<(String, bool, bool)> = record
        .files
        .iter()
        .map(|file| (file.path.clone(), file.before, file.after))
        .collect();
    files.sort();
    assert_eq!(
        files,
        [
            ("edited.txt".into(), true, true),
            ("gone.txt".into(), true, false),
            ("src/new.txt".into(), false, true),
        ]
    );
    let read =
        |side: &str, path: &str| std::fs::read_to_string(turn_dir.join(side).join(path)).ok();
    assert_eq!(read(BEFORE, "edited.txt").as_deref(), Some("old"));
    assert_eq!(read(AFTER, "edited.txt").as_deref(), Some("new"));
    assert_eq!(read(BEFORE, "gone.txt").as_deref(), Some("bye"));
    assert_eq!(read(AFTER, "gone.txt"), None);
    assert_eq!(read(AFTER, "src/new.txt").as_deref(), Some("hi"));
    assert_eq!(read(BEFORE, "kept.txt"), None);
}

#[test]
fn a_turn_without_both_snapshots_or_with_no_change_records_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = TurnRecord {
        before: Some("abc".into()),
        ..TurnRecord::default()
    };
    record_changes(dir.path(), &mut record, dir.path()).unwrap();
    record.after = Some("abc".into());
    record_changes(dir.path(), &mut record, dir.path()).unwrap();
    assert!(record.files.is_empty());
}

#[test]
fn rewinding_and_forwarding_put_the_files_back() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("edited.txt"), "new").unwrap();
    std::fs::create_dir_all(folder.join("src")).unwrap();
    std::fs::write(folder.join("src/new.txt"), "hi").unwrap();

    let turn_dir = dir.path().join("turn");
    keep(&turn_dir.join(BEFORE), "edited.txt", b"old").unwrap();
    keep(&turn_dir.join(AFTER), "edited.txt", b"new").unwrap();
    keep(&turn_dir.join(BEFORE), "gone/deep.txt", b"bye").unwrap();
    keep(&turn_dir.join(AFTER), "src/new.txt", b"hi").unwrap();
    assert!(keep(&turn_dir, "../out.txt", b"x").is_err());
    let record = TurnRecord {
        folder: folder.to_string_lossy().into_owned(),
        files: vec![
            FileRecord {
                path: "edited.txt".into(),
                before: true,
                after: true,
            },
            FileRecord {
                path: "gone/deep.txt".into(),
                before: true,
                after: false,
            },
            FileRecord {
                path: "src/new.txt".into(),
                before: false,
                after: true,
            },
            FileRecord {
                path: "../outside.txt".into(),
                before: false,
                after: false,
            },
        ],
        ..TurnRecord::default()
    };

    put_files(&turn_dir, &record, false).unwrap();
    assert_eq!(
        std::fs::read_to_string(folder.join("edited.txt")).unwrap(),
        "old"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("gone/deep.txt")).unwrap(),
        "bye"
    );
    assert!(!folder.join("src/new.txt").exists());

    put_files(&turn_dir, &record, true).unwrap();
    assert_eq!(
        std::fs::read_to_string(folder.join("edited.txt")).unwrap(),
        "new"
    );
    assert!(!folder.join("gone/deep.txt").exists());
    assert_eq!(
        std::fs::read_to_string(folder.join("src/new.txt")).unwrap(),
        "hi"
    );

    let nothing = TurnRecord {
        folder: "/nowhere/at/all".into(),
        ..TurnRecord::default()
    };
    put_files(&turn_dir, &nothing, false).unwrap();
}

#[test]
fn the_turn_list_shows_each_turns_files_and_artifacts() {
    let dir = tempfile::tempdir().unwrap();
    write_json(
        &dir.path().join(STATE),
        &Progress {
            current: 1,
            last: 2,
        },
    )
    .unwrap();
    turn(
        dir.path(),
        1,
        &TurnRecord {
            n: 1,
            run_id: "run-1".into(),
            account: "ana".into(),
            files: vec![FileRecord {
                path: "a.txt".into(),
                before: false,
                after: true,
            }],
            ..TurnRecord::default()
        },
    );
    write_json(
        &dir.path().join("1").join(ARTIFACTS),
        &vec![ArtifactRecord {
            id: "art".into(),
            space: "s".into(),
            before: 0,
            after: 1,
        }],
    )
    .unwrap();
    turn(
        dir.path(),
        2,
        &TurnRecord {
            n: 2,
            run_id: "run-2".into(),
            ..TurnRecord::default()
        },
    );

    let listed = turns_of(dir.path());
    assert_eq!(listed.current, 1);
    assert_eq!(listed.turns.len(), 2);
    assert_eq!(listed.turns[0].run_id, "run-1");
    assert_eq!(listed.turns[0].files, ["a.txt"]);
    assert_eq!(listed.turns[0].artifacts, 1);
    assert_eq!(listed.turns[1].artifacts, 0);

    assert!(owned_by(dir.path(), "ana", 2));
    assert!(!owned_by(dir.path(), "lee", 2));
    assert!(owned_by(dir.path(), "lee", 0));
}

#[test]
fn a_fresh_thread_has_no_turns() {
    let dir = tempfile::tempdir().unwrap();
    let listed = turns_of(dir.path());
    assert_eq!(listed.current, 0);
    assert!(listed.turns.is_empty());
}

#[tokio::test]
async fn no_artifacts_means_nothing_to_restore() {
    put_artifacts(Vec::new(), true).await.unwrap();
}
