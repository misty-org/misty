use super::*;
use crate::engines::store;
use crate::server_api::fake_server::{self, Reply};
use serde_json::json;
use std::cell::Cell;

fn context() -> Context {
    Context {
        owner: serde_json::from_value(json!({
            "account":"ada","profile":"personal","windowId":"open_1","spaceId":"one",
            "channelId":"channel","threadId":"thread","agentId":"agent","deviceId":"dev_mac",
            "lastSeq":9,"sessionVersion":3
        }))
        .unwrap(),
        label: "window-73".into(),
        epoch: 1,
        scope: "https://misty.local|ada".into(),
    }
}
fn project() -> Target {
    Target::Project {
        project_id: "p".into(),
        folder: "/work/secret".into(),
    }
}
fn fixture() -> (tempfile::TempDir, Store, String) {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap().join("repo");
    std::fs::create_dir_all(&folder).unwrap();
    let db = Store::at(dir.path().join("misty.db"));
    let name = folder.to_str().unwrap().to_string();
    store::add_project(&db, "ada", &name).unwrap();
    (dir, db, name)
}

#[test]
fn moves_detach_only_the_owned_session_and_keep_the_files() {
    let (_dir, db, folder) = fixture();
    let key = context().key();
    let before = binding::read(&db, &key).unwrap();
    assert_eq!(before.target, Target::Scratch);
    for (a, t) in [("ada", "thread"), ("ada", "other"), ("bob", "thread")] {
        store::keep_session(&db, a, t, "claude", "/prior", "prior").unwrap();
    }
    assert!(allow_adoption(&db, "ada", "thread", "claude", "prior").unwrap());
    let file = Path::new(&folder).join("local.txt");
    std::fs::write(&file, "local").unwrap();
    let target = Target::Directory {
        folder: folder.clone(),
    };
    let next = binding::change(&db, &key, &before, target.clone(), &[], || Ok(())).unwrap();
    assert_eq!(
        binding::resolve(&db, &key, &next, &[]).unwrap(),
        Path::new(&folder)
    );
    assert_ne!(next.revision, before.revision);
    assert!(store::chat_session(&db, "ada", "thread").is_none());
    assert!(store::chat_session(&db, "bob", "thread").is_some());
    assert!(store::chat_session(&db, "ada", "other").is_some());
    assert!(allow_adoption(&db, "ada", "thread", "claude", "prior").is_err());
    store::keep_session(&db, "ada", "thread", "codex", &folder, "current").unwrap();
    assert!(!allow_adoption(&db, "ada", "thread", "codex", "current").unwrap());
    assert!(binding::change(&db, &key, &before, Target::Scratch, &[], || Ok(())).is_err());
    assert_eq!(
        binding::change(&db, &key, &next, target, &[], || Ok(())).unwrap(),
        next
    );
    assert!(store::chat_session(&db, "ada", "thread").is_some());
    store::remove_project(&db, "ada", &folder).unwrap();
    assert!(binding::resolve(&db, &key, &next, &[]).is_err());
    let cleared = binding::change(&db, &key, &next, Target::Scratch, &[], || Ok(())).unwrap();
    assert_ne!(cleared.revision, before.revision);
    assert!(allow_adoption(&db, "ada", "thread", "claude", "prior").is_err());
    store::keep_run_session(
        &db,
        "ada",
        "thread",
        "claude",
        &folder,
        "delayed",
        Some(&next.revision),
    )
    .unwrap();
    assert!(store::chat_session(&db, "ada", "thread").is_none());
    store::keep_run_session(
        &db,
        "ada",
        "thread",
        "claude",
        "/new",
        "ok",
        Some(&cleared.revision),
    )
    .unwrap();
    assert_eq!(store::chat_session(&db, "ada", "thread").unwrap().1, "ok");
    store::forget_chat(&db, "ada", "thread").unwrap();
    assert!(binding::lookup(&db, "ada", "thread").unwrap().is_none());
    assert_eq!(std::fs::read_to_string(file).unwrap(), "local");
}

#[test]
fn changed_window_rolls_back_the_move_and_session_detach() {
    let (_dir, db, folder) = fixture();
    let key = context().key();
    let before = binding::read(&db, &key).unwrap();
    store::keep_session(&db, "ada", "thread", "claude", "/prior", "prior").unwrap();
    let checks = Cell::new(0);
    let check = || {
        checks.set(checks.get() + 1);
        if checks.get() == 2 {
            Err(CHANGED.to_string())
        } else {
            Ok(())
        }
    };
    assert!(binding::change(&db, &key, &before, Target::Directory { folder }, &[], check).is_err());
    assert_eq!(checks.get(), 2);
    assert_eq!(binding::read(&db, &key).unwrap(), before);
    assert_eq!(
        store::chat_session(&db, "ada", "thread").unwrap().1,
        "prior"
    );
}

