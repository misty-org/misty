use std::{
    ffi::OsStr,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use super::checked::{CheckedDir, Gate, Verdict};
use super::place::{clone_or_copy_new, keep_both_names, rename_keep_both, rename_new};
use super::walk::{copy_tree_checked, remove_tree_checked, tree_size_checked, WalkFor};
use super::{
    allow_files, check_agent, check_disk, check_files, check_files_link, files_allowed, files_turn,
    fs_disk, fs_files, normalize_asked, revoke_files, sys, DiskFolder,
};
use crate::files::Access;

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
    let outcome = copy_tree_checked(
        &project,
        &root,
        OsStr::new("copy"),
        WalkFor::Person,
        &mut |_, _| true,
    )
    .unwrap();
    let copy = root.join("copy");
    assert!(copy.join("app/main.rs").exists());
    assert!(!copy.join(".ssh").exists());
    assert!(!copy.join("app/.env").exists());
    assert!(outcome
        .skipped
        .iter()
        .any(|(path, _)| path.ends_with(".ssh")));
    #[cfg(unix)]
    {
        assert!(fs::symlink_metadata(copy.join("app/inside")).is_ok());
        assert!(fs::symlink_metadata(copy.join("app/outside")).is_err());
        assert!(fs::symlink_metadata(copy.join("app/escape")).is_err());
    }

    let agent = copy_tree_checked(
        &project,
        &root,
        OsStr::new("agent-copy"),
        WalkFor::Agent,
        &mut |_, _| true,
    );
    let agent = agent.unwrap();
    assert!(root.join("agent-copy/app/main.rs").exists());
    assert!(!root.join("agent-copy/.ssh/id_ed25519").exists());
    assert!(!root.join("agent-copy/app/.env").exists());
    assert!(!agent.skipped.is_empty());
}

#[test]
fn copying_a_tree_leaves_keychains_behind() {
    let library = home().join("Library");
    fs::create_dir_all(library.join("Keychains")).unwrap();
    fs::write(library.join("Keychains/login.keychain-db"), b"keys").unwrap();
    fs::write(library.join("notes.txt"), b"notes").unwrap();
    let (_directory, root) = scratch();
    let outcome = copy_tree_checked(
        &library,
        &root,
        OsStr::new("Library"),
        WalkFor::Person,
        &mut |_, _| true,
    );
    if cfg!(target_os = "macos") {
        let outcome = outcome.unwrap();
        assert!(root.join("Library/notes.txt").exists());
        assert!(!root.join("Library/Keychains").exists());
        assert!(outcome
            .skipped
            .iter()
            .any(|(path, _)| path.ends_with("Keychains")));
    }
}

#[test]
fn removing_a_tree_that_holds_a_closed_place_is_refused() {
    let library = home().join("Library");
    fs::create_dir_all(library.join("Keychains")).unwrap();
    fs::write(library.join("Keychains/login.keychain-db"), b"keys").unwrap();
    if cfg!(target_os = "macos") {
        let error = remove_tree_checked(&library, WalkFor::Person, &mut |_| true).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::PermissionDenied);
        assert!(library.join("Keychains/login.keychain-db").exists());
    }
    let misty = crate::files::paths::misty_root_dir().expect("misty root");
    fs::create_dir_all(&misty).unwrap();
    assert!(remove_tree_checked(&home(), WalkFor::Person, &mut |_| true).is_err());
    assert!(misty.exists());
}

#[test]
fn removing_and_sizing_a_plain_tree_works() {
    let (_directory, root) = scratch();
    let tree = root.join("tree");
    fs::create_dir_all(tree.join("a/b")).unwrap();
    fs::write(tree.join("a/one"), b"12345").unwrap();
    fs::write(tree.join("a/b/two"), b"123").unwrap();
    let (bytes, items) = tree_size_checked(&tree, WalkFor::Person, &|| false).unwrap();
    assert_eq!(bytes, 8);
    assert_eq!(items, 5);
    let mut removed = 0;
    remove_tree_checked(&tree, WalkFor::Person, &mut |_| {
        removed += 1;
        true
    })
    .unwrap();
    assert!(!tree.exists());
    assert_eq!(removed, 5);
}

