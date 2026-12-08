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
