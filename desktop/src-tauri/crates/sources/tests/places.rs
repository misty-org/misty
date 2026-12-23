#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::{
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use jobs::{Jobs, Kinds, Outcome};
use sources::{
    copies,
    index::{ContentJob, IndexJob},
    store, sync, Availability, Origin, Source, SourceId, SourceKind, Sources,
};

struct Fixture {
    runtime: tokio::runtime::Runtime,
    jobs: Jobs,
    root: PathBuf,
    trashed: Mutex<Vec<PathBuf>>,
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let root = tempfile::Builder::new()
            .prefix("misty-places-")
            .tempdir()
            .unwrap()
            .keep();
        let root = std::fs::canonicalize(root).unwrap();
        files::disk::allow_files();
        Sources::open(&root.join("data")).unwrap();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut kinds = Kinds::new();
        sources::register_jobs(&mut kinds);
        let jobs = Jobs::in_memory(kinds, runtime.handle().clone(), 4).unwrap();
        jobs.start().unwrap();
        sources::index::attach_queue(&jobs);
        let trash = root.join("trash");
        std::fs::create_dir_all(&trash).unwrap();
        sync::set_local_trash(move |path: &Path| {
            let fixture = fixture();
            let to = trash.join(format!(
                "{}-{}",
                fixture.trashed.lock().unwrap().len(),
                path.file_name().unwrap().to_string_lossy()
            ));
            std::fs::rename(path, &to).map_err(|error| error.to_string())?;
            fixture.trashed.lock().unwrap().push(path.to_path_buf());
            Ok(())
        });
        Fixture {
            runtime,
            jobs,
            root,
            trashed: Mutex::new(Vec::new()),
        }
    })
}

fn folder(name: &str) -> PathBuf {
    let path = fixture().root.join(name);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn add(name: &str, path: &Path, contents: bool) -> Source {
    Sources::get()
        .unwrap()
        .add(
            SourceKind::Folder,
            name,
            Origin::Local {
                path: path.to_path_buf(),
                volume: None,
            },
            contents,
        )
        .unwrap()
}

fn index(source: &Source) {
    let fixture = fixture();
    fixture.runtime.block_on(async {
        let id = fixture
            .jobs
            .dispatch(IndexJob {
                source: source.id.0.clone(),
                name: source.name.clone(),
            })
            .unwrap();
        assert!(matches!(fixture.jobs.wait(id).await, Outcome::Completed(_)));
        let id = fixture
            .jobs
            .dispatch(ContentJob {
                source: source.id.0.clone(),
                name: source.name.clone(),
            })
            .unwrap();
        fixture.jobs.wait(id).await;
    });
    settle(|| {
        Sources::get()
            .unwrap()
            .store(&source.id)
            .unwrap()
            .pending_content(1)
            .unwrap()
            .is_empty()
    });
}

fn settle(done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < deadline, "it never settled");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn unique(tag: &str) -> Vec<u8> {
    format!("{tag}-{}", uuid_like()).into_bytes()
}

fn uuid_like() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
        .to_string()
}

#[test]
fn a_folder_is_indexed_into_its_store_skipping_build_folders() {
    let root = folder("indexed");
    write(&root.join("notes/plan.md"), b"the launch plan");
    write(&root.join("notes/todo.txt"), b"ship the beta");
    write(&root.join("node_modules/pkg/index.js"), b"ignored");
    write(&root.join(".git/HEAD"), b"ignored");
    let source = add("Indexed", &root, true);
    index(&source);
    let sources = Sources::get().unwrap();
    let store = sources.store(&source.id).unwrap();
    let top: Vec<String> = store
        .children("", 50)
        .unwrap()
        .into_iter()
        .map(|record| record.name)
        .collect();
    assert_eq!(top, vec!["notes".to_owned()]);
    let plan = store.get("notes/plan.md").unwrap().unwrap();
    assert_eq!(plan.size, 15);
    assert!(plan.content_id.is_some());
    assert_eq!(store.files().unwrap(), 2);
    let listed = sources.source(&source.id).unwrap();
    assert_eq!(listed.records, 2);
    assert!(listed.indexed_at.is_some());
    assert_eq!(listed.availability, Availability::Live);
    assert!(sources
        .content()
        .search("launch", None, 10)
        .unwrap()
        .iter()
        .any(|hit| hit.path == "notes/plan.md"));
    assert_eq!(
        sources
            .holding(&root.join("notes/plan.md"))
            .unwrap()
            .map(|found| found.id),
        Some(source.id.clone())
    );
}

