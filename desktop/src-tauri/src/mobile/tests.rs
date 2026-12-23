use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::mpsc,
    thread,
};

fn token(kind: &str, sub: &str) -> String {
    let claims = serde_json::json!({ "token_use": kind, "sub": sub, "exp": 4_000_000_000u64 });
    format!("e30.{}.c2ln", URL_SAFE_NO_PAD.encode(claims.to_string()))
}

fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        map.append(
            HeaderName::from_bytes(name.as_bytes()).unwrap(),
            HeaderValue::from_str(value).unwrap(),
        );
    }
    map
}

fn answer(status: &str, pairs: &[(&str, &str)], body: &str) -> String {
    let mut text = format!("HTTP/1.1 {status}\r\n");
    for (name, value) in pairs {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));
    text
}

struct Server {
    origin: String,
    heard: mpsc::Receiver<String>,
}

fn serve(reply: String, hold: Option<mpsc::Receiver<()>>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let (tell, heard) = mpsc::channel();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut seen = Vec::new();
        let mut buffer = [0u8; 4096];
        while !seen.windows(4).any(|window| window == b"\r\n\r\n") {
            let read = stream.read(&mut buffer).unwrap();
            if read == 0 {
                return;
            }
            seen.extend_from_slice(&buffer[..read]);
        }
        let _ = tell.send(String::from_utf8_lossy(&seen).into_owned());
        if let Some(hold) = hold {
            let _ = hold.recv();
        }
        let _ = stream.write_all(reply.as_bytes());
    });
    Server { origin, heard }
}

fn signed_in(origin: &str, access: &str, refresh: Option<&str>) {
    device_key::hold_for_tests(origin);
    sessions().lock().unwrap().tokens.insert(
        origin.to_owned(),
        StoredTokens {
            access: Some(access.to_owned()),
            refresh: refresh.map(str::to_owned),
        },
    );
}

fn held(origin: &str) -> Option<StoredTokens> {
    sessions().lock().unwrap().tokens.get(origin).cloned()
}

fn outgoing(origin: &str, path: &str, token: Token) -> Outgoing {
    Outgoing {
        method: reqwest::Method::POST,
        url: url::Url::parse(&format!("{origin}{path}")).unwrap(),
        origin: origin.to_owned(),
        headers: Vec::new(),
        body: None,
        token,
    }
}

fn slot() -> RequestSlot {
    RequestSlot {
        cancel: Notify::new(),
        response: AsyncMutex::new(None),
        device_wait_origin: None,
    }
}

fn run<T>(work: impl std::future::Future<Output = T>) -> T {
    tauri::async_runtime::block_on(work)
}

#[test]
fn the_page_never_sets_the_headers_that_carry_a_session() {
    for name in [
        "authorization",
        "Authorization",
        "dpop",
        "DPoP-Nonce",
        "x-misty-device",
        "X-Misty-Platform",
        "x-misty-access-token",
        "x-misty-refresh-token",
        "cookie",
    ] {
        assert!(!renderer_may_set(name), "{name}");
    }
    assert!(renderer_may_set("content-type"));
    assert!(renderer_may_set("x-misty-device-name"));
}

#[test]
fn the_page_never_sees_tokens_or_the_nonce() {
    let shown = renderer_headers(&headers(&[
        ("x-misty-access-token", "a"),
        ("x-misty-refresh-token", "r"),
        ("x-misty-session-ended", "1"),
        ("DPoP-Nonce", "n"),
        ("set-cookie", "c=1"),
        ("content-type", "application/json"),
    ]));
    assert_eq!(
        shown,
        vec![("content-type".to_owned(), "application/json".to_owned())]
    );
}

