use std::sync::Arc;

use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};

use super::*;
use crate::host::mcp::mcp_server::{HostMcpRun, HostMcpServer};

const RUN: &str = "host-run-tok-1";

fn server() -> (tempfile::TempDir, Arc<HostMcpServer>) {
    let dir = tempfile::tempdir().unwrap();
    let vault: Arc<dyn crate::host::remote::realtime::Vault> =
        Arc::new(crate::host::remote::realtime::MemoryVault::new());
    let trust = crate::host::remote::device_trust::DeviceTrust::open(dir.path(), "acct", vault);
    let verifier =
        crate::host::bots::bot_card::BotCardVerifier::new(dir.path(), "acct", Arc::clone(&trust));
    let db = crate::host::bots::bot_jobs::LocalJobDb::open(dir.path(), "acct");
    let exchanges = Arc::new(crate::host::bots::bot_exchanges::BotExchangeCoordinator::default());
    let server = HostMcpServer::new(trust, verifier, db, exchanges);
    server.register_run(run(RUN));
    (dir, server)
}

fn run(token: &str) -> HostMcpRun {
    HostMcpRun {
        run_token: token.into(),
        job_id: "j1".into(),
        bot_id: "b1".into(),
        session_id: "s1".into(),
        provider: "claude".into(),
        caller: crate::tools::CallerKind::Bot,
        mode: crate::tools::PermissionMode::Ask,
        card: crate::tools::BotCardScope::default(),
        daily_minutes_limit: 60,
        daily_usd_limit_cents: 500,
        run_pass_token: "mrp_testpass".into(),
        api_base: None,
        active_job: None,
        allowed_tools: None,
        script_is_approved: false,
        origin_kind: "user".into(),
        parent_job_id: String::new(),
        family_id: String::new(),
        depth: 0,
        inside_ask_turn: false,
    }
}

async fn listening(server: &Arc<HostMcpServer>) -> (McpProxy, String) {
    let proxy = McpProxy::default();
    proxy.attach_host_server(Arc::clone(server));
    let port = proxy.port(0).await.unwrap();
    (proxy, format!("http://127.0.0.1:{port}/mcp"))
}

struct Reply {
    status: StatusCode,
    session: Option<String>,
    body: Option<Value>,
}

/// Sends one request the way an agent's MCP client does.
async fn send(
    url: &str,
    method: Method,
    token: Option<&str>,
    session: Option<&str>,
    body: Value,
) -> Reply {
    let client: Client = crate::host::remote::realtime::http_client()
        .no_proxy()
        .build()
        .unwrap();
    let mut request = client
        .request(method, url)
        .header("Accept", "application/json, text/event-stream");
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    if let Some(session) = session {
        request = request.header("Mcp-Session-Id", session);
    }
    let reply = request.json(&body).send().await.unwrap();
    let status = reply.status();
    let session = reply
        .headers()
        .get("mcp-session-id")
        .map(|id| id.to_str().unwrap().to_owned());
    let text = reply.text().await.unwrap();
    let body = serde_json::from_str(&text).ok().or_else(|| {
        text.lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .find_map(|data| serde_json::from_str(data.trim()).ok())
    });
    Reply {
        status,
        session,
        body,
    }
}

async fn open_session(url: &str, token: &str) -> String {
    let opened = send(
        url,
        Method::POST,
        Some(token),
        None,
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "test", "version": "1" }
            }
        }),
    )
    .await;
    assert_eq!(opened.status, StatusCode::OK);
    let session = opened.session.unwrap();
    let taken = send(
        url,
        Method::POST,
        Some(token),
        Some(&session),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )
    .await;
    assert_eq!(taken.status, StatusCode::ACCEPTED);
    session
}

fn tool_call(id: u32) -> Value {
    json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": { "name": "permissions_read", "arguments": {} }
    })
}

#[tokio::test]
async fn a_token_misty_never_gave_opens_nothing_and_every_answer_says_why() {
    let (_dir, server) = server();
    let (_proxy, url) = listening(&server).await;
    let unknown = Some("hmcp_never_given");

    let called = send(&url, Method::POST, unknown, None, tool_call(7)).await;
    assert_eq!(called.status, StatusCode::OK);
    let body = called.body.unwrap();
    assert_eq!(body["id"], 7);
    assert_eq!(body["result"]["isError"], true);
    assert_eq!(body["result"]["content"][0]["text"], RUN_OVER_MESSAGE);
    assert_eq!(body["result"]["structuredContent"]["status"], "unavailable");

    let listed = send(
        &url,
        Method::POST,
        unknown,
        None,
        json!({ "jsonrpc": "2.0", "id": "a", "method": "tools/list" }),
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK);
    let body = listed.body.unwrap();
    assert_eq!(body["error"]["message"], RUN_OVER_MESSAGE);
    assert!(body.get("result").is_none(), "no tools are named: {body}");

    let opened = send(
        &url,
        Method::POST,
        unknown,
        None,
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
    )
    .await;
    assert!(opened.session.is_none(), "no session opens for it");
    assert_eq!(opened.body.unwrap()["error"]["message"], RUN_OVER_MESSAGE);
}

