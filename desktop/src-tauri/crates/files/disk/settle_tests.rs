use std::{
    ffi::OsStr,
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

use super::super::walk::{copy_tree_resumable, CopyOutcome};
use super::*;

fn scratch() -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(directory.path()).unwrap();
    (directory, root)
}

fn write(path: &Path, body: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn go_on(from: &Path, dir: &Path, name: &str) -> CopyOutcome {
    copy_tree_resumable(
        from,
        dir,
        OsStr::new(name),
        WalkFor::Files,
        true,
        &mut |_, _| true,
    )
    .unwrap()
}

fn check(original: &Path, copy: &Path) -> io::Result<Checked> {
    check_copy(original, copy, WalkFor::Files, &mut || true)
}

#[test]
fn a_part_that_no_longer_matches_is_copied_again() {
    let (_directory, root) = scratch();
    let from = root.join("film.mov");
    write(&from, b"abcdefgh");
    write(&root.join("same"), b"abcd");
    write(&root.join("other"), b"WXYZ");
    write(&root.join("longer"), b"abcdefgh and more");
    for name in ["same", "other", "longer"] {
        let outcome = go_on(&from, &root, name);
        assert_eq!(outcome.bytes, 8, "{name}");
        assert_eq!(fs::read(root.join(name)).unwrap(), b"abcdefgh", "{name}");
        assert_eq!(
            fs::metadata(root.join(name)).unwrap().modified().unwrap(),
            fs::metadata(&from).unwrap().modified().unwrap()
        );
    }
}

#[test]
fn going_on_works_inside_read_only_folders_and_drops_what_is_gone() {
    let (_directory, root) = scratch();
    let from = root.join("Box");
    write(&from.join("shut/a.txt"), b"a");
    write(&from.join("b.txt"), b"b");
    set_mode(&from.join("shut/a.txt"), 0o444);
    set_mode(&from.join("shut"), 0o555);
    go_on(&from, &root, "part");

    set_mode(&from.join("shut"), 0o755);
    write(&from.join("shut/new.txt"), b"new");
    set_mode(&from.join("shut"), 0o555);
    fs::remove_file(from.join("b.txt")).unwrap();
    let outcome = go_on(&from, &root, "part");

    assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
    let part = root.join("part");
    assert_eq!(fs::read(part.join("shut/a.txt")).unwrap(), b"a");
    assert_eq!(fs::read(part.join("shut/new.txt")).unwrap(), b"new");
    assert!(!part.join("b.txt").exists());
    assert_eq!(
        fs::metadata(part.join("shut")).unwrap().mode() & 0o777,
        0o555
    );

    discard_tree(&part, WalkFor::Files).unwrap();
    assert!(!part.exists());
    discard_tree(&part, WalkFor::Files).unwrap();
    set_mode(&from.join("shut"), 0o755);
}

#[test]
fn a_stopped_copy_keeps_its_part_and_goes_on_from_it() {
    let (_directory, root) = scratch();
    let from = root.join("Trip");
    for n in 0..4 {
        write(&from.join(format!("{n}.txt")), b"day");
    }
    let mut asked = 0;
    let stopped = copy_tree_resumable(
        &from,
        &root,
        OsStr::new("part"),
        WalkFor::Files,
        true,
        &mut |_, _| {
            asked += 1;
            asked < 4
        },
    )
    .unwrap();
    assert!(stopped.cancelled);
    assert!(root.join("part").exists());
    go_on(&from, &root, "part");
    check(&from, &root.join("part")).unwrap();
}

#[test]
fn a_copy_missing_or_changing_anything_is_not_the_same() {
    let (_directory, root) = scratch();
    let from = root.join("from");
    write(&from.join("in/a.txt"), b"aaaa");
    std::os::unix::fs::symlink("in/a.txt", from.join("link")).unwrap();
    go_on(&from, &root, "copy");
    let copy = root.join("copy");
    check(&from, &copy).unwrap();

    write(&copy.join("in/a.txt"), b"aaab");
    assert!(check(&from, &copy).is_err());
    write(&copy.join("in/a.txt"), b"aaaa");
    check(&from, &copy).unwrap();

    fs::remove_file(copy.join("link")).unwrap();
    assert!(check(&from, &copy).is_err());
    std::os::unix::fs::symlink("elsewhere", copy.join("link")).unwrap();
    assert!(check(&from, &copy).is_err());
}

#[test]
fn only_what_was_checked_is_removed() {
    let (_directory, root) = scratch();
    let from = root.join("from");
    write(&from.join("old.txt"), b"old");
    write(&from.join("in/edited.txt"), b"before");
    write(&from.join("in/same.txt"), b"same");
    go_on(&from, &root, "copy");
    let checked = check(&from, &root.join("copy")).unwrap();

    write(&from.join("in/edited.txt"), b"after the check");
    write(&from.join("late.txt"), b"late");
    let done = remove_checked(&from, WalkFor::Files, &checked).unwrap();

    assert_eq!(done.removed, 2);
    let mut left: Vec<PathBuf> = done.left.into_iter().map(|(path, _)| path).collect();
    left.sort();
    assert_eq!(left, [from.join("in/edited.txt"), from.join("late.txt")]);
    assert_eq!(
        fs::read(from.join("in/edited.txt")).unwrap(),
        b"after the check"
    );
    assert!(!from.join("old.txt").exists() && !from.join("in/same.txt").exists());

    let whole = root.join("whole");
    write(&whole.join("a/b.txt"), b"b");
    go_on(&whole, &root, "whole copy");
    let checked = check(&whole, &root.join("whole copy")).unwrap();
    let done = remove_checked(&whole, WalkFor::Files, &checked).unwrap();
    assert!(done.left.is_empty() && !whole.exists());
}

#[test]
fn flushing_reaches_files_folders_and_links() {
    let (_directory, root) = scratch();
    write(&root.join("tree/in/a.txt"), b"a");
    set_mode(&root.join("tree/in/a.txt"), 0o444);
    std::os::unix::fs::symlink("nowhere", root.join("tree/link")).unwrap();
    for path in ["tree", "tree/in/a.txt", "tree/link"] {
        flush_tree(&root.join(path), WalkFor::Files, &mut || true).unwrap();
    }
    assert!(flush_tree(&root.join("tree"), WalkFor::Files, &mut || false).is_err());
}

#[test]
fn a_stamp_tells_an_edit_or_another_item_from_the_one_misty_left() {
    let (_directory, root) = scratch();
    let file = root.join("a.txt");
    write(&file, b"one");
    let now = |path: &Path, inside| stamp(path, WalkFor::Files, inside).unwrap();
    let left = now(&file, true);
    assert_eq!(left, now(&file, true));
    write(&file, b"edited");
    assert_ne!(left, now(&file, true));
    fs::remove_file(&file).unwrap();
    write(&file, b"one");
    assert_ne!(left, now(&file, true));

    let folder = root.join("folder");
    write(&folder.join("in/a.txt"), b"a");
    let (inside, only) = (now(&folder, true), now(&folder, false));
    write(&folder.join(".DS_Store"), b"finder");
    assert_eq!(inside, now(&folder, true));
    write(&folder.join("in/b.txt"), b"b");
    assert_ne!(inside, now(&folder, true));
    assert_eq!(only, now(&folder, false));

    let was = identity(&folder, WalkFor::Files).unwrap();
    fs::rename(&folder, root.join("moved")).unwrap();
    assert_eq!(was, identity(&root.join("moved"), WalkFor::Files).unwrap());
    fs::create_dir(&folder).unwrap();
    assert_ne!(was, identity(&folder, WalkFor::Files).unwrap());
}

#[cfg(target_os = "macos")]
#[test]
fn both_dates_and_hidden_survive_either_way_of_copying() {
    use std::os::macos::fs::MetadataExt as _;
    let (_directory, root) = scratch();
    let from = root.join("Old");
    let file = from.join("a.txt");
    write(&file, b"abcdef");
    let made = UNIX_EPOCH + Duration::from_secs(1_400_000_000);
    let changed = UNIX_EPOCH + Duration::from_secs(1_300_000_000);
    for path in [&file, &from] {
        fs::File::open(path)
            .unwrap()
            .set_times(sys::dates(Some(changed), Some(made)))
            .unwrap();
        let text = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
        // SAFETY: text is NUL-terminated and names a file this test made.
        assert_eq!(unsafe { libc::chflags(text.as_ptr(), libc::UF_HIDDEN) }, 0);
    }
    go_on(&from, &root, "cloned");
    write(&root.join("streamed/a.txt"), b"abc");
    go_on(&from, &root, "streamed");
    for copy in ["cloned", "streamed", "cloned/a.txt", "streamed/a.txt"] {
        let meta = fs::metadata(root.join(copy)).unwrap();
        assert_eq!(meta.modified().unwrap(), changed, "{copy}");
        assert_eq!(meta.created().unwrap(), made, "{copy}");
        assert_ne!(meta.st_flags() & libc::UF_HIDDEN, 0, "{copy}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_locked_file_copies_and_its_copy_can_be_renamed() {
    let (_directory, root) = scratch();
    let from = root.join("locked.txt");
    write(&from, b"locked");
    let lock = |flags| {
        let text = std::ffi::CString::new(from.to_str().unwrap()).unwrap();
        // SAFETY: text is NUL-terminated and names a file this test made.
        assert_eq!(unsafe { libc::chflags(text.as_ptr(), flags) }, 0);
    };
    lock(libc::UF_IMMUTABLE);
    go_on(&from, &root, "part");
    let renamed = fs::rename(root.join("part"), root.join("copy.txt"));
    lock(0);
    renamed.unwrap();
    assert_eq!(fs::read(root.join("copy.txt")).unwrap(), b"locked");
}
