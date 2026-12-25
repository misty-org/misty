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
    let error = trash_path(Path::new("/")).unwrap_err();
    assert!(error.ends_with("A whole drive can't be removed here."));
    assert!(trash_path(&missing).unwrap_err().starts_with("gone.txt: "));

    let home = dirs::home_dir().unwrap();
    let error = trash_path(&home).unwrap_err();
    assert!(error.ends_with("Your home folder can't be removed here."));
    if let Some(misty) = ::files::paths::misty_root_dir() {
        assert_eq!(
            protected(&misty.join("anything")),
            Some("That folder holds Misty's own data.")
        );
    }
}

#[test]
fn an_unknown_trashed_item_is_reported_not_guessed() {
    assert_eq!(
        put_back("no-such-id").unwrap_err(),
        "Misty doesn't know where that item came from."
    );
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
fn trashed_items_come_back_where_they_were() {
    let root = scratch();
    let file = root.path().join("Folder/report.txt");
    put(&file, "words");

    let trashed = trash_path(&file).unwrap();

    assert!(!file.exists());
    assert!(Path::new(&trashed.trashed_path).starts_with(system::test_trash()));
    assert_eq!(trashed.size, 5);

    std::fs::remove_dir_all(root.path().join("Folder")).unwrap();
    assert_eq!(put_back(&trashed.id).unwrap(), file);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "words");
    assert!(!ledger().iter().any(|item| item.id == trashed.id));
}

fn noted(original: &Path, trashed: &Path) -> String {
    let id = uuid::Uuid::new_v4().to_string();
    ledger().push(TrashedItem {
        id: id.clone(),
        original_path: original.display().to_string(),
        trashed_path: trashed.display().to_string(),
        trashed_at: 0,
        kind: FileKind::File,
        size: 0,
        identity: None,
    });
    id
}

#[test]
fn an_item_on_a_drive_that_is_away_is_remembered_until_it_is_back() {
    let root = scratch();
    let trashed = root.path().join("drive/Trashes/a.txt");
    let id = noted(&root.path().join("a.txt"), &trashed);

    assert!(put_back(&id).is_err(), "it says so");
    assert!(ledger().iter().any(|item| item.id == id));

    put(&trashed, "a");
    put_back(&id).unwrap();
    assert_eq!(
        std::fs::read_to_string(root.path().join("a.txt")).unwrap(),
        "a"
    );
}

#[test]
fn a_name_that_is_taken_is_never_replaced() {
    let root = scratch();
    let trashed = root.path().join("trash/a.txt");
    put(&trashed, "older");
    let taken = root.path().join("taken.txt");
    put(&taken, "newer");
    let id = noted(&taken, &trashed);

    let landed = put_back(&id).unwrap();

    assert_eq!(std::fs::read_to_string(&taken).unwrap(), "newer");
    assert_ne!(landed, taken);
}
