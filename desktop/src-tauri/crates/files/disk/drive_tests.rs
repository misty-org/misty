//! What only shows with a second drive, or with what a Mac keeps besides an item's bytes. Each
//! drive is a small disk image made in a temporary folder and put away again.
use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

use super::checked::{is_held, CheckedDir, Gate, Verdict};
use super::place::clone_or_copy_new;
use super::settle::discard_tree;
use super::walk::{copy_tree_checked, WalkFor};
use crate::Access;

fn scratch() -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(directory.path()).unwrap();
    (directory, root)
}

fn write(path: &Path, body: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn ran(command: &mut Command) {
    let done = command.output().unwrap();
    assert!(
        done.status.success(),
        "{command:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

fn set_attribute(path: &Path, name: &str, hex: &str) {
    ran(Command::new("/usr/bin/xattr")
        .args(["-w", "-x", name, hex])
        .arg(path));
}

struct Drive(PathBuf);

impl Drive {
    fn mounted(root: &Path, kind: &str, megabytes: u32, at: &Path) -> Self {
        let image = root.join(format!("{}.dmg", at.file_name().unwrap().to_string_lossy()));
        fs::create_dir_all(at).unwrap();
        ran(Command::new("/usr/bin/hdiutil")
            .args(["create", "-quiet", "-volname", "MistyTest", "-fs", kind])
            .args(["-size", &format!("{megabytes}m")])
            .arg(&image));
        ran(Command::new("/usr/bin/hdiutil")
            .args(["attach", "-quiet", "-nobrowse", "-mountpoint"])
            .args([at, &image]));
        Self(at.to_path_buf())
    }
}

impl Drop for Drive {
    fn drop(&mut self) {
        let _ = Command::new("/usr/bin/hdiutil")
            .args(["detach", "-quiet", "-force"])
            .arg(&self.0)
            .status();
    }
}

/// Copies one file into another folder, as Misty does with the person's own files.
fn copy(from: &Path, to: &Path) {
    let read = CheckedDir::open_for_files(from.parent().unwrap(), Access::Read).unwrap();
    let write = CheckedDir::open_for_files(to, Access::Write).unwrap();
    let name = from.file_name().unwrap();
    clone_or_copy_new(&read, name, &write, name).unwrap();
}

#[test]
fn a_copy_stops_at_a_name_the_disk_cannot_tell_from_another() {
    let (_directory, root) = scratch();
    let sensitive = root.join("sensitive");
    let _drive = Drive::mounted(&root, "Case-sensitive HFS+", 8, &sensitive);
    let from = sensitive.join("Trip");
    write(&from.join("README"), b"the first one");
    write(&from.join("readme"), b"the other one");

    let agents = copy_tree_checked(&from, &root, OsStr::new("agent"), WalkFor::Agent);
    assert!(agents.is_err(), "an agent isn't told of what is left out");
    assert!(!root.join("agent").exists());
}

#[test]
fn what_is_kept_with_a_file_reaches_another_drive() {
    use std::{
        os::macos::fs::MetadataExt,
        time::{Duration, UNIX_EPOCH},
    };
    let (_directory, root) = scratch();
    let file = root.join("a.txt");
    write(&file, b"abcdef");
    set_attribute(&file, "com.example.note", "00ff10");
    ran(Command::new("/usr/bin/chflags").arg("hidden").arg(&file));
    let made = UNIX_EPOCH + Duration::from_secs(1_400_000_000);
    let changed = UNIX_EPOCH + Duration::from_secs(1_300_000_000);
    let opened = fs::File::open(&file).unwrap();
    opened.set_modified(changed).unwrap();
    opened.set_times(super::sys::made_on(made)).unwrap();
    let drive = root.join("drive");
    let _drive = Drive::mounted(&root, "HFS+", 8, &drive);

    copy(&file, &drive);

    let there = drive.join("a.txt");
    assert_eq!(fs::read(&there).unwrap(), b"abcdef");
    let meta = fs::metadata(&there).unwrap();
    assert_eq!(meta.modified().unwrap(), changed);
    assert_eq!(meta.created().unwrap(), made);
    assert_ne!(meta.st_flags() & libc::UF_HIDDEN, 0);
    ran(Command::new("/usr/bin/xattr")
        .args(["-p", "com.example.note"])
        .arg(&there));
}

#[test]
fn a_copy_macos_keeps_from_being_deleted_can_be_cleared() {
    let (_directory, root) = scratch();
    let held = root.join(format!(".misty-{}.part", "0123456789abcdef".repeat(2)));
    write(&held.join("Inner/a.txt"), b"a");
    for path in [&held, &held.join("Inner"), &held.join("Inner/a.txt")] {
        ran(Command::new("/bin/chmod")
            .args(["+a", "everyone deny delete"])
            .arg(path));
    }
    assert!(discard_tree(&held, WalkFor::Files).unwrap());
    assert!(!held.exists());
}

#[test]
fn only_misty_s_own_unfinished_items_and_trash_open_past_the_policy() {
    let open =
        |gate: Gate, path: &str| gate.verdict(Path::new(path), Access::Write) == Verdict::Open;
    let made = "0123456789abcdef0123456789abcdef";
    let held = format!("/Volumes/USB/.misty-{made}.part");
    assert!(open(Gate::Held, &held));
    assert!(open(Gate::Held, &format!("{held}/in/a.txt")));
    assert!(!open(Gate::Files, &held));
    for name in [
        "a.part".to_owned(),
        ".misty-.part".to_owned(),
        ".misty-notes.part".to_owned(),
        format!(".misty-{made}.old"),
        format!("x.misty-{made}.part"),
    ] {
        assert!(!is_held(OsStr::new(&name)), "{name}");
        assert!(!open(Gate::Held, &format!("/Volumes/USB/{name}")), "{name}");
    }

    // SAFETY: getuid has no preconditions and can't fail.
    let me = unsafe { libc::getuid() };
    let trash = format!("/Volumes/USB/.Trashes/{me}");
    assert!(open(Gate::Trash, &trash) && open(Gate::Trash, &format!("{trash}/a.txt")));
    assert!(!open(Gate::Person, &format!("{trash}/a.txt")));
    for other in [
        "/Volumes/USB/a.txt".to_owned(),
        format!("/Volumes/USB/.Trashes/{}/a.txt", me + 1),
        format!("/Volumes/USB/in/.Trashes/{me}/a.txt"),
        "/Users/someone-else/.Trash/a.txt".to_owned(),
    ] {
        assert!(!open(Gate::Trash, &other), "{other}");
    }
}

#[test]
fn only_an_unfinished_item_is_cleared() {
    let (_directory, root) = scratch();
    let name = format!(".misty-{}.part", "0123456789abcdef".repeat(2));
    write(&root.join(&name).join("in/a.txt"), b"a");
    assert!(discard_tree(&root.join(&name), WalkFor::Files).unwrap());
    assert!(!root.join(&name).exists());
    // A folder that isn't there may be on a drive that is away.
    let away = root.join("away").join(&name);
    assert!(!discard_tree(&away, WalkFor::Files).unwrap());
    let kind = |result: io::Result<bool>| result.unwrap_err().kind();
    let outside = Path::new("/usr/misty-not-there.part");
    assert_eq!(
        kind(discard_tree(outside, WalkFor::Files)),
        io::ErrorKind::PermissionDenied
    );
}
