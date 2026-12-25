use std::{
    ffi::OsStr,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use super::checked::{CheckedDir, Gate, Verdict};
use super::place::{clone_or_copy_new, keep_both_names, rename_keep_both, rename_new};
use super::walk::{copy_tree_checked, WalkFor};
use super::{normalize_asked, sys};
use crate::Access;

fn scratch() -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(directory.path()).unwrap();
    (directory, root)
}

fn home() -> PathBuf {
    dirs::home_dir().expect("a home folder")
}

#[test]
fn dot_dot_and_relative_paths_are_refused() {
    let (_directory, root) = scratch();
    fs::create_dir_all(root.join("a")).unwrap();
    assert!(normalize_asked(&root.join("a/../a")).is_err());
    assert!(normalize_asked(Path::new("relative/folder")).is_err());
    assert_eq!(normalize_asked(&root.join("./a")).unwrap(), root.join("a"));
    assert!(CheckedDir::open(&root.join("a/../a"), Access::Read).is_err());
}

#[cfg(unix)]
#[test]
fn links_are_never_followed_from_a_handle() {
    let (_directory, root) = scratch();
    fs::create_dir_all(root.join("real")).unwrap();
    fs::write(root.join("real/file.txt"), b"x").unwrap();
    std::os::unix::fs::symlink(root.join("real"), root.join("link")).unwrap();
    std::os::unix::fs::symlink(root.join("real/file.txt"), root.join("file-link")).unwrap();
    let dir = CheckedDir::open(&root, Access::Write).unwrap();
    assert_eq!(
        dir.child(OsStr::new("link"), Access::Read)
            .unwrap_err()
            .kind(),
        ErrorKind::PermissionDenied
    );
    assert!(dir.open_file(OsStr::new("file-link")).is_err());
    assert!(dir.child(OsStr::new(".."), Access::Read).is_err());
    assert!(dir.open_file(OsStr::new("real/file.txt")).is_err());
    assert!(sys::Dir::open_real(&root.join("link")).is_err());
}

#[cfg(unix)]
#[test]
fn a_folder_swapped_for_a_link_keeps_its_handle_on_the_real_folder() {
    let (_directory, root) = scratch();
    fs::create_dir_all(root.join("a")).unwrap();
    fs::create_dir_all(root.join("outside")).unwrap();
    let dir = CheckedDir::open(&root.join("a"), Access::Write).unwrap();
    fs::rename(root.join("a"), root.join("b")).unwrap();
    std::os::unix::fs::symlink(root.join("outside"), root.join("a")).unwrap();
    dir.create_file(OsStr::new("note.txt")).unwrap();
    assert!(root.join("b/note.txt").exists());
    assert!(!root.join("outside/note.txt").exists());
}

#[test]
fn rename_new_never_replaces() {
    let (_directory, root) = scratch();
    fs::write(root.join("a.txt"), b"a").unwrap();
    fs::write(root.join("b.txt"), b"b").unwrap();
    let dir = CheckedDir::open(&root, Access::Write).unwrap();
    let error = rename_new(&dir, OsStr::new("a.txt"), &dir, OsStr::new("b.txt")).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::AlreadyExists);
    assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"a");
    assert_eq!(fs::read(root.join("b.txt")).unwrap(), b"b");
    let used = rename_keep_both(&dir, OsStr::new("a.txt"), &dir, OsStr::new("b.txt")).unwrap();
    assert_eq!(used, OsStr::new("b 2.txt"));
    assert_eq!(fs::read(root.join("b 2.txt")).unwrap(), b"a");
    let copied = clone_or_copy_new(&dir, OsStr::new("b.txt"), &dir, OsStr::new("b 2.txt"));
    assert_eq!(copied.unwrap_err().kind(), ErrorKind::AlreadyExists);
    assert_eq!(
        clone_or_copy_new(&dir, OsStr::new("b.txt"), &dir, OsStr::new("c.txt")).unwrap(),
        1
    );
    assert_eq!(fs::read(root.join("c.txt")).unwrap(), b"b");
}

#[test]
fn keep_both_numbers_names_as_finder_does() {
    let first = |name: &str| keep_both_names(name).next().unwrap();
    assert_eq!(first("photo.jpg"), "photo 2.jpg");
    assert_eq!(first("notes 2.txt"), "notes 3.txt");
    assert_eq!(first("archive"), "archive 2");
    assert_eq!(first("Report 10.pdf"), "Report 11.pdf");
    assert_eq!(first("Take 1.mov"), "Take 1 2.mov");
    assert_eq!(
        keep_both_names("photo.jpg").take(3).collect::<Vec<_>>(),
        ["photo 2.jpg", "photo 3.jpg", "photo 4.jpg"]
    );
}

