use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

use super::*;

#[derive(Default)]
struct Server {
    busy: AtomicUsize,
    asked_nonce: AtomicUsize,
    refreshes: AtomicUsize,
    sockets: AtomicUsize,
    seen: Mutex<Vec<String>>,
    nonces: Mutex<Vec<Option<String>>>,
    socket_queries: Mutex<Vec<(String, bool)>>,
    close: Notify,
}

fn claims(proof: &str) -> serde_json::Value {
    let payload = proof.split('.').nth(1).unwrap_or("");
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

async fn respond(stream: &mut TcpStream, status: &str, headers: &[(&str, &str)], body: &str) {
    let mut head = format!(
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n",
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body.as_bytes()).await;
    let _ = stream.shutdown().await;
}

async fn http(server: Arc<Server>, mut stream: TcpStream) {
    let mut raw = Vec::new();
    let mut chunk = [0_u8; 4096];
    let head_end = loop {
        let read = stream.read(&mut chunk).await.unwrap_or(0);
        if read == 0 {
            return;
        }
        raw.extend_from_slice(&chunk[..read]);
        if let Some(at) = raw.windows(4).position(|window| window == b"\r\n\r\n") {
            break at + 4;
        }
    };
    let head = String::from_utf8_lossy(&raw[..head_end]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or("").to_owned();
    let headers: HashMap<String, String> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    let length: usize = headers
        .get("content-length")
        .and_then(|length| length.parse().ok())
        .unwrap_or(0);
    while raw.len() < head_end + length {
        let read = stream.read(&mut chunk).await.unwrap_or(0);
        if read == 0 {
            break;
        }
        raw.extend_from_slice(&chunk[..read]);
    }
    let path = request_line.split(' ').nth(1).unwrap_or("").to_owned();
    let authorization = headers.get("authorization").cloned().unwrap_or_default();
    let proof = headers.get("dpop").cloned().unwrap_or_default();
    lock(&server.seen).push(format!("{path} {authorization}"));
    lock(&server.nonces).push(claims(&proof)["nonce"].as_str().map(str::to_owned));
    match path.as_str() {
        "/api/realtime/tickets" => {
            if server.asked_nonce.fetch_add(1, Ordering::SeqCst) == 0 {
                return respond(
                    &mut stream,
                    "401 Unauthorized",
                    &[
                        ("www-authenticate", "DPoP error=\"use_dpop_nonce\""),
                        ("dpop-nonce", "nonce-1"),
                    ],
                    "{}",
                )
                .await;
            }
            if authorization == "DPoP access-new" && claims(&proof)["ath"].is_string() {
                respond(&mut stream, "201 Created", &[], "{\"ticket\":\"ticket-1\"}").await
            } else {
                respond(&mut stream, "401 Unauthorized", &[], "{}").await
            }
        }
        "/api/probe" if authorization == "DPoP access-new" => {
            respond(&mut stream, "200 OK", &[], "{\"ok\":true}").await
        }
        "/api/busy" if server.busy.fetch_add(1, Ordering::SeqCst) < 2 => {
            let headers = [("retry-after", "0")];
            respond(
                &mut stream,
                "429 Too Many Requests",
                &headers,
                "too many requests",
            )
            .await
        }
        "/api/busy" => respond(&mut stream, "200 OK", &[], "{\"ok\":true}").await,
        "/api/blocked" => {
            let headers = [("retry-after", "60")];
            respond(
                &mut stream,
                "429 Too Many Requests",
                &headers,
                "temporarily blocked",
            )
            .await
        }
        "/api/auth/refresh" if authorization == "DPoP refresh-1" => {
            server.refreshes.fetch_add(1, Ordering::SeqCst);
            respond(
                &mut stream,
                "200 OK",
                &[
                    ("x-misty-access-token", "access-new"),
                    ("x-misty-refresh-token", "refresh-2"),
                ],
                "{}",
            )
            .await
        }
        "/api/logout"
            if authorization.starts_with("DPoP refresh-") && claims(&proof)["ath"].is_null() =>
        {
            respond(&mut stream, "200 OK", &[], "{\"status\":\"ok\"}").await
        }
        _ => respond(&mut stream, "401 Unauthorized", &[], "{}").await,
    }
}

#[allow(
    clippy::result_large_err,
    reason = "tungstenite's own handshake callback type"
)]
async fn socket(server: Arc<Server>, stream: TcpStream) {
    let catcher = server.clone();
    let callback = move |request: &tokio_tungstenite::tungstenite::handshake::server::Request,
                         response| {
        lock(&catcher.socket_queries).push((
            request.uri().query().unwrap_or("").to_owned(),
            request.headers().contains_key("dpop"),
        ));
        Ok(response)
    };
    let Ok(mut socket) = tokio_tungstenite::accept_hdr_async(stream, callback).await else {
        return;
    };
    let n = server.sockets.fetch_add(1, Ordering::SeqCst) + 1;
    let replay = serde_json::json!({
        "type":"replay","events":[],"device_id":"studio","connection_id":format!("conn-{n}"),
    })
    .to_string();
    if socket.send(Message::Text(replay.into())).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            received = socket.next() => match received {
                Some(Ok(_)) => {}
                _ => return,
            },
            () = server.close.notified() => {
                let _ = socket.close(None).await;
                return;
            }
        }
    }
}

