use std::path::Path;

use super::*;

fn granted(root: &str) -> Grant {
    Grant {
        id: "grant-1".into(),
        agent_id: "scout".into(),
        root: PathBuf::from(root),
        caps: Caps::Read,
        label: String::new(),
        created_at: 0,
        revoked_at: None,
    }
}

#[test]
fn a_grant_lasts_until_it_is_removed() {
    let grant = granted("/Users/ana/Projects/site");
    assert!(grant.live());
    let removed = Grant {
        revoked_at: Some(1),
        ..grant
    };
    assert!(!removed.live());
}

#[test]
fn a_grant_reaches_its_folder_and_below_and_nothing_beside_it() {
    let grant = granted("/Users/ana/Projects/site");

    assert!(grant.holds(Path::new("/Users/ana/Projects/site")));
    assert!(grant.holds(Path::new("/Users/ana/Projects/site/src/index.ts")));
    assert!(!grant.holds(Path::new("/Users/ana/Projects/site-private/keys.txt")));
    assert!(!grant.holds(Path::new("/Users/ana/Projects")));
    assert!(!grant.holds(Path::new("/Users/ana/.ssh/id_ed25519")));
}

#[test]
fn only_a_read_write_grant_lets_an_agent_change_things() {
    assert!(!Caps::Read.writes());
    assert!(Caps::ReadWrite.writes());
    assert_eq!(Caps::parse("read_write"), Caps::ReadWrite);
    assert_eq!(Caps::parse("write"), Caps::Read);
    assert_eq!(Caps::parse(""), Caps::Read);
    assert_eq!(Caps::Read.as_str(), "read");
    assert_eq!(Caps::ReadWrite.as_str(), "read_write");
}

fn grant_store() -> (tempfile::TempDir, rusqlite::Connection) {
    let directory = tempfile::tempdir().unwrap();
    let connection = misty_core::storage::store::Store::at(directory.path().join("misty.db"))
        .connect()
        .unwrap();
    (directory, connection)
}

fn give(connection: &rusqlite::Connection, agent: &str, root: &str, now: i64) -> Grant {
    keep_on(
        connection,
        fresh(agent, PathBuf::from(root), Caps::ReadWrite, " Site ", now),
    )
    .unwrap()
}

#[test]
fn a_new_grant_is_kept_with_its_caps() {
    let (_directory, connection) = grant_store();
    let grant = give(&connection, "scout", "/Users/ana/site", 1_000);
    assert_eq!(grant.label, "Site");
    let read = get_on(&connection, &grant.id).unwrap().unwrap();
    assert_eq!(read.agent_id, "scout");
    assert_eq!(read.root, PathBuf::from("/Users/ana/site"));
    assert_eq!(read.caps, Caps::ReadWrite);
    assert_eq!(read.created_at, 1_000);
    assert!(read.revoked_at.is_none());
    assert!(get_on(&connection, "nobody").unwrap().is_none());
    assert!(insert_on(&connection, &read)
        .unwrap_err()
        .starts_with("Misty couldn't keep its folder grants"));
}

#[test]
fn giving_a_folder_again_keeps_the_one_grant_and_its_new_caps() {
    let (_directory, connection) = grant_store();
    let first = give(&connection, "scout", "/a", 0);
    let again = keep_on(
        &connection,
        fresh("scout", PathBuf::from("/a"), Caps::Read, "", 10),
    )
    .unwrap();
    assert_eq!(again.id, first.id);
    assert_eq!(again.caps, Caps::Read);
    assert_eq!(
        listed_on(&connection, Some("scout"), false).unwrap().len(),
        1
    );
    assert_eq!(
        get_on(&connection, &first.id).unwrap().unwrap().caps,
        Caps::Read
    );
}

#[test]
fn listing_keeps_to_one_agent_and_leaves_out_removed_grants() {
    let (_directory, connection) = grant_store();
    let old = give(&connection, "scout", "/a", 0);
    let newer = give(&connection, "scout", "/b", 10);
    let other = give(&connection, "atlas", "/c", 20);
    let all = listed_on(&connection, None, false).unwrap();
    assert_eq!(
        all.iter()
            .map(|grant| grant.id.as_str())
            .collect::<Vec<_>>(),
        [other.id.as_str(), newer.id.as_str(), old.id.as_str()]
    );
    revoke_on(&connection, &old.id, 30).unwrap();
    let scouts = listed_on(&connection, Some("scout"), false).unwrap();
    assert_eq!(scouts.len(), 1);
    assert_eq!(
        listed_on(&connection, Some("scout"), true).unwrap().len(),
        2
    );
    assert!(listed_on(&connection, Some("nobody"), true)
        .unwrap()
        .is_empty());
}

#[test]
fn removing_ends_a_grant_once() {
    let (_directory, connection) = grant_store();
    let grant = give(&connection, "scout", "/a", 0);
    revoke_on(&connection, &grant.id, 50).unwrap();
    assert_eq!(
        get_on(&connection, &grant.id).unwrap().unwrap().revoked_at,
        Some(50)
    );
    revoke_on(&connection, &grant.id, 90).unwrap();
    assert_eq!(
        get_on(&connection, &grant.id).unwrap().unwrap().revoked_at,
        Some(50)
    );
    revoke_on(&connection, "nobody", 1).unwrap();
}

#[test]
fn only_an_existing_folder_can_be_given_to_a_named_agent() {
    let directory = tempfile::tempdir().unwrap();
    assert_eq!(
        folder_root("  ", directory.path()).unwrap_err(),
        "Pick an agent to give this folder to."
    );
    assert_eq!(
        folder_root("scout", &directory.path().join("gone")).unwrap_err(),
        "That folder isn't there any more."
    );
    let file = directory.path().join("note.txt");
    std::fs::write(&file, "hi").unwrap();
    assert_eq!(
        folder_root("scout", &file).unwrap_err(),
        "Only a folder can be given to an agent."
    );
    let root = folder_root("scout", directory.path()).unwrap();
    assert!(root.is_absolute() && root.is_dir());
}

#[test]
fn a_grant_request_may_change_things_unless_it_says_read_only() {
    let plain: GrantRequest =
        serde_json::from_value(serde_json::json!({ "agentId": "a", "path": "/p" })).unwrap();
    assert_eq!(plain.caps(), Caps::ReadWrite);
    assert!(plain.label.is_empty());
    let read: GrantRequest = serde_json::from_value(
        serde_json::json!({ "agentId": "a", "path": "/p", "writes": false, "label": "x" }),
    )
    .unwrap();
    assert_eq!(read.caps(), Caps::Read);
}

#[cfg(unix)]
#[test]
fn a_whole_disk_or_the_home_folder_is_never_given() {
    let home = Path::new("/Users/ana");
    for root in ["/", "/Volumes/Work", "/Users", "/Users/ana"] {
        assert!(
            not_everything(Path::new(root), Some(home)).is_err(),
            "{root}"
        );
    }
    assert!(not_everything(Path::new("/Users/ana/Budget"), Some(home)).is_ok());
}