#[test]
fn only_a_fresh_nonce_on_a_401_that_asks_for_one_is_retried() {
    let origin = "https://heard.misty.test";
    let asks = r#"DPoP error="use_dpop_nonce""#;
    assert!(!heard(origin, 200, &headers(&[("DPoP-Nonce", "one")])));
    assert_eq!(kept_nonce(origin).as_deref(), Some("one"));
    assert!(!heard(
        origin,
        401,
        &headers(&[("DPoP-Nonce", "one"), ("www-authenticate", asks)])
    ));
    assert!(heard(
        origin,
        401,
        &headers(&[("DPoP-Nonce", "two"), ("www-authenticate", asks)])
    ));
    assert!(!heard(
        origin,
        401,
        &headers(&[("DPoP-Nonce", "three"), ("www-authenticate", "DPoP")])
    ));
    assert!(!heard(
        origin,
        401,
        &headers(&[("DPoP-Nonce", &"x".repeat(65)), ("www-authenticate", asks)])
    ));
    assert!(!heard(origin, 401, &headers(&[("www-authenticate", asks)])));
    assert_eq!(kept_nonce(origin).as_deref(), Some("three"));
}

#[test]
fn each_path_sends_its_own_token_and_never_the_pages() {
    let origin = "https://tokens.misty.test";
    signed_in(origin, "access-1", Some("refresh-1"));
    let mut access = outgoing(origin, "/v1/me", Token::Access);
    access.headers = vec![("Authorization".into(), "DPoP stolen".into())];
    let sent = |out: &Outgoing| prepared(out).unwrap().build().unwrap();
    let request = sent(&access);
    assert_eq!(request.headers()[AUTHORIZATION], "DPoP access-1");
    assert!(request.headers().contains_key("dpop"));
    assert!(request.headers().contains_key("x-misty-device"));
    let refresh = sent(&outgoing(origin, "/v1/auth/refresh", Token::Refresh));
    assert_eq!(refresh.headers()[AUTHORIZATION], "DPoP refresh-1");
    assert_eq!(refresh.timeout(), Some(&REFRESH_TIMEOUT));
    let login = sent(&outgoing(origin, "/v1/login", Token::Neither));
    assert!(!login.headers().contains_key(AUTHORIZATION));
    assert!(login.headers().contains_key("dpop"));
}

#[test]
fn only_a_matching_pair_of_tokens_is_kept() {
    let origin = "https://capture.misty.test";
    signed_in(origin, "old-access", Some("old-refresh"));
    let (access, refresh) = (token("access", "usr_1"), token("refresh", "usr_1"));
    assert!(matches!(
        capture(origin, &headers(&[("x-misty-access-token", &access)])),
        Captured::Nothing
    ));
    assert!(matches!(
        capture(
            origin,
            &headers(&[
                ("x-misty-access-token", &access),
                ("x-misty-refresh-token", &token("refresh", "usr_2")),
            ])
        ),
        Captured::Nothing
    ));
    assert!(matches!(
        capture(
            origin,
            &headers(&[
                ("x-misty-access-token", &refresh),
                ("x-misty-refresh-token", &access),
            ])
        ),
        Captured::Nothing
    ));
    assert_eq!(held(origin).unwrap().access.as_deref(), Some("old-access"));
    assert!(matches!(
        capture(
            origin,
            &headers(&[
                ("x-misty-access-token", &access),
                ("x-misty-refresh-token", &refresh),
            ])
        ),
        Captured::Signed
    ));
    let kept = held(origin).unwrap();
    assert_eq!(kept.access, Some(access));
    assert_eq!(kept.refresh, Some(refresh));
    assert!(matches!(
        capture(origin, &headers(&[("x-misty-session-ended", "1")])),
        Captured::Ended
    ));
    assert!(held(origin).is_none());
}

#[test]
fn a_refresh_already_done_by_another_request_is_not_sent_again() {
    let origin = "https://rotated.misty.test";
    signed_in(origin, "newer", Some("refresh"));
    let answer = run(rotate(
        outgoing(origin, "/v1/auth/refresh", Token::Refresh),
        Some("older".into()),
    ));
    assert_eq!(answer, Ok((204, None)));
}

