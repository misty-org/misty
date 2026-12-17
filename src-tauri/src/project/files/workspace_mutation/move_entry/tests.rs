use super::super::Access;
use super::*;
use std::fs;

fn rev(root: &Path, relative: &str) -> String {
    let path = root.join(relative);
    revision(&path, &fs::symlink_metadata(&path).unwrap()).unwrap()
}

fn apply(
    root: &Path,
    relative: &str,
    destination: &str,
    links: &[PathBuf],
) -> Result<Option<String>, String> {
    let path = root.join(relative);
    let parent = CheckedDir::open(path.parent().unwrap(), Access::Write).unwrap();
    let expected = (!destination.is_empty()).then(|| rev(root, destination));
    move_entry(
        root,
        &parent,
        path.file_name().unwrap(),
        &rev(root, relative),
        relative,
        destination,
        expected.as_deref(),
        links,
        &|| true,
    )
}

#[test]
fn moving_a_folder_or_file_returns_a_fresh_receipt_and_can_move_back_to_root() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    fs::create_dir_all(root.join("folder/deep")).unwrap();
    fs::create_dir(root.join("out")).unwrap();
    fs::write(root.join("folder/deep/a.txt"), "keep").unwrap();
    let links = [root.clone()];
    let moved = apply(&root, "folder", "out", &links).unwrap();
    assert_eq!(moved.unwrap(), rev(&root, "out/folder"));
    assert!(!root.join("folder").exists());
    let returned = apply(&root, "out/folder", "", &links).unwrap();
    assert_eq!(returned.unwrap(), rev(&root, "folder"));
    let child = apply(&root, "folder/deep/a.txt", "out", &links).unwrap();
    assert_eq!(child.unwrap(), rev(&root, "out/a.txt"));
    assert_eq!(fs::read_to_string(root.join("out/a.txt")).unwrap(), "keep");
    assert_eq!(apply(&root, "out/a.txt", "out", &links).unwrap(), None);
}

#[test]
fn stale_receipts_and_destination_replacements_are_rejected_across_a_batch() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir(root.join("out")).unwrap();
    fs::write(root.join("item"), "old").unwrap();
    let before = rev(&root, "out");
    let held = Destination::verify(&root, "out", Some(&before), &[]).unwrap();
    let old = rev(&root, "item");
    let parent = CheckedDir::open(&root, Access::Write).unwrap();
    let run = |source: &str, dest: Option<&str>| {
        move_entry(
            &root,
            &parent,
            OsStr::new("item"),
            source,
            "item",
            "out",
            dest,
            &[],
            &|| true,
        )
    };
    fs::write(root.join("item"), "new content").unwrap();
    assert!(run(&old, Some(&before)).is_err());
    let latest = rev(&root, "item");
    assert!(run(&latest, None).is_err());
    fs::write(root.join("out/other"), "other").unwrap();
    assert!(run(&latest, Some(&before)).is_err());
    let fresh = held.refresh().unwrap().unwrap();
    assert_eq!(fresh, rev(&root, "out"));
    fs::rename(root.join("out"), root.join("elsewhere")).unwrap();
    fs::create_dir(root.join("out")).unwrap();
    assert!(held.refresh().is_err());
    assert!(run(&latest, Some(&fresh)).is_err());
    assert!(root.join("item").exists());
    assert!(!root.join("out/item").exists());
}

#[test]
fn moves_cannot_overwrite_files_or_empty_directories_or_target_descendants() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("out/folder")).unwrap();
    fs::create_dir_all(root.join("folder/deep")).unwrap();
    fs::write(root.join("file"), "a").unwrap();
    fs::write(root.join("out/file"), "b").unwrap();
    for (from, to) in [
        ("folder", "folder"),
        ("folder", "folder/deep"),
        ("folder", "out"),
        ("file", "out"),
    ] {
        assert!(apply(&root, from, to, &[]).is_err(), "{from} to {to}");
    }
    for to in [
        "..",
        "out/..",
        "/out",
        "out//deep",
        "out/.",
        "out/.git",
        "out\\deep",
    ] {
        assert!(Destination::verify(&root, to, Some("stale"), &[]).is_err());
    }
    assert_eq!(fs::read_to_string(root.join("out/file")).unwrap(), "b");
    assert_eq!(fs::read_to_string(root.join("file")).unwrap(), "a");
    assert!(root.join("folder/deep").exists());
    assert!(!root.join("out/folder/deep").exists());
}

