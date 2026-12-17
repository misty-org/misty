use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

use super::*;

#[derive(Default)]
struct Server {
    asked_nonce: AtomicUsize,
    refreshes: AtomicUsize,
    sockets: AtomicUsize,
    environment: AtomicUsize,
    resolutions: AtomicUsize,
    seen: Mutex<Vec<String>>,
    nonces: Mutex<Vec<Option<String>>>,
    socket_queries: Mutex<Vec<(String, bool)>>,
    released: Mutex<Vec<String>>,
    claim_connections: Mutex<Vec<String>>,
    turns: Mutex<Vec<serde_json::Value>>,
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
        "/api/spaces/s1/conversations" => respond(&mut stream,"200 OK",&[],r#"{"conversations":[{"id":"c1","agent_id":"a1"}]}"#).await,
        "/api/spaces/s1/agents" if server.environment.load(Ordering::SeqCst)==4 => respond(&mut stream,"200 OK",&[],r#"{"agents":[{"agent_id":"a1","engine_id":"codex"}]}"#).await,
        "/api/spaces/s1/agents" => respond(&mut stream,"200 OK",&[],r#"{"agents":[{"agent_id":"a1","engine_id":"claude"}]}"#).await,
        path if path.ends_with("/queue/pending/claim") => {
            let claim:serde_json::Value=serde_json::from_str(&body).unwrap();
            lock(&server.claim_connections).push(claim["connection_id"].as_str().unwrap().to_owned());
            // This mock records attempts without handing out any execution lease.
            respond(&mut stream,"200 OK",&[],r#"{"lease":false}"#).await
        }
        path if path.ends_with("/queue/q1/claim") => {
            let request:serde_json::Value=serde_json::from_str(&body).unwrap();
            assert_eq!(request["environment_schema"],1);
            let mut sent=serde_json::json!({
                "lease":true,"session_scope":"a".repeat(64),
                "message":{"id":"p1","sender_user_id":"acct-1","thread_id":"th","kind":"person","seq":4,"body":{"v":1,"text":"check files"}}
            });
            if server.environment.load(Ordering::SeqCst) == 7 {
                assert_eq!(request["workflow_timeouts"], true);
                sent["message"]["client_nonce"] = "auto_10000000-0000-4000-8000-000000000000".into();
                sent["message"]["body"]["workflow_timeout_ms"] = 1500.into();
            } else {
                assert!(request.get("workflow_timeouts").is_none());
            }
            if (1..=3).contains(&server.environment.load(Ordering::SeqCst)) {sent["environment_schema"]=1.into();}
            if server.environment.load(Ordering::SeqCst)==3{
                assert!(path.contains("/spaces/domain_acct1/conversations/personal_agent_scout/"));
                sent["message"]["seq"]=1.into();
                sent["message"]["body"]["text"]="private-request".into();
            }
            respond(&mut stream,"200 OK",&[],&sent.to_string()).await
        },
        path if path.ends_with("/environment/resolve") => {
            assert!(request_line.starts_with("POST "));
            assert_eq!(authorization,"DPoP access-new");
            let request:serde_json::Value=serde_json::from_str(&body).unwrap();
            assert_eq!(request,serde_json::json!({"connection_id":"conn-1","message_id":"p1","session_scope":"a".repeat(64)}));
            let count=server.resolutions.fetch_add(1,Ordering::SeqCst);
            if server.environment.load(Ordering::SeqCst)==2 && count>=2 {
                return respond(&mut stream,"403 Forbidden",&[],"{}").await;
            }
            let expiry=time::OffsetDateTime::now_utc()+time::Duration::seconds(60);
            let mut resolved=serde_json::json!({
                "schema":1,"scope":"a".repeat(64),"actor_id":"acct-1","space_id":"s1","conversation_id":"c1",
                "thread_id":"th","message_id":"p1","engine":"claude","agent_id":"a1","revision":2,
                "mode":"supervised","output_scope":"thread","expires_at":expiry.format(&time::format_description::well_known::Rfc3339).unwrap(),
                "skills":[{"id":"summarize-document","revision":1}],
                "bindings":[{"id":"space-library.read","actions":["read"],"artifact_id":"doc1","version":4}],
                "context":{"artifact_id":"doc1","version":4,"text":"approved-document-text"}
            });
            if server.environment.load(Ordering::SeqCst)==3 {
                assert!(path.contains("/spaces/domain_acct1/conversations/personal_agent_scout/"));
                resolved["space_id"]="domain_acct1".into();
                resolved["conversation_id"]="personal_agent_scout".into();
                resolved["agent_id"]="personal_agent_scout".into();
                resolved["skills"]=serde_json::json!([]);
                resolved["bindings"]=serde_json::json!([]);
                resolved["context"]=serde_json::Value::Null;
            }
            respond(&mut stream,"200 OK",&[],&resolved.to_string()).await
        },
        path if path.ends_with("/messages?limit=20&before=4") => respond(&mut stream,"200 OK",&[],r#"{"messages":[{"id":"c","kind":"comment","body":{"text":"privatecomment"}},{"id":"a","kind":"agent","reply_to":"p0","turn_nonce":"old","body":{"done":true,"message":{"state":"completed","content":"earlierresponse"},"items":["privatetool"]}},{"id":"p0","kind":"person","body":{"text":"earlierprompt"}}]}"#).await,
        path if path.ends_with("/folder") || (path.ends_with("/session") && request_line.starts_with("GET ")) => respond(&mut stream,"404 Not Found",&[],"{}").await,
        path if path.ends_with("/session") => {
            let marker:serde_json::Value=serde_json::from_str(&body).unwrap();
            assert_eq!(marker["body"]["v"],2);
            assert!(marker["body"]["scopeHash"].is_string());
            assert!(!body.contains("sess-a"));
            respond(&mut stream,"200 OK",&[],"{}").await
        },
        path if path.ends_with("/turns") || path.ends_with("/turns/t1") => {
            let snapshot:serde_json::Value=serde_json::from_str(&body).unwrap();
            let reply=serde_json::json!({"message":{"id":"t1","thread_id":path.split('/').nth(7),"reply_to":snapshot["reply_to"]},"lease":snapshot["done"]==false});
            {
            let mut turns=lock(&server.turns);
            assert_eq!(request_line.starts_with("POST ") && path.ends_with("/turns"),turns.is_empty());
            if !turns.is_empty(){assert!(request_line.starts_with("PATCH ") && path.ends_with("/turns/t1"));}
            turns.push(snapshot);
            }
            respond(&mut stream,"200 OK",&[],&reply.to_string()).await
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
    let device = if server.environment.load(Ordering::SeqCst) == 6 && n == 2 {
        "second-mac"
    } else {
        "studio"
    };
    let replay = serde_json::json!({
        "type":"replay","events":[],"device_id":device,"connection_id":format!("conn-{n}"),
    })
    .to_string();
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
    // A late frame for a different prompt in this same thread must never stop r2.
    realtime.store_turn(&place("t2"), None, serde_json::json!({
        "connection_id":"conn-1", "reply_to":"p1", "done":false, "body":{"invocationId":"r2"}
    })).await.unwrap();
    realtime.heard_from_server(
        r#"{"type":"agent_stop","thread_id":"t2","by_user_id":"acct-1","message_id":"older"}"#,
    );
    assert!(lock(&stopped).is_empty());
    *lock(&server.to_say) =
        Some("{\"type\":\"agent_stop\",\"thread_id\":\"t2\",\"by_user_id\":\"acct-1\",\"message_id\":\"p1\"}".into());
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
        Some("{\"type\":\"agent_stop\",\"thread_id\":\"t9\",\"by_user_id\":\"acct-1\",\"message_id\":\"p1\"}".into());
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
        "{\"type\":\"agent_answer\",\"thread_id\":\"t8\",\"request_id\":\"q1\",\"message_id\":\"p1\",\"by_user_id\":\"acct-1\",\"decision_id\":\"d1\",\"decision\":{\"decision\":\"allow_once\"}}".into(),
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

#[cfg(unix)]
#[test]
fn phone_run_checkpoints_the_question_and_answer_without_desktop() {
    use crate::space_runner::{
        tests::{make_harness, write_script},
        SpaceRunner,
    };
    use serde_json::json;
    let root = tempfile::tempdir().unwrap();
    if std::env::var_os("MISTY_PHONE_TEST_CHILD").is_none() {
        write_script(
            root.path(),
            "claude",
            r#"#!/bin/sh
case "$*" in
  *"auth status"*) echo '{"loggedIn":true}'; exit 0 ;;
esac
test -z "$MISTY_HOST_TOKEN$MISTY_HOST_API" || exit 13
read line
case "$line" in
  *privatecomment*|*privatetool*) exit 9 ;;
  *private-request*)
    case "$line" in *earlierprompt*|*approved-document-text*) exit 17 ;; esac
    case "$*" in *"--tools  --no-session-persistence"*) ;; *) exit 18 ;; esac
    echo '{"type":"system","subtype":"init","session_id":"private","model":"haiku","tools":[],"mcp_servers":[]}'
    echo '{"type":"result","subtype":"success","is_error":false,"result":"private-reply","session_id":"private","usage":{"input_tokens":1,"output_tokens":1}}'
    cat > /dev/null
    exit 0 ;;
  *earlierprompt*earlierresponse*) ;;
  *) exit 11 ;;
esac
test -z "$MISTY_TEST_UNRELATED_SECRET" || exit 12
case "$*" in
  *approved-document-text*) exit 14 ;;
  *"Summarize the selected document"*"--safe-mode"*"--strict-mcp-config"*"--tools  --no-session-persistence"*)
    case "$line" in *approved-document-text*) ;; *) exit 15 ;; esac
    echo '{"type":"system","subtype":"init","session_id":"protected","model":"haiku","tools":[],"mcp_servers":[]}'
    echo '{"type":"result","subtype":"success","is_error":false,"result":"approved-summary","session_id":"protected","usage":{"input_tokens":1,"output_tokens":1}}'
    cat > /dev/null
    exit 0 ;;
