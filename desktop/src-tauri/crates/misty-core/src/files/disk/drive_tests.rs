//! What only shows with a second drive, or with what a Mac keeps besides an item's bytes. Each
//! drive is a small disk image made in a temporary folder and put away again.
use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

use super::checked::{is_held, CheckedDir, Gate, Verdict};
use super::settle::{check_copy, discard_tree, remove_checked};
use super::walk::{
    copy_tree_checked, copy_tree_resumable, remove_tree_checked, CopyOutcome, WalkFor,
};
use super::{files_turn, place::rename_new, revoke_files};
use crate::files::Access;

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

fn copy(from: &Path, dir: &Path, name: &str) -> CopyOutcome {
    let name = OsStr::new(name);
    copy_tree_resumable(from, dir, name, WalkFor::Files, true, &mut |_, _| true).unwrap()
}

#[test]
fn names_a_disk_cannot_tell_apart_are_left_out_and_said_so() {
    let (_directory, root) = scratch();
    let sensitive = root.join("sensitive");
    let _drive = Drive::mounted(&root, "Case-sensitive HFS+", 8, &sensitive);
    let from = sensitive.join("Trip");
    write(&from.join("README"), b"the first one");
    write(&from.join("readme"), b"the other one");
    write(&from.join("Docs/plan.txt"), b"plan");
    write(&from.join("docs/notes.txt"), b"notes");
    std::os::unix::fs::symlink("README", from.join("Link")).unwrap();
    std::os::unix::fs::symlink("readme", from.join("LINK")).unwrap();

    // Again over what the first try left, as after a pause.
    for _ in 0..2 {
        let outcome = copy(&from, &root, "part");
        let mut left: Vec<PathBuf> = outcome.skipped.into_iter().map(|(path, _)| path).collect();
        left.sort();
        assert_eq!(left.len(), 3, "{left:?}");
        let mut made: Vec<String> = fs::read_dir(root.join("part"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        made.sort();
        assert_eq!(made.len(), 3, "{made:?}");
        for name in &made {
            assert!(
                !left.contains(&from.join(name)),
                "{name} was made and left out"
            );
            let (from, made) = (from.join(name), root.join("part").join(name));
            if from.is_dir() {
                let inside = fs::read_dir(&from).unwrap().next().unwrap().unwrap();
                assert_eq!(
                    fs::read(inside.path()).unwrap(),
                    fs::read(made.join(inside.file_name())).unwrap()
                );
                assert_eq!(fs::read_dir(&made).unwrap().count(), 1);
            } else if from.symlink_metadata().unwrap().is_symlink() {
                assert_eq!(fs::read_link(&from).unwrap(), fs::read_link(&made).unwrap());
            } else {
                assert_eq!(fs::read(&from).unwrap(), fs::read(&made).unwrap());
            }
        }
    }
    assert!(check_copy(&from, &root.join("part"), WalkFor::Files, &mut || true).is_err());

    let agents = copy_tree_checked(
        &from,
        &root,
        OsStr::new("agent"),
        WalkFor::Agent,
        &mut |_, _| true,
    );
    assert!(agents.is_err(), "an agent isn't told of what is left out");
    assert!(!root.join("agent").exists());
}

#[test]
fn deleting_or_moving_a_folder_never_reaches_a_drive_mounted_inside() {
    let (_directory, root) = scratch();
    let work = root.join("work");
    write(&work.join("a.txt"), b"a");
    write(&work.join("in/b.txt"), b"b");
    let inside = work.join("in/mnt");
    let _drive = Drive::mounted(&root, "HFS+", 8, &inside);
    write(&inside.join("kept/c.txt"), b"c");
    let everything = || {
        for (name, body) in [
            ("a.txt", "a"),
            ("in/b.txt", "b"),
            ("in/mnt/kept/c.txt", "c"),
        ] {
            assert_eq!(fs::read_to_string(work.join(name)).unwrap(), body);
        }
    };

    for who in [WalkFor::Files, WalkFor::Person, WalkFor::Agent] {
        let error = remove_tree_checked(&work, who, &mut |_| true).unwrap_err();
        assert!(error.to_string().contains("mnt"), "{error}");
        everything();
    }

    copy(&work, &root, "copy");
    let checked = check_copy(&work, &root.join("copy"), WalkFor::Files, &mut || true).unwrap();
    let done = remove_checked(&work, WalkFor::Files, &checked).unwrap();
    assert_eq!((done.removed, done.left.len()), (0, 1));
    everything();
}

#[test]
fn a_full_drive_that_cuts_off_a_resource_fork_does_not_cost_the_original() {
    let (_directory, root) = scratch();
    let from = root.join("song.aif");
    write(&from, b"the words fit");
    let fork: Vec<u8> = (0..20_000_000u32).map(|n| (n % 251) as u8).collect();
    fs::write(from.join("..namedfork/rsrc"), &fork).unwrap();
    let small = root.join("small");
    let _drive = Drive::mounted(&root, "HFS+", 12, &small);

    copy(&from, &small, "part");
    assert_eq!(fs::read(small.join("part")).unwrap(), b"the words fit");
    let check = check_copy(&from, &small.join("part"), WalkFor::Files, &mut || true);
    assert!(check.is_err(), "the fork didn't fit");

    // The same bytes, and the same length of fork, with one byte of it changed.
    copy(&from, &root, "near");
    let near = root.join("near");
    check_copy(&from, &near, WalkFor::Files, &mut || true).unwrap();
    let mut other = fork;
    other[15_000_000] ^= 1;
    fs::write(near.join("..namedfork/rsrc"), &other).unwrap();
    assert!(check_copy(&from, &near, WalkFor::Files, &mut || true).is_err());
}

#[test]
fn what_is_kept_with_an_item_reaches_every_kind_of_drive_whole() {
    let (_directory, root) = scratch();
    let from = root.join("Box");
    let file = from.join("a.txt");
    write(&file, b"a");
    for path in [&from, &file] {
        set_attribute(path, "com.example.note", "00ff10");
        set_attribute(path, "com.example.empty", "");
        set_attribute(path, "com.example.kept#N", "01");
        set_attribute(path, "com.apple.metadata:_kMDItemUserTags", "62706c697374");
        // A color label, which Finder keeps in its own record.
        let info = format!("{}{}", "00".repeat(9), "0c".to_owned() + &"00".repeat(22));
        set_attribute(path, "com.apple.FinderInfo", &info);
    }
    // Drives that keep a fork in a file beside this one refuse a fork too short to be one.
    fs::write(file.join("..namedfork/rsrc"), [7u8; 4096]).unwrap();
    for (n, kind) in ["HFS+", "ExFAT", "MS-DOS"].into_iter().enumerate() {
        let drive = root.join(format!("drive-{n}"));
        let _drive = Drive::mounted(&root, kind, 16, &drive);
        copy(&from, &drive, "Box");
        check_copy(&from, &drive.join("Box"), WalkFor::Files, &mut || true)
            .unwrap_or_else(|error| panic!("{kind}: {error}"));
    }
}

#[test]
fn a_copy_of_a_folder_macos_protects_takes_its_name_and_can_be_cleared() {
    let (_directory, root) = scratch();
    let from = root.join("Documents");
    write(&from.join("Inner/a.txt"), b"a");
    for path in [&from, &from.join("Inner"), &from.join("Inner/a.txt")] {
        ran(Command::new("/bin/chmod")
            .args(["+a", "everyone deny delete"])
            .arg(path));
    }
    ran(Command::new("/bin/chmod")
        .args(["+a", "everyone deny delete,chown"])
        .arg(&from));
    ran(Command::new("/bin/chmod")
        .args(["+a", "everyone allow readattr"])
        .arg(&from));
    let rules = |path: &Path| {
        let shown = Command::new("/bin/ls").arg("-lde").arg(path).output();
        String::from_utf8(shown.unwrap().stdout).unwrap()
    };

    let held = format!(".misty-{}-0.part", "0123456789abcdef".repeat(2));
    copy(&from, &root, &held);
    let dir = CheckedDir::open_for_files(&root, Access::Write).unwrap();
    rename_new(&dir, OsStr::new(&held), &dir, OsStr::new("Documents copy")).unwrap();
    let made = root.join("Documents copy");
    let shown = rules(&made);
    assert!(!shown.contains("delete"), "{shown}");
    assert!(shown.contains("deny chown"), "{shown}");
    assert!(shown.contains("allow readattr"), "{shown}");
    assert!(rules(&made.join("Inner")).contains("deny delete"));

    // Going on with it, and giving it up, work whatever rules it has by now.
    copy(&from, &root, &held);
    copy(&from, &root, &held);
    assert!(discard_tree(&root.join(&held), WalkFor::Files).unwrap());
    assert!(!root.join(&held).exists());

    for path in [&from.join("Inner/a.txt"), &from.join("Inner"), &from] {
        ran(Command::new("/bin/chmod").arg("-N").arg(path));
    }
    for path in ["Documents copy/Inner/a.txt", "Documents copy/Inner"] {
        ran(Command::new("/bin/chmod").arg("-N").arg(root.join(path)));
    }
}

#[test]
fn only_misty_s_own_unfinished_items_and_trash_open_past_the_policy() {
    let _turn = files_turn();
    revoke_files();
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
fn an_unfinished_item_is_cleared_after_files_is_turned_off() {
    let (_directory, root) = scratch();
    let name = format!(".misty-{}.part", "0123456789abcdef".repeat(2));
    write(&root.join(&name).join("in/a.txt"), b"a");
    assert!(discard_tree(&root.join(&name), WalkFor::Files).unwrap());
    assert!(!root.join(&name).exists());
    // A folder that isn't there may be on a drive that is away.
    let away = root.join("away").join(&name);
    assert!(!discard_tree(&away, WalkFor::Files).unwrap());
    let kind = |result: io::Result<bool>| result.unwrap_err().kind();
    let _turn = files_turn();
    revoke_files();
    let outside = Path::new("/usr/misty-not-there.part");
    assert_eq!(
        kind(discard_tree(outside, WalkFor::Files)),
        io::ErrorKind::PermissionDenied
    );
}