#[test]
fn no_move_through_linked_projects_nested_repositories_or_private_folders() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("folder/deep")).unwrap();
    fs::create_dir_all(root.join("out/.ssh")).unwrap();
    fs::write(root.join("folder/deep/a"), "keep").unwrap();
    fs::write(root.join("file"), "keep").unwrap();
    let links = [root.join("folder/deep")];
    for (from, to) in [
        ("folder", "out"),
        ("folder/deep/a", "out"),
        ("file", "folder/deep"),
        ("file", "out/.ssh"),
    ] {
        assert!(apply(&root, from, to, &links).is_err(), "{from} to {to}");
    }
    let missing = [root.join("out/folder/linked")];
    assert!(apply(&root, "folder", "out", &missing).is_err());
    fs::write(root.join("folder/deep/.git"), "gitdir: other").unwrap();
    assert!(apply(&root, "folder", "out", &[]).is_err());
    assert!(apply(&root, "folder/deep/a", "out", &[]).is_err());
    assert!(apply(&root, "file", "folder/deep", &[]).is_err());
    assert!(root.join("file").exists());
    assert!(root.join("folder/deep/a").exists());
}

#[cfg(unix)]
#[test]
fn reject_linked_items_anywhere_in_the_tree_including_destination_aliases() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("folder/deep")).unwrap();
    fs::create_dir(root.join("out")).unwrap();
    fs::write(root.join("file"), "keep").unwrap();
    std::os::unix::fs::symlink(root.join("out"), root.join("alias")).unwrap();
    let alias = rev(&root, "out");
    assert!(Destination::verify(&root, "alias", Some(&alias), &[]).is_err());
    fs::hard_link(root.join("file"), root.join("folder/deep/hard")).unwrap();
    assert!(apply(&root, "file", "out", &[]).is_err());
    assert!(apply(&root, "folder", "out", &[]).is_err());
    fs::remove_file(root.join("folder/deep/hard")).unwrap();
    std::os::unix::fs::symlink(root.join("file"), root.join("folder/deep/link")).unwrap();
    assert!(apply(&root, "folder", "out", &[]).is_err());
    assert!(root.join("folder/deep/link").is_symlink());
    assert!(root.join("file").exists());
}

#[test]
fn move_rechecks_authority_at_publication_and_rejects_a_late_directory_swap() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("src/nested")).unwrap();
    fs::write(root.join("src/nested/file"), "keep").unwrap();
    fs::create_dir(root.join("out")).unwrap();
    let parent = CheckedDir::open(&root, Access::Write).unwrap();
    let source = rev(&root, "src");
    let target = rev(&root, "out");
    let apply = |authorized: &dyn Fn() -> bool| {
        move_entry(
            &root,
            &parent,
            OsStr::new("src"),
            &source,
            "src",
            "out",
            Some(&target),
            &[],
            authorized,
        )
    };
    assert_eq!(apply(&|| false).unwrap_err(), CHANGED);
    assert!(root.join("src/nested/file").exists());
    assert!(!root.join("out/src").exists());
    assert_eq!(
        apply(&|| {
            fs::rename(root.join("out"), root.join("previous")).unwrap();
            fs::create_dir(root.join("out")).unwrap();
            true
        })
        .unwrap_err(),
        CHANGED
    );
    assert_eq!(
        fs::read_to_string(root.join("src/nested/file")).unwrap(),
        "keep"
    );
    assert!(!root.join("out/src").exists());
    assert!(!root.join("previous/src").exists());
}
