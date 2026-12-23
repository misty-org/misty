use std::fs;

use super::*;

fn scratch() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("misty-search-folder-")
        .tempdir()
        .unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

fn put(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"x").unwrap();
}

fn search(root: &Path, text: &str, limits: &Limits) -> FolderFound {
    find(
        root,
        text,
        &Narrow::default(),
        &ScanFilter::new(Path::new("/nobody")),
        limits,
        &Stop::default(),
    )
    .unwrap()
}

fn names(found: &FolderFound) -> Vec<&str> {
    found
        .entries
        .iter()
        .map(|entry| entry.name.as_str())
        .collect()
}

#[test]
fn it_finds_names_in_the_folder_and_under_it() {
    let (_dir, root) = scratch();
    put(&root.join("deep/er/plan.txt"));
    put(&root.join("plan.txt"));
    put(&root.join("other.txt"));
    put(&root.join(".hidden/plan.txt"));
    let found = search(&root, " Plan ", &LIMITS);
    let paths: Vec<&str> = found
        .entries
        .iter()
        .map(|entry| entry.path.as_str())
        .collect();
    assert_eq!(
        paths,
        [
            root.join("plan.txt").to_str().unwrap(),
            root.join("deep/er/plan.txt").to_str().unwrap()
        ],
        "the nearest comes first, and hidden folders stay closed"
    );
    assert_eq!(found.stopped, None);
    assert!(search(&root, "  ", &LIMITS).entries.is_empty());
}

#[test]
fn it_says_which_limit_ended_it() {
    let (_dir, root) = scratch();
    for number in 0..6 {
        put(&root.join(format!("note {number}.txt")));
    }
    let few = |items, found, time| Limits { items, found, time };
    let long = Duration::from_secs(60);
    let cut = search(&root, "note", &few(3, 10, long));
    assert_eq!((names(&cut).len(), cut.stopped), (3, Some(Limit::Items)));
    let many = search(&root, "note", &few(100, 2, long));
    assert_eq!((names(&many).len(), many.stopped), (2, Some(Limit::Found)));
    let late = search(&root, "note", &few(100, 10, Duration::ZERO));
    assert_eq!((names(&late).len(), late.stopped), (0, Some(Limit::Time)));
    let whole = search(&root, "note", &few(6, 6, long));
    assert_eq!((names(&whole).len(), whole.stopped), (6, None));
}

#[test]
fn it_stops_when_asked() {
    let (_dir, root) = scratch();
    put(&root.join("plan.txt"));
    let op = progress::Op::detached("window", "search");
    let stop = op.stop();
    stop.stop();
    let ended = find(
        &root,
        "plan",
        &Narrow::default(),
        &ScanFilter::new(Path::new("/nobody")),
        &LIMITS,
        &stop,
    );
    assert_eq!(ended.unwrap_err(), SUPERSEDED);
}

#[test]
fn it_narrows_what_it_finds() {
    let (_dir, root) = scratch();
    fs::create_dir_all(root.join("plans")).unwrap();
    put(&root.join("plans.txt"));
    let narrow = Narrow {
        folders: Some(true),
        ..Narrow::default()
    };
    let found = find(
        &root,
        "plans",
        &narrow,
        &ScanFilter::new(Path::new("/nobody")),
        &LIMITS,
        &Stop::default(),
    )
    .unwrap();
    assert_eq!(names(&found), ["plans"]);
}

#[cfg(unix)]
#[test]
fn it_never_follows_a_link() {
    let (_dir, root) = scratch();
    put(&root.join("outside/plan.txt"));
    fs::create_dir_all(root.join("open")).unwrap();
    std::os::unix::fs::symlink(root.join("outside"), root.join("open/way out")).unwrap();
    std::os::unix::fs::symlink(root.join("open"), root.join("open/loop")).unwrap();
    assert!(search(&root.join("open"), "plan", &LIMITS)
        .entries
        .is_empty());
    assert_eq!(
        names(&search(&root.join("open"), "way out", &LIMITS)),
        ["way out"],
        "the link itself is an item of the folder"
    );
}

#[test]
fn the_index_covers_the_home_folder_but_not_what_it_walks_past() {
    let home = Path::new("/Users/example");
    assert!(covered(home, home));
    assert!(covered(&home.join("Projects/app"), home));
    assert!(!covered(&home.join("Projects/app/node_modules"), home));
    assert!(!covered(Path::new("/Volumes/Backup"), home));
}
