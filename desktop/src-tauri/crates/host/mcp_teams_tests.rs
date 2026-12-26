use std::sync::{Arc, Mutex};
use std::time::Duration;

use misty_tools::{BotCardScope, CallerKind, PermissionMode};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::super::{HostMcpRun, HostMcpServer};
use crate::bot_card::BotCardVerifier;
use crate::bot_exchanges::BotExchangeCoordinator;
use crate::bot_jobs::LocalJobDb;
use crate::device_trust::DeviceTrust;
use crate::realtime::MemoryVault;

const PASS: &str = "mrp_teams_test";

type Calls = Arc<Mutex<Vec<(String, Value)>>>;

/// What the server answers about a Space with a web team, an HR team and projects of either or both.
fn answer(call: &str) -> Value {
    match call {
        "GET /spaces/sp_1/teams" => json!({ "teams": [
            { "id": "team_web", "key": "WEB" },
            { "id": "team_hr", "key": "HR" },
        ]}),
        "GET /spaces/sp_1/tasks/t_web" => {
            json!({ "task": { "id": "t_web", "team_id": "team_web" } })
        }
        "GET /spaces/sp_1/tasks/t_hr" => json!({ "task": { "id": "t_hr", "team_id": "team_hr" } }),
        "GET /spaces/sp_1/tasks/search?q=pay" => json!({ "hits": [
            { "task": { "key": "WEB-1" }, "excerpt": "pay page" },
            { "task": { "key": "HR-4" }, "excerpt": "pay raise" },
        ]}),
        "GET /spaces/sp_1/projects" => json!({ "projects": [
            { "id": "pr_web", "team_ids": ["team_web"] },
            { "id": "pr_both", "team_ids": ["team_web", "team_hr"] },
            { "id": "pr_hidden", "team_ids": [] },
        ]}),
        "GET /spaces/sp_1/projects/pr_web" => json!({ "project": { "team_ids": ["team_web"] } }),
        "GET /spaces/sp_1/projects/pr_both" => {
            json!({ "project": { "team_ids": ["team_web", "team_hr"] } })
        }
        "GET /spaces/sp_1/projects/pr_hidden" => json!({ "project": { "team_ids": [] } }),
        _ => json!({ "ok": true }),
    }
}

fn whole(request: &[u8]) -> bool {
    let request = String::from_utf8_lossy(request);
    let Some((head, body)) = request.split_once("\r\n\r\n") else {
        return false;
    };
    let length = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse().ok())?
    });
    body.len() >= length.unwrap_or(0)
}

async fn space_server(calls: Calls) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = Vec::new();
            // A body can come after its head.
            while stream
                .read_buf(&mut request)
                .await
                .is_ok_and(|read| read > 0)
                && !whole(&request)
            {}
            let request = String::from_utf8_lossy(&request).into_owned();
            let (head, sent) = request.split_once("\r\n\r\n").unwrap_or((&request, ""));
            let line = head.lines().next().unwrap_or_default();
            let call = line.trim_end_matches(" HTTP/1.1").to_owned();
            let reply = answer(&call).to_string();
            calls
                .lock()
                .unwrap()
                .push((call, serde_json::from_str(sent).unwrap_or(Value::Null)));
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            );
            let _ = stream.write_all(response.as_bytes()).await;
        }
    });
    format!("http://{address}")
}

/// A Bot whose card holds these entries in `allowed_projects`, in the mode that asks for nothing.
async fn bot_with(allowed_projects: &[&str]) -> (tempfile::TempDir, Arc<HostMcpServer>, Calls) {
    let dir = tempfile::tempdir().unwrap();
    let trust = DeviceTrust::open(dir.path(), "owner_1", Arc::new(MemoryVault::new()));
    let verifier = BotCardVerifier::new(dir.path(), "owner_1", Arc::clone(&trust));
    let server = HostMcpServer::new(
        trust,
        verifier,
        LocalJobDb::open(dir.path(), "owner_1"),
        Arc::new(BotExchangeCoordinator::default()),
    )
    .with_approval_wait(Duration::from_millis(50));
    let calls = Calls::default();
    server.register_run(HostMcpRun {
        run_token: "run".into(),
        job_id: "job".into(),
        bot_id: "bot".into(),
        provider: "claude".into(),
        caller: CallerKind::Bot,
        mode: PermissionMode::Bypass,
        card: BotCardScope {
            allowed_spaces: vec!["sp_1".into()],
            allowed_projects: allowed_projects.iter().map(|id| (*id).to_owned()).collect(),
            ..BotCardScope::default()
        },
        daily_minutes_limit: 0,
        daily_usd_limit_cents: 0,
        run_pass_token: PASS.into(),
        api_base: Some(space_server(Arc::clone(&calls)).await),
        active_job: None,
        allowed_tools: None,
        script_is_approved: false,
        origin_kind: "user".into(),
        parent_job_id: String::new(),
        inside_ask_turn: false,
    });
    (dir, server, calls)
}

