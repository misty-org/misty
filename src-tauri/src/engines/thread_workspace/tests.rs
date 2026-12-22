use super::*;

use crate::server_api::fake_server::{self, Reply};
use serde_json::json;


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

