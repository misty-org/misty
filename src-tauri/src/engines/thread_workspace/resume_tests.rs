use super::*;
use crate::engines::providers::session_history::cursor::Cursor;
use crate::engines::store;
use crate::server_api::fake_server::{self, Reply, Seen};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const SESSION_UUID: &str = "123e4567-e89b-42d3-a456-426614174000";

fn test_cursor(path: &str, len: usize, digest: String) -> Cursor {
    serde_json::from_value(json!({
        "id": SESSION_UUID,
        "path": path,
        "length": len,
        "digest": digest
    }))
    .unwrap()
}

fn default_cursor() -> Cursor {
    test_cursor("/tmp/fake.jsonl", 10, "0".repeat(64))
}

fn fixture_store() -> (tempfile::TempDir, std::path::PathBuf, Store, String) {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap().join("repo");
    std::fs::create_dir_all(&folder).unwrap();
    let db_path = dir.path().join("misty.db");
    let db = Store::at(db_path.clone());
    let name = folder.to_str().unwrap().to_string();
    store::add_project(&db, "ada", &name).unwrap();
    (dir, db_path, db, name)
}

fn make_key(thread: &str) -> binding::Key {
    binding::Key {
        scope: "https://misty.local|ada".into(),
        account: "ada".into(),
        profile: "personal".into(),
        space: "one".into(),
        channel: "channel".into(),
        thread: thread.into(),
        agent: "agent".into(),
        device: "dev_mac".into(),
    }
}

fn make_target(folder: &str, cursor: Cursor) -> resume::BindTarget {
    resume::BindTarget {
        server_scope: "https://misty.local|ada".into(),
        account: "ada".into(),
        profile: "personal".into(),
        space_id: "one".into(),
        project_id: "p".into(),
        folder: folder.into(),
        engine: "claude".into(),
        channel_id: "channel".into(),
        agent_id: "agent".into(),
        device_id: "dev_mac".into(),
        cursor,
    }
}

fn spaces_json() -> Value {
    json!({"spaces":[{"id":"one","owner_user_id":"ada","is_personal":true}]})
}

fn private_channel_row(id: &str, agent: &str) -> Value {
    json!({
        "id": id,
        "space_id": "one",
        "kind": "agent",
        "agent_id": agent,
        "audience": "single",
        "created_by_user_id": "ada",
        "readable": true,
        "archived_at": null,
        "project_member": true,
        "agent_unavailable": null,
        "permissions": ["messages.write"],
        "participants": [{"user_id": "ada"}]
    })
}

fn projects_json() -> Value {
    json!({"projects":[{"id":"p","space_id":"one","archived_at":null,"owner_user_id":"ada","role":"admin"}]})
}

fn live_thread_row(id: &str, channel: &str) -> Value {
    json!({
        "id": id,
        "space_id": "one",
        "conversation_id": channel,
        "maker_user_id": "ada",
        "imported": false,
        "importing": false,
        "last_seq": 0,
        "session_version": 0,
        "queued": 0,
        "environment_revision": 0,
        "lease_user_id": null,
        "run_message_id": null,
        "active_turn_id": null,
        "run_sender_user_id": null,
        "members": ["ada"]
    })
}

fn post_count(seen: &[Seen]) -> usize {
    seen.iter()
        .filter(|r| r.method == "POST" && r.path.ends_with("/agent-threads"))
        .count()
}

fn assert_no_provider_leak(seen: &[Seen]) {
    for req in seen {
        assert!(!req.path.contains(SESSION_UUID), "provider id in path");
        assert!(
            !String::from_utf8_lossy(&req.body).contains(SESSION_UUID),
            "provider id in body"
        );
        for (_, val) in &req.headers {
            assert!(!val.contains(SESSION_UUID), "provider id in header");
        }
    }
}