#[test]
fn location_is_bound_to_server_account_profile_device_space_channel_agent_and_grant() {
    let (_dir, db, folder) = fixture();
    let key = context().key();
    let before = binding::read(&db, &key).unwrap();
    let target = Target::Project {
        project_id: "mine".into(),
        folder: folder.clone(),
    };
    let protected = [PathBuf::from(&folder)];
    assert!(binding::change(&db, &key, &before, target.clone(), &protected, || Ok(())).is_err());
    let current = binding::change(&db, &key, &before, target, &[], || Ok(())).unwrap();
    assert!(binding::resolve(&db, &key, &current, &protected).is_err());
    for name in ["scope", "profile", "space", "agent", "channel"] {
        let mut other = serde_json::to_value(&key).unwrap();
        other[name] = json!("other");
        let other = serde_json::from_value(other).unwrap();
        assert!(binding::read(&db, &other).is_err());
        assert!(binding::resolve(&db, &other, &current, &[]).is_err());
    }
    assert!(binding::lookup(&db, "bob", "thread").unwrap().is_none());
    let mut rotated = context();
    rotated.owner.device_id = "dev_rotated".into();
    let reset = binding::read(&db, &rotated.key()).unwrap();
    assert_eq!(reset.target, Target::Scratch);
    assert!(binding::resolve(&db, &rotated.key(), &current, &[]).is_err());
    let new_target = Target::Directory {
        folder: folder.clone(),
    };
    assert!(binding::change(&db, &rotated.key(), &reset, new_target, &[], || Ok(())).is_ok());
    assert!(binding::resolve(&db, &key, &current, &[]).is_err());
    for folder in ["relative", "/work/a/../b", "/work/b\n", "/work/./b"] {
        assert!(Target::Directory {
            folder: folder.into()
        }
        .validate()
        .is_err());
    }
    assert!(serde_json::from_value::<Target>(
        json!({"kind":"project","projectId":"p","folder":folder,"grant":true})
    )
    .is_err());
}

#[test]
fn moves_and_launches_serialize_per_thread() {
    let held = reserve("workspace-user", "one").unwrap();
    assert!(reserve("workspace-user", "one").is_err());
    assert!(reserve("workspace-user", "two").is_ok());
    drop(held);
    assert!(reserve("workspace-user", "one").is_ok());
}

#[test]
fn only_a_local_user_turn_can_use_a_binding() {
    let ctx = context();
    let body = json!({"account":"ada","trigger":"message","execution_mode":"user","profile":"personal","space_id":"one","agent_id":"agent",
        "window_label":"window-73","conversation_id":"thread","origin_device_id":"device_mac",
        "engine":{"space":"one","channel":"channel","id":"claude"}});
    assert!(ctx.owner.matches_launch(&body, &ctx.label));
    assert!(!ctx.owner.matches_launch(&body, "window-74"));
    for (name, value) in [
        ("hosted", json!(true)),
        ("parent_run_id", json!("worker")),
        ("private_worktree", json!("/other")),
        ("resumed_from", json!("foreign")),
        ("origin_device_id", Value::Null),
        ("trigger", json!("delegated")),
        ("profile", json!("other")),
        ("agent_id", json!("another")),
        ("conversation_id", json!("other")),
    ] {
        let mut other = body.clone();
        other[name] = value;
        assert!(!ctx.owner.matches_launch(&other, &ctx.label));
    }
}

fn thread() -> Value {
    json!({"id":"thread","space_id":"one","conversation_id":"channel","maker_user_id":"ada",
        "members":[],"environment_revision":0,"imported":false,"importing":false,
        "queued":0,"session_version":3,"last_seq":9})
}
async fn server(row: Value, personal: bool, audience: &'static str) -> fake_server::Fake {
    fake_server::start(move|seen,_| {
        let response=match seen.path.as_str(){
            "/v1/spaces"=>json!({"spaces":[{"id":"one","owner_user_id":"ada","is_personal":personal}]}),
            "/v1/spaces/one/conversations"=>json!({"conversations":[{"id":"channel","space_id":"one","created_by_user_id":"ada","kind":"agent","agent_id":"agent",
                "audience":audience,"readable":true,"permissions":["messages.write"],"participants":[{"user_id":"ada"}]}]}),
            "/v1/spaces/one/projects"=>json!({"projects":[{"id":"p","space_id":"one","role":"admin","owner_user_id":"ada"}]}),
            "/v1/spaces/one/conversations/channel/agent-threads"=>json!({"threads":[row]}),
            _=>return Reply::json(404,json!({})),
        }; Reply::json(200,response)
    }).await
}