#[test]
fn copying_a_tree_leaves_secrets_behind() {
    let (_directory, root) = scratch();
    let project = root.join("project");
    fs::create_dir_all(project.join(".ssh")).unwrap();
    fs::create_dir_all(project.join("app")).unwrap();
    fs::write(project.join(".ssh/id_ed25519"), b"key").unwrap();
    fs::write(project.join("app/.env"), b"TOKEN=1").unwrap();
    fs::write(project.join("app/main.rs"), b"fn main() {}").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("main.rs", project.join("app/inside")).unwrap();
        std::os::unix::fs::symlink("/etc/hosts", project.join("app/outside")).unwrap();
        std::os::unix::fs::symlink("../../escape", project.join("app/escape")).unwrap();
    }
    let skipped = copy_tree_checked(&project, &root, OsStr::new("copy"), WalkFor::Person).unwrap();
    let copy = root.join("copy");
    assert!(copy.join("app/main.rs").exists());
    assert!(!copy.join(".ssh").exists());
    assert!(!copy.join("app/.env").exists());
    assert!(skipped.iter().any(|(path, _)| path.ends_with(".ssh")));
    #[cfg(unix)]
    {
        assert!(fs::symlink_metadata(copy.join("app/inside")).is_ok());
        assert!(fs::symlink_metadata(copy.join("app/outside")).is_err());
        assert!(fs::symlink_metadata(copy.join("app/escape")).is_err());
    }

    let agent = copy_tree_checked(&project, &root, OsStr::new("agent-copy"), WalkFor::Agent);
    let skipped = agent.unwrap();
    assert!(root.join("agent-copy/app/main.rs").exists());
    assert!(!root.join("agent-copy/.ssh/id_ed25519").exists());
    assert!(!root.join("agent-copy/app/.env").exists());
    assert!(!skipped.is_empty());
}

#[test]
fn copying_a_tree_leaves_keychains_behind() {
    let library = home().join("Library");
    fs::create_dir_all(library.join("Keychains")).unwrap();
    fs::write(library.join("Keychains/login.keychain-db"), b"keys").unwrap();
    fs::write(library.join("notes.txt"), b"notes").unwrap();
    let (_directory, root) = scratch();
    let skipped = copy_tree_checked(&library, &root, OsStr::new("Library"), WalkFor::Person);
    if cfg!(target_os = "macos") {
        let skipped = skipped.unwrap();
        assert!(root.join("Library/notes.txt").exists());
        assert!(!root.join("Library/Keychains").exists());
        assert!(skipped.iter().any(|(path, _)| path.ends_with("Keychains")));
    }
}

/// Only asks the gate. Nothing in a closed place is made, changed or removed here.
#[test]
fn closed_places_stay_closed_to_the_person_s_own_files() {
    let misty = crate::paths::misty_root_dir().expect("misty root");
    for access in [Access::Read, Access::Write] {
        for path in [misty.clone(), misty.join("misty.conf")] {
            assert_ne!(Gate::Files.verdict(&path, access), Verdict::Open);
        }
        if cfg!(target_os = "macos") {
            let keychain = home().join("Library/Keychains/login.keychain-db");
            assert_ne!(Gate::Files.verdict(&keychain, access), Verdict::Open);
        }
    }
}

#[test]
fn the_person_s_own_files_open_only_where_the_policy_does() {
    let (_directory, root) = scratch();
    assert!(CheckedDir::open_for_files(&root, Access::Write).is_ok());
    let outside = if cfg!(windows) {
        Path::new(r"C:\misty-outside-test\photo.jpg")
    } else {
        Path::new("/misty-outside-test/photo.jpg")
    };
    assert_ne!(Gate::Files.verdict(outside, Access::Read), Verdict::Open);
    #[cfg(unix)]
    assert!(CheckedDir::open_for_files(Path::new("/usr"), Access::Read).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn a_copy_of_the_person_s_own_file_keeps_dates_modes_and_extended_attributes() {
    use std::os::unix::{ffi::OsStrExt, fs::PermissionsExt};
    use std::time::{Duration, SystemTime};

    const NAME: &std::ffi::CStr = c"com.misty.test";

    fn c(path: &Path) -> std::ffi::CString {
        std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap()
    }
    fn mark(path: &Path) {
        // SAFETY: the path and name are NUL-terminated and the value is two bytes long.
        let set = unsafe {
            libc::setxattr(
                c(path).as_ptr(),
                NAME.as_ptr(),
                b"ok".as_ptr().cast(),
                2,
                0,
                0,
            )
        };
        assert_eq!(set, 0);
    }
    fn marked(path: &Path) -> bool {
        let mut value = [0u8; 8];
        // SAFETY: the path and name are NUL-terminated and `value` is writable for its length.
        let read = unsafe {
            libc::getxattr(
                c(path).as_ptr(),
                NAME.as_ptr(),
                value.as_mut_ptr().cast(),
                value.len(),
                0,
                0,
            )
        };
        read == 2 && value.starts_with(b"ok")
    }

    let (_directory, root) = scratch();
    let file = root.join("run.sh");
    fs::write(&file, b"echo").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o750)).unwrap();
    mark(&file);
    let then = SystemTime::now() - Duration::from_secs(86_400);
    let opened = fs::File::options().write(true).open(&file).unwrap();
    opened.set_modified(then).unwrap();
    drop(opened);
    let then = fs::metadata(&file).unwrap().modified().unwrap();

    let dir = CheckedDir::open_for_files(&root, Access::Write).unwrap();
    clone_or_copy_new(&dir, OsStr::new("run.sh"), &dir, OsStr::new("copy.sh")).unwrap();

    let copied = root.join("copy.sh");
    let meta = fs::metadata(&copied).unwrap();
    assert!(marked(&copied));
    assert_eq!(meta.permissions().mode() & 0o777, 0o750);
    assert_eq!(meta.modified().unwrap(), then);
}