esac
echo '{"type":"system","subtype":"init","session_id":"sess-a","model":"haiku","tools":[],"mcp_servers":[]}'
echo '{"type":"control_request","request_id":"req-1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"echo hi"},"tool_use_id":"toolu_1","display_name":"Bash"}}'
read answer
echo '{"type":"result","subtype":"success","is_error":false,"result":"done","session_id":"sess-a","usage":{"input_tokens":1,"output_tokens":1}}'
cat > /dev/null
"#,
        );
        write_script(root.path(), "codex", "#!/bin/sh\nexit 1\n");
        // Desktop absent, closing mid-run, read-only Library grant, and
        // revocation before release, and a separate personal conversation.
        for (initial_clients, environment) in [
            ("0", "0"),
            ("1", "0"),
            ("0", "1"),
            ("0", "2"),
            ("0", "3"),
            ("0", "7"), // Workflow deadline while waiting for a tool approval.
            ("0", "5"), // Host connection lost at the waiting checkpoint.
            ("0", "4"),
        ] {
            if environment == "4" {
                write_script(
                    root.path(),
                    "codex",
                    r#"#!/bin/sh
case "$*" in
 "login status") exit 0 ;;
 *"features.plugins=false"*"notify=[]"*"allow_login_shell=false"*"app-server"*) ;;
 *) exit 11 ;;