/// Holds Files' access on, and turns it off again however the test ends.
struct Allowed(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

impl Allowed {
    fn on() -> Self {
        let turn = files_turn();
        allow_files();
        Self(turn)
    }
}

impl Drop for Allowed {
    fn drop(&mut self) {
        revoke_files();
    }
}

fn outside() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\misty-outside-test\photo.jpg")
    } else {
        PathBuf::from("/misty-outside-test/photo.jpg")
    }
}

#[test]
fn files_open_the_disk_only_while_the_person_allows_it() {
    let allowed = Allowed::on();
    let outside = outside();
    assert!(files_allowed());
    assert_eq!(Gate::Files.verdict(&outside, Access::Write), Verdict::Open);
    #[cfg(unix)]
    {
        assert!(check_files(Path::new("/usr/bin"), Access::Read).is_ok());
        assert!(check_files_link(Path::new("/usr/bin"), Access::Read).is_ok());
        assert!(CheckedDir::open_for_files(Path::new("/usr"), Access::Read).is_ok());
        assert!(fs_files::is_dir("/usr/bin"));
        let usr = DiskFolder::open(Path::new("/usr")).unwrap();
        assert!(usr.allows("bin", Access::Read));
    }

    revoke_files();
    assert!(!files_allowed());
    assert_ne!(Gate::Files.verdict(&outside, Access::Read), Verdict::Open);
    #[cfg(unix)]
    {
        assert!(check_files(Path::new("/usr/bin"), Access::Read).is_err());
        assert!(check_files_link(Path::new("/usr/bin"), Access::Read).is_err());
        assert!(CheckedDir::open_for_files(Path::new("/usr"), Access::Read).is_err());
        assert!(!fs_files::is_dir("/usr/bin"));
        let usr = DiskFolder::open(Path::new("/usr")).unwrap();
        assert!(!usr.allows("bin", Access::Read));
    }
    drop(allowed);
}

#[test]
fn files_reach_what_the_policy_opens_with_the_switch_off() {
    let _turn = files_turn();
    revoke_files();
    let (_directory, root) = scratch();
    fs::write(root.join("a.txt"), b"a").unwrap();
    assert!(CheckedDir::open_for_files(&root, Access::Write).is_ok());
    assert!(fs_files::exists(root.join("a.txt")));
}

#[test]
fn letting_files_in_changes_nothing_for_projects_agents_or_the_app() {
    let turn = files_turn();
    revoke_files();
    let (_directory, root) = scratch();
    let misty = crate::files::paths::misty_root_dir().expect("misty root");
    let mut places = vec![
        outside(),
        root.join("notes.txt"),
        root.join(".env"),
        root.join(".ssh/id_ed25519"),
        home().join("Documents/letter.txt"),
        home().join(".ssh/id_ed25519"),
        home().join("Library/Keychains/login.keychain-db"),
        misty.join("misty.conf"),
    ];
    if cfg!(unix) {
        places.push(PathBuf::from("/usr/bin/true"));
        places.push(PathBuf::from("/etc/hosts"));
    }
    let seen = || {
        let mut seen = Vec::new();
        for place in &places {
            for access in [Access::Read, Access::Write] {
                for gate in [Gate::Person, Gate::Agent, Gate::App] {
                    seen.push(format!(
                        "{} {access:?} {gate:?} {:?} {}",
                        place.display(),
                        gate.verdict(place, access),
                        gate.skips_secret(place.file_name().unwrap()),
                    ));
                }
                seen.push(format!(
                    "{} {access:?} {:?} {:?} {:?}",
                    place.display(),
                    check_disk(place, access).map_err(|error| error.to_string()),
                    check_agent(place, access).map_err(|error| error.to_string()),
                    crate::files::check(place, access).map_err(|error| error.to_string()),
                ));
            }
            seen.push(format!("{} {}", place.display(), fs_disk::exists(place)));
        }
        seen
    };
    let off = seen();
    drop(turn);
    let allowed = Allowed::on();
    let on = seen();
    drop(allowed);
    assert_eq!(off, on);
}