fn count_attempts(db: &Store) -> i64 {
    let conn = db.connect().unwrap();
    let exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='engine_thread_native_session_attempts')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    if !exists {
        return 0;
    }
    conn.query_row(
        "SELECT COUNT(*) FROM engine_thread_native_session_attempts",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

async fn start_raw_drop_server(
    drop_on_method: &'static str,
    drop_on_suffix: &'static str,
    created_by_key: Arc<Mutex<HashMap<String, String>>>,
    post_hits: Arc<AtomicUsize>,
    drop_first_only: bool,
) -> (url::Url, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = url::Url::parse(&format!("http://{addr}/v1")).unwrap();
    let handle = tokio::spawn(async move {
        let mut dropped = false;
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let mut buf = vec![0u8; 8192];
            let Ok(n) = socket.read(&mut buf).await else {
                continue;
            };
            if n == 0 {
                continue;
            }
            let raw = String::from_utf8_lossy(&buf[..n]);
            let mut lines = raw.lines();
            let first = lines.next().unwrap_or("");
            let mut parts = first.split_whitespace();
            let method = parts.next().unwrap_or("");
            let path = parts.next().unwrap_or("");
            let mut idem = String::new();
            for line in lines {
                if let Some((k, v)) = line.split_once(':') {
                    if k.eq_ignore_ascii_case("idempotency-key") {
                        idem = v.trim().to_owned();
                    }
                }
            }
            if method == "POST" && path.ends_with("/agent-threads") {
                post_hits.fetch_add(1, Ordering::SeqCst);
                let tid = {
                    let mut map = created_by_key.lock().unwrap();
                    let next = map.len() + 1;
                    map.entry(idem.clone())
                        .or_insert_with(|| format!("thread_once_{next}"))
                        .clone()
                };
                if drop_on_method == "POST" && path.ends_with(drop_on_suffix) && (!drop_first_only || !dropped) {
                    dropped = true;
                    drop(socket);
                    continue;
                }
                let body = live_thread_row(&tid, "channel").to_string();
                let resp = format!(
                    "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                continue;
            }
            if method == drop_on_method && path.ends_with(drop_on_suffix) && (!drop_first_only || !dropped) {
                dropped = true;
                drop(socket);
                continue;
            }
            let body = if path.ends_with("/spaces") {
                spaces_json().to_string()
            } else if path.ends_with("/conversations") {
                json!({"conversations":[private_channel_row("channel", "agent")]}).to_string()
            } else if path.ends_with("/projects") {
                projects_json().to_string()
            } else {
                json!({"threads":[]}).to_string()
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = socket.write_all(resp.as_bytes()).await;
        }
    });
    (base, handle)
}

#[tokio::test]
async fn ambiguous_thread_list_errors_and_paginated_or_malformed_responses_preserve_binding() {
    let cases: Vec<(&str, Reply)> = vec![
        ("408 timeout", Reply::json(408, json!({"code":"timeout"}))),
        ("504 timeout", Reply::json(504, json!({"code":"gateway_timeout"}))),
        ("403 forbidden", Reply::json(403, json!({"code":"forbidden"}))),
        ("404 anti-enum", Reply::json(404, json!({"code":"not_found"}))),
        ("500 error", Reply::json(500, json!({"code":"internal"}))),
        ("malformed json", Reply::bytes(200, b"{not json")),
        ("threads not array", Reply::json(200, json!({"threads":"nope"}))),
        ("thread item not object", Reply::json(200, json!({"threads":[123]}))),
        ("thread empty id", Reply::json(200, json!({"threads":[{"id":""}]}))),
        (
            "duplicate thread ids",
            Reply::json(
                200,
                json!({"threads":[live_thread_row("thread", "channel"), live_thread_row("thread", "channel")]}),
            ),
        ),
        ("has_more true", Reply::json(200, json!({"threads":[],"has_more":true}))),
        ("hasMore true", Reply::json(200, json!({"threads":[],"hasMore":true}))),
        ("truncated true", Reply::json(200, json!({"threads":[],"truncated":true}))),
        ("partial true", Reply::json(200, json!({"threads":[],"partial":true}))),
        ("has_more string", Reply::json(200, json!({"threads":[],"has_more":"yes"}))),
        ("next_cursor", Reply::json(200, json!({"threads":[],"next_cursor":"c1"}))),
        ("next_before", Reply::json(200, json!({"threads":[],"next_before":"b1"}))),
        ("next_page_token", Reply::json(200, json!({"threads":[],"next_page_token":"t1"}))),
        (
            "shared thread extra member",
            Reply::json(
                200,
                json!({"threads":[{
                    "id":"thread","space_id":"one","conversation_id":"channel",
                    "maker_user_id":"ada","imported":false,"importing":false,
                    "environment_revision":0,"members":["ada","eve"]
                }]}),
            ),
        ),
        (
            "changed environment_revision",
            Reply::json(
                200,
                json!({"threads":[{
                    "id":"thread","space_id":"one","conversation_id":"channel",
                    "maker_user_id":"ada","imported":false,"importing":false,
                    "environment_revision":1,"members":["ada"]
                }]}),
            ),
        ),
        (
            "imported true",
            Reply::json(
                200,
                json!({"threads":[{
                    "id":"thread","space_id":"one","conversation_id":"channel",
                    "maker_user_id":"ada","imported":true,"importing":false,
                    "environment_revision":0,"members":["ada"]
                }]}),
            ),
        ),
    ];

    for (label, reply) in cases {
        let (_dir, _db_path, db, folder) = fixture_store();
        let cursor = default_cursor();
        let key = make_key("thread");
        resume::commit_binding(&db, &key, "p", &folder, "claude", &cursor, &[], || Ok(())).unwrap();
        let reply_status = reply.status;
        let reply_headers = reply.headers.clone();
        let reply_body = reply.body.clone();
        let fake = fake_server::start(move |req, _| {
            if req.path.ends_with("/spaces") {
                Reply::json(200, spaces_json())
            } else if req.path.ends_with("/conversations") {
                Reply::json(200, json!({"conversations":[private_channel_row("channel", "agent")]}))
            } else if req.path.ends_with("/projects") {
                Reply::json(200, projects_json())
            } else if req.method == "GET" && req.path.ends_with("/agent-threads") {
                Reply {
                    status: reply_status,
                    headers: reply_headers.clone(),
                    body: reply_body.clone(),
                }
            } else {
                Reply::json(201, live_thread_row("thread_dup", "channel"))
            }
        })
        .await;
        let api = fake.signed_in("ada");
        let target = make_target(&folder, cursor);
        let res = resume::bind_session_core(&db, &api, &target, &[], || Ok(())).await;
        assert!(res.is_err(), "case {label} should fail safely");
        assert_eq!(post_count(&fake.seen()), 0, "case {label} created duplicate thread");
        let conn = db.connect().unwrap();
        let stored = resume::load_by_source(&conn, "ada", "claude", SESSION_UUID)
            .unwrap()
            .expect("original binding must be preserved");
        assert_eq!(stored.owner.thread, "thread", "case {label} altered binding");
    }

    // Raw TCP transport drop (status 0) on GET .../agent-threads preserves binding
    let (_dir, _db_path, db, folder) = fixture_store();
    let cursor = default_cursor();
    let key = make_key("thread");
    resume::commit_binding(&db, &key, "p", &folder, "claude", &cursor, &[], || Ok(())).unwrap();
    let created = Arc::new(Mutex::new(HashMap::new()));
    let posts = Arc::new(AtomicUsize::new(0));
    let (base, handle) = start_raw_drop_server("GET", "/agent-threads", created, posts.clone(), false).await;
    crate::account::session::sign_in_for_tests(&base, "ada");
    let api = crate::server_api::Server::new(base, "ada".into()).unwrap();
    let res = resume::bind_session_core(&db, &api, &make_target(&folder, cursor), &[], || Ok(())).await;
    handle.abort();
    assert!(res.is_err());
    assert_eq!(posts.load(Ordering::SeqCst), 0);
    assert!(is_native_bound(&db, "ada", "thread"));
}

#[tokio::test]
async fn corrupt_local_read_wrong_scope_and_revoked_channel_preserve_binding() {
    // 1. Corrupt local workspace row -> binding::read fails -> Unknown -> keep binding
    let (_dir, _db_path, db, folder) = fixture_store();
    let cursor = default_cursor();
    let key = make_key("thread");
    resume::commit_binding(&db, &key, "p", &folder, "claude", &cursor, &[], || Ok(())).unwrap();
    {
        let conn = db.connect().unwrap();
        conn.execute(
            "UPDATE engine_thread_workspaces SET snapshot='{corrupt' WHERE account='ada' AND thread_id='thread'",
            [],
        )
        .unwrap();
    }
    let fake = fake_server::start(move |req, _| {
        if req.path.ends_with("/spaces") {
            Reply::json(200, spaces_json())
        } else if req.path.ends_with("/conversations") {
            Reply::json(200, json!({"conversations":[private_channel_row("channel", "agent")]}))
        } else if req.path.ends_with("/projects") {
            Reply::json(200, projects_json())
        } else {
            Reply::json(200, json!({"threads":[]}))
        }
    })
    .await;
    let api = fake.signed_in("ada");
    assert!(
        resume::bind_session_core(&db, &api, &make_target(&folder, cursor.clone()), &[], || Ok(()))
            .await
            .is_err()
    );
    assert_eq!(post_count(&fake.seen()), 0);
    assert!(is_native_bound(&db, "ada", "thread"));

    // 2. Wrong scope (different project_id) -> keep binding, 0 POSTs
    let (_dir2, _db_path2, db2, folder2) = fixture_store();
    resume::commit_binding(&db2, &key, "p", &folder2, "claude", &cursor, &[], || Ok(())).unwrap();
    let fake2 = fake_server::start(move |req, _| {
        if req.path.ends_with("/spaces") {
            Reply::json(200, spaces_json())
        } else if req.path.ends_with("/conversations") {
            Reply::json(200, json!({"conversations":[private_channel_row("channel", "agent")]}))
        } else if req.path.ends_with("/projects") {
            Reply::json(
                200,
                json!({"projects":[{"id":"p2","space_id":"one","archived_at":null,"owner_user_id":"ada","role":"admin"}]}),
            )
        } else {
            Reply::json(200, json!({"threads":[]}))
        }
    })
    .await;
    let api2 = fake2.signed_in("ada");
    let mut wrong_scope = make_target(&folder2, cursor.clone());
    wrong_scope.project_id = "p2".into();
    assert!(resume::bind_session_core(&db2, &api2, &wrong_scope, &[], || Ok(())).await.is_err());
    assert_eq!(post_count(&fake2.seen()), 0);
    assert!(is_native_bound(&db2, "ada", "thread"));

    // 3. Revoked bound channel (readable:false / project_member:false / absent) while target channel is valid -> keep binding!
    for bad_bound_channel in [
        Some(json!({
            "id":"old_ch","space_id":"one","kind":"agent","agent_id":"old_agent","audience":"single",
            "created_by_user_id":"ada","readable":false,"archived_at":null,"project_member":true,
            "agent_unavailable":null,"permissions":["messages.write"],"participants":[{"user_id":"ada"}]
        })),
        Some(json!({
            "id":"old_ch","space_id":"one","kind":"agent","agent_id":"old_agent","audience":"single",
            "created_by_user_id":"ada","readable":true,"archived_at":null,"project_member":false,
            "agent_unavailable":null,"permissions":["messages.write"],"participants":[{"user_id":"ada"}]
        })),
        None,
    ] {
        let (_dir3, _db_path3, db3, folder3) = fixture_store();
        let mut old_key = make_key("thread_old");
        old_key.channel = "old_ch".into();
        old_key.agent = "old_agent".into();
        resume::commit_binding(&db3, &old_key, "p", &folder3, "claude", &cursor, &[], || Ok(()))
            .unwrap();
        let mut convs = vec![private_channel_row("channel", "agent")];
        if let Some(row) = bad_bound_channel {
            convs.push(row);
        }
        let fake3 = fake_server::start(move |req, _| {
            if req.path.ends_with("/spaces") {
                Reply::json(200, spaces_json())
            } else if req.path.ends_with("/conversations") {
                Reply::json(200, json!({"conversations": convs}))
            } else if req.path.ends_with("/projects") {
                Reply::json(200, projects_json())
            } else {
                Reply::json(200, json!({"threads":[]}))
            }
        })
        .await;
        let api3 = fake3.signed_in("ada");
        assert!(
            resume::bind_session_core(&db3, &api3, &make_target(&folder3, cursor.clone()), &[], || Ok(()))
                .await
                .is_err()
        );
        assert_eq!(post_count(&fake3.seen()), 0);
        assert!(is_native_bound(&db3, "ada", "thread_old"));
    }
}

#[tokio::test]
async fn verified_live_reuse_authoritative_deletion_stale_revision_and_real_detach() {
    // 1. Verified live reuse -> created: false, 0 POSTs
    let (_dir, _db_path, db, folder) = fixture_store();
    let cursor = default_cursor();
    let key = make_key("thread");
    resume::commit_binding(&db, &key, "p", &folder, "claude", &cursor, &[], || Ok(())).unwrap();
    let fake_live = fake_server::start(move |req, _| {
        if req.path.ends_with("/spaces") {
            Reply::json(200, spaces_json())
        } else if req.path.ends_with("/conversations") {
            Reply::json(200, json!({"conversations":[private_channel_row("channel", "agent")]}))
        } else if req.path.ends_with("/projects") {
            Reply::json(200, projects_json())
        } else {
            Reply::json(200, json!({"threads":[live_thread_row("thread", "channel")]}))
        }
    })
    .await;
    let api_live = fake_live.signed_in("ada");
    let reused = resume::bind_session_core(&db, &api_live, &make_target(&folder, cursor.clone()), &[], || Ok(()))
        .await
        .unwrap();
    assert_eq!(reused.thread_id, "thread");
    assert!(!reused.created);
    assert_eq!(post_count(&fake_live.seen()), 0);

    // 2. Stale revision checks in forget_conn_if_revision
    let expected_target = Target::Project {
        project_id: "p".into(),
        folder: folder.clone(),
    };
    let snap = binding::read(&db, &key).unwrap();
    {
        let mut conn = db.connect().unwrap();
        assert!(resume_check::forget_conn_if_revision(
            &mut conn,
            &key,
            &expected_target,
            "wrong-rev",
            false
        )
        .is_err());
        assert!(resume_check::forget_conn_if_revision(
            &mut conn,
            &key,
            &expected_target,
            &snap.revision,
            true
        )
        .is_err());
    }
    assert!(is_native_bound(&db, "ada", "thread"));

    // 3. Authoritative remote deletion (complete valid {"threads":[]}) -> cleans and creates 1 new thread
    let fake_del = fake_server::start(move |req, _| {
        if req.path.ends_with("/spaces") {
            Reply::json(200, spaces_json())
        } else if req.path.ends_with("/conversations") {
            Reply::json(200, json!({"conversations":[private_channel_row("channel", "agent")]}))
        } else if req.path.ends_with("/projects") {
            Reply::json(200, projects_json())
        } else if req.method == "GET" && req.path.ends_with("/agent-threads") {
            Reply::json(200, json!({"threads":[live_thread_row("other_thread", "channel")]}))
        } else {
            Reply::json(201, live_thread_row("thread_rebound", "channel"))
        }
    })
    .await;
    let api_del = fake_del.signed_in("ada");
    let rebound = resume::bind_session_core(&db, &api_del, &make_target(&folder, cursor.clone()), &[], || Ok(()))
        .await
        .unwrap();
    assert_eq!(rebound.thread_id, "thread_rebound");
    assert!(rebound.created);
    assert_eq!(post_count(&fake_del.seen()), 1);
    assert!(!is_native_bound(&db, "ada", "thread"));
    assert!(is_native_bound(&db, "ada", "thread_rebound"));

    // 4. Real explicit detach via binding::change -> rebinds cleanly
    let rebound_key = make_key("thread_rebound");
    let rebound_snap = binding::read(&db, &rebound_key).unwrap();
    binding::change(&db, &rebound_key, &rebound_snap, Target::Scratch, &[], || Ok(())).unwrap();
    assert!(!is_native_bound(&db, "ada", "thread_rebound"));
    let fake_after_detach = fake_server::start(move |req, _| {
        if req.path.ends_with("/spaces") {
            Reply::json(200, spaces_json())
        } else if req.path.ends_with("/conversations") {
            Reply::json(200, json!({"conversations":[private_channel_row("channel", "agent")]}))
        } else if req.path.ends_with("/projects") {
            Reply::json(200, projects_json())
        } else {
            Reply::json(201, live_thread_row("thread_after_detach", "channel"))
        }
    })
    .await;
    let api_detach = fake_after_detach.signed_in("ada");
    let after_detach =
        resume::bind_session_core(&db, &api_detach, &make_target(&folder, cursor), &[], || Ok(()))
            .await
            .unwrap();
    assert_eq!(after_detach.thread_id, "thread_after_detach");
    assert!(after_detach.created);
    assert_eq!(post_count(&fake_after_detach.seen()), 1);
}

#[tokio::test]
async fn concurrent_attempts_converge_on_one_thread() {
    let (_dir, _db_path, db, folder) = fixture_store();
    let cursor = default_cursor();
    let threads: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let threads_ref = threads.clone();
    let fake = fake_server::start(move |req, _| {
        if req.path.ends_with("/spaces") {
            Reply::json(200, spaces_json())
        } else if req.path.ends_with("/conversations") {
            Reply::json(200, json!({"conversations":[private_channel_row("channel", "agent")]}))
        } else if req.path.ends_with("/projects") {
            Reply::json(200, projects_json())
        } else if req.method == "POST" && req.path.ends_with("/agent-threads") {
            std::thread::sleep(std::time::Duration::from_millis(60));
            let mut list = threads_ref.lock().unwrap();
            let row = live_thread_row(&format!("thread_c_{}", list.len() + 1), "channel");
            list.push(row.clone());
            Reply::json(201, row)
        } else {
            let list = threads_ref.lock().unwrap().clone();
            Reply::json(200, json!({"threads": list}))
        }
    })
    .await;
    let api_a = fake.signed_in("ada");
    let api_b = fake.signed_in("ada");
    let t_a = make_target(&folder, cursor.clone());
    let t_b = make_target(&folder, cursor);
    let (r1, r2) = tokio::join!(
        resume::bind_session_core(&db, &api_a, &t_a, &[], || Ok(())),
        resume::bind_session_core(&db, &api_b, &t_b, &[], || Ok(())),
    );
    let r1 = r1.unwrap();
    let r2 = r2.unwrap();
    assert_eq!(r1.thread_id, r2.thread_id);
    assert_ne!(r1.created, r2.created);
    assert_eq!(post_count(&fake.seen()), 1);
    assert_no_provider_leak(&fake.seen());
    assert_eq!(count_attempts(&db), 0);
}

#[tokio::test]
async fn lost_response_restart_definitive_reject_and_rollback_converge_cleanly() {
    // 1. Raw socket drop after server created thread_once_1 -> restart -> retry reuses Idempotency-Key
    let (_dir, db_path, db, folder) = fixture_store();
    let cursor = default_cursor();
    let created = Arc::new(Mutex::new(HashMap::new()));
    let post_hits = Arc::new(AtomicUsize::new(0));
    let (base, handle) = start_raw_drop_server(
        "POST",
        "/agent-threads",
        created.clone(),
        post_hits.clone(),
        true,
    )
    .await;
    crate::account::session::sign_in_for_tests(&base, "ada");
    let api = crate::server_api::Server::new(base.clone(), "ada".into()).unwrap();
    let first = resume::bind_session_core(&db, &api, &make_target(&folder, cursor.clone()), &[], || Ok(())).await;
    assert!(first.is_err());
    assert_eq!(count_attempts(&db), 1);
    assert_eq!(created.lock().unwrap().len(), 1);
    let stored_key = created.lock().unwrap().keys().next().unwrap().clone();
    assert!(stored_key.starts_with("native_bind_"));
    assert!(!stored_key.contains(SESSION_UUID));

    // Simulate desktop restart with a fresh Store on the same SQLite file
    let reopened = Store::at(db_path.clone());
    let second = resume::bind_session_core(
        &reopened,
        &api,
        &make_target(&folder, cursor.clone()),
        &[],
        || Ok(()),
    )
    .await
    .unwrap();
    handle.abort();
    assert_eq!(second.thread_id, "thread_once_1");
    assert!(second.created);
    assert_eq!(created.lock().unwrap().len(), 1, "idempotency key must converge on one thread");
    assert_eq!(count_attempts(&reopened), 0);
    assert!(is_native_bound(&reopened, "ada", "thread_once_1"));

    // 2. Lost IPC reply after commit + restart -> reuses live thread with 0 POSTs
    let fake_live = fake_server::start(move |req, _| {
        if req.path.ends_with("/spaces") {
            Reply::json(200, spaces_json())
        } else if req.path.ends_with("/conversations") {
            Reply::json(200, json!({"conversations":[private_channel_row("channel", "agent")]}))
        } else if req.path.ends_with("/projects") {
            Reply::json(200, projects_json())
        } else {
            Reply::json(200, json!({"threads":[live_thread_row("thread_once_1", "channel")]}))
        }
    })
    .await;
    let api_live = fake_live.signed_in("ada");
    let third = resume::bind_session_core(
        &Store::at(db_path),
        &api_live,
        &make_target(&folder, cursor.clone()),
        &[],
        || Ok(()),
    )
    .await
    .unwrap();
    assert_eq!(third.thread_id, "thread_once_1");
    assert!(!third.created);
    assert_eq!(post_count(&fake_live.seen()), 0);

    // 3. Definitive 403 on POST clears pending attempt; rollback 204 DELETE clears pending attempt
    let (_dir2, _db_path2, db2, folder2) = fixture_store();
    let fake_403 = fake_server::start(move |req, _| {
        if req.path.ends_with("/spaces") {
            Reply::json(200, spaces_json())
        } else if req.path.ends_with("/conversations") {
            Reply::json(200, json!({"conversations":[private_channel_row("channel", "agent")]}))
        } else if req.path.ends_with("/projects") {
            Reply::json(200, projects_json())
        } else {
            Reply::json(403, json!({"code":"forbidden"}))
        }
    })
    .await;
    let api_403 = fake_403.signed_in("ada");
    assert!(
        resume::bind_session_core(&db2, &api_403, &make_target(&folder2, cursor.clone()), &[], || Ok(()))
            .await
            .is_err()
    );
    assert_eq!(count_attempts(&db2), 0);

    // Rollback when commit check fails -> DELETE returns 204 No Content -> attempt cleared
    let fake_rb = fake_server::start(move |req, _| {
        if req.path.ends_with("/spaces") {
            Reply::json(200, spaces_json())
        } else if req.path.ends_with("/conversations") {
            Reply::json(200, json!({"conversations":[private_channel_row("channel", "agent")]}))
        } else if req.path.ends_with("/projects") {
            Reply::json(200, projects_json())
        } else if req.method == "POST" {
            Reply::json(201, live_thread_row("thread_rb", "channel"))
        } else if req.method == "DELETE" {
            Reply::bytes(204, b"")
        } else {
            Reply::json(200, json!({"threads":[]}))
        }
    })
    .await;
    let api_rb = fake_rb.signed_in("ada");
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_check = calls.clone();
    let rb = resume::bind_session_core(&db2, &api_rb, &make_target(&folder2, cursor), &[], move || {
        // Succeeds on lock check (1) and pre-create check (2), fails on commit check (3)
        if calls_check.fetch_add(1, Ordering::SeqCst) >= 2 {
            Err(CHANGED.into())
        } else {
            Ok(())
        }
    })
    .await;
    assert!(rb.is_err());
    assert_eq!(count_attempts(&db2), 0);
    assert!(fake_rb
        .seen()
        .iter()
        .any(|r| r.method == "DELETE" && r.path.ends_with("/agent-threads/thread_rb")));
}

#[test]
fn next_turn_resolves_local_cli_session_across_restart_and_refuses_tamper_or_revocation() {
    let (dir, db_path, db, folder) = fixture_store();
    let root = std::fs::canonicalize(dir.path())
        .unwrap()
        .join("claude_projects");
    let encoded: String = folder
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect();
    let session_dir = root.join(&encoded);
    std::fs::create_dir_all(&session_dir).unwrap();
    let session_file = session_dir.join(format!("{SESSION_UUID}.jsonl"));
    let initial_line = json!({
        "type": "user",
        "cwd": folder,
        "sessionId": SESSION_UUID,
        "message": { "role": "user", "content": "Hello local session" }
    })
    .to_string()
        + "\n";
    std::fs::write(&session_file, &initial_line).unwrap();
    let digest = blake3::hash(initial_line.as_bytes()).to_hex().to_string();
    let cursor = test_cursor(
        session_file.to_str().unwrap(),
        initial_line.len(),
        digest,
    );
    let key = make_key("thread_turn");
    resume::commit_binding(&db, &key, "p", &folder, "claude", &cursor, &[], || Ok(())).unwrap();

    // Cold restart + resolve_native_with returns exact provider UUID
    let reopened = Store::at(db_path);
    let snap = binding::read(&reopened, &key).unwrap();
    let resolved = resume::resolve_native_with(
        &reopened,
        &key,
        &snap,
        "claude",
        Path::new(&folder),
        |c, e, f| c.verify_file_for_test(&root, e, f),
    )
    .unwrap();
    assert_eq!(resolved.as_deref(), Some(SESSION_UUID));

    // Appending a new turn preserves the approved prefix
    let second_line = json!({
        "type": "assistant",
        "cwd": folder,
        "sessionId": SESSION_UUID,
        "message": { "role": "assistant", "content": "Follow-up reply" }
    })
    .to_string()
        + "\n";
    std::fs::write(&session_file, format!("{initial_line}{second_line}")).unwrap();
    let after_append = resume::resolve_native_with(
        &reopened,
        &key,
        &snap,
        "claude",
        Path::new(&folder),
        |c, e, f| c.verify_file_for_test(&root, e, f),
    )
    .unwrap();
    assert_eq!(after_append.as_deref(), Some(SESSION_UUID));

    // Wrong engine or tampered prefix fails
    assert!(resume::resolve_native_with(
        &reopened,
        &key,
        &snap,
        "codex",
        Path::new(&folder),
        |c, e, f| c.verify_file_for_test(&root, e, f),
    )
    .is_err());
    std::fs::write(&session_file, format!("X{}", &initial_line[1..])).unwrap();
    assert!(resume::resolve_native_with(
        &reopened,
        &key,
        &snap,
        "claude",
        Path::new(&folder),
        |c, e, f| c.verify_file_for_test(&root, e, f),
    )
    .is_err());

    // Revoking project link refuses workspace resolution
    store::remove_project(&reopened, "ada", &folder).unwrap();
    assert!(binding::resolve(&reopened, &key, &snap, &[]).is_err());
}