async fn call(server: &HostMcpServer, tool: &str, mut args: Value) -> (bool, String) {
    args["spaceId"] = json!("sp_1");
    let result = server.call_tool("run", tool, &args, false).await;
    let text = result["content"][0]["text"].as_str().unwrap_or_default();
    (result["isError"] == false, text.to_owned())
}

#[tokio::test]
async fn a_bot_kept_to_a_team_reaches_nothing_of_another() {
    let (_dir, server, calls) = bot_with(&["/work/shop", "team_web"]).await;
    for (tool, args) in [
        ("teams_task_list", json!({})),
        ("teams_task_list", json!({ "teamId": "team_hr" })),
        (
            "teams_task_list",
            json!({ "teamId": "team_web", "projectId": "pr_both" }),
        ),
        ("teams_task_get", json!({ "taskId": "t_hr" })),
        ("teams_task_get", json!({ "taskId": "t_gone" })),
        (
            "teams_task_update",
            json!({ "taskId": "t_hr", "status": "done" }),
        ),
        (
            "teams_task_update",
            json!({ "taskId": "t_web", "projectId": "pr_both" }),
        ),
        (
            "teams_task_create",
            json!({ "teamId": "team_web", "title": "x", "parentTaskId": "t_hr" }),
        ),
        ("teams_project_get", json!({ "projectId": "pr_both" })),
        ("teams_project_get", json!({ "projectId": "pr_hidden" })),
        (
            "teams_project_update",
            json!({ "projectId": "pr_both", "status": "completed" }),
        ),
        (
            "teams_project_update",
            json!({ "projectId": "pr_web", "teamIds": ["team_web", "team_hr"] }),
        ),
        (
            "teams_project_create",
            json!({ "name": "Launch", "teamIds": ["team_hr"] }),
        ),
    ] {
        let (done, text) = call(&server, tool, args.clone()).await;
        assert!(!done, "{tool} {args}: {text}");
    }
    let calls = calls.lock().unwrap();
    assert!(
        calls.iter().all(|(call, _)| call.starts_with("GET ")),
        "a refused call changed something: {calls:?}"
    );
}

#[tokio::test]
async fn a_bot_kept_to_a_team_works_in_it_and_sees_only_its_part_of_a_list() {
    let (_dir, server, calls) = bot_with(&["team_web"]).await;
    // Changes come first: after reading what others wrote, a Bot asks before each one.
    for (tool, args) in [
        (
            "teams_task_update",
            json!({ "taskId": "t_web", "estimate": 3, "revision": 7 }),
        ),
        (
            "teams_project_create",
            json!({ "name": "Launch", "teamIds": ["team_web"], "targetOn": "2027-02-01" }),
        ),
        (
            "teams_task_list",
            json!({ "teamId": "team_web", "projectId": "pr_web", "cycleId": "c_1" }),
        ),
    ] {
        let (done, text) = call(&server, tool, args).await;
        assert!(done, "{tool}: {text}");
    }
    let (_, teams) = call(&server, "teams_list", json!({})).await;
    assert!(
        teams.contains("team_web") && !teams.contains("team_hr"),
        "{teams}"
    );
    let (_, projects) = call(&server, "teams_project_list", json!({})).await;
    assert!(projects.contains("pr_web"), "{projects}");
    assert!(
        !projects.contains("pr_both") && !projects.contains("pr_hidden"),
        "{projects}"
    );
    let search = json!({ "teamId": "team_web", "query": "pay" });
    let (_, hits) = call(&server, "teams_task_search", search).await;
    assert!(hits.contains("WEB-1") && !hits.contains("HR-4"), "{hits}");

    let calls = calls.lock().unwrap();
    for expected in [
        (
            "GET /spaces/sp_1/tasks?team=team_web&project=pr_web&cycle=c_1",
            Value::Null,
        ),
        (
            "PATCH /spaces/sp_1/tasks/t_web",
            json!({ "estimate": 3, "revision": 7 }),
        ),
        (
            "POST /spaces/sp_1/projects",
            json!({ "name": "Launch", "team_ids": ["team_web"], "target_on": "2027-02-01" }),
        ),
    ] {
        let expected = (expected.0.to_owned(), expected.1);
        assert!(
            calls.contains(&expected),
            "{expected:?} is missing from {calls:?}"
        );
    }
}

#[tokio::test]
async fn a_bot_without_teams_on_its_card_works_across_its_space() {
    let (_dir, server, calls) = bot_with(&["/work/shop"]).await;
    let (done, projects) = call(&server, "teams_project_list", json!({})).await;
    assert!(done && projects.contains("pr_both"), "{projects}");
    let (done, text) = call(&server, "teams_task_get", json!({ "taskId": "t_hr" })).await;
    assert!(done, "{text}");
    assert_eq!(calls.lock().unwrap().len(), 2, "nothing extra is looked up");
}