/// Only asks the gate. Nothing in a closed place is made, changed or removed here.
#[test]
fn closed_places_stay_closed_to_files() {
    let misty = crate::files::paths::misty_root_dir().expect("misty root");
    let _allowed = Allowed::on();
    for access in [Access::Read, Access::Write] {
        for path in [misty.clone(), misty.join("misty.conf")] {
            assert_ne!(Gate::Files.verdict(&path, access), Verdict::Open);
            assert!(check_files(&path, access).is_err());
        }
        if cfg!(target_os = "macos") {
            let keychain = home().join("Library/Keychains/login.keychain-db");
            assert_ne!(Gate::Files.verdict(&keychain, access), Verdict::Open);
            assert!(check_files(&keychain, access).is_err());
        }
    }
    #[cfg(target_os = "macos")]
    {
        let tool = Path::new("/usr/bin/true");
        assert_eq!(Gate::Files.verdict(tool, Access::Read), Verdict::Open);
        assert_ne!(Gate::Files.verdict(tool, Access::Write), Verdict::Open);
    }
}

#[test]
fn a_copy_through_files_leaves_nothing_behind() {
    let _allowed = Allowed::on();
    let (_directory, root) = scratch();
    let project = root.join("project");
    fs::create_dir_all(project.join(".ssh")).unwrap();
    fs::create_dir_all(project.join("app")).unwrap();
    fs::write(project.join(".ssh/id_ed25519"), b"key").unwrap();
    fs::write(project.join("app/.env"), b"TOKEN=1").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("../../beside", project.join("app/beside")).unwrap();
    let outcome = copy_tree_checked(
        &project,
        &root,
        OsStr::new("copy"),
        WalkFor::Files,
        &mut |_, _| true,
    )
    .unwrap();
    assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
    let copy = root.join("copy");
    assert_eq!(fs::read(copy.join("app/.env")).unwrap(), b"TOKEN=1");
    assert_eq!(fs::read(copy.join(".ssh/id_ed25519")).unwrap(), b"key");
    #[cfg(unix)]
    assert_eq!(
        fs::read_link(copy.join("app/beside")).unwrap(),
        Path::new("../../beside")
    );

    let mut seen = Vec::new();
    super::walk::walk(&project, Access::Read, WalkFor::Files, &mut |step| {
        seen.push(step.relative.to_path_buf());
        Ok(super::WalkFlow::Continue)
    })
    .unwrap();
    assert!(seen.contains(&PathBuf::from("app/.env")));
}

#[cfg(target_os = "macos")]
#[test]
fn a_copy_through_files_keeps_dates_modes_and_extended_attributes() {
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

    let _allowed = Allowed::on();
    let (_directory, root) = scratch();
    let from = root.join("from");
    fs::create_dir_all(from.join("inner")).unwrap();
    let file = from.join("inner/run.sh");
    fs::write(&file, b"echo").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o750)).unwrap();
    for path in [&file, &from, &from.join("inner")] {
        mark(path);
    }
    let then = SystemTime::now() - Duration::from_secs(86_400);
    let opened = fs::File::options().write(true).open(&file).unwrap();
    opened.set_modified(then).unwrap();
    drop(opened);
    let then = fs::metadata(&file).unwrap().modified().unwrap();

    copy_tree_checked(
        &from,
        &root,
        OsStr::new("to"),
        WalkFor::Files,
        &mut |_, _| true,
    )
    .unwrap();
    let to = root.join("to");
    assert!(marked(&to) && marked(&to.join("inner")));

    // Read and written piece by piece, as between two disks, where nothing can be cloned.
    let source = CheckedDir::open_for_files(&from.join("inner"), Access::Read).unwrap();
    let target = CheckedDir::open_for_files(&root, Access::Write).unwrap();
    super::place::stream_file(
        &source,
        OsStr::new("run.sh"),
        &target,
        OsStr::new("streamed.sh"),
        0,
        &mut |_| true,
    )
    .unwrap();
    for copied in [to.join("inner/run.sh"), root.join("streamed.sh")] {
        let meta = fs::metadata(&copied).unwrap();
        assert!(marked(&copied), "{}", copied.display());
        assert_eq!(meta.permissions().mode() & 0o777, 0o750);
        assert_eq!(meta.modified().unwrap(), then);
    }
}