esac
test -z "$MISTY_HOST_TOKEN$MISTY_HOST_API$MISTY_TEST_UNRELATED_SECRET" || exit 12
while IFS= read -r line; do
 id=$(printf '%s\n' "$line" | sed -n 's/^{"id":\([0-9]*\),.*/\1/p')
 case "$line" in
 *'"method":"initialize"'*) printf '{"id":%s,"result":{}}\n' "$id" ;;
 *'"method":"thread/start"'*)
   case "$line" in *'"approvalPolicy":"untrusted"'*'"sandbox":"read-only"'*) ;; *) exit 13 ;; esac
   printf '{"id":%s,"result":{"thread":{"id":"main"},"model":"codex"}}\n' "$id" ;;
 *'"method":"turn/start"'*)
   case "$line" in *privatecomment*|*privatetool*) exit 14 ;; *earlierprompt*earlierresponse*) ;; *) exit 15 ;; esac
   printf '{"id":%s,"result":{"turn":{"id":"n"}}}\n' "$id"
   echo '{"method":"turn/started","params":{"threadId":"main","turn":{"id":"n","items":[],"status":"inProgress"}}}'
   echo '{"id":100,"method":"item/commandExecution/requestApproval","params":{"threadId":"main","turnId":"n","itemId":"cmd","command":"echo hi","startedAtMs":1}}' ;;
 *'"id":100'*'"decision":"accept"'*)
   echo '{"method":"item/completed","params":{"threadId":"main","turnId":"n","item":{"id":"response","type":"agentMessage","text":"done"}}}'
   echo '{"method":"turn/completed","params":{"threadId":"main","turn":{"id":"n","items":[],"status":"completed","error":null}}}' ;;
 esac
