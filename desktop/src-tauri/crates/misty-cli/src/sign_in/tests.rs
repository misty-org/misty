use super::*;

#[test]
fn a_server_is_named_by_its_origin() {
    assert_eq!(
        origin("https://cloud.misty.example").unwrap(),
        "https://cloud.misty.example"
    );
    assert_eq!(
        origin(" https://Cloud.Misty.Example:443/v1/ ").unwrap(),
        "https://cloud.misty.example"
    );
    assert_eq!(
        origin("http://localhost:8081").unwrap(),
        "http://localhost:8081"
    );
    for refused in [
        "cloud.misty.example",
        "http://cloud.misty.example",
        "https://user:pass@cloud.misty.example",
        "https://cloud.misty.example/other",
        "https://cloud.misty.example/?next=1",
        "https://cloud.misty.example/#here",
        "ftp://cloud.misty.example",
    ] {
        assert!(origin(refused).is_err(), "{refused}");
    }
}

#[test]
fn ids_and_tokens_cannot_escape_their_place() {
    assert!(path_segment("a1B2-c3_d4.e5"));
    for bad in ["", ".", "..", "a/b", "a?b", "a b", "a%2Fb"] {
        assert!(!path_segment(bad), "{bad}");
    }
    assert!(token_shaped("eyJhbGciOi.eyJzdWIi.c2ln"));
    for bad in ["", "a b", "a\"b", "a\\b", "a\nb"] {
        assert!(!token_shaped(bad), "{bad:?}");
    }
    assert_eq!(printable("WDJB-MJHT\u{1b}[2J"), "WDJB-MJHT[2J");
}

#[test]
fn the_wait_ends_on_its_one_answer() {
    let stream = ": waiting\n\nevent: approved\ndata: {\"session_id\":\"s1\",\ndata: \"refresh_token\":\"r1\"}\n\n";
    let Some(Answer::Approved(answer)) = http::read_answer(stream.as_bytes()).unwrap() else {
        panic!("expected an approval");
    };
    assert_eq!(answer["session_id"], "s1");
    assert_eq!(answer["refresh_token"], "r1");
    assert!(matches!(
        http::read_answer("event: refused\r\ndata: {}\r\n\r\n".as_bytes()).unwrap(),
        Some(Answer::Refused)
    ));
    assert!(matches!(
        http::read_answer("event: expired".as_bytes()).unwrap(),
        Some(Answer::Expired)
    ));
    assert!(http::read_answer("event: other\ndata: x\n\n".as_bytes())
        .unwrap()
        .is_none());
    assert!(http::read_answer("event: approved\ndata: not json\n\n".as_bytes()).is_err());
}

#[test]
fn replies_keep_the_final_status_and_its_headers() {
    let reply = http::parse_reply(
        b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 204 No Content\r\nX-Misty-Access-Token: a.b.c\r\nCache-Control: no-store\r\n\r\n",
    )
    .unwrap();
    assert_eq!(reply.status, 204);
    assert!(reply.ok());
    assert_eq!(reply.header("x-misty-access-token"), Some("a.b.c"));
    assert!(reply.body.is_empty());
    let reply =
        http::parse_reply(b"HTTP/2 429 \r\ncontent-type: application/json\r\n\r\n{\"error\":1}")
            .unwrap();
    assert_eq!(reply.status, 429);
    assert_eq!(reply.body, b"{\"error\":1}");
    assert!(access_token(&reply).is_err());
}

#[test]
fn a_silent_server_is_an_error_not_a_session() {
    crate::test_support::fake_tools();
    let api = "http://127.0.0.1:9/v1";
    assert!(http::request(
        "POST",
        &format!("{api}/auth/device"),
        &[],
        Some(&json!({"name": "x"}))
    )
    .is_err());
    assert!(http::request("GET", "http://127.0.0.1:9/\u{7}", &[], None).is_err());
    assert!(http::wait(&format!("{api}/auth/device/abc"), 1).is_err());
    let session = Session {
        session_id: "s1".into(),
        refresh_token: "r1".into(),
    };
    assert!(end_session(api, &session).is_err());
}

#[test]
fn the_device_is_named_after_this_computer() {
    assert!(device_name().starts_with("misty-cli"));
}

#[test]
fn replies_without_headers_or_status_are_refused() {
    assert!(http::parse_reply(b"").is_err());
    assert!(http::parse_reply(b"garbage\r\n\r\n").is_err());
    let reply =
        http::parse_reply(b"HTTP/1.1 401 Unauthorized\nWWW-Authenticate: Bearer\n\nbody").unwrap();
    assert_eq!(reply.status, 401);
    assert!(!reply.ok());
    assert_eq!(reply.header("www-authenticate"), Some("Bearer"));
    assert_eq!(reply.header("missing"), None);
    assert_eq!(reply.body, b"body");
    let refreshed =
        http::parse_reply(b"HTTP/1.1 200 OK\r\nX-Misty-Access-Token: has space\r\n\r\n").unwrap();
    assert!(access_token(&refreshed).is_err());
    let refreshed =
        http::parse_reply(b"HTTP/1.1 200 OK\r\nX-Misty-Access-Token: a.b.c\r\n\r\n").unwrap();
    assert_eq!(access_token(&refreshed).unwrap(), "a.b.c");
}

#[test]
fn answers_tolerate_comments_unknown_fields_and_bare_names() {
    let stream = ":hi\nid: 4\nevent:refused\ndata\n\n";
    assert!(matches!(
        http::read_answer(stream.as_bytes()).unwrap(),
        Some(Answer::Refused)
    ));
    assert!(http::read_answer("".as_bytes()).unwrap().is_none());
    assert!(http::read_answer("event: approved\ndata: {}\n".as_bytes())
        .unwrap()
        .is_some());
}
