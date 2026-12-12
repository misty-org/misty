use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

use super::*;

#[derive(Default)]
struct Server {
    asked_nonce: AtomicUsize,
    refreshes: AtomicUsize,
    sockets: AtomicUsize,
    seen: Mutex<Vec<String>>,
    nonces: Mutex<Vec<Option<String>>>,
    socket_queries: Mutex<Vec<(String, bool)>>,
    released: Mutex<Vec<String>>,
    frames: Mutex<Vec<String>>,
    close: Notify,
    say: Notify,
    to_say: Mutex<Option<String>>,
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
    let body = String::from_utf8_lossy(&raw[head_end..]).to_string();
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
        released
            if released.starts_with("/api/spaces/s1/conversations/c1/agent-threads/")
                && released.ends_with("/release") =>
        {
            lock(&server.released).push(body);
            respond(&mut stream, "204 No Content", &[], "").await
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
    let replay = format!("{{\"type\":\"replay\",\"events\":[],\"connection_id\":\"conn-{n}\"}}");
    if socket.send(Message::Text(replay.into())).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            received = socket.next() => match received {
                Some(Ok(Message::Text(text))) => lock(&server.frames).push(text.to_string()),
                Some(Ok(_)) => {}
                _ => return,
            },
            () = server.close.notified() => {
                let _ = socket.close(None).await;
                return;
            }
            () = server.say.notified() => {
                let said = lock(&server.to_say).take();
                if let Some(text) = said {
                    let _ = socket.send(Message::Text(text.into())).await;
                }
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

async fn connected(watch: &mut watch::Receiver<Option<String>>, want: Option<&str>) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while watch.borrow_and_update().as_deref() != want {
            watch.changed().await.unwrap();
        }
    })
    .await
    .expect("the connection didn't change in time");
}

