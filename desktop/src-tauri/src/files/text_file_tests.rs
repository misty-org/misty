use super::*;
use crate::files::versions;

fn scratch() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("misty-text-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    (dir, root)
}

#[test]
fn a_file_is_read_with_plain_line_breaks_and_no_mark() {
    let (_dir, root) = scratch();
    let path = root.join("a.txt");
    std::fs::write(&path, "\u{feff}one\r\ntwo\rthree\n\nlast").unwrap();
    assert_eq!(read(&path).unwrap().text, "one\ntwo\nthree\n\nlast");
    std::fs::write(&path, "").unwrap();
    assert_eq!(read(&path).unwrap().text, "");
}

#[test]
fn what_cannot_be_compared_says_why() {
    let (_dir, root) = scratch();
    let path = root.join("a.txt");
    let why = |bytes: &[u8]| {
        std::fs::write(&path, bytes).unwrap();
        read(&path).unwrap_err()
    };
    assert!(why(b"PK\x03\x04\0\0").contains("isn't text"));
    assert!(why(b"\xFF\xFEh\0i\0").contains("UTF-8"));
    assert!(why(b"caf\xE9").contains("UTF-8"));
    assert!(why(&vec![b'a'; MOST_BYTES as usize + 1]).contains("over 2 MB"));
    assert!(why("x\n".repeat(MOST_LINES + 1).as_bytes()).contains("over 20,000 lines"));
    assert!(read(&root).unwrap_err().contains("only a file"));
    assert!(read(&root.join("none")).is_err());
}

#[test]
fn a_saved_file_keeps_its_line_breaks_its_last_line_and_its_mark() {
    assert_eq!(shaped("a\nb\nc\n", "x\r\ny"), "a\r\nb\r\nc");
    assert_eq!(shaped("a\nb", "x\ny\n"), "a\nb\n");
    assert_eq!(shaped("a\nb", "\u{feff}x\n"), "\u{feff}a\nb\n");
    assert_eq!(shaped("a\n\n", "x"), "a\n");
    assert_eq!(shaped("a\nb\n", ""), "a\nb\n");
    assert_eq!(shaped("", "x\n"), "");
    assert_eq!(
        shaped("one\nnew\ntwo\nthree\n", "one\r\ntwo\nthree\n"),
        "one\r\nnew\ntwo\nthree\n"
    );
}

#[test]
fn saving_keeps_the_old_version_and_the_permissions() {
    let _serial = versions::tests::serial();
    let (_dir, root) = scratch();
    let path = root.join("run.sh");
    std::fs::write(&path, "echo one\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o750)).unwrap();
    }
    let opened = read(&path).unwrap();
    let saved = save(&path, "echo two\n", &opened.stamp).unwrap();
    assert_eq!(saved.text, "echo two\n");
    assert_ne!(saved.stamp, opened.stamp);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "echo two\n");
    let kept = versions::list(&path);
    assert_eq!(kept.len(), 1);
    assert_eq!(
        versions::bytes_of(&path, kept[0].id).unwrap(),
        b"echo one\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o750);
    }
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
}

#[test]
fn a_file_that_changed_meanwhile_is_never_saved_over() {
    let (_dir, root) = scratch();
    let path = root.join("a.txt");
    std::fs::write(&path, "one\n").unwrap();
    let opened = read(&path).unwrap();
    std::fs::write(&path, "two\n").unwrap();
    let error = save(&path, "mine\n", &opened.stamp).unwrap_err();
    assert!(error.contains("changed since"), "{error}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "two\n");
    std::fs::remove_file(&path).unwrap();
    assert!(save(&path, "mine\n", &opened.stamp).is_err());
    assert!(!path.exists());
}

#[test]
fn a_new_file_never_takes_the_place_of_one() {
    let (_dir, root) = scratch();
    let like = root.join("a.txt");
    std::fs::write(&like, "one\r\n").unwrap();
    std::fs::write(root.join("taken.txt"), "there").unwrap();
    let error = save_new("text-tests", &root, "taken.txt", "x", &like).unwrap_err();
    assert_eq!(error, "The name taken.txt is already taken.");
    assert_eq!(
        std::fs::read_to_string(root.join("taken.txt")).unwrap(),
        "there"
    );
    assert!(save_new("text-tests", &root, "../up.txt", "x", &like).is_err());
    let made = save_new("text-tests", &root, "merged.txt", "x\ny\n", &like).unwrap();
    assert_eq!(made.name, "merged.txt");
    assert_eq!(
        std::fs::read_to_string(root.join("merged.txt")).unwrap(),
        "x\r\ny\r\n"
    );
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 3);
}