done
"#,
                );
            }
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .arg("phone_run_checkpoints_the_question_and_answer_without_desktop")
                .env("MISTY_PHONE_TEST_CHILD", initial_clients)
                .env("MISTY_TEST_ENVIRONMENT", environment)
                .env("MISTY_TEST_UNRELATED_SECRET", "must not be inherited")
                .env("MISTY_DATA_ROOT", root.path())
                .env("HOME", root.path())
                .env("PATH", format!("{}:/usr/bin:/bin", root.path().display()))
                .status()
                .unwrap();
            assert!(
                status.success(),
                "initial Desktop connections: {initial_clients}, environment: {environment}"
            );
        }
        return;
    }
    let (runtime, _, engines, clients) = make_harness(root.path());
    runtime.block_on(async {
        let server=Arc::new(Server::default());
        let environment=std::env::var("MISTY_TEST_ENVIRONMENT").unwrap().parse::<usize>().unwrap();
        server.environment.store(environment,Ordering::SeqCst);
        let base=serve(server.clone()).await;
        let origin=origin_of(&url::Url::parse(&base).unwrap());
        let session=protocol::paths::session_name(&origin,"acct-1");
        let initial = std::env::var("MISTY_PHONE_TEST_CHILD").unwrap().parse::<usize>().unwrap();
        let apps=Arc::new(AtomicUsize::new(initial));
        let attached=apps.clone();
        let realtime=Realtime::new(&session,Arc::new(MemoryVault::new()),Arc::new(|_|{}),Arc::new(move||attached.load(Ordering::SeqCst)));
        let runner=SpaceRunner::new(realtime.clone(),engines.clone(),clients,runtime.handle().clone());
        runner.set_enabled(true);
        let weak=Arc::downgrade(&runner);
        realtime.on_connected(Arc::new(move|id|{if let Some(handler)=weak.upgrade(){handler.set_device_id(id);handler.publish_readiness();}}));
        let weak=Arc::downgrade(&runner);
        realtime.on_space_event(Arc::new(move|frame|{if let Some(handler)=weak.upgrade(){handler.handle_frame(frame);}}));
        let mut watch=realtime.watch_connection();
        realtime.start(runtime.handle());
        realtime.keep(base,"acct-1".into(),"access-new".into(),"refresh-1".into()).unwrap();
        connected(&mut watch,Some("conn-1")).await;
        let ready_engines=if environment==4 {vec!["claude","codex"]}else{vec!["claude"]};
        tokio::time::timeout(Duration::from_secs(10),async {
            while !lock(&server.frames).iter().any(|frame|serde_json::from_str::<serde_json::Value>(frame).unwrap()==json!({
                "type":"device.readiness","engines":ready_engines,"environment_schema":1
            })){tokio::time::sleep(Duration::from_millis(20)).await;}
        }).await.expect("the background host verifies sign-in before announcing readiness");
        let send=|frame:serde_json::Value|{*lock(&server.to_say)=Some(frame.to_string()); server.say.notify_one();};
        let (space_id,channel_id)=if environment==3 {("domain_acct1","personal_agent_scout")} else {("s1","c1")};
        let mut queue=json!({"type":"event","event":{"space_id":space_id,"type":"agent_thread.queue_next","payload":{"sender_user_id":"acct-1","host_only":true,"target_device_id":"studio","thread_id":"th","conversation_id":channel_id,"entry_id":"q1"}}});
        for (field,value) in [("target_device_id",json!("second-mac")),("target_device_id",json!(null)),("sender_user_id",json!("observer")),("target_user_id",json!("observer"))]{
            let mut wrong=queue.clone();
            wrong["event"]["payload"][field]=value;
            wrong["event"]["payload"]["entry_id"]=json!("other-target");
            realtime.heard_from_server(&wrong.to_string());
        }
        if environment == 7 { queue["event"]["payload"]["workflow_timeouts"] = json!(true); }
        send(queue.clone());
        let wait=|done:bool|{let server=server.clone();async move {tokio::time::timeout(Duration::from_secs(10),async {
            loop {
                if let Some(turn)=lock(&server.turns).last().filter(|turn|turn["done"]==done).cloned(){return turn;}
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }).await.unwrap_or_else(|_|panic!("calls {:?} turns {:?}",lock(&server.seen),lock(&server.turns)))}};
        if (1..=3).contains(&environment) {
            let completed=wait(true).await;
            assert_eq!(server.resolutions.load(Ordering::SeqCst),3,"{completed}");
            assert_eq!(apps.load(Ordering::SeqCst),0);
            assert!(!lock(&server.seen).iter().any(|path|["/agents ","/folder ","/session "].iter().any(|endpoint|path.contains(endpoint))));
            assert!(!completed.to_string().contains("approved-document-text"));
            assert!(!lock(&server.frames).iter().any(|line|line.contains("approved-document-text")));
            if environment==3 {
                assert_eq!(completed["outcome"],"done");
                assert_eq!(completed["body"]["message"]["content"],"private-reply");
                assert!(!lock(&server.seen).iter().any(|path|path.contains("/spaces/s1/")));
            } else if environment==1 {
                assert_eq!(completed["outcome"],"done");
                assert_eq!(completed["body"]["message"]["content"],"approved-summary");
            } else {
                assert_eq!(completed["outcome"],"failed");
                assert!(!completed.to_string().contains("approved-summary"));
            }
            return;
        }
        let checkpoint=wait(false).await;
        let ask=checkpoint["body"]["items"].as_array().unwrap().iter().find(|v|v["type"]=="approval_request").unwrap();
        assert_eq!(ask["status"],"waiting");
        assert!(ask["requestId"].is_string());
        assert!(!checkpoint.to_string().contains("earlierprompt"));
        assert!(!lock(&server.frames).iter().any(|line|line.contains("earlierprompt")));
        assert_eq!(checkpoint["reply_to"],"p1");
        assert_eq!(checkpoint["connection_id"],"conn-1");
        let run=checkpoint["body"]["invocationId"].as_str().unwrap();
        assert!(realtime.runs_headless(&crate::journal::Meta::new(run,"acct-1",Some(place("th")))));
        assert!(!realtime.runs_headless(&crate::journal::Meta::new("desktop-run","acct-1",Some(place("other")))));
        assert_eq!(apps.swap(0,Ordering::SeqCst),initial);
        realtime.desktop_departed();
        assert!(engines.list().is_empty(),"Desktop cannot adopt or close the host provider session");
        if initial>0{
            apps.store(1,Ordering::SeqCst);
            realtime.let_go(&|_,owner|owner.is_some());
            realtime.heard_from_server(&queue.to_string());
            assert!(realtime.hold(Some(7),place("th"),"other".into()).is_err());
            assert!(realtime.release_desktop(7,&place("th")).is_err());
            assert!(realtime.store_turn(&place("th"),None,json!({"body":{"invocationId":"other"},"connection_id":"conn-1"})).await.is_err());
            assert!(realtime.store_turn(&place("th"),None,json!({"body":{"invocationId":run},"connection_id":"old-connection"})).await.is_err());
        }
        assert_eq!(realtime.lease_count(),1);
        assert!(realtime.send_from_app(json!({"type":"agent_answer_ack","thread_id":"th"}).to_string()).is_err());
        let expires=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64+60_000;
        let decision=json!({"type":"agent_answer","expires_at_ms":expires,"thread_id":"th","message_id":"p1","invocation_id":run,"decision_id":"d1","request_id":ask["requestId"],"decision":{"decision":"allow_once"},"by_user_id":"acct-1"});
        assert!(!lock(&server.seen).iter().any(|path|path.contains("/queue/other-target/claim")));
        if environment == 7 {
            let failed = wait(true).await;
            assert_eq!(failed["turn_nonce"], checkpoint["turn_nonce"]);
            assert_eq!(failed["reply_to"], "p1");
            assert_eq!(failed["outcome"], "failed");
            assert_eq!(failed["body"]["message"]["state"], "failed");
            assert_eq!(failed["body"]["message"]["content"], "The workflow step exceeded its time limit.");
            assert_eq!(engines.count(), 0);
            realtime.heard_from_server(&decision.to_string());
            assert!(!lock(&server.frames).iter().any(|frame|frame.contains("agent_answer_ack")));
            assert_eq!(lock(&server.seen).iter().filter(|v|v.contains("/queue/q1/claim")).count(),1);
            return;
        }
        if environment==5 {
            // No approval may be applied under a replacement connection, even
            // if the sender, request and device still match.
            realtime.heard_from_server(&queue.to_string());
            server.close.notify_one();
            connected(&mut watch,None).await;
            connected(&mut watch,Some("conn-2")).await;
            tokio::time::timeout(Duration::from_secs(5),async{
                while engines.count()!=0 {tokio::time::sleep(Duration::from_millis(10)).await;}
            }).await.expect("losing the host connection must end the provider");
            assert_eq!(realtime.lease_count(),0);
            realtime.heard_from_server(&decision.to_string());
            assert!(!lock(&server.frames).iter().any(|frame|frame.contains("agent_answer_ack")));
            assert_eq!(lock(&server.seen).iter().filter(|v|v.contains("/queue/q1/claim")).count(),1);
            assert!(!lock(&server.turns).iter().any(|turn|turn["done"]==true));
            assert!(lock(&server.released).is_empty());
            return;
        }
        let mut foreign = decision.clone();
        foreign["by_user_id"] = json!("observer");
        realtime.heard_from_server(&foreign.to_string());
        let mut stale = decision.clone();
        stale["message_id"] = json!("previous");
        realtime.heard_from_server(&stale.to_string());
        assert!(!lock(&server.frames).iter().any(|v|v.contains("agent_answer_ack")));
        send(decision);
        let final_turn=wait(true).await;
        assert_eq!(final_turn["turn_nonce"],checkpoint["turn_nonce"]);
        assert_eq!(final_turn["outcome"],"done");
        assert_eq!(final_turn["body"]["message"]["state"],"completed");
        assert!(final_turn["body"]["message"]["durationMs"].as_u64().is_some());
        assert_eq!(final_turn["body"]["message"]["content"],"done");
        assert_eq!(apps.load(Ordering::SeqCst),initial);
        assert_eq!(lock(&server.turns).iter().filter(|v|v["done"]==true).count(),1);
        assert_eq!(lock(&server.seen).iter().filter(|v|v.contains("/queue/q1/claim")).count(),1);
        assert!(final_turn["body"]["items"].as_array().unwrap().iter().any(|v|v["answer"]["decision"]=="allow_once"));
        assert!(lock(&server.frames).iter().any(|f|f.contains("device.readiness")));
        tokio::time::timeout(Duration::from_secs(2),async {
            while !lock(&server.frames).iter().any(|f|serde_json::from_str::<serde_json::Value>(f).unwrap()==json!({
                "type":"agent_answer_ack","decision_id":"d1","thread_id":"th","message_id":"p1","request_id":ask["requestId"]
            })) {tokio::time::sleep(Duration::from_millis(10)).await;}
        }).await.expect("host confirms delivery after engine receipt");
        assert!(lock(&server.released).is_empty());
    });
}