async fn serve(server: Arc<Server>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let server = server.clone();
            tokio::spawn(async move {
                let mut first = [0_u8; 64];
                let peeked = stream.peek(&mut first).await.unwrap_or(0);
                if first[..peeked].starts_with(b"GET /api/realtime") {
                    socket(server, stream).await;
                } else {
                    http(server, stream).await;
                }
            });
        }
    });
    format!("http://{address}/api")
}

/// Waits until the server has seen `sockets` connections and the host reports being `online`.
async fn connected(realtime: &Realtime, server: &Server, sockets: usize, online: bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while server.sockets.load(Ordering::SeqCst) < sockets
            || realtime.status().connected != online
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the connection didn't change in time");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_host_connects_with_its_own_session_and_reconnects() {
    let server = Arc::new(Server::default());
    let base = serve(server.clone()).await;
    let origin = origin_of(&url::Url::parse(&base).unwrap());
    let session = misty_core::protocol::paths::session_name(&origin, "acct-1");
    let vault = Arc::new(MemoryVault::new());
    let realtime = Realtime::new(&session, vault.clone());
    assert!(!realtime.status().signed_in);
    let proof = realtime
        .proof("POST", &format!("{base}/me/sessions/host"), Some("n-0"))
        .unwrap();
    assert_eq!(claims(&proof)["htu"], format!("{base}/me/sessions/host"));
    assert_eq!(claims(&proof)["nonce"], "n-0");
    assert!(claims(&proof).get("ath").is_none());
    assert!(realtime
        .proof("GET", &format!("{base}/me/sessions/host"), None)
        .is_err());
    assert!(realtime
        .proof("POST", &format!("{base}/auth/refresh"), None)
        .is_err());
    assert!(vault
        .load(SERVICE, &format!("session-proof/{origin}\nhost"))
        .unwrap()
        .is_some());
    assert!(matches!(
        realtime.keep(base.clone(), "someone-else".into(), "a".into(), "r".into()),
        Err(HostError::Denied(_))
    ));

    realtime.start(&tokio::runtime::Handle::current());
    realtime
        .keep(
            base.clone(),
            "acct-1".into(),
            "access-old".into(),
            "refresh-1".into(),
        )
        .unwrap();
    connected(&realtime, &server, 1, true).await;
    let kept: serde_json::Value = serde_json::from_str(
        &vault
            .load(SERVICE, &session_entry(&session))
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(kept["refresh"], "refresh-2");
    let seen = lock(&server.seen).clone();
    assert!(
        seen.contains(&"/api/auth/refresh DPoP refresh-1".to_owned()),
        "{seen:?}"
    );
    assert!(lock(&server.nonces)
        .iter()
        .skip(1)
        .all(|nonce| nonce.as_deref() == Some("nonce-1")));
    let (query, proved) = lock(&server.socket_queries)[0].clone();
    assert!(
        query.contains("ticket=ticket-1")
            && query.contains("live=1")
            && query.contains("client=host")
    );
    assert!(proved);

    server.close.notify_waiters();
    connected(&realtime, &server, 2, true).await;

    let kept = realtime.saved().unwrap().refresh;
    realtime.sign_out().await;
    connected(&realtime, &server, 2, false).await;
    assert!(lock(&server.seen).contains(&format!("/api/logout DPoP {kept}")));
    assert!(vault
        .load(SERVICE, &session_entry(&session))
        .unwrap()
        .is_none());
    assert!(!realtime.status().signed_in);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_calls_that_find_the_access_token_stale_refresh_it_once() {
    let server = Arc::new(Server::default());
    let base = serve(server.clone()).await;
    let origin = origin_of(&url::Url::parse(&base).unwrap());
    let session = misty_core::protocol::paths::session_name(&origin, "acct-1");
    let realtime = Realtime::new(&session, Arc::new(MemoryVault::new()));
    realtime
        .keep(
            base.clone(),
            "acct-1".into(),
            "access-old".into(),
            "refresh-1".into(),
        )
        .unwrap();
    let (first, second) = tokio::join!(
        realtime.call("/probe", serde_json::json!({})),
        realtime.call("/probe", serde_json::json!({}))
    );
    assert_eq!(first.unwrap()["ok"], true);
    assert_eq!(second.unwrap()["ok"], true);
    assert_eq!(server.refreshes.load(Ordering::SeqCst), 1);
    assert!(realtime.status().signed_in);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_is_asked_too_much_is_asked_again_when_it_says_so() {
    let server = Arc::new(Server::default());
    let base = serve(server.clone()).await;
    let origin = origin_of(&url::Url::parse(&base).unwrap());
    let session = misty_core::protocol::paths::session_name(&origin, "acct-1");
    let realtime = Realtime::new(&session, Arc::new(MemoryVault::new()));
    realtime
        .keep(
            base.clone(),
            "acct-1".into(),
            "access-new".into(),
            "refresh-1".into(),
        )
        .unwrap();
    let answer = realtime.call("/busy", serde_json::json!({})).await;
    assert_eq!(answer.unwrap()["ok"], true);
    assert_eq!(server.busy.load(Ordering::SeqCst), 3);

    // A minute is too long to keep whoever asked waiting.
    let asked = std::time::Instant::now();
    let refused = realtime
        .call("/blocked", serde_json::json!({}))
        .await
        .unwrap_err();
    assert_eq!(refused.status(), Some(429));
    assert!(!refused.is_final() && asked.elapsed() < Duration::from_secs(5));
}

#[test]
fn what_an_address_asks_for_stays_out_of_its_path() {
    let base = base_of("https://api.misty.test/v1").unwrap();
    assert_eq!(
        endpoint(&base, "/me/memory-files?include_teammates=1").as_str(),
        "https://api.misty.test/v1/me/memory-files?include_teammates=1"
    );
    assert_eq!(
        endpoint(&base, "/me/bots").as_str(),
        "https://api.misty.test/v1/me/bots"
    );
}

#[test]
fn what_the_server_says_about_devices_and_runs_reaches_this_computer() {
    let realtime = Realtime::new("s", Arc::new(MemoryVault::new()));
    let heard = Arc::new(Mutex::new(Vec::new()));
    let hears = heard.clone();
    realtime.on_host_control(Arc::new(move |frame: &serde_json::Value| {
        let about = frame["event"]["type"].as_str().unwrap_or("host").to_owned();
        lock(&hears).push(about);
    }));
    let every = [
        "shared_workspace",
        "runs",
        "permissions",
        "bot_question",
        "bot_automation",
        "security.device_confirmed",
        "security.device_revoked",
        "security.recovery_completed",
    ];
    for about in every.iter().chain(&["typing", "message"]) {
        let frame = serde_json::json!({ "type": "event", "event": { "type": about } });
        realtime.heard_from_server(&frame.to_string());
    }
    assert_eq!(*lock(&heard), every);
}
