use serde_json::{json, Value};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

use super::*;

fn request(method: &str, authorized: bool, body: Value) -> Request {
    Request {
        method: method.into(),
        authorized,
        token: authorized.then(|| "run-token".into()),
        session_id: None,
        body: body.to_string().into_bytes(),
    }
}

fn body_of(response: &[u8]) -> (String, Option<Value>) {
    let text = String::from_utf8(response.to_vec()).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    let status = head.lines().next().unwrap().to_owned();
    (status, serde_json::from_str(body).ok())
}

#[test]
fn a_tool_call_while_misty_is_closed_is_a_tool_error_that_says_so() {
    let response = answer_closed(&request(
        "POST",
        true,
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "memory_recall" } }),
    ));
    let (status, body) = body_of(&response);
    assert_eq!(status, "HTTP/1.1 200 OK");
    let body = body.unwrap();
    assert_eq!(body["id"], 7);
    assert_eq!(body["result"]["isError"], true);
    assert_eq!(body["result"]["content"][0]["text"], CLOSED_MESSAGE);
}

#[test]
fn other_requests_get_an_error_and_notifications_are_taken() {
    let (status, body) = body_of(&answer_closed(&request(
        "POST",
        true,
        json!({ "jsonrpc": "2.0", "id": "a", "method": "tools/list" }),
    )));
    assert_eq!(status, "HTTP/1.1 200 OK");
    assert_eq!(body.unwrap()["error"]["message"], CLOSED_MESSAGE);
    let (status, body) = body_of(&answer_closed(&request(
        "POST",
        true,
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )));
    assert_eq!(status, "HTTP/1.1 202 Accepted");
    assert!(body.is_none());
    let (status, body) = body_of(&answer_closed(&request(
        "POST",
        true,
        json!([
            { "jsonrpc": "2.0", "id": 1, "method": "tools/call" },
            { "jsonrpc": "2.0", "method": "notifications/cancelled" },
        ]),
    )));
    assert_eq!(status, "HTTP/1.1 200 OK");
    assert_eq!(body.unwrap().as_array().unwrap().len(), 1);
}

#[test]
fn nothing_answers_without_a_token_or_on_a_stream() {
    let (status, _) = body_of(&answer_closed(&request("POST", false, json!({ "id": 1 }))));
    assert_eq!(status, "HTTP/1.1 401 Unauthorized");
    let (status, _) = body_of(&answer_closed(&request("GET", true, Value::Null)));
    assert_eq!(status, "HTTP/1.1 405 Method Not Allowed");
}

#[test]
fn the_head_gives_the_method_the_length_and_whether_a_token_came() {
    let (head, length) = parse_head(
        b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nauthorization: Bearer abc\r\nContent-Length: 12",
    )
    .unwrap();
    assert_eq!(head.method, "POST");
    assert!(head.authorized);
    assert_eq!(length, 12);
    let (head, _) = parse_head(b"POST /mcp HTTP/1.1\r\nAuthorization: Bearer ").unwrap();
    assert!(!head.authorized);
}

async fn post(port: u16, body: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer run-token\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).await.unwrap();
    reply
}

#[tokio::test]
async fn calls_reach_misty_while_it_is_attached_and_fail_clearly_once_it_is_gone() {
    let app = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let app_port = app.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = app.accept().await.unwrap();
            tokio::spawn(async move {
                let mut seen = vec![0u8; 4096];
                let _ = stream.read(&mut seen).await;
                let _ = stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\nfrom misty!")
                    .await;
                let _ = stream.shutdown().await;
            });
        }
    });
    let proxy = McpProxy::default();
    let port = proxy.port(0).await.unwrap();
    assert_eq!(proxy.port(0).await.unwrap(), port, "the port is bound once");
    proxy.set_upstream(1, Some(app_port));
    let call =
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"artifacts_list"}}"#;
    assert!(post(port, call).await.ends_with("from misty!"));
    proxy.set_upstream(2, None);
    assert_eq!(
        proxy.upstream(),
        Some(app_port),
        "another client can't unset it"
    );
    proxy.client_gone(1);
    assert_eq!(proxy.upstream(), None);
    let closed = post(port, call).await;
    assert!(closed.starts_with("HTTP/1.1 200 OK"), "{closed}");
    assert!(closed.contains(CLOSED_MESSAGE));
}

#[tokio::test]
async fn host_issued_token_answers_directly_without_desktop_app() {
    let dir = tempfile::tempdir().unwrap();
    let vault: std::sync::Arc<dyn crate::realtime::Vault> =
        std::sync::Arc::new(crate::realtime::MemoryVault::new());
    let trust = crate::device_trust::DeviceTrust::open(dir.path(), "acct", vault);
    let verifier = crate::bot_card::BotCardVerifier::new(dir.path(), "acct", Arc::clone(&trust));
    let db = crate::bot_jobs::LocalJobDb::open(dir.path(), "acct");
    let exchanges = Arc::new(crate::bot_exchanges::BotExchangeCoordinator::default());
    let server = crate::mcp_server::HostMcpServer::new(trust, verifier, db, exchanges);
    let tok = "host-run-tok-1";
    server.register_run(crate::mcp_server::HostMcpRun {
        run_token: tok.into(),
        job_id: "j1".into(),
        bot_id: "b1".into(),
        provider: "claude".into(),
        caller: misty_tools::CallerKind::Bot,
        mode: misty_tools::PermissionMode::Ask,
        card: misty_tools::BotCardScope::default(),
        daily_minutes_limit: 60,
        daily_usd_limit_cents: 500,
        run_pass_token: "mrp_testpass".into(),
        api_base: None,
        active_job: None,
        allowed_tools: None,
        script_is_approved: false,
        origin_kind: "user".into(),
        parent_job_id: String::new(),
        inside_ask_turn: false,
    });
    let proxy = McpProxy::default();
    proxy.attach_host_server(server);
    let port = proxy.port(0).await.unwrap();
    // Notice: NO upstream desktop app attached at all!
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let body = r#"{"jsonrpc":"2.0","id":11,"method":"tools/list","params":{}}"#;
    let req = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {tok}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).await.unwrap();
    assert!(reply.starts_with("HTTP/1.1 200 OK"), "{reply}");
    assert!(reply.contains("\"tools\""), "{reply}");
    assert!(!reply.contains(CLOSED_MESSAGE), "{reply}");
}