fn place(thread: &str) -> ThreadRef {
    ThreadRef {
        space: "s1".into(),
        channel: "c1".into(),
        thread: thread.into(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_host_connects_with_its_own_session_and_holds_leases_while_connected() {
    let server = Arc::new(Server::default());
    let base = serve(server.clone()).await;
    let origin = origin_of(&url::Url::parse(&base).unwrap());
    let session = protocol::paths::session_name(&origin, "acct-1");
    let vault = Arc::new(MemoryVault::new());
    let events = Arc::new(Mutex::new(Vec::new()));
    let into = events.clone();
    let apps = Arc::new(AtomicUsize::new(0));
    let attached = apps.clone();
    let realtime = Realtime::new(
        &session,
        vault.clone(),
        Arc::new(move |event| lock(&into).push(event)),
        Arc::new(move || attached.load(Ordering::SeqCst)),
    );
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
    assert!(realtime.hold(None, place("t1"), "r1".into()).is_err());

    realtime.start(&tokio::runtime::Handle::current());
    let mut watch = realtime.watch_connection();
    realtime
        .keep(
            base.clone(),
            "acct-1".into(),
            "access-old".into(),
            "refresh-1".into(),
        )
        .unwrap();
    connected(&mut watch, Some("conn-1")).await;
    assert!(realtime.status().connected);
    let kept: serde_json::Value =
        serde_json::from_str(&vault.load(SERVICE, &session_entry(&session)).unwrap().unwrap()).unwrap();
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

    realtime.hold(None, place("t1"), "r1".into()).unwrap();
    realtime.hold(None, place("t2"), "r2".into()).unwrap();
    let event = serde_json::json!({ "type": "agent_turn_event", "thread_id": "t1", "turn_nonce": "n", "event": {} });
    realtime.send(event.to_string()).unwrap();
    let foreign = serde_json::json!({ "type": "agent_turn_event", "thread_id": "t9", "turn_nonce": "n", "event": {} });
    assert!(realtime.send(foreign.to_string()).is_err());
    assert!(realtime.send("{\"type\":\"presence\"}".into()).is_err());
    tokio::time::timeout(Duration::from_secs(5), async {
        while lock(&server.frames).is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(lock(&server.frames)[0].contains("\"thread_id\":\"t1\""));

    let mut engine_run = crate::journal::Meta::new("engine-1", "acct-1", Some(place("t1")));
    engine_run.invocations.push("r1".into());
    realtime.run_ended(&engine_run);
    tokio::time::timeout(Duration::from_secs(5), async {
        while lock(&server.released).is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(lock(&server.released)[0], "{\"connection_id\":\"conn-1\"}");

    let stopped = Arc::new(Mutex::new(Vec::<String>::new()));
    {
        let stopped = stopped.clone();
        realtime.on_stop(Arc::new(move |run| lock(&stopped).push(run.to_owned())));
    }
    *lock(&server.to_say) =
        Some("{\"type\":\"agent_stop\",\"thread_id\":\"t2\",\"by_user_id\":\"bo\"}".into());
    server.say.notify_waiters();
    tokio::time::timeout(Duration::from_secs(5), async {
        while lock(&stopped).is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(lock(&stopped).as_slice(), ["r2"]);

    apps.store(1, Ordering::SeqCst);
    *lock(&server.to_say) =
        Some("{\"type\":\"agent_stop\",\"thread_id\":\"t9\",\"by_user_id\":\"bo\"}".into());
    server.say.notify_waiters();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let heard = lock(&events).iter().any(
                |event| matches!(event, HostEvent::RealtimeMessage { text } if text.contains("t9")),
            );
            if heard {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("a stop for a thread the host holds no lease of yet still reaches Misty");
    assert_eq!(lock(&stopped).len(), 1);

    *lock(&server.to_say) = Some(
        "{\"type\":\"agent_answer\",\"thread_id\":\"t8\",\"request_id\":\"q1\",\"decision\":{\"decision\":\"allow_once\"}}".into(),
    );
    server.say.notify_waiters();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let heard = lock(&events).iter().any(
                |event| matches!(event, HostEvent::RealtimeMessage { text } if text.contains("agent_answer")),
            );
            if heard {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("an answer to an approval reaches Misty");
    assert_eq!(lock(&stopped).len(), 1);

    realtime.hold(Some(7), place("t3"), "r3".into()).unwrap();
    assert_eq!(realtime.lease_count(), 2);
    realtime.run_ended(&crate::journal::Meta::new(
        "r3",
        "acct-1",
        Some(place("t3")),
    ));
    assert_eq!(realtime.lease_count(), 2, "Misty still owns that turn");
    realtime.owner_gone(7);
    realtime.run_ended(&crate::journal::Meta::new(
        "r3",
        "acct-1",
        Some(place("t3")),
    ));
    assert_eq!(realtime.lease_count(), 1);
    realtime.hold(Some(8), place("t4"), "r4".into()).unwrap();
    realtime.let_go(&|thread, _| thread == "t4");
    assert_eq!(realtime.lease_count(), 1);
    realtime.let_go(&|_, _| false);
    assert_eq!(realtime.lease_count(), 0);
    assert!(lock(&stopped).iter().any(|run| run == "r4"));
    realtime.hold(None, place("t2"), "r2".into()).unwrap();
    apps.store(0, Ordering::SeqCst);

    server.close.notify_waiters();
    connected(&mut watch, Some("conn-2")).await;
    let events = lock(&events).clone();
    assert!(events.contains(&HostEvent::RealtimeChanged {
        connection_id: None
    }));
    assert!(events.contains(&HostEvent::LeaseLost {
        thread: place("t2")
    }));
    assert!(!events.contains(&HostEvent::LeaseLost {
        thread: place("t1")
    }));
    assert!(realtime.send(event.to_string()).is_err());

    let kept = realtime.saved().unwrap().refresh;
    realtime.sign_out().await;
    connected(&mut watch, None).await;
    assert!(lock(&server.seen).contains(&format!("/api/logout DPoP {kept}")));
    assert!(vault.load(SERVICE, &session_entry(&session)).unwrap().is_none());
    assert!(!realtime.status().signed_in);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_calls_that_find_the_access_token_stale_refresh_it_once() {
    let server = Arc::new(Server::default());
    let base = serve(server.clone()).await;
    let origin = origin_of(&url::Url::parse(&base).unwrap());
    let session = protocol::paths::session_name(&origin, "acct-1");
    let realtime = Realtime::new(
        &session,
        Arc::new(MemoryVault::new()),
        Arc::new(|_| {}),
        Arc::new(|| 0),
    );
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
