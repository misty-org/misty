use super::*;
use crate::storage::tabs::document::entities::Kind;
use serde_json::json;

const P: &str = "profile-a";
const C: &str = "bookmarks";

fn store() -> (tempfile::TempDir, LocalStore) {
    let directory = tempfile::tempdir().unwrap();
    let store = LocalStore::open(&directory.path().join("records.sqlite"), || Ok(None)).unwrap();
    (directory, store)
}

fn record(id: &str, title: &str) -> ViewRecord {
    ViewRecord {
        kind: Kind::OpenTab,
        id: id.into(),
        fields: serde_json::from_value(json!({ "title": title })).unwrap(),
    }
}

/// The file an older version left behind, with one readable and one damaged record.
fn sealed_file(path: &Path, key: &[u8; 32]) {
    use aes_gcm::{
        aead::{Aead, Payload},
        Aes256Gcm, KeyInit, Nonce,
    };
    let raw = Connection::open(path).unwrap();
    raw.execute_batch(
        "CREATE TABLE records (profile TEXT NOT NULL, collection TEXT NOT NULL, id TEXT NOT NULL,
           sealed BLOB, edited_at INTEGER NOT NULL, version INTEGER NOT NULL DEFAULT 0,
           dirty INTEGER NOT NULL DEFAULT 1, PRIMARY KEY (profile, collection, id)) WITHOUT ROWID;",
    )
    .unwrap();
    let aad = serde_json::to_vec(&("misty.local-record.v1", P, C, "a")).unwrap();
    let msg = serde_json::to_vec(&record("a", "kept")).unwrap();
    let mut sealed = vec![9; 12];
    sealed.extend(
        Aes256Gcm::new_from_slice(key)
            .unwrap()
            .encrypt(
                Nonce::from_slice(&[9; 12]),
                Payload {
                    msg: &msg,
                    aad: &aad,
                },
            )
            .unwrap(),
    );
    for (id, body) in [("a", sealed), ("damaged", vec![1; 40])] {
        raw.execute(
            "INSERT INTO records (profile, collection, id, sealed, edited_at) VALUES (?1,?2,?3,?4,1)",
            params![P, C, id, body],
        )
        .unwrap();
    }
}

#[test]
fn records_an_older_version_sealed_are_kept() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("records.sqlite");
    sealed_file(&path, &[7; 32]);
    let old = |bytes| {
        move || {
            Ok(Some(OldKey {
                name: "test-old-records".into(),
                bytes,
            }))
        }
    };
    assert!(matches!(
        LocalStore::open(&path, || Ok(None)),
        Err(Error::Unlock)
    ));
    assert!(matches!(
        LocalStore::open(&path, old([8; 32])),
        Err(Error::Unlock)
    ));
    let store = LocalStore::open(&path, old([7; 32])).unwrap();
    assert!(store.get(P, C, "a").unwrap() == Some(record("a", "kept")));
    drop(store);
    let store = LocalStore::open(&path, || panic!("converted once")).unwrap();
    assert_eq!(store.list(P, C).unwrap().len(), 1);
}

#[test]
fn profiles_and_collections_are_separate() {
    let (_directory, mut store) = store();
    store
        .write(P, C, vec![("a".into(), Some(record("a", "x")))])
        .unwrap();
    assert!(store.list("profile-b", C).unwrap().is_empty());
    assert!(store.list(P, "passwords").unwrap().is_empty());
}

#[test]
fn writing_the_same_record_changes_nothing() {
    let (_directory, mut store) = store();
    assert_eq!(
        store
            .write(P, C, vec![("a".into(), Some(record("a", "x")))])
            .unwrap(),
        1
    );
    assert_eq!(
        store
            .write(P, C, vec![("a".into(), Some(record("a", "x")))])
            .unwrap(),
        0
    );
}

#[test]
fn a_deletion_removes_the_record() {
    let (_directory, mut store) = store();
    store
        .write(P, C, vec![("a".into(), Some(record("a", "x")))])
        .unwrap();
    store.write(P, C, vec![("a".into(), None)]).unwrap();
    assert!(store.get(P, C, "a").unwrap().is_none());
    assert!(store.deleted_ids(P, C).unwrap().is_empty());
}

#[test]
fn a_row_this_version_cannot_read_is_kept_not_lost() {
    let (_directory, mut store) = store();
    let future = br#"{"kind":"from_the_future","id":"z","fields":{}}"#;
    store.write_one(P, C, "z", Some(future)).unwrap();
    store
        .write(P, C, vec![("a".into(), Some(record("a", "x")))])
        .unwrap();
    assert_eq!(store.list(P, C).unwrap().len(), 1);
    assert!(store.get(P, C, "z").is_err());
}

#[test]
fn a_crash_halfway_through_a_page_leaves_everything_as_it_was() {
    let (_directory, mut store) = store();
    let body = serde_json::to_vec(&record("a", "x")).unwrap();
    let result: Result<()> = store.atomic(|store| {
        store.write_one(P, C, "a", Some(&body))?;
        store.set_meta("cursor", "9")?;
        Err(Error::Invalid)
    });
    assert!(result.is_err());
    assert!(store.list(P, C).unwrap().is_empty());
    assert_eq!(store.meta("cursor").unwrap(), None);
}

#[test]
fn an_old_deletion_is_forgotten_once_settled() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("records.db");
    {
        let mut store = LocalStore::open(&path, || Ok(None)).unwrap();
        for id in ["old", "unsent", "recent"] {
            store.write_one("p", "tabs", id, Some(b"tab")).unwrap();
            store
                .connection
                .execute("UPDATE records SET version = 1 WHERE id = ?1", [id])
                .unwrap();
            store.write_one("p", "tabs", id, None).unwrap();
        }
        store
            .connection
            .execute(
                "UPDATE records SET dirty = 0, edited_at = 1 WHERE id = 'old'",
                [],
            )
            .unwrap();
        store
            .connection
            .execute("UPDATE records SET edited_at = 1 WHERE id = 'unsent'", [])
            .unwrap();
        store
            .connection
            .execute("UPDATE records SET dirty = 0 WHERE id = 'recent'", [])
            .unwrap();
    }
    let store = LocalStore::open(&path, || Ok(None)).unwrap();
    let mut left = store.deleted_ids("p", "tabs").unwrap();
    left.sort();
    assert_eq!(left, ["recent", "unsent"]);
}
