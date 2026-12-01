use std::path::Path;

use super::*;

fn lent_until(expires_at: i64) -> Grant {
    Grant {
        id: "grant-1".into(),
        agent_id: "scout".into(),
        root: PathBuf::from("/Users/ana/Projects/site"),
        caps: Caps::Read,
        kind: GrantKind::Task,
        label: String::new(),
        created_at: 0,
        expires_at,
        revoked_at: None,
    }
}

#[test]
fn a_grant_ends_at_its_time_or_the_moment_it_is_revoked() {
    let grant = lent_until(10 * MINUTE);

    assert!(grant.live(10 * MINUTE - 1));
    assert!(!grant.live(10 * MINUTE));
    assert!(!grant.live(11 * MINUTE));

    let revoked = Grant {
        revoked_at: Some(MINUTE),
        ..grant
    };
    assert!(!revoked.live(2 * MINUTE));
}

#[test]
fn a_grant_reaches_its_folder_and_below_and_nothing_beside_it() {
    let grant = lent_until(HOUR);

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
}

fn lending_store() -> (tempfile::TempDir, rusqlite::Connection) {
    let directory = tempfile::tempdir().unwrap();
    let connection = database::store::Store::at(directory.path().join("misty.db"))
        .connect()
        .unwrap();
    (directory, connection)
}

fn lend(connection: &rusqlite::Connection, agent: &str, root: &str, now: i64) -> Grant {
    let grant = fresh(
        agent,
        PathBuf::from(root),
        Caps::ReadWrite,
        GrantKind::Task,
        None,
        " Site ",
        now,
    );
    insert_on(connection, &grant).unwrap();
    grant
}

#[test]
fn a_new_grant_is_kept_with_its_caps_kind_and_end() {
    let (_directory, connection) = lending_store();
    let grant = lend(&connection, "scout", "/Users/ana/site", 1_000);
    assert_eq!(grant.label, "Site");
    assert_eq!(grant.expires_at, 1_000 + HOUR);
    let read = get_on(&connection, &grant.id).unwrap().unwrap();
    assert_eq!(read.agent_id, "scout");
    assert_eq!(read.root, PathBuf::from("/Users/ana/site"));
    assert_eq!(read.caps, Caps::ReadWrite);
    assert_eq!(read.kind, GrantKind::Task);
    assert_eq!((read.created_at, read.expires_at), (1_000, 1_000 + HOUR));
    assert!(read.revoked_at.is_none());
    assert!(get_on(&connection, "nobody").unwrap().is_none());
    let standing = fresh(
        "scout",
        PathBuf::from("/x"),
        Caps::Read,
        GrantKind::Standing,
        Some(10),
        "",
        0,
    );
    insert_on(&connection, &standing).unwrap();
    let read = get_on(&connection, &standing.id).unwrap().unwrap();
    assert_eq!(
        (read.caps, read.kind, read.expires_at),
        (Caps::Read, GrantKind::Standing, 10 * MINUTE)
    );
    assert!(insert_on(&connection, &standing)
        .unwrap_err()
        .starts_with("Misty couldn't keep its folder grants"));
}

#[test]
fn listing_keeps_to_one_agent_and_leaves_out_ended_grants() {
    let (_directory, connection) = lending_store();
    let old = lend(&connection, "scout", "/a", 0);
    let newer = lend(&connection, "scout", "/b", 10);
    let other = lend(&connection, "atlas", "/c", 20);
    let all = listed_on(&connection, None, false, 30).unwrap();
    assert_eq!(
        all.iter()
            .map(|grant| grant.id.as_str())
            .collect::<Vec<_>>(),
        [other.id.as_str(), newer.id.as_str(), old.id.as_str()]
    );
    let scouts = listed_on(&connection, Some("scout"), false, 30).unwrap();
    assert_eq!(scouts.len(), 2);
    assert!(scouts.iter().all(|grant| grant.agent_id == "scout"));
    assert_eq!(
        listed_on(&connection, Some("scout"), false, HOUR + 5)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        listed_on(&connection, Some("scout"), true, HOUR + 5)
            .unwrap()
            .len(),
        2
    );
    assert!(listed_on(&connection, Some("nobody"), true, 0)
        .unwrap()
        .is_empty());
}

