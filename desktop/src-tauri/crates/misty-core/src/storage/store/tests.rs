use super::*;

fn temp_store() -> (tempfile::TempDir, Store) {
    let directory = tempfile::tempdir().unwrap();
    let store = Store::at(directory.path().join("nested/misty.db"));
    (directory, store)
}

#[test]
fn creates_the_database_once() {
    let (_directory, store) = temp_store();
    let connection = store.connect().unwrap();
    assert_eq!(version(&connection).unwrap() as usize, LATEST);
    drop(connection);
    let again = store.connect().unwrap();
    assert_eq!(version(&again).unwrap() as usize, LATEST);
}

#[test]
fn refuses_a_database_from_a_newer_version() {
    let (_directory, store) = temp_store();
    let connection = store.connect().unwrap();
    connection
        .execute_batch(&format!("PRAGMA user_version = {}", LATEST + 1))
        .unwrap();
    drop(connection);
    assert!(store.connect().is_err());
}

#[test]
fn concurrent_first_opens_do_not_conflict() {
    let (_directory, store) = temp_store();
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let store = store.clone();
            std::thread::spawn(move || store.connect().map(|_| ()))
        })
        .collect();
    for handle in handles {
        handle.join().unwrap().unwrap();
    }
}

#[test]
fn refuses_a_database_from_before_the_starting_schema() {
    let (_directory, store) = temp_store();
    let connection = store.connect().unwrap();
    connection
        .execute_batch(&format!("PRAGMA user_version = {}", BASELINE - 1))
        .unwrap();
    drop(connection);
    assert!(store.connect().is_err());
}

#[test]
fn a_database_at_the_starting_schema_gains_the_later_tables() {
    let mut connection = Connection::open_in_memory().unwrap();
    connection.execute_batch(SCHEMA).unwrap();
    connection
        .execute_batch(&format!("PRAGMA user_version = {BASELINE}"))
        .unwrap();
    migrate(&mut connection).unwrap();
    assert_eq!(version(&connection).unwrap() as usize, LATEST);
    connection
        .execute_batch(
            "INSERT INTO files_starred (path, starred_at) VALUES ('/a', 1);
             INSERT INTO files_recent (path, opened_at) VALUES ('/a', 1);
             UPDATE files_trash_ledger SET identity = '1:2';",
        )
        .unwrap();
}

#[test]
fn a_new_profile_opens_after_its_layout_is_noted() {
    let home = tempfile::tempdir().unwrap();
    crate::storage::keychain::set_layout_version(home.path(), 4).unwrap();
    let connection = Store::in_home(home.path()).connect().unwrap();
    assert_eq!(version(&connection).unwrap() as usize, LATEST);
    assert_eq!(
        crate::storage::keychain::layout_version(home.path()).unwrap(),
        Some(4)
    );
}
