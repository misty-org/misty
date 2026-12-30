use std::{cell::Cell, collections::BTreeSet, fs, path::Path, path::PathBuf};

use super::super::catalog::{self, Catalog};
use super::super::query::{self, Narrow};
use super::*;

struct Home {
    _dir: tempfile::TempDir,
    home: PathBuf,
    catalog: Catalog,
}

fn home() -> Home {
    let dir = tempfile::Builder::new()
        .prefix("misty-scan-")
        .tempdir()
        .unwrap();
    let base = fs::canonicalize(dir.path()).unwrap();
    let home = base.join("home");
    fs::create_dir_all(&home).unwrap();
    let catalog = catalog::open(&base.join("files-index")).unwrap();
    Home {
        _dir: dir,
        home,
        catalog,
    }
}

fn put(path: &Path, body: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn yes() -> bool {
    true
}

fn names(catalog: &Catalog, text: &str) -> Vec<String> {
    catalog.reader.reload().unwrap();
    let hits = match query::matches(
        &catalog.reader,
        &catalog.fields,
        text,
        None,
        &Narrow::default(),
        50,
        &yes,
    )
    .unwrap()
    {
        Ok(hits) => hits,
        Err(_) => panic!("superseded"),
    };
    hits.into_iter().map(|hit| hit.name).collect()
}

fn full_scan(home: &mut Home, after: Option<&str>, parts: &mut Vec<String>) -> Changes {
    let publish = || {};
    let mut done = |_: &Catalog, part: &str| {
        parts.push(part.to_owned());
        Ok(())
    };
    scan(
        &mut home.catalog,
        &home.home,
        after,
        &yes,
        &publish,
        &mut done,
    )
    .unwrap()
}

fn count(home: &Home) -> u64 {
    catalog::count_below(&home.catalog.manifest, &home.home.to_string_lossy()).unwrap()
}

#[test]
fn a_walk_indexes_the_home_folder_and_skips_generated_folders() {
    let mut home = home();
    put(&home.home.join("Documents/invoice march.pdf"), b"abc");
    put(&home.home.join("Documents/notes/plan.md"), b"x");
    put(
        &home.home.join("code/app/node_modules/left-pad/index.js"),
        b"x",
    );
    put(&home.home.join("code/app/main.rs"), b"x");
    put(&home.home.join("top.txt"), b"x");
    put(&home.home.join(".cargo/registry/x.rs"), b"x");

    let mut parts = Vec::new();
    let changes = full_scan(&mut home, None, &mut parts);
    assert_eq!(parts, vec!["Documents".to_owned(), "code".to_owned()]);
    assert!(changes.any());
    assert_eq!(changes.removed, 0);
    assert_eq!(changes.added, count(&home));
    assert_eq!(changes.added, 8);

    assert_eq!(names(&home.catalog, "invoice"), vec!["invoice march.pdf"]);
    assert_eq!(names(&home.catalog, "plan"), vec!["plan.md"]);
    assert!(names(&home.catalog, "left-pad").is_empty());
    assert!(names(&home.catalog, "registry").is_empty());

    let again = full_scan(&mut home, None, &mut Vec::new());
    assert!(!again.any());
    assert_eq!(again.unchanged, 8);
}

#[test]
fn a_second_walk_drops_what_went_and_takes_what_changed() {
    let mut home = home();
    put(&home.home.join("Documents/a.txt"), b"one");
    put(&home.home.join("Documents/b.txt"), b"two");
    put(&home.home.join("loose.txt"), b"x");
    full_scan(&mut home, None, &mut Vec::new());

    fs::remove_file(home.home.join("Documents/b.txt")).unwrap();
    fs::remove_file(home.home.join("loose.txt")).unwrap();
    put(&home.home.join("Documents/a.txt"), b"a longer body");
    let changes = full_scan(&mut home, None, &mut Vec::new());
    assert_eq!(changes.removed, 2);
    assert_eq!(changes.updated, 2);
    assert_eq!(changes.added, 0);
    assert!(names(&home.catalog, "loose").is_empty());
    assert_eq!(count(&home), 2);
}

#[test]
fn a_walk_resumed_after_a_folder_keeps_what_it_skipped() {
    let mut home = home();
    put(&home.home.join("Alpha/one.txt"), b"x");
    put(&home.home.join("Beta/two.txt"), b"x");
    full_scan(&mut home, None, &mut Vec::new());

    fs::remove_file(home.home.join("Alpha/one.txt")).unwrap();
    put(&home.home.join("Beta/three.txt"), b"x");
    let mut parts = Vec::new();
    let changes = full_scan(&mut home, Some("Alpha"), &mut parts);
    assert_eq!(parts, vec!["Beta".to_owned()]);
    assert_eq!(changes.removed, 0);
    assert_eq!(changes.added, 1);
    assert_eq!(names(&home.catalog, "one"), vec!["one.txt"]);
    assert_eq!(names(&home.catalog, "three"), vec!["three.txt"]);
}

#[test]
fn a_walk_stops_when_told_to() {
    let mut home = home();
    put(&home.home.join("Documents/a.txt"), b"x");
    let publish = || {};
    let mut done = |_: &Catalog, _: &str| Ok(());
    let error = scan(
        &mut home.catalog,
        &home.home,
        None,
        &|| false,
        &publish,
        &mut done,
    )
    .unwrap_err();
    assert_eq!(error, STOPPED);

    let calls = Cell::new(0);
    let later = || {
        calls.set(calls.get() + 1);
        calls.get() < 2
    };
    let error = scan(
        &mut home.catalog,
        &home.home,
        None,
        &later,
        &publish,
        &mut done,
    )
    .unwrap_err();
    assert_eq!(error, STOPPED);
}

#[test]
fn a_part_that_fails_to_save_fails_the_walk() {
    let mut home = home();
    put(&home.home.join("Documents/a.txt"), b"x");
    let publish = || {};
    let mut done = |_: &Catalog, _: &str| Err("full".to_owned());
    let error = scan(
        &mut home.catalog,
        &home.home,
        None,
        &yes,
        &publish,
        &mut done,
    )
    .unwrap_err();
    assert_eq!(error, "full");
}

fn changes_of(home: &mut Home, changed: &[&str], rescan: &[&str]) -> Changes {
    let changed: BTreeSet<PathBuf> = changed.iter().map(|path| home.home.join(path)).collect();
    let rescan: BTreeSet<PathBuf> = rescan.iter().map(|path| home.home.join(path)).collect();
    let published = Cell::new(0);
    let publish = || published.set(published.get() + 1);
    let changes = apply(
        &mut home.catalog,
        &home.home,
        &changed,
        &rescan,
        &yes,
        &publish,
    )
    .unwrap();
    assert_eq!(published.get() > 0, changes.any());
    changes
}

#[test]
fn events_add_change_and_remove_single_paths() {
    let mut home = home();
    put(&home.home.join("Documents/a.txt"), b"x");
    full_scan(&mut home, None, &mut Vec::new());

    put(&home.home.join("Documents/new report.txt"), b"x");
    put(&home.home.join("Documents/Fresh/inside/deep.txt"), b"x");
    let changes = changes_of(
        &mut home,
        &["Documents/new report.txt", "Documents/Fresh"],
        &[],
    );
    assert_eq!(changes.added, 4);
    assert_eq!(names(&home.catalog, "deep"), vec!["deep.txt"]);

    fs::remove_dir_all(home.home.join("Documents/Fresh")).unwrap();
    let changes = changes_of(&mut home, &["Documents/Fresh"], &[]);
    assert_eq!(changes.removed, 3);
    assert!(names(&home.catalog, "deep").is_empty());

    put(&home.home.join("Documents/a.txt"), b"longer now");
    let changes = changes_of(&mut home, &["Documents/a.txt"], &[]);
    assert_eq!(changes.updated, 1);

    let changes = changes_of(
        &mut home,
        &[
            "Documents/a.txt",
            "code/node_modules/x.js",
            "Missing/gone.txt",
        ],
        &[],
    );
    assert!(!changes.any());
    assert_eq!(changes.unchanged, 1);
}

#[cfg(unix)]
#[test]
fn a_path_that_became_a_link_leaves_the_index() {
    let mut home = home();
    put(&home.home.join("Documents/a.txt"), b"x");
    full_scan(&mut home, None, &mut Vec::new());
    fs::remove_file(home.home.join("Documents/a.txt")).unwrap();
    std::os::unix::fs::symlink(
        home.home.join("Documents"),
        home.home.join("Documents/a.txt"),
    )
    .unwrap();
    let changes = changes_of(&mut home, &["Documents/a.txt"], &[]);
    assert_eq!(changes.removed, 1);
}

#[test]
fn a_rescan_walks_a_folder_again_and_drops_what_left() {
    let mut home = home();
    put(&home.home.join("Documents/one.txt"), b"x");
    put(&home.home.join("Documents/sub/two.txt"), b"x");
    full_scan(&mut home, None, &mut Vec::new());

    fs::remove_dir_all(home.home.join("Documents/sub")).unwrap();
    put(&home.home.join("Documents/three.txt"), b"x");
    let changes = changes_of(&mut home, &[], &["Documents"]);
    assert_eq!(changes.added, 1);
    assert_eq!(changes.removed, 2);
    assert_eq!(names(&home.catalog, "three"), vec!["three.txt"]);

    fs::remove_dir_all(home.home.join("Documents")).unwrap();
    let changes = changes_of(&mut home, &[], &["Documents", "code/target"]);
    assert_eq!(changes.removed, 3);
    assert_eq!(count(&home), 0);
}

#[test]
fn applying_stops_when_told_to() {
    let mut home = home();
    put(&home.home.join("Documents/a.txt"), b"x");
    let changed: BTreeSet<PathBuf> = [home.home.join("Documents/a.txt")].into();
    let publish = || {};
    let error = apply(
        &mut home.catalog,
        &home.home,
        &changed,
        &BTreeSet::new(),
        &|| false,
        &publish,
    )
    .unwrap_err();
    assert_eq!(error, STOPPED);
}

#[test]
fn a_walk_saves_its_place_inside_a_folder_and_picks_up_there() {
    let mut home = home();
    put(&home.home.join("Alpha/a/one.txt"), b"x");
    put(&home.home.join("Alpha/b/two.txt"), b"x");
    put(&home.home.join("Beta/three.txt"), b"x");
    let mut parts = Vec::new();
    let mut done = |_: &Catalog, part: &str| {
        parts.push(part.to_owned());
        Ok(())
    };
    scan_saving(
        &mut home.catalog,
        &home.home,
        None,
        &yes,
        &|| {},
        &mut done,
        Duration::ZERO,
    )
    .unwrap();
    assert_eq!(parts, vec!["Alpha/a", "Alpha/b", "Alpha", "Beta"]);

    fs::remove_file(home.home.join("Alpha/a/one.txt")).unwrap();
    fs::remove_file(home.home.join("Alpha/b/two.txt")).unwrap();
    let mut parts = Vec::new();
    let changes = full_scan(&mut home, Some("Alpha/a"), &mut parts);
    assert_eq!(parts, vec!["Alpha", "Beta"]);
    assert_eq!(changes.removed, 1);
    assert_eq!(names(&home.catalog, "one"), vec!["one.txt"]);
    assert!(names(&home.catalog, "two").is_empty());
}

#[test]
fn a_resumed_walk_still_drops_a_folder_that_went() {
    let mut home = home();
    put(&home.home.join("Alpha/deep/one.txt"), b"x");
    put(&home.home.join("Beta/two.txt"), b"x");
    full_scan(&mut home, None, &mut Vec::new());

    fs::remove_dir_all(home.home.join("Alpha")).unwrap();
    let changes = full_scan(&mut home, Some("Alpha"), &mut Vec::new());
    assert_eq!(changes.removed, 3);
    assert_eq!(count(&home), 2);
}

#[test]
fn folders_below_the_last_part_are_walked_too() {
    let mut home = home();
    put(&home.home.join("a/b/c/d/e/f/deep.txt"), b"x");
    full_scan(&mut home, None, &mut Vec::new());
    assert_eq!(names(&home.catalog, "deep"), vec!["deep.txt"]);

    fs::remove_file(home.home.join("a/b/c/d/e/f/deep.txt")).unwrap();
    let changes = full_scan(&mut home, None, &mut Vec::new());
    assert_eq!(changes.removed, 1);
}

#[test]
fn what_was_indexed_in_a_cache_before_is_dropped() {
    let mut home = home();
    put(&home.home.join("go/src/main.go"), b"x");
    full_scan(&mut home, None, &mut Vec::new());
    let old = home.home.join("go/pkg/mod/left.go");
    let doc = catalog::doc_at(&old, true, false, 1, None).unwrap();
    let publish = || {};
    let mut sink = Sink::new(&mut home.catalog, &publish);
    sink.accept(doc).unwrap();
    sink.finish().unwrap();
    assert_eq!(names(&home.catalog, "left"), vec!["left.go"]);

    let changes = forget_generated(&mut home.catalog, &home.home, &publish).unwrap();
    assert_eq!(changes.removed, 1);
    assert!(names(&home.catalog, "left").is_empty());
    assert_eq!(names(&home.catalog, "main"), vec!["main.go"]);
}