#[tokio::test]
async fn notifications_are_taken_and_a_batch_answers_only_what_asked() {
    let (_dir, server) = server();
    let (_proxy, url) = listening(&server).await;
    let unknown = Some("hmcp_never_given");
    let taken = send(
        &url,
        Method::POST,
        unknown,
        None,
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )
    .await;
    assert_eq!(taken.status, StatusCode::ACCEPTED);
    assert!(taken.body.is_none());
    let batch = send(
        &url,
        Method::POST,
        unknown,
        None,
        json!([
            { "jsonrpc": "2.0", "id": 1, "method": "tools/call" },
            { "jsonrpc": "2.0", "method": "notifications/cancelled" },
        ]),
    )
    .await;
    assert_eq!(batch.status, StatusCode::OK);
    assert_eq!(batch.body.unwrap().as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn nothing_answers_without_a_token_or_on_a_stream() {
    let (_dir, server) = server();
    let (_proxy, url) = listening(&server).await;
    let no_token = send(&url, Method::POST, None, None, json!({ "id": 1 })).await;
    assert_eq!(no_token.status, StatusCode::UNAUTHORIZED);
    let empty = send(&url, Method::POST, Some(""), None, json!({ "id": 1 })).await;
    assert_eq!(empty.status, StatusCode::UNAUTHORIZED);
    let stream = send(
        &url,
        Method::GET,
        Some("hmcp_never_given"),
        None,
        Value::Null,
    )
    .await;
    assert_eq!(stream.status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn the_port_is_bound_once_and_answers_before_and_after_the_server_is_attached() {
    let proxy = McpProxy::default();
    let port = proxy.port(0).await.unwrap();
    assert_eq!(proxy.port(0).await.unwrap(), port);
    let url = format!("http://127.0.0.1:{port}/mcp");
    let early = send(&url, Method::POST, Some(RUN), None, tool_call(3)).await;
    assert_eq!(early.body.unwrap()["result"]["isError"], true);
    let (_dir, server) = server();
    proxy.attach_host_server(server);
    assert_eq!(proxy.port(0).await.unwrap(), port);
    open_session(&url, RUN).await;
}

#[tokio::test]
async fn host_issued_token_answers_directly_without_desktop_app() {
    let (_dir, server) = server();
    let (_proxy, url) = listening(&server).await;
    // No Misty window was ever open here.
    let session = open_session(&url, RUN).await;
    let listed = send(
        &url,
        Method::POST,
        Some(RUN),
        Some(&session),
        json!({ "jsonrpc": "2.0", "id": 11, "method": "tools/list", "params": {} }),
    )
    .await;
    assert_eq!(listed.status, StatusCode::OK);
    let body = listed.body.unwrap();
    assert!(!body["result"]["tools"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn a_run_that_is_over_loses_its_tools_while_its_agent_is_still_connected() {
    let (_dir, server) = server();
    let (_proxy, url) = listening(&server).await;
    let session = open_session(&url, RUN).await;
    let works = send(&url, Method::POST, Some(RUN), Some(&session), tool_call(2)).await;
    assert_eq!(works.body.unwrap()["result"]["isError"], false);
    server.unregister_run(RUN);
    let over = send(&url, Method::POST, Some(RUN), Some(&session), tool_call(3)).await;
    assert_eq!(over.status, StatusCode::OK);
    let body = over.body.unwrap();
    assert_eq!(body["result"]["isError"], true);
    assert_eq!(body["result"]["content"][0]["text"], RUN_OVER_MESSAGE);
}

#[tokio::test]
async fn one_run_cannot_use_the_session_of_another() {
    let (_dir, server) = server();
    let other = HostMcpRun {
        job_id: "j2".into(),
        allowed_tools: Some(vec!["permissions.read".into()]),
        ..run("host-run-tok-2")
    };
    server.register_run(other);
    let (_proxy, url) = listening(&server).await;
    let first = open_session(&url, RUN).await;
    let listed = send(
        &url,
        Method::POST,
        Some("host-run-tok-2"),
        Some(&first),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/list", "params": {} }),
    )
    .await;
    let names: Vec<String> = listed
        .body
        .iter()
        .flat_map(|body| {
            body["result"]["tools"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        })
        .map(|tool| tool["name"].as_str().unwrap().to_owned())
        .collect();
    assert!(
        names.iter().all(|name| name == "permissions_read"),
        "the caller's own token decides, not the session: {names:?}"
    );
}

#[tokio::test]
async fn stopping_all_bots_ends_the_agents_they_started_too() {
    let (_dir, server) = server();
    let chat = |token: &str, card| HostMcpRun {
        bot_id: String::new(),
        caller: crate::tools::CallerKind::OrdinaryChat,
        card,
        ..run(token)
    };
    let card = crate::tools::BotCardScope::default();
    let helper = card.for_helper("b1", Vec::new(), "/copy".into());
    server.register_run(chat("helper", helper));
    server.register_run(chat("own-chat", card));
    let mut ended = server.revoke_all_bot_runs();
    ended.sort();
    assert_eq!(ended, ["helper", RUN]);
}