#[cfg(unix)]
#[test]
fn two_hosts_wait_for_an_explicit_queue_target_before_attempting_a_claim() {
    use crate::space_runner::{tests::make_harness, SpaceRunner};
    use serde_json::json;
    let root = tempfile::tempdir().unwrap();
    let (runtime, _, engines, clients) = make_harness(root.path());
    runtime.block_on(async {
        let server = Arc::new(Server::default());
        server.environment.store(6, Ordering::SeqCst);
        let base = serve(server.clone()).await;
        let origin = origin_of(&url::Url::parse(&base).unwrap());
        let session = protocol::paths::session_name(&origin, "acct-1");
        let mut hosts = Vec::new();
        for device in ["studio", "second-mac"] {
            let realtime = Realtime::new(
                &session,
                Arc::new(MemoryVault::new()),
                Arc::new(|_| {}),
                Arc::new(|| 0),
            );
            let runner = SpaceRunner::new(
                realtime.clone(),
                engines.clone(),
                clients.clone(),
                runtime.handle().clone(),
            );
            runner.set_enabled(true);
            let ready = Arc::new(Notify::new());
            let signal = ready.clone();
            let weak = Arc::downgrade(&runner);
            realtime.on_connected(Arc::new(move |id| {
                assert_eq!(id.as_deref(), Some(device));
                weak.upgrade().unwrap().set_device_id(id);
                signal.notify_one();
            }));
            let weak = Arc::downgrade(&runner);
            realtime.on_space_event(Arc::new(move |frame| {
                weak.upgrade().unwrap().handle_frame(frame);
            }));
            realtime.start(runtime.handle());
            realtime
                .keep(
                    base.clone(),
                    "acct-1".into(),
                    "access-new".into(),
                    "refresh-1".into(),
                )
                .unwrap();
            tokio::time::timeout(Duration::from_secs(5), ready.notified())
                .await
                .unwrap();
            hosts.push((realtime, runner));
        }
        let announce = |device: &str| {
            let text = json!({
                "type":"event","event":{"space_id":"s1","type":"agent_thread.queue_next",
                 "payload":{"target_device_id":device,"host_only":true,"sender_user_id":"acct-1",
                 "thread_id":"th","conversation_id":"c1","entry_id":"pending"}}
            })
            .to_string();
            for (host, _) in &hosts {
                host.heard_from_server(&text);
            }
        };
        let wait_for = |count: usize| {
            let server = server.clone();
            async move {
                tokio::time::timeout(Duration::from_secs(5), async {
                    while lock(&server.claim_connections).len() < count {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                })
                .await
                .unwrap();
            }
        };
        // A sender's unavailable computer cannot be replaced by a ready sibling.
        announce("offline-mac");
        announce("");
        announce("studio");
        wait_for(1).await;
        assert_eq!(*lock(&server.claim_connections), ["conn-1"]);
        hosts[0].1.set_enabled(false);
        announce("studio");
        // This is the same pending entry after explicit server retargeting.
        announce("second-mac");
        wait_for(2).await;
        assert_eq!(*lock(&server.claim_connections), ["conn-1", "conn-2"]);
        assert_eq!(engines.count(), 0);
        assert!(hosts.iter().all(|(host, _)| host.lease_count() == 0));
    });
}
