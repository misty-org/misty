use std::path::Path;

use super::*;

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-trash-")
        .tempdir()
        .unwrap()
}

#[test]
fn what_cannot_be_trashed_says_why_and_nothing_moves() {
    let root = scratch();
    let missing = root.path().join("gone.txt");
    let (trashed, failures) = trash_paths(&[PathBuf::from("/"), missing.clone()]);
    assert!(trashed.is_empty());
    assert_eq!(failures.len(), 2);
    assert!(failures[0]
        .error
        .ends_with("A whole drive can't be removed here."));
    assert_eq!(failures[1].path, missing.display().to_string());
    assert!(trash_now("trash-tests", &[missing]).is_err());

    let home = dirs::home_dir().unwrap();
    let (_, failures) = trash_paths(std::slice::from_ref(&home));
    assert!(failures[0]
        .error
        .ends_with("Your home folder can't be removed here."));
    if let Some(misty) = file_access::paths::misty_root_dir() {
        assert_eq!(
            protected(&misty.join("anything")),
            Some("That folder holds Misty's own data.")
        );
    }
}

#[test]
fn an_unknown_trashed_item_is_reported_not_guessed() {
    let (result, left) = put_back_ids(&["no-such-id".into()]);
    assert!(result.created.is_empty());
    assert_eq!(
        result.failed[0].error,
        "Misty doesn't know where that item came from."
    );
    assert!(left.is_empty());
    let failures = delete_trashed_now(&["no-such-id".into()]);
    assert_eq!(failures[0].error, "That item isn't in the Trash anymore.");
}

#[test]
fn kinds_survive_the_ledger() {
    for kind in [
        FileKind::Folder,
        FileKind::File,
        FileKind::Link,
        FileKind::Package,
    ] {
        assert_eq!(kind_from(kind_text(kind)), kind);
    }
    assert_eq!(kind_from("anything else"), FileKind::File);
}

fn put(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

#[test]
fn trashed_items_come_back_where_they_were_and_undo_brings_them_back() {
    let root = scratch();
    let file = root.path().join("Folder/report.txt");
    put(&file, "words");
    let window = "trash-tests-undo";

    let trashed = trash_now(window, std::slice::from_ref(&file)).unwrap();

    assert_eq!(trashed.len(), 1);
    assert!(!file.exists());
    assert!(Path::new(&trashed[0].trashed_path).starts_with(system::test_trash()));
    assert_eq!(trashed[0].name, "report.txt");
    assert_eq!(trashed[0].size, 5);
    assert!(trashed_now().iter().any(|item| item.id == trashed[0].id));
    assert_eq!(
        super::super::undo::state_of(window).undo.as_deref(),
        Some("Undo Move to Trash")
    );

    std::fs::remove_dir_all(root.path().join("Folder")).unwrap();
    super::super::undo::step(window, true).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "words");
    assert!(!trashed_now().iter().any(|item| item.id == trashed[0].id));

    let again = trash_now(window, std::slice::from_ref(&file)).unwrap();
    let landed = PathBuf::from(&again[0].trashed_path);
    assert!(landed.exists());
    assert!(delete_trashed_now(&[again[0].id.clone()]).is_empty());
    assert!(!landed.exists());
    assert!(!trashed_now().iter().any(|item| item.id == again[0].id));
}