#[tokio::test]
async fn authenticated_move_checks_send_no_local_paths_and_require_a_private_space() {
    let ctx = context();
    for (personal, audience, expected) in [
        (true, "single", true),
        (false, "single", false),
        (true, "all", false),
    ] {
        let fake = server(thread(), personal, audience).await;
        let api = fake.signed_in("ada");
        assert_eq!(
            ctx.fetch(&api, Some(&project()), None).await.is_ok(),
            expected
        );
        assert!(fake
            .seen()
            .iter()
            .all(|s| s.method == "GET" && s.body.is_empty() && !s.path.contains("secret")));
        assert_eq!(fake.seen().len(), if expected { 4 } else { 2 });
    }
}

#[test]
fn stale_queued_imported_or_leased_threads_do_not_move() {
    let ctx = context();
    let verify = |row, running: bool| {
        ctx.owner
            .thread(&json!({"threads":[row]}), running.then_some("msg"))
    };
    assert!(verify(thread(), false).is_ok());
    for (name, value) in [
        ("queued", json!(1)),
        ("imported", json!(true)),
        ("environment_revision", json!(1)),
        ("lease_user_id", json!("ada")),
        ("members", json!(["ada", "eve"])),
        ("last_seq", json!(10)),
        ("session_version", json!(2)),
        ("maker_user_id", json!("eve")),
    ] {
        let mut row = thread();
        row[name] = value;
        assert!(verify(row, false).is_err());
    }
    let mut running = thread();
    assert!(verify(running.clone(), true).is_err());
    running["lease_user_id"] = json!("ada");
    running["run_message_id"] = json!("msg");
    running["run_sender_user_id"] = json!("ada");
    assert!(verify(running.clone(), true).is_ok());
    assert!(verify(running.clone(), false).is_err());
    assert!(ctx
        .owner
        .thread(&json!({"threads":[running]}), Some("different"))
        .is_err());
    running["run_sender_user_id"] = json!("eve");
    assert!(verify(running, true).is_err());
}

#[test]
fn promotion_preserves_the_session_files_and_permissions_and_refuses_shared_scratch() {
    let dir = tempfile::tempdir().unwrap();
    let db = Store::at(dir.path().join("db").join("misty.db"));
    let key = context().key();
    let before = binding::read(&db, &key).unwrap();
    let safe = || promotion::managed(&db, &key, &before, "thread");
    assert!(safe().is_err());
    let path = crate::engines::chat_folder::working_folder(&db, "thread").unwrap();
    std::fs::write(path.join("notes"), "keep").unwrap();
    store::keep_session(
        &db,
        "ada",
        "thread",
        "codex",
        path.to_str().unwrap(),
        "retained",
    )
    .unwrap();
    safe().unwrap();
    let conn = db.connect().unwrap();
    assert!(!store::in_linked_project(&conn, "ada", &path).unwrap());
    for (child, parent) in [("thread", "other"), ("archived", "thread")] {
        conn.execute(
            "INSERT INTO chat_side_chats(thread,parent) VALUES(?1,?2)",
            [child, parent],
        )
        .unwrap();
        assert!(safe().is_err());
        conn.execute("DELETE FROM chat_side_chats", []).unwrap();
    }
    #[cfg(unix)]
    {
        let alias = path.with_file_name("sibling");
        std::os::unix::fs::symlink(&path, &alias).unwrap();
        assert!(safe().is_err());
        std::fs::remove_file(alias).unwrap();
    }
    safe().unwrap();
    let stale = Snapshot {
        revision: "outdated".into(),
        target: Target::Scratch,
    };
    assert!(promotion::managed(&db, &key, &stale, "thread").is_err());
    let moved = Snapshot {
        revision: before.revision.clone(),
        target: project(),
    };
    assert!(promotion::managed(&db, &key, &moved, "thread").is_err());
    assert_eq!(std::fs::read_to_string(path.join("notes")).unwrap(), "keep");
    assert_eq!(
        store::chat_session(&db, "ada", "thread").unwrap().1,
        "retained"
    );
    assert_eq!(binding::read(&db, &key).unwrap(), before);
}

