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
    let drive = failures.iter().find(|failure| failure.path == "/").unwrap();
    assert!(drive
        .error
        .ends_with("A whole drive can't be removed here."));
    assert!(failures
        .iter()
        .any(|failure| failure.path == missing.display().to_string()));
    assert!(trash_now("trash-tests", &[missing]).is_err());

    let home = dirs::home_dir().unwrap();
    let (_, failures) = trash_paths(std::slice::from_ref(&home));
    assert!(failures[0]
        .error
        .ends_with("Your home folder can't be removed here."));
    if let Some(misty) = misty_core::files::paths::misty_root_dir() {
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

fn noted(original: &Path, trashed: &Path) -> String {
    let id = uuid::Uuid::new_v4().to_string();
    ledger().push(TrashedItem {
        id: id.clone(),
        name: "a.txt".into(),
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

    assert!(!trashed_now().iter().any(|item| item.id == id));
    let failures = delete_trashed_now(std::slice::from_ref(&id));
    assert_eq!(failures.len(), 1, "it wasn't deleted, and says so");
    let (result, left) = put_back_for(std::slice::from_ref(&id), WalkFor::Files);
    assert_eq!((result.failed.len(), left), (1, vec![id.clone()]));

    // At once, as a drive does. Other tests look through the same list meanwhile.
    put(&root.path().join("away/Trashes/a.txt"), "a");
    std::fs::rename(root.path().join("away"), root.path().join("drive")).unwrap();
    assert!(trashed_now().iter().any(|item| item.id == id));
    std::fs::remove_file(&trashed).unwrap();
    assert!(!trashed_now().iter().any(|item| item.id == id));
    assert!(!ledger().iter().any(|item| item.id == id), "it was emptied");
}

#[cfg(unix)]
#[test]
fn trading_back_from_a_trash_that_will_not_open_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let root = scratch();
    let trash = root.path().join("trash");
    put(&trash.join("a.txt"), "the person's");
    let file = root.path().join("a.txt");
    put(&file, "the agent's");
    let id = noted(&file, &trash.join("a.txt"));
    let mode = |mode| {
        std::fs::set_permissions(&trash, std::fs::Permissions::from_mode(mode)).unwrap();
    };

    mode(0o500);
    let error = trade_back(&file, &id).unwrap_err();
    mode(0o700);
    assert!(error.starts_with("It's still in the Trash."), "{error}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "the agent's");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 2);

    trade_back(&file, &id).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "the person's");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 2);
    assert!(!trash.join("a.txt").exists());
    let there = file.display().to_string();
    let agents = trashed_now()
        .into_iter()
        .find(|item| item.original_path == there)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(agents.trashed_path).unwrap(),
        "the agent's"
    );
}

#[test]
fn an_item_that_cannot_simply_go_back_says_why() {
    let root = scratch();
    let trash = root.path().join("trash");
    let item = |original: &Path, name: &str| {
        put(&trash.join(name), "a");
        noted(original, &trash.join(name))
    };
    let taken = root.path().join("taken.txt");
    put(&taken, "newer");
    let ids = [
        item(&root.path().join("free.txt"), "1"),
        item(&taken, "2"),
        item(&root.path().join("gone/a.txt"), "3"),
        item(Path::new(""), "4"),
        "no-such-id".to_owned(),
    ];

    let found: Vec<_> = doubts(&ids)
        .into_iter()
        .map(|doubt| (doubt.id, doubt.why))
        .collect();

    assert_eq!(
        found,
        vec![
            (ids[1].clone(), Doubt::Taken),
            (ids[2].clone(), Doubt::Gone),
            (ids[3].clone(), Doubt::Unknown),
        ]
    );
    let (result, _) = put_back_ids(&[ids[1].clone()]);
    assert!(result.failed.is_empty());
    assert_eq!(std::fs::read_to_string(&taken).unwrap(), "newer");
    assert_eq!(result.created.len(), 1);
    assert_ne!(result.created[0], taken.display().to_string());
}