#[test]
fn a_refresh_without_a_refresh_token_signs_out() {
    let origin = "https://norefresh.misty.test";
    signed_in(origin, "access", None);
    let (status, body) = run(rotate(
        outgoing(origin, "/v1/auth/refresh", Token::Refresh),
        Some("access".into()),
    ))
    .unwrap();
    assert_eq!(status, 401);
    assert!(body.is_some());
    assert!(held(origin).is_none());
}

#[test]
fn a_rotated_pair_is_kept() {
    let (access, refresh) = (token("access", "usr_9"), token("refresh", "usr_9"));
    let server = serve(
        answer(
            "200 OK",
            &[
                ("x-misty-access-token", &access),
                ("x-misty-refresh-token", &refresh),
            ],
            "",
        ),
        None,
    );
    signed_in(&server.origin, "used", Some("old-refresh"));
    let answer = run(rotate(
        outgoing(&server.origin, "/v1/auth/refresh", Token::Refresh),
        Some("used".into()),
    ));
    assert_eq!(answer, Ok((204, None)));
    let request = server.heard.recv().unwrap().to_ascii_lowercase();
    assert!(request.contains("authorization: dpop old-refresh"));
    let kept = held(&server.origin).unwrap();
    assert_eq!((kept.access, kept.refresh), (Some(access), Some(refresh)));
}

#[test]
fn a_refused_refresh_signs_out() {
    let server = serve(
        answer("401 Unauthorized", &[], r#"{"code":"not_authenticated"}"#),
        None,
    );
    signed_in(&server.origin, "used", Some("old-refresh"));
    let (status, body) = run(rotate(
        outgoing(&server.origin, "/v1/auth/refresh", Token::Refresh),
        Some("used".into()),
    ))
    .unwrap();
    assert_eq!(status, 401);
    assert_eq!(
        body.as_deref(),
        Some(&br#"{"code":"not_authenticated"}"#[..])
    );
    assert!(held(&server.origin).is_none());
}

#[test]
fn a_refresh_that_answers_without_tokens_is_a_bad_gateway() {
    let server = serve(answer("200 OK", &[], "{}"), None);
    signed_in(&server.origin, "used", Some("old-refresh"));
    let (status, _) = run(rotate(
        outgoing(&server.origin, "/v1/auth/refresh", Token::Refresh),
        Some("used".into()),
    ))
    .unwrap();
    assert_eq!(status, 502);
    assert_eq!(
        held(&server.origin).unwrap().refresh.as_deref(),
        Some("old-refresh")
    );
}

#[test]
fn a_refresh_canceled_after_the_server_rotated_still_keeps_the_new_tokens() {
    let (access, rotated) = (token("access", "usr_7"), token("refresh", "usr_7"));
    let (release, hold) = mpsc::channel();
    let server = serve(
        answer(
            "200 OK",
            &[
                ("x-misty-access-token", &access),
                ("x-misty-refresh-token", &rotated),
            ],
            "",
        ),
        Some(hold),
    );
    signed_in(&server.origin, "used", Some("old-refresh"));
    let request = outgoing(&server.origin, "/v1/auth/refresh", Token::Refresh);
    let waiting = Arc::new(slot());
    let canceler = waiting.clone();
    let heard = server.heard;
    let watcher = thread::spawn(move || {
        heard.recv().unwrap();
        canceler.cancel.notify_one();
    });
    let outcome = run(refresh(&request, &waiting, Some("used".into())));
    watcher.join().unwrap();
    assert_eq!(outcome, Err("Request aborted".to_owned()));
    assert_eq!(
        held(&server.origin).unwrap().refresh.as_deref(),
        Some("old-refresh")
    );
    release.send(()).unwrap();
    run(async {
        drop(REFRESHING.get().unwrap().lock().await);
    });
    let kept = held(&server.origin).unwrap();
    assert_eq!((kept.access, kept.refresh), (Some(access), Some(rotated)));
}
