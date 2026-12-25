use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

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

#[test]
fn an_unfinished_copy_is_cleared_with_its_read_only_folders() {
    let (_directory, root) = scratch();
    let part = root.join("part");
    write(&part.join("shut/a.txt"), b"a");
    set_mode(&part.join("shut/a.txt"), 0o444);
    set_mode(&part.join("shut"), 0o555);
    assert!(discard_tree(&part, WalkFor::Files).unwrap());
    assert!(!part.exists());
    assert!(discard_tree(&part, WalkFor::Files).unwrap());
}

#[test]
fn an_item_is_known_after_a_move_and_another_in_its_place_is_not_it() {
    let (_directory, root) = scratch();
    let folder = root.join("folder");
    write(&folder.join("a.txt"), b"a");
    let was = identity(&folder, WalkFor::Files).unwrap();
    fs::rename(&folder, root.join("moved")).unwrap();
    assert_eq!(was, identity(&root.join("moved"), WalkFor::Files).unwrap());
    fs::create_dir(&folder).unwrap();
    assert_ne!(was, identity(&folder, WalkFor::Files).unwrap());
}

#[cfg(target_os = "macos")]
#[test]
fn a_locked_file_copies_and_its_copy_can_be_renamed() {
    use super::super::place::clone_or_copy_new;
    let (_directory, root) = scratch();
    let from = root.join("locked.txt");
    write(&from, b"locked");
    let lock = |flags| {
        let text = std::ffi::CString::new(from.to_str().unwrap()).unwrap();
        // SAFETY: text is NUL-terminated and names a file this test made.
        assert_eq!(unsafe { libc::chflags(text.as_ptr(), flags) }, 0);
    };
    lock(libc::UF_IMMUTABLE);
    let dir = CheckedDir::open_for_files(&root, Access::Write).unwrap();
    let copied = clone_or_copy_new(&dir, OsStr::new("locked.txt"), &dir, OsStr::new("part"));
    let renamed = fs::rename(root.join("part"), root.join("copy.txt"));
    lock(0);
    copied.unwrap();
    renamed.unwrap();
    assert_eq!(fs::read(root.join("copy.txt")).unwrap(), b"locked");
}