#[test]
fn a_file_gone_from_the_folder_is_swept_on_the_next_walk() {
    let root = folder("swept");
    write(&root.join("keep.txt"), &unique("keep"));
    write(&root.join("gone.txt"), &unique("gone"));
    let source = add("Swept", &root, false);
    index(&source);
    let store = Sources::get().unwrap().store(&source.id).unwrap();
    assert!(store.get("gone.txt").unwrap().is_some());
    std::fs::remove_file(root.join("gone.txt")).unwrap();
    index(&source);
    assert!(store.get("gone.txt").unwrap().is_none());
    assert!(store.get("keep.txt").unwrap().is_some());
}

#[test]
fn a_folder_that_vanished_is_marked_lost_rather_than_emptied() {
    let root = folder("vanishing");
    write(&root.join("a.txt"), &unique("lost"));
    let source = add("Vanishing", &root, false);
    index(&source);
    std::fs::remove_dir_all(&root).unwrap();
    let fixture = fixture();
    fixture.runtime.block_on(async {
        let id = fixture
            .jobs
            .dispatch(IndexJob {
                source: source.id.0.clone(),
                name: source.name.clone(),
            })
            .unwrap();
        match fixture.jobs.wait(id).await {
            Outcome::Completed(output) => assert_eq!(output["lost"], true),
            other => panic!("{other:?}"),
        }
    });
    let sources = Sources::get().unwrap();
    assert_eq!(
        sources.source(&source.id).unwrap().availability,
        Availability::Lost
    );
    assert_eq!(sources.store(&source.id).unwrap().files().unwrap(), 1);
}

#[test]
fn the_same_file_in_two_places_is_a_copy_and_a_lone_file_is_only_here() {
    let one = folder("copies-one");
    let two = folder("copies-two");
    let shared = unique("both");
    let alone = unique("alone");
    write(&one.join("photo.raw"), &shared);
    write(&one.join("sub/again.raw"), &shared);
    write(&one.join("only.raw"), &alone);
    write(&two.join("photo-backup.raw"), &shared);
    let first = add("Copies one", &one, false);
    let second = add("Copies two", &two, false);
    index(&first);
    index(&second);
    let store = Sources::get().unwrap().store(&first.id).unwrap();
    let shared_id = store.get("photo.raw").unwrap().unwrap().content_id.unwrap();
    let alone_id = store.get("only.raw").unwrap().unwrap().content_id.unwrap();
    assert_eq!(
        store.get("sub/again.raw").unwrap().unwrap().content_id,
        Some(shared_id.clone())
    );
    let mut found: Vec<(String, String)> = copies::copies_of(&shared_id)
        .unwrap()
        .into_iter()
        .map(|copy| (copy.source_name, copy.path))
        .collect();
    found.sort();
    assert_eq!(
        found,
        vec![
            ("Copies one".to_owned(), "photo.raw".to_owned()),
            ("Copies one".to_owned(), "sub/again.raw".to_owned()),
            ("Copies two".to_owned(), "photo-backup.raw".to_owned()),
        ]
    );
    let set = copies::duplicates(10_000)
        .unwrap()
        .into_iter()
        .find(|set| set.content_id == shared_id)
        .expect("a duplicate set");
    assert_eq!(set.copies.len(), 3);
    assert_eq!(set.size, shared.len() as u64);
    assert!(!copies::duplicates(10_000)
        .unwrap()
        .iter()
        .any(|set| set.content_id == alone_id));
    let focused = copies::redundancy(Some(&first.id), 100).unwrap();
    assert_eq!(focused.places.len(), 1);
    let place = &focused.places[0];
    assert_eq!((place.files, place.checked), (3, 3));
    assert_eq!((place.elsewhere, place.alone), (2, 1));
    assert_eq!(place.alone_bytes, alone.len() as u64);
    assert_eq!(focused.only_here.len(), 1);
    assert_eq!(focused.only_here[0].path, "only.raw");
    let everywhere = copies::redundancy(None, 100).unwrap();
    assert!(everywhere
        .places
        .iter()
        .any(|place| place.source == second.id.0));
}