#[test]
fn revoking_ends_a_grant_once() {
    let (_directory, connection) = lending_store();
    let grant = lend(&connection, "scout", "/a", 0);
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
    assert!(listed_on(&connection, Some("scout"), false, 60)
        .unwrap()
        .is_empty());
    assert_eq!(
        listed_on(&connection, Some("scout"), true, 60)
            .unwrap()
            .len(),
        1
    );
    revoke_on(&connection, "nobody", 1).unwrap();
}

#[test]
fn extending_measures_a_new_end_from_now_within_bounds() {
    let (_directory, connection) = lending_store();
    let grant = lend(&connection, "scout", "/a", 0);
    let end = extended(&grant, Some(30), 1_000).unwrap();
    assert_eq!(end, 1_000 + 30 * MINUTE);
    assert_eq!(extended(&grant, Some(100_000), 0).unwrap(), 12 * HOUR);
    set_end(&connection, &grant.id, end).unwrap();
    assert_eq!(
        get_on(&connection, &grant.id).unwrap().unwrap().expires_at,
        end
    );
    assert_eq!(
        extended(&grant, None, HOUR).unwrap_err(),
        "That grant has ended; lend the folder again."
    );
    let revoked = Grant {
        revoked_at: Some(1),
        ..grant
    };
    assert!(extended(&revoked, None, 2).is_err());
}

#[test]
fn a_remote_place_is_lent_by_its_address() {
    let grant = remote_grant(
        "scout",
        " s3://bucket/photos/ ",
        Caps::Read,
        GrantKind::Task,
        Some(5),
        "",
        0,
    )
    .unwrap();
    assert_eq!(grant.root, PathBuf::from("s3://bucket/photos"));
    assert_eq!(grant.expires_at, 5 * MINUTE);
    assert_eq!(
        remote_grant(" ", "s3://bucket", Caps::Read, GrantKind::Task, None, "", 0).unwrap_err(),
        "Pick an agent to lend this place to."
    );
    assert_eq!(
        remote_grant(
            "scout",
            "s3://bucket/../other",
            Caps::Read,
            GrantKind::Task,
            None,
            "",
            0
        )
        .unwrap_err(),
        "That address can't be lent."
    );
}

#[test]
fn only_an_existing_folder_can_be_lent_to_a_named_agent() {
    let directory = tempfile::tempdir().unwrap();
    assert_eq!(
        folder_root("  ", directory.path()).unwrap_err(),
        "Pick an agent to lend this folder to."
    );
    assert_eq!(
        folder_root("scout", &directory.path().join("gone")).unwrap_err(),
        "That folder isn't there any more."
    );
    let file = directory.path().join("note.txt");
    std::fs::write(&file, "hi").unwrap();
    assert_eq!(
        folder_root("scout", &file).unwrap_err(),
        "Only a folder can be lent to an agent."
    );
    let root = folder_root("scout", directory.path()).unwrap();
    assert!(root.is_absolute() && root.is_dir());
}

#[test]
fn a_lend_request_picks_its_caps_and_kind() {
    let plain: LendRequest =
        serde_json::from_value(serde_json::json!({ "agentId": "a", "path": "/p" })).unwrap();
    assert_eq!((plain.caps(), plain.kind()), (Caps::Read, GrantKind::Task));
    assert!(plain.label.is_empty() && plain.minutes.is_none());
    let full: LendRequest = serde_json::from_value(
        serde_json::json!({ "agentId": "a", "path": "/p", "writes": true, "standing": true, "minutes": 9, "label": "x" }),
    )
    .unwrap();
    assert_eq!(
        (full.caps(), full.kind()),
        (Caps::ReadWrite, GrantKind::Standing)
    );
    assert_eq!(full.minutes, Some(9));
}

#[test]
fn kinds_and_caps_are_stored_by_name() {
    assert_eq!(Caps::Read.as_str(), "read");
    assert_eq!(Caps::ReadWrite.as_str(), "read_write");
    assert_eq!(GrantKind::Task.as_str(), "task");
    assert_eq!(GrantKind::Standing.as_str(), "standing");
    assert_eq!(GrantKind::parse("standing"), GrantKind::Standing);
    assert_eq!(GrantKind::parse("other"), GrantKind::Task);
}