#[tokio::test]
async fn promotion_submits_only_the_approved_metadata_and_checks_identity() {
    for correct in [true, false] {
        let fake=fake_server::start(move|_,_|Reply::json(200,json!({
            "space_id":"one","thread_id":if correct{"thread"}else{"foreign"},"project_id":"project"
        }))).await;
        let api = fake.signed_in("ada");
        let owner = context().owner;
        assert!(promotion::create(&owner, &api, " ").await.is_err());
        assert_eq!(
            promotion::create(&owner, &api, "Roadmap").await.is_ok(),
            correct
        );
        let requests = fake.seen();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "POST");
        assert_eq!(
            requests[0].path,
            "/v1/spaces/one/conversations/channel/agent-threads/thread/project"
        );
        assert_eq!(
            requests[0].json(),
            json!({"name":"Roadmap","last_seq":9,"session_version":3,"agent_id":"agent"})
        );
    }
}

#[tokio::test]
async fn empty_thread_creation_sends_no_title_transcript_or_provider_id() {
    let fake = fake_server::start(move |_, _| {
        Reply::json(
            201,
            json!({
                "id": "thread_new",
                "space_id": "one",
                "conversation_id": "channel",
                "maker_user_id": "ada",
                "imported": false,
                "importing": false,
                "last_seq": 0,
                "session_version": 0,
                "queued": 0,
                "environment_revision": 0,
                "members": ["ada"]
            }),
        )
    })
    .await;
    let api = fake.signed_in("ada");
    let created = resume::create_empty_thread(&api, "ada", "one", "channel")
        .await
        .unwrap();
    assert_eq!(created, "thread_new");
    let seen = fake.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/v1/spaces/one/conversations/channel/agent-threads");
    assert_eq!(seen[0].json(), json!({"open": false, "imported": false}));
}

#[test]
fn native_session_binding_keeps_provider_id_local_blocks_duplicates_and_detaches_on_move_or_forget() {
    let (_dir, db, folder) = fixture();
    let key = context().key();
    let uuid = "123e4567-e89b-42d3-a456-426614174000";
    let cursor: crate::engines::providers::session_history::cursor::Cursor =
        serde_json::from_value(json!({
            "id": uuid,
            "path": "/tmp/fake.jsonl",
            "length": 10,
            "digest": "0".repeat(64)
        }))
        .unwrap();
    store::keep_session(&db, "ada", "thread", "claude", "/old", "old-session").unwrap();
    resume::commit_binding(&db, &key, "p", &folder, "claude", &cursor, &[], || Ok(())).unwrap();
    // Binding clears engine_sessions and marks the thread native-bound.
    assert!(store::chat_session(&db, "ada", "thread").is_none());
    assert!(is_native_bound(&db, "ada", "thread"));
    // Duplicate source binding for the same account/engine/session is rejected.
    let mut second_key = key.clone();
    second_key.thread = "thread_2".into();
    assert!(
        resume::commit_binding(&db, &second_key, "p", &folder, "claude", &cursor, &[], || Ok(()))
            .is_err()
    );
    // keep_run_session never writes the provider ID into engine_sessions for a native-bound thread.
    let snap = binding::read(&db, &key).unwrap();
    store::keep_run_session(
        &db,
        "ada",
        "thread",
        "claude",
        &folder,
        uuid,
        Some(&snap.revision),
    )
    .unwrap();
    assert!(store::chat_session(&db, "ada", "thread").is_none());
    // allow_adoption refuses adopting a foreign server session onto the bound thread.
    assert!(allow_adoption(&db, "ada", "thread", "claude", uuid).is_err());
    // Moving the workspace detaches the native session binding atomically.
    let moved = binding::change(&db, &key, &snap, Target::Scratch, &[], || Ok(())).unwrap();
    assert!(!is_native_bound(&db, "ada", "thread"));
    assert_eq!(moved.target, Target::Scratch);
    // After detachment, re-binding to a new thread succeeds, and forget_chat removes it.
    resume::commit_binding(&db, &second_key, "p", &folder, "claude", &cursor, &[], || Ok(()))
        .unwrap();
    assert!(is_native_bound(&db, "ada", "thread_2"));
    store::forget_chat(&db, "ada", "thread_2").unwrap();
    assert!(!is_native_bound(&db, "ada", "thread_2"));
}