fn rule_ran(id: &str, after: Option<i64>) -> sync::Rule {
    settle(|| {
        let rule = Sources::get().unwrap().rule(id).unwrap().unwrap();
        rule.last_run.is_some() && rule.last_run != after
    });
    Sources::get().unwrap().rule(id).unwrap().unwrap()
}

#[test]
fn a_copy_rule_adds_and_updates_but_never_deletes_where_copies_land() {
    let from = folder("sync-from");
    let to = folder("sync-to");
    write(&from.join("Photos/a.jpg"), &unique("a"));
    write(&from.join("Photos/trip/b.jpg"), &unique("b"));
    write(&from.join("Photos/.misty-skip.part"), b"half");
    let from_source = add("Sync from", &from, false);
    let to_source = add("Sync to", &to, false);
    index(&from_source);
    index(&to_source);
    let rule = sync::add(&from_source.id, "/Photos/", &to_source.id, "Backup").unwrap();
    assert_eq!(
        (rule.from_path.as_str(), rule.to_path.as_str()),
        ("Photos", "Backup")
    );
    let ran = rule_ran(&rule.id, None);
    assert_eq!(ran.last_error, None);
    assert_eq!(ran.last_copied, 2);
    assert_eq!(
        std::fs::read(to.join("Backup/a.jpg")).unwrap(),
        std::fs::read(from.join("Photos/a.jpg")).unwrap()
    );
    assert!(to.join("Backup/trip/b.jpg").exists());
    assert!(!to.join("Backup/.misty-skip.part").exists());

    std::fs::remove_file(from.join("Photos/a.jpg")).unwrap();
    let changed = unique("b changed, and longer than before");
    write(&from.join("Photos/trip/b.jpg"), &changed);
    index(&from_source);
    let fixture = fixture();
    let before = ran.last_run;
    sync::run(&rule.id).unwrap();
    let again = rule_ran(&rule.id, before);
    assert_eq!(again.last_error, None);
    assert!(to.join("Backup/a.jpg").exists());
    assert_eq!(
        std::fs::read(to.join("Backup/trip/b.jpg")).unwrap(),
        changed
    );
    assert!(fixture
        .trashed
        .lock()
        .unwrap()
        .iter()
        .any(|path| path.ends_with("Backup/trip/b.jpg")));
    assert!(from.join("Photos/trip/b.jpg").exists());
}

#[cfg(unix)]
#[test]
fn a_copy_that_fails_leaves_no_half_file_where_copies_land() {
    use std::os::unix::fs::PermissionsExt;
    let from = folder("sync-fails-from");
    let to = folder("sync-fails-to");
    write(&from.join("shut.bin"), &unique("shut"));
    write(&from.join("open.bin"), &unique("open"));
    let from_source = add("Sync fails from", &from, false);
    let to_source = add("Sync fails to", &to, false);
    std::fs::set_permissions(
        from.join("shut.bin"),
        std::fs::Permissions::from_mode(0o000),
    )
    .unwrap();
    let rule = sync::add(&from_source.id, "", &to_source.id, "").unwrap();
    let ran = rule_ran(&rule.id, None);
    assert!(ran.last_error.unwrap().starts_with("shut.bin: "));
    let there: Vec<_> = std::fs::read_dir(&to)
        .unwrap()
        .map(|item| item.unwrap().file_name())
        .collect();
    assert_eq!(there, ["open.bin"]);
}

