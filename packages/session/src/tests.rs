//! Requests against a small pretend server, which counts what it was asked.

use crate::{
    tokens::{self, made, Pair},
    transport::{address, request, sign_out, Ask},
    Problem,
};
use serde_json::json;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

const FAR: u64 = 9_999_999_999;

#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<(String, HashMap<String, String>)>>>);

impl Heard {
    fn count(&self, line: &str) -> usize {
        self.0.lock().unwrap().iter().filter(|(asked, _)| asked == line).count()
    }
    fn header(&self, line: &str, name: &str) -> String {
        let heard = self.0.lock().unwrap();
        let (_, headers) = heard.iter().rev().find(|(asked, _)| asked == line).unwrap();
        headers.get(name).cloned().unwrap_or_default()
    }
}

/// Answers each request with what `answer` makes of its first line and its headers.
async fn server(
    answer: impl Fn(&str, &HashMap<String, String>) -> (u16, String, String) + Send + Sync + 'static,
) -> (String, Heard) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let (heard, answer) = (Heard::default(), Arc::new(answer));
    let kept = heard.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let (kept, answer) = (kept.clone(), answer.clone());
            tokio::spawn(async move {
                let mut bytes = Vec::new();
                while !bytes.windows(4).any(|four| four == b"\r\n\r\n") {
                    if stream.read_buf(&mut bytes).await.unwrap_or(0) == 0 {
                        return;
                    }
                }
                let text = String::from_utf8_lossy(&bytes).into_owned();
                let mut lines = text.lines();
                let line = lines.next().unwrap().trim_end_matches(" HTTP/1.1").to_owned();
                let headers: HashMap<String, String> = lines
                    .take_while(|line| !line.is_empty())
                    .filter_map(|line| line.split_once(": "))
                    .map(|(name, value)| (name.to_ascii_lowercase(), value.to_owned()))
                    .collect();
                kept.0.lock().unwrap().push((line.clone(), headers.clone()));
                let (status, extra, body) = answer(&line, &headers);
                let length = body.len();
                let _ = stream
                    .write_all(format!("HTTP/1.1 {status} X\r\n{extra}content-length: {length}\r\nconnection: close\r\n\r\n{body}").as_bytes())
                    .await;
                let _ = stream.shutdown().await;
            });
        }
    });
    (base, heard)
}

fn signed_in(base: &str, access: &str) -> String {
    let (_, origin) = address(base, "/me").unwrap();
    let pair = Pair::checked(access, &made("ana", "refresh", FAR)).unwrap();
    tokens::sign_in(&origin, pair).unwrap();
    origin
}

fn ask(base: &str, method: &str, path: &str) -> Ask {
    Ask { base: base.into(), method: method.into(), path: path.into(), ..Ask::default() }
}

/// Every sign-in and sign-out counts as a change for all servers, so these take turns.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn new_pair() -> String {
    format!(
        "x-misty-access-token: {}\r\nx-misty-refresh-token: {}\r\n",
        made("ana", "access", FAR),
        made("ana", "refresh", FAR - 1)
    )
}

