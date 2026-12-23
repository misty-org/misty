use std::sync::{Arc, Mutex};

use axum::http::{header as h, HeaderMap, StatusCode as Status};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;

use super::*;

type Seen = Arc<Mutex<Vec<(String, Option<String>, Option<String>)>>>;

fn reply(id: &Value, result: Value) -> Response {
    (
        [
            (h::CONTENT_TYPE, "application/json"),
            (h::HeaderName::from_static("mcp-session-id"), "s-1"),
        ],
        json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
    )
        .into_response()
}

fn answer(seen: &Seen, headers: &HeaderMap, body: &str) -> Response {
    let request: Value = serde_json::from_str(body).unwrap();
    let method = request["method"].as_str().unwrap_or_default().to_owned();
    let header_text = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    seen.lock().unwrap().push((
        method.clone(),
        header_text("mcp-session-id"),
        header_text("authorization"),
    ));
    if header_text("authorization").as_deref() == Some("Bearer expired") {
        return Status::UNAUTHORIZED.into_response();
    }
    let id = &request["id"];
    match method.as_str() {
        "initialize" => reply(id, json!({ "protocolVersion": PROTOCOL_VERSION })),
        "notifications/initialized" => Status::ACCEPTED.into_response(),
        "tools/list" if request["params"]["cursor"] == "p2" => (
            [(h::CONTENT_TYPE, "text/event-stream")],
            format!(
                "event: message\ndata: {}\n\n",
                json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": [{ "name": "b" }] } })
            ),
        )
            .into_response(),
        "tools/list" => reply(
            id,
            json!({ "tools": [{ "name": "a" }], "nextCursor": "p2" }),
        ),
        "tools/call" => match request["params"]["name"].as_str() {
            Some("fail") => (
                [(h::CONTENT_TYPE, "application/json")],
                json!({ "jsonrpc": "2.0", "id": id, "error": { "message": "No such thing" } })
                    .to_string(),
            )
                .into_response(),
            Some("silent") => (
                [(h::CONTENT_TYPE, "application/json")],
                json!({ "jsonrpc": "2.0", "id": id, "error": {} }).to_string(),
            )
                .into_response(),
            Some("boom") => Status::INTERNAL_SERVER_ERROR.into_response(),
            Some("garbled") => ([(h::CONTENT_TYPE, "application/json")], "{").into_response(),
            _ => reply(id, json!({ "echo": request["params"]["arguments"] })),
        },
        "resources/read" => reply(
            id,
            json!({ "contents": [{ "uri": request["params"]["uri"] }] }),
        ),
        _ => Status::NOT_FOUND.into_response(),
    }
}

async fn server() -> (String, Seen) {
    let seen = Seen::default();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    let router = Router::new().route(
        "/mcp",
        post({
            let seen = seen.clone();
            move |headers: HeaderMap, body: String| {
                let seen = seen.clone();
                async move { answer(&seen, &headers, &body) }
            }
        }),
    );
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    (url, seen)
}

fn http() -> Client {
    let _ = rustls::crypto::ring::default_provider().install_default();
    Client::builder().no_proxy().build().unwrap()
}

fn failed(result: Result<Value, CallError>) -> String {
    match result {
        Err(CallError::Failed(message)) => message,
        other => panic!("expected a failure, got {other:?}"),
    }
}

#[tokio::test]
async fn tools_are_listed_across_pages_in_one_session() {
    let (url, seen) = server().await;
    let tools = tools(&http(), &url, "token").await.unwrap();
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(names, ["a", "b"]);
    let seen = seen.lock().unwrap();
    let methods: Vec<&str> = seen.iter().map(|(method, _, _)| method.as_str()).collect();
    assert_eq!(
        methods,
        [
            "initialize",
            "notifications/initialized",
            "tools/list",
            "tools/list"
        ]
    );
    assert_eq!(seen[0].1, None);
    assert!(seen[1..]
        .iter()
        .all(|(_, session, _)| session.as_deref() == Some("s-1")));
    assert!(seen
        .iter()
        .all(|(_, _, auth)| auth.as_deref() == Some("Bearer token")));
}

#[tokio::test]
async fn a_call_passes_its_arguments_and_returns_the_result() {
    let (url, _) = server().await;
    let result = call(&http(), &url, "token", "echo", &json!({ "n": 1 }))
        .await
        .unwrap();
    assert_eq!(result, json!({ "echo": { "n": 1 } }));
    let read = read_resource(&http(), &url, "token", "ui://view")
        .await
        .unwrap();
    assert_eq!(read["contents"][0]["uri"], "ui://view");
}

#[tokio::test]
async fn an_ended_sign_in_is_told_apart_from_other_failures() {
    let (url, _) = server().await;
    assert!(matches!(
        tools(&http(), &url, "expired").await,
        Err(CallError::Unauthorized)
    ));
}

#[tokio::test]
async fn failures_say_what_went_wrong() {
    let (url, _) = server().await;
    let client = http();
    assert_eq!(
        failed(call(&client, &url, "t", "fail", &json!({})).await),
        "No such thing"
    );
    assert_eq!(
        failed(call(&client, &url, "t", "silent", &json!({})).await),
        "The app refused the request."
    );
    assert_eq!(
        failed(call(&client, &url, "t", "boom", &json!({})).await),
        "The app answered 500."
    );
    assert_eq!(
        failed(call(&client, &url, "t", "garbled", &json!({})).await),
        "The app's answer couldn't be read."
    );
    assert_eq!(
        failed(
            call(
                &client,
                &url.replace("/mcp", "/other"),
                "t",
                "x",
                &json!({})
            )
            .await
        ),
        "The app answered 404."
    );
}

#[tokio::test]
async fn a_server_that_is_not_there_did_not_answer() {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    drop(listener);
    assert_eq!(
        failed(call(&http(), &url, "t", "x", &json!({})).await),
        "The app didn't answer. Try again."
    );
}

#[test]
fn an_event_stream_is_read_to_the_answer_with_the_right_id() {
    let stream =
        "data: {\"id\":1,\"result\":1}\n\ndata: not json\n\ndata: {\"id\":2,\ndata: \"result\":2}";
    assert_eq!(
        answer_in(stream, "text/event-stream; charset=utf-8", 2).unwrap()["result"],
        2
    );
    assert_eq!(
        answer_in(stream, "text/event-stream", 1).unwrap()["result"],
        1
    );
    assert!(answer_in(stream, "text/event-stream", 3).is_none());
    assert!(answer_in("{", "application/json", 1).is_none());
}
