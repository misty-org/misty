use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::http::HeaderMap;
use axum::response::Redirect;
use axum::routing::get;
use axum::Router;
use crate::tools::{BotCardScope, CallerKind, PermissionMode, TaintState};

use super::*;

const ENOUGH: usize = 1024;
const SOON: Duration = Duration::from_secs(5);

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    base
}

fn run() -> HostMcpRun {
    HostMcpRun {
        run_token: "tok".into(),
        job_id: "run_1".into(),
        bot_id: String::new(),
        session_id: "c1".into(),
        provider: "none".into(),
        caller: CallerKind::OrdinaryChat,
        mode: PermissionMode::Ask,
        card: BotCardScope::default(),
        daily_minutes_limit: 0,
        daily_usd_limit_cents: 0,
        run_pass_token: "mrp_1".into(),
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

/// Reads the file `/file` of a server that keeps its files at `store`.
async fn read_file(store: &str, most: usize) -> (Result<Vec<u8>, String>, usize) {
    let asked = Arc::new(AtomicUsize::new(0));
    let (heard, place) = (Arc::clone(&asked), format!("{store}/kept?sign=1"));
    let server = serve(Router::new().route(
        "/file",
        get(move |headers: HeaderMap| async move {
            assert_eq!(headers["authorization"], "Bearer mrp_1");
            heard.fetch_add(1, Ordering::SeqCst);
            Redirect::to(&place)
        }),
    ))
    .await;
    let taint = TaintState::default();
    let ctx = DispatchContext {
        taint: &taint,
        target_bot: None,
        document: None,
        owner_approved: false,
        approved_question_id: Some("ask_1"),
        idempotency_key: None,
    };
    let read = HostMcpServer::default()
        .run_pass_bytes(&run(), &ctx, &format!("{server}/file"), most, SOON)
        .await
        .map_err(|why| why.to_string());
    (read, asked.load(Ordering::SeqCst))
}

#[tokio::test]
async fn a_file_is_read_from_where_it_is_kept_and_the_pass_stays_here() {
    let headers = Arc::new(Mutex::new(HeaderMap::new()));
    let heard = Arc::clone(&headers);
    let store = serve(Router::new().route(
        "/kept",
        get(move |sent: HeaderMap| async move {
            *heard.lock().unwrap() = sent;
            "the file"
        }),
    ))
    .await;
    let (read, asked) = read_file(&store, ENOUGH).await;
    assert_eq!(read.unwrap(), b"the file");
    assert_eq!(asked, 1);
    let headers = std::mem::take(&mut *headers.lock().unwrap());
    assert!(!headers.contains_key("authorization") && !headers.contains_key("misty-approval"));
    let (read, _) = read_file(&store, 3).await;
    assert!(read.unwrap_err().contains("over the limit"));
}

#[tokio::test]
async fn an_address_that_ran_out_is_asked_for_again() {
    let times = Arc::new(AtomicUsize::new(0));
    let store = serve(Router::new().route(
        "/kept",
        get(move || async move {
            if times.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(StatusCode::FORBIDDEN)
            } else {
                Ok("the file")
            }
        }),
    ))
    .await;
    let (read, asked) = read_file(&store, ENOUGH).await;
    assert_eq!(read.unwrap(), b"the file");
    assert_eq!(asked, 2);
}

#[test]
fn a_secure_server_never_sends_a_reader_to_an_open_address() {
    let ask = "https://api.example.com/v1/file";
    assert!(file_address(ask, "http://files.example.com/kept").is_none());
    assert!(file_address(ask, "file:///etc/passwd").is_none());
    assert!(file_address(ask, "https://files.example.com/kept").is_some());
    let own = file_address("http://127.0.0.1:1/v1/file", "/v1/blobs/a").unwrap();
    assert_eq!(own.as_str(), "http://127.0.0.1:1/v1/blobs/a");
}
