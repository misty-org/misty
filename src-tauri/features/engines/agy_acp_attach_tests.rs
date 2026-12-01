use serde_json::{json, Value};

use super::*;
use crate::engines::acp_session::spawn_piped_acp;
use crate::engines::fake_acp::FakeAcp;

struct Attached {
    fake: FakeAcp,
    result: Result<(String, Option<String>), String>,
}

async fn attach(plan: Value, change: impl FnOnce(&mut SendRequest)) -> Option<Attached> {
    let fake = FakeAcp::new(plan)?;
    let mut req = SendRequest::for_test(fake.workspace(), "hi");
    change(&mut req);
    let mut command = tokio::process::Command::new(&fake.bin);
    let mut spawned = spawn_piped_acp(&mut command, "agy", fake.workspace()).unwrap();
    let killed = AtomicBool::new(false);
    let result = attach_session(&mut spawned.acp, &req, json!([]), &killed).await;
    let _ = spawned.child.start_kill();
    let _ = spawned.child.wait().await;
    Some(Attached { fake, result })
}

fn levels() -> Value {
    json!([{ "id": "thought_level", "options": [
        { "value": "low" }, { "value": "medium" }, { "value": "high" }] }])
}

#[tokio::test]
async fn a_saved_session_is_resumed_and_put_in_the_run_s_mode() {
    let Some(attached) = attach(json!({}), |req| {
        req.session_id = Some("agy-7".into());
        req.permission = Some("plan".into());
    })
    .await
    else {
        return;
    };
    assert_eq!(attached.result.unwrap(), ("agy-7".to_string(), None));
    assert_eq!(
        attached.fake.methods(),
        ["session/resume", "session/set_mode"]
    );
    let resume = attached.fake.request("session/resume").unwrap();
    assert_eq!(resume["params"]["sessionId"], "agy-7");
    assert_eq!(
        resume["params"]["cwd"],
        attached.fake.workspace().to_string_lossy().as_ref()
    );
    let mode = attached.fake.request("session/set_mode").unwrap();
    assert_eq!(mode["params"]["sessionId"], "agy-7");
    assert_eq!(mode["params"]["modeId"], "plan");
}

#[tokio::test]
async fn a_session_antigravity_cannot_resume_starts_afresh() {
    let plan = json!({
        "session/resume": { "error": { "code": -32002, "message": "gone" } },
        "session/new": { "result": { "sessionId": "agy-new" } },
    });
    let Some(attached) = attach(plan, |req| req.session_id = Some("agy-old".into())).await else {
        return;
    };
    assert_eq!(attached.result.unwrap().0, "agy-new");
    assert_eq!(
        attached.fake.methods(),
        ["session/resume", "session/new", "session/set_mode"]
    );
    assert_eq!(
        attached.fake.request("session/set_mode").unwrap()["params"]["modeId"],
        "default"
    );
}

#[tokio::test]
async fn a_new_session_without_an_id_is_an_error() {
    let Some(attached) = attach(json!({ "session/new": { "result": {} } }), |_| {}).await else {
        return;
    };
    assert_eq!(
        attached.result.unwrap_err(),
        "Antigravity's session handshake returned no sessionId"
    );
    assert_eq!(attached.fake.methods(), ["session/new"]);
}

#[tokio::test]
async fn effort_is_set_to_the_nearest_level_the_session_offers() {
    let plan = json!({
        "session/new": { "result": { "sessionId": "s1", "configOptions": levels() } },
    });
    let Some(attached) = attach(plan, |req| req.effort = Some("max".into())).await else {
        return;
    };
    assert_eq!(attached.result.unwrap(), ("s1".into(), Some("high".into())));
    let set = attached.fake.request("session/set_config_option").unwrap();
    assert_eq!(set["params"]["configId"], "thought_level");
    assert_eq!(set["params"]["value"], "high");
}

#[tokio::test]
async fn a_model_s_own_levels_are_learned_while_it_is_set() {
    let plan = json!({
        "session/new": { "result": { "sessionId": "s2" } },
        "session/set_model": {
            "updates": [{ "sessionId": "s2", "update": {
                "sessionUpdate": "config_option_update", "configOptions": levels() } }],
        },
    });
    let Some(attached) = attach(plan, |req| {
        req.model = Some(" gemini-pro ".into());
        req.effort = Some("minimal".into());
    })
    .await
    else {
        return;
    };
    assert_eq!(attached.result.unwrap(), ("s2".into(), Some("low".into())));
    assert_eq!(
        attached.fake.methods(),
        [
            "session/new",
            "session/set_model",
            "session/set_config_option",
            "session/set_mode"
        ]
    );
    assert_eq!(
        attached.fake.request("session/set_model").unwrap()["params"]["modelId"],
        "gemini-pro"
    );
}

#[tokio::test]
async fn a_model_named_for_its_level_takes_no_separate_effort() {
    let plan = json!({
        "session/new": { "result": { "sessionId": "s3", "configOptions": levels() } },
    });
    let Some(attached) = attach(plan, |req| {
        req.model = Some("gemini-flash-high".into());
        req.effort = Some("low".into());
    })
    .await
    else {
        return;
    };
    assert_eq!(attached.result.unwrap(), ("s3".into(), None));
    assert!(attached.fake.request("session/set_config_option").is_none());
}

#[tokio::test]
async fn a_refused_mode_fails_the_handshake() {
    let plan = json!({
        "session/new": { "result": { "sessionId": "s4" } },
        "session/set_mode": { "error": { "code": -1, "message": "no such mode" } },
    });
    let Some(attached) = attach(plan, |_| {}).await else {
        return;
    };
    assert!(attached.result.unwrap_err().contains("no such mode"));
}