#[cfg(unix)]
#[test]
fn a_copy_rule_gets_past_files_that_cannot_be_read_and_counts_them() {
    use std::os::unix::fs::PermissionsExt;
    let from = folder("sync-many-from");
    let to = folder("sync-many-to");
    for n in 0..7 {
        let shut = from.join(format!("a{n}.bin"));
        write(&shut, &unique("shut"));
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    write(&from.join("z.bin"), &unique("open"));
    let from_source = add("Sync many from", &from, false);
    let to_source = add("Sync many to", &to, false);
    let rule = sync::add(&from_source.id, "", &to_source.id, "").unwrap();
    let ran = rule_ran(&rule.id, None);
    assert!(to.join("z.bin").exists());
    assert_eq!(ran.last_copied, 1);
    let said = ran.last_error.unwrap();
    assert!(said.starts_with("7 items couldn't be copied."), "{said}");
}

#[test]
fn a_file_changed_without_growing_is_copied_again() {
    let from = folder("sync-same-size-from");
    let to = folder("sync-same-size-to");
    let long_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    let dated = |bytes: &[u8], at| {
        write(&from.join("disk.img"), bytes);
        let file = std::fs::File::options()
            .write(true)
            .open(from.join("disk.img"))
            .unwrap();
        file.set_modified(at).unwrap();
    };
    dated(b"before", long_ago);
    let from_source = add("Sync same size from", &from, false);
    let to_source = add("Sync same size to", &to, false);
    let rule = sync::add(&from_source.id, "", &to_source.id, "").unwrap();
    let ran = rule_ran(&rule.id, None);
    assert_eq!(ran.last_copied, 1);
    // Older than the copy, as a file put back from a backup would be.
    dated(b"after!", long_ago - Duration::from_secs(60));
    sync::run(&rule.id).unwrap();
    let again = rule_ran(&rule.id, ran.last_run);
    assert_eq!((again.last_copied, again.last_error), (1, None));
    assert_eq!(std::fs::read(to.join("disk.img")).unwrap(), b"after!");
    sync::run(&rule.id).unwrap();
    assert_eq!(rule_ran(&rule.id, again.last_run).last_copied, 0);
}

#[test]
fn a_place_cannot_be_copied_into_itself() {
    let root = folder("self-copy");
    let source = add("Self copy", &root, false);
    assert!(sync::add(&source.id, "Photos", &source.id, "Photos/Backup").is_err());
    assert!(sync::add(&source.id, "Photos", &source.id, "Photos").is_err());
    assert!(sync::add(&source.id, "", &source.id, "Elsewhere").is_err());
    assert!(sync::add(&source.id, "../elsewhere", &source.id, "b").is_err());
    assert!(sync::add(&SourceId("nope".into()), "a", &source.id, "b").is_err());
    assert!(sync::run("sync_missing").is_err());
}

#[test]
fn the_list_of_places_remembers_settings_and_forgets_a_removed_place() {
    fixture();
    let sources = Sources::get().unwrap();
    let root = folder("settings");
    write(&root.join("x.txt"), &unique("settings"));
    let source = add("Settings", &root, false);
    assert_eq!(add("Again", &root, false).id, source.id);
    assert!(add("Again", &root, true).contents);
    sources.set_versions(&source.id, true).unwrap();
    sources.rename(&source.id, "Renamed").unwrap();
    sources
        .set_availability(&source.id, Availability::Degraded)
        .unwrap();
    let read = sources.source(&source.id).unwrap();
    assert!(read.versions && read.contents);
    assert_eq!(read.name, "Renamed");
    assert_eq!(read.availability, Availability::Degraded);
    assert!(sources
        .list()
        .unwrap()
        .iter()
        .any(|item| item.id == source.id));
    let other = add("Other", &folder("settings-other"), false);
    let rule = sync::Rule {
        id: "sync_settings".into(),
        from_source: source.id.0.clone(),
        from_path: "a".into(),
        to_source: other.id.0.clone(),
        to_path: "b".into(),
        created_at: 1,
        last_run: None,
        last_copied: 0,
        last_error: None,
    };
    sources.add_rule(&rule).unwrap();
    sources
        .set_rule_result("sync_settings", 3, Some("one failed"))
        .unwrap();
    let kept = sources.rule("sync_settings").unwrap().unwrap();
    assert_eq!(
        (kept.last_copied, kept.last_error.as_deref()),
        (3, Some("one failed"))
    );
    sources.remove(&source.id).unwrap();
    assert!(sources.source(&source.id).is_err());
    assert!(sources.rule("sync_settings").unwrap().is_none());
    assert!(!sources.dir().join(&source.id.0).exists());
    sources.remove_rule("sync_settings").unwrap();
    assert_eq!(
        sources
            .store(&other.id)
            .unwrap()
            .get("x.txt")
            .unwrap()
            .map(|r| r.path),
        None
    );
    assert_eq!(store::name_of("a/b"), "b");
}

#[test]
fn an_unplugged_drive_is_lost_and_nothing_lands_in_the_folder_it_left() {
    fixture();
    let sources = Sources::get().unwrap();
    let from = folder("unplugged-from");
    write(&from.join("a.txt"), &unique("a"));
    let from_source = add("Unplugged from", &from, false);
    let drive = folder("unplugged-drive");
    let there = sources
        .add(
            SourceKind::Volume,
            "Stick",
            Origin::Local {
                path: drive.clone(),
                volume: Some("another volume".into()),
            },
            false,
        )
        .unwrap();
    index(&from_source);
    let rule = sync::add(&from_source.id, "", &there.id, "").unwrap();
    let ran = rule_ran(&rule.id, None);
    assert_eq!(ran.last_error.as_deref(), Some("Stick isn't connected."));
    assert_eq!(std::fs::read_dir(&drive).unwrap().count(), 0);
    index(&there);
    assert_eq!(
        sources.source(&there.id).unwrap().availability,
        Availability::Lost
    );
}

#[test]
fn what_a_key_or_password_file_says_never_enters_the_index() {
    let root = folder("secret-text");
    write(&root.join("open.txt"), b"zebrafish in the open");
    write(&root.join("credentials.txt"), b"zebrafish kept too");
    write(&root.join(".ssh/config.txt"), b"zebrafish in a key folder");
    let source = add("Secret text", &root, true);
    index(&source);
    let mut found: Vec<String> = Sources::get()
        .unwrap()
        .content()
        .search("zebrafish", None, 10)
        .unwrap()
        .into_iter()
        .map(|hit| hit.path)
        .collect();
    found.sort();
    assert_eq!(found, vec!["credentials.txt", "open.txt"]);
}

#[test]
fn a_change_in_a_followed_folder_reaches_its_store() {
    let root = folder("followed");
    write(&root.join("first.txt"), &unique("first"));
    let source = add("Followed", &root, false);
    index(&source);
    let store = Sources::get().unwrap().store(&source.id).unwrap();
    write(&root.join("later.txt"), &unique("later"));
    settle(|| store.get("later.txt").unwrap().is_some());
    std::fs::remove_file(root.join("later.txt")).unwrap();
    settle(|| store.get("later.txt").unwrap().is_none());
    // A whole folder arrives as one change.
    let outside = folder("followed-outside");
    write(&outside.join("deep/inside.txt"), &unique("inside"));
    std::fs::rename(&outside, root.join("arrived")).unwrap();
    settle(|| store.get("arrived/deep/inside.txt").unwrap().is_some());
}
