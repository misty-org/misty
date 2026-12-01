use std::time::Duration;

use serde_json::{json, Value};

use super::*;
use crate::engines::fake_acp::FakeAcp;

async fn forked(plan: Value, kept: usize) -> Option<(Result<String, String>, FakeAcp)> {
    let fake = FakeAcp::new(plan)?;
    let mut rpc = Session::start(
        tokio::process::Command::new(&fake.bin),
        true,
        Duration::from_secs(20),
    )
    .await
    .expect("the fake app server starts");
    let result = fork(&mut rpc, "thread-1", kept).await;
    rpc.stop().await;
    Some((result, fake))
}

fn three_turns() -> Value {
    json!({ "result": { "thread": { "turns": [{ "id": "t1" }, { "id": "t2" }, { "id": "t3" }] } } })
}

#[tokio::test]
async fn a_branch_keeps_the_turns_before_the_next_one() {
    let plan = json!({
        "thread/read": three_turns(),
        "thread/fork": { "result": { "thread": { "id": "branch-1" } } },
    });
    let Some((result, fake)) = forked(plan, 2).await else {
        return;
    };
    assert_eq!(result.unwrap(), "branch-1");
    let fork = fake.request("thread/fork").unwrap();
    assert_eq!(fork["params"]["threadId"], "thread-1");
    assert_eq!(fork["params"]["beforeTurnId"], "t3");
    assert_eq!(fork["params"]["excludeTurns"], true);
    let read = fake.request("thread/read").unwrap();
    assert_eq!(read["params"]["includeTurns"], true);
}

#[tokio::test]
async fn a_branch_at_the_last_turn_keeps_them_all() {
    let plan = json!({
        "thread/read": three_turns(),
        "thread/fork": { "result": { "thread": { "id": "branch-all" } } },
    });
    let Some((result, fake)) = forked(plan, 3).await else {
        return;
    };
    assert_eq!(result.unwrap(), "branch-all");
    assert!(fake.request("thread/fork").unwrap()["params"]
        .get("beforeTurnId")
        .is_none());
}

#[tokio::test]
async fn a_thread_codex_has_not_loaded_is_resumed_then_asked_again() {
    let plan = json!({
        "thread/read": [
            { "error": { "code": -32600, "message": "Thread not loaded: thread-1" } },
            three_turns(),
        ],
        "thread/resume": { "result": {} },
        "thread/fork": { "result": { "thread": { "id": "branch-2" } } },
    });
    let Some((result, fake)) = forked(plan, 1).await else {
        return;
    };
    assert_eq!(result.unwrap(), "branch-2");
    assert_eq!(
        fake.methods(),
        [
            "initialize",
            "initialized",
            "thread/read",
            "thread/resume",
            "thread/read",
            "thread/fork"
        ]
    );
    assert_eq!(
        fake.request("thread/resume").unwrap()["params"]["excludeTurns"],
        true
    );
}

#[tokio::test]
async fn a_turn_codex_does_not_have_is_refused_before_forking() {
    for kept in [0, 4] {
        let Some((result, fake)) = forked(json!({ "thread/read": three_turns() }), kept).await
        else {
            return;
        };
        assert_eq!(result.unwrap_err(), "Codex doesn't have that turn.");
        assert!(fake.request("thread/fork").is_none());
    }
}

#[tokio::test]
async fn a_refusal_or_an_empty_answer_is_said_plainly() {
    let refused = json!({
        "thread/read": three_turns(),
        "thread/fork": { "error": { "code": -1, "message": "disk full" } },
    });
    let Some((result, _)) = forked(refused, 1).await else {
        return;
    };
    assert_eq!(result.unwrap_err(), "disk full");

    let empty = json!({
        "thread/read": three_turns(),
        "thread/fork": { "result": { "thread": { "id": "" } } },
    });
    let Some((result, _)) = forked(empty, 1).await else {
        return;
    };
    assert_eq!(result.unwrap_err(), "Codex made no thread for the branch.");

    let other = json!({ "thread/read": { "error": { "code": -1, "message": "boom" } } });
    let Some((result, fake)) = forked(other, 1).await else {
        return;
    };
    assert_eq!(result.unwrap_err(), "boom");
    assert!(
        fake.request("thread/resume").is_none(),
        "only a thread not loaded is resumed"
    );
}