#[tokio::test]
async fn several_requests_with_an_old_token_share_one_refresh() {
    let _turn = TURN.lock().await;
    let fresh = format!("DPoP {}", made("ana", "access", FAR));
    let (base, heard) = server(move |line, headers| match line {
        "POST /v1/auth/refresh" => (204, new_pair(), String::new()),
        _ if headers["authorization"] == fresh => (200, String::new(), r#"{"id":"ana"}"#.into()),
        _ => (401, String::new(), r#"{"code":"not_authenticated"}"#.into()),
    })
    .await;
    signed_in(&base, &made("ana", "access", FAR - 5));
    let (one, two, three) = tokio::join!(
        request(ask(&base, "GET", "/me")),
        request(ask(&base, "GET", "/me")),
        request(ask(&base, "GET", "/me"))
    );
    for answer in [one, two, three] {
        let answer = answer.unwrap();
        assert_eq!((answer.status, answer.ended), (200, false));
        assert_eq!(answer.body["id"], "ana");
    }
    assert_eq!(heard.count("POST /v1/auth/refresh"), 1);
}

#[tokio::test]
async fn a_token_that_is_nearly_over_is_replaced_before_it_is_used() {
    let _turn = TURN.lock().await;
    let (base, heard) = server(|line, _| match line {
        "POST /v1/auth/refresh" => (204, new_pair(), String::new()),
        _ => (200, String::new(), "{}".into()),
    })
    .await;
    signed_in(&base, &made("ana", "access", 100));
    assert_eq!(request(ask(&base, "GET", "/me")).await.unwrap().status, 200);
    assert_eq!((heard.count("POST /v1/auth/refresh"), heard.count("GET /v1/me")), (1, 1));
}

#[tokio::test]
async fn a_wrong_password_signs_nobody_out() {
    let _turn = TURN.lock().await;
    let (base, heard) = server(|_, _| (401, String::new(), "invalid credentials".into())).await;
    let origin = signed_in(&base, &made("ana", "access", FAR));
    let answer = request(ask(&base, "PUT", "/me/password")).await.unwrap();
    assert_eq!((answer.status, answer.ended), (401, false));
    assert_eq!(answer.body, json!("invalid credentials"));
    assert_eq!(heard.count("POST /v1/auth/refresh"), 0);
    assert!(tokens::of(&origin).unwrap().is_some());
}

#[tokio::test]
async fn a_session_the_server_ended_is_forgotten_here() {
    let _turn = TURN.lock().await;
    let (base, _) = server(|line, _| match line {
        "POST /v1/auth/refresh" => (401, "x-misty-session-ended: 1\r\n".into(), "not authenticated".into()),
        _ => (401, String::new(), "not authenticated".into()),
    })
    .await;
    let origin = signed_in(&base, &made("ana", "access", FAR));
    let answer = request(ask(&base, "GET", "/me")).await.unwrap();
    assert_eq!((answer.status, answer.ended), (401, true));
    assert!(tokens::of(&origin).unwrap().is_none());
}

#[tokio::test]
async fn a_proof_the_server_refuses_signs_nobody_out() {
    let _turn = TURN.lock().await;
    let challenge = "www-authenticate: DPoP error=\"invalid_dpop_proof\", algs=\"ES256\"\r\n";
    let (base, _) = server(move |_, _| (401, challenge.into(), "not authenticated".into())).await;
    let origin = signed_in(&base, &made("ana", "access", FAR));
    let answer = request(ask(&base, "GET", "/me")).await.unwrap();
    assert_eq!((answer.status, answer.ended), (401, false));
    assert!(tokens::of(&origin).unwrap().is_some());
}

#[tokio::test]
async fn a_server_in_trouble_signs_nobody_out() {
    let _turn = TURN.lock().await;
    let (base, _) = server(|line, _| match line {
        "POST /v1/auth/refresh" => (503, String::new(), "authentication unavailable".into()),
        _ => (401, String::new(), "not authenticated".into()),
    })
    .await;
    let origin = signed_in(&base, &made("ana", "access", FAR));
    let answer = request(ask(&base, "GET", "/me")).await.unwrap();
    assert_eq!((answer.status, answer.ended), (503, false));
    assert!(tokens::of(&origin).unwrap().is_some());

    let nowhere = "http://127.0.0.1:9/v1";
    let origin = signed_in(nowhere, &made("ana", "access", FAR));
    assert!(matches!(request(ask(nowhere, "GET", "/me")).await, Err(Problem::Unreachable)));
    assert!(tokens::of(&origin).unwrap().is_some());
}

#[tokio::test]
async fn a_request_is_sent_again_with_the_nonce_the_server_wants() {
    let _turn = TURN.lock().await;
    let (base, heard) = server(|_, headers| {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
        let claims = URL_SAFE_NO_PAD.decode(headers["dpop"].split('.').nth(1).unwrap()).unwrap();
        let claims: serde_json::Value = serde_json::from_slice(&claims).unwrap();
        if claims["nonce"] == "n-1" {
            (200, String::new(), "{}".into())
        } else {
            let wanted = "www-authenticate: DPoP error=\"use_dpop_nonce\", algs=\"ES256\"\r\ndpop-nonce: n-1\r\n";
            (401, wanted.into(), "{}".into())
        }
    })
    .await;
    assert_eq!(request(ask(&base, "POST", "/login")).await.unwrap().status, 200);
    assert_eq!(heard.count("POST /v1/login"), 2);
    assert_eq!(heard.header("POST /v1/login", "authorization"), "");
}

#[tokio::test]
async fn signing_out_forgets_the_session_even_if_no_server_hears_it() {
    let _turn = TURN.lock().await;
    let (base, heard) = server(|_, _| (200, "x-misty-session-ended: 1\r\n".into(), "{}".into())).await;
    let origin = signed_in(&base, &made("ana", "access", FAR));
    sign_out(&base).await.unwrap();
    let sent = heard.header("POST /v1/logout", "authorization");
    assert_eq!(sent, format!("DPoP {}", made("ana", "refresh", FAR)));
    assert!(tokens::of(&origin).unwrap().is_none());

    let nowhere = "http://127.0.0.1:9/v1";
    let origin = signed_in(nowhere, &made("ana", "access", FAR));
    sign_out(nowhere).await.unwrap();
    assert!(tokens::of(&origin).unwrap().is_none());
}

#[tokio::test]
async fn tokens_that_arrive_after_signing_out_are_not_kept() {
    let _turn = TURN.lock().await;
    let origin = signed_in("https://late.test/v1", &made("ana", "access", FAR));
    let since = tokens::changes().unwrap();
    tokens::forget(&origin).unwrap();
    let late = Pair::checked(&made("ana", "access", FAR), &made("ana", "refresh", FAR)).unwrap();
    assert!(!tokens::replace(&origin, late, since).unwrap());
    assert!(tokens::of(&origin).unwrap().is_none());
}

#[test]
fn a_path_cannot_leave_the_server() {
    let base = "https://api.misty.test/v1";
    assert_eq!(address(base, "/me?x=1").unwrap().0.as_str(), "https://api.misty.test/v1/me?x=1");
    for path in ["me", "@evil.test/me", ".evil.test/me", "/../admin", "/../../x"] {
        assert!(address(base, path).is_err(), "{path}");
    }
    for base in ["ftp://api.misty.test/v1", "http://api.misty.test/v1", "http://localhost.evil.test/v1"] {
        assert!(address(base, "/me").is_err(), "{base}");
    }
    assert!(address("http://localhost:8081/v1", "/me").is_ok());
    assert!(address("https://ana:secret@api.misty.test/v1", "/me").is_err());
}
