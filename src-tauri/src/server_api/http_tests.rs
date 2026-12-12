use base64::Engine as _;
use serde_json::json;

use super::super::fake_server::{self, Reply};
use super::*;

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-server-api-")
        .tempdir()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signed_in_request_carries_its_token_and_reads_the_answer() {
    let fake = fake_server::start(|_, _| Reply::json(200, json!({ "name": "Harbor" }))).await;
    let server = fake.signed_in("ada");

    let answer: Value = server
        .json(Method::POST, "/spaces/s1", Some(json!({ "a": 1 })))
        .await
        .unwrap();

    assert_eq!(answer["name"], "Harbor");
    let seen = fake.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/v1/spaces/s1");
    assert_eq!(seen[0].json(), json!({ "a": 1 }));
    assert!(seen[0]
        .header("authorization")
        .is_some_and(|value| value.starts_with("DPoP header.")));
    let proof = seen[0].header("dpop").unwrap();
    let claims: Value = serde_json::from_slice(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(proof.split('.').nth(1).unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(claims["htm"], "POST");
    assert_eq!(claims["htu"], format!("{}/v1/spaces/s1", fake.origin));
    let token = seen[0].header("authorization").unwrap().trim_start_matches("DPoP ");
    assert_eq!(claims["ath"], ::session::token_hash(token));
    assert_eq!(seen[0].header("x-misty-csrf"), Some("1"));
    assert_eq!(seen[0].header("x-misty-token-transport"), Some("bearer"));
    assert_eq!(seen[0].header("content-type"), Some("application/json"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_asked_for_a_nonce_is_signed_again_with_it() {
    let asked = std::sync::atomic::AtomicUsize::new(0);
    let fake = fake_server::start(move |seen, _| {
        if asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            assert!(seen.header("dpop").is_some());
            Reply::json(401, json!({ "code": "use_dpop_nonce" }))
                .with("www-authenticate", "DPoP error=\"use_dpop_nonce\", algs=\"ES256\"")
                .with("dpop-nonce", "n-7")
        } else {
            Reply::json(200, json!({ "ok": true }))
        }
    })
    .await;
    let server = fake.signed_in("ada");
    let answer: Value = server.json(Method::GET, "/spaces/s1", None).await.unwrap();
    assert_eq!(answer["ok"], true);
    let seen = fake.seen();
    assert_eq!(seen.len(), 2);
    let proofs: Vec<&str> = seen.iter().map(|one| one.header("dpop").unwrap()).collect();
    assert_ne!(proofs[0], proofs[1]);
    let claims: Value = serde_json::from_slice(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(proofs[1].split('.').nth(1).unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(claims["nonce"], "n-7");
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_sent_without_the_account_s_session() {
    let fake = fake_server::start(|_, _| Reply::json(200, json!({}))).await;
    let stranger = Server::new(fake.base.clone(), "nobody".into()).unwrap();
    let error = stranger
        .json::<Value>(Method::GET, "/spaces", None)
        .await
        .unwrap_err();
    assert_eq!(error.code, "signed_out");
    assert_eq!(error.status, 401);

    fake.signed_in("ada");
    let other = Server::new(fake.base.clone(), "bob".into()).unwrap();
    let error = other.send(Method::GET, "/spaces", None).await.unwrap_err();
    assert_eq!(error.code, "signed_out");
    assert!(fake.seen().is_empty(), "no request left this computer");
}

#[tokio::test(flavor = "multi_thread")]
async fn refusals_read_as_plain_words() {
    let fake = fake_server::start(|seen, _| match seen.path.as_str() {
        "/v1/gone" => Reply::json(404, json!({ "error": "not_found" })),
        "/v1/full" => Reply::json(413, json!({ "error": "storage_limit" })),
        "/v1/forbidden" => Reply::json(403, json!({ "error": "forbidden" })),
        "/v1/said" => Reply::json(409, json!({ "error": "taken", "message": "Name taken." })),
        "/v1/bare" => Reply::bytes(500, b"oops"),
        _ => Reply::bytes(200, b"not json"),
    })
    .await;
    let server = fake.signed_in("ada");
    let error = |path: &'static str| {
        let server = &server;
        async move {
            server
                .json::<Value>(Method::GET, path, None)
                .await
                .unwrap_err()
        }
    };

    let gone = error("/gone").await;
    assert_eq!((gone.status, gone.code.as_str()), (404, "not_found"));
    assert_eq!(gone.message, "That isn't on the server any more.");
    assert_eq!(
        error("/full").await.message,
        "This Space has no room left for that."
    );
    assert_eq!(
        error("/forbidden").await.message,
        "You can't do that in this Space."
    );
    let said = error("/said").await;
    assert_eq!(
        (said.code.as_str(), said.message.as_str()),
        ("taken", "Name taken.")
    );
    assert_eq!(error("/bare").await.message, "The server answered 500.");
    let unreadable = error("/odd").await;
    assert_eq!(unreadable.code, "bad_answer");
    assert_eq!(String::from(unreadable.clone()), unreadable.to_string());
    assert!(server.send(Method::DELETE, "/odd", None).await.is_ok());
    assert_eq!(
        server
            .send(Method::DELETE, "/gone", None)
            .await
            .unwrap_err()
            .status,
        404
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_server_reads_as_offline() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = url::Url::parse(&format!("http://{}/v1", listener.local_addr().unwrap())).unwrap();
    drop(listener);
    crate::account::session::sign_in_for_tests(&base, "ada");
    let server = Server::new(base, "ada".into()).unwrap();
    let error = server.send(Method::GET, "/x", None).await.unwrap_err();
    assert_eq!(error.code, "offline");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_part_is_put_with_only_the_headers_it_may_carry() {
    let fake = fake_server::start(|seen, _| {
        if seen.path == "/blob/fail" {
            Reply::bytes(500, b"")
        } else {
            Reply::bytes(200, b"").with("etag", "\"part-1\"")
        }
    })
    .await;
    let server = fake.signed_in("ada");
    let dir = scratch();
    let file = dir.path().join("video.bin");
    std::fs::write(&file, b"0123456789").unwrap();
    let target = json!({
        "url": format!("{}/blob/one", fake.origin),
        "method": "put",
        "headers": { "x-amz-meta-who": "ada", "Content-Length": "999", "Host": "evil" },
    });

    let etag = server.put_file(&target, &file, 3, 4).await.unwrap();

    assert_eq!(etag.as_deref(), Some("\"part-1\""));
    let seen = fake.seen();
    assert_eq!(seen[0].method, "PUT");
    assert_eq!(seen[0].body, b"3456");
    assert_eq!(seen[0].header("x-amz-meta-who"), Some("ada"));
    assert_eq!(seen[0].header("content-length"), Some("4"));
    assert!(
        seen[0].header("authorization").is_none(),
        "no Misty token goes to storage"
    );

    let failed = server
        .put_file(
            &json!({ "url": format!("{}/blob/fail", fake.origin) }),
            &file,
            0,
            10,
        )
        .await
        .unwrap_err();
    assert_eq!(failed.code, "upload_failed");
    for target in [
        json!({ "url": "file:///etc/passwd" }),
        json!({ "url": "not a url" }),
        json!({ "url": format!("{}/blob/x", fake.origin), "method": "DELETE" }),
    ] {
        assert_eq!(
            server
                .put_file(&target, &file, 0, 1)
                .await
                .unwrap_err()
                .code,
            "bad_target"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn downloads_land_whole_or_not_at_all() {
    let fake = fake_server::start(|seen, origin| match seen.path.as_str() {
        "/v1/inline" => Reply::bytes(200, b"inline bytes"),
        "/v1/moved" => Reply::redirect(&format!("{origin}/storage/object")),
        "/v1/relative" => Reply::redirect("/storage/object"),
        "/v1/ftp" => Reply::redirect("ftp://elsewhere/file"),
        "/v1/nowhere" => Reply::bytes(302, b""),
        "/v1/broken" => Reply::redirect("/storage/missing"),
        "/storage/object" => Reply::bytes(200, b"stored bytes"),
        "/storage/missing" => Reply::bytes(404, b""),
        _ => Reply::json(404, json!({})),
    })
    .await;
    let server = fake.signed_in("ada");
    let dir = scratch();
    let to = dir.path().join("out.bin");

    assert_eq!(server.download("/inline", &to, 100).await.unwrap(), 12);
    assert_eq!(std::fs::read(&to).unwrap(), b"inline bytes");
    assert_eq!(server.download("/moved", &to, 100).await.unwrap(), 12);
    assert_eq!(std::fs::read(&to).unwrap(), b"stored bytes");
    let storage = fake
        .seen()
        .into_iter()
        .find(|seen| seen.path == "/storage/object")
        .unwrap();
    assert!(storage.header("authorization").is_none());
    assert_eq!(server.download("/relative", &to, 100).await.unwrap(), 12);

    let small = dir.path().join("small.bin");
    assert_eq!(
        server
            .download("/inline", &small, 4)
            .await
            .unwrap_err()
            .code,
        "too_big"
    );
    assert_eq!(
        server.download("/moved", &small, 4).await.unwrap_err().code,
        "too_big"
    );
    assert_eq!(
        server.download("/ftp", &small, 100).await.unwrap_err().code,
        "bad_target"
    );
    assert_eq!(
        server
            .download("/nowhere", &small, 100)
            .await
            .unwrap_err()
            .code,
        "bad_answer"
    );
    assert_eq!(
        server
            .download("/broken", &small, 100)
            .await
            .unwrap_err()
            .code,
        "download_failed"
    );
    assert_eq!(
        server
            .download("/gone", &small, 100)
            .await
            .unwrap_err()
            .status,
        404
    );
    assert!(!small.exists());
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, vec!["out.bin"], "no partial file is left behind");
}

#[test]
fn segments_escape_everything_but_unreserved_characters() {
    assert_eq!(segment("a b/c"), "a%20b%2Fc");
    assert_eq!(segment("abc123"), "abc123");
    assert_eq!(segment("space_c4-9.x~y"), "space_c4-9.x~y");
}
