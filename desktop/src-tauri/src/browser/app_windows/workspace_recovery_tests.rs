use super::*;

const LOST: &str =
    "Could not save or recover the local workspace. Existing data has been preserved.";

#[test]
fn a_signed_out_workspace_is_kept_under_the_local_deployment() {
    assert_eq!(
        recovery_deployment("not a url", LOCAL_ACCOUNT_SCOPE).unwrap(),
        "local"
    );
    assert_eq!(
        recovery_deployment("not a url", "someone").unwrap_err(),
        LOST
    );
    assert_eq!(
        recovery_deployment("http://example.com", "someone").unwrap_err(),
        LOST
    );
    assert!(recovery_deployment("https://misty.example/api", "someone").is_ok());
}

#[test]
fn each_account_on_each_server_has_a_folder_of_its_own() {
    let app = tauri::test::mock_app();
    let handle = app.handle();
    let one = recovery_directory(handle, "https://a.example", "one").unwrap();
    let again = recovery_directory(handle, "https://a.example", "one").unwrap();
    let two = recovery_directory(handle, "https://a.example", "two").unwrap();
    let elsewhere = recovery_directory(handle, "https://b.example", "one").unwrap();
    assert_eq!(one, again);
    assert_ne!(one, two);
    assert_ne!(one, elsewhere);
    assert!(one
        .parent()
        .unwrap()
        .ends_with(std::path::Path::new("data").join("workspace-recovery")));
    assert_eq!(one.file_name().unwrap().len(), 64);
}

#[test]
fn removing_recovery_takes_its_files_and_nothing_else() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path();
    for name in ["recovery.sqlite", "recovery.sqlite-wal", "notes.txt"] {
        std::fs::write(path.join(name), b"x").unwrap();
    }
    std::fs::create_dir_all(path.join("recovery-pending").join("deep")).unwrap();
    remove_recovery_files(path).unwrap();
    assert!(!path.join("recovery.sqlite").exists());
    assert!(!path.join("recovery.sqlite-wal").exists());
    assert!(!path.join("recovery-pending").exists());
    assert!(path.join("notes.txt").exists());
    remove_recovery_files(path).unwrap();
    remove_recovery_files(&path.join("missing")).unwrap();
}

#[test]
fn a_recovery_file_that_will_not_go_is_reported() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join("recovery.sqlite").join("inside")).unwrap();
    assert_eq!(
        remove_recovery_files(folder.path()).unwrap_err(),
        "Could not remove workspace recovery. Retry removing this account."
    );
}

#[test]
fn closing_the_account_forgets_what_was_unsaved() {
    UNSAVED.lock().unwrap().insert("recovery-test-key".into());
    assert!(unsaved_count() >= 1);
    close_account().unwrap();
    assert_eq!(unsaved_count(), 0);
    assert!(client().lock().unwrap().is_none());
}
