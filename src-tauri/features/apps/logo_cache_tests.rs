use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n rest of a picture";

async fn serve(head: &'static str, body: &'static [u8]) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request).await;
                let reply = format!(
                    "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes()).await;
                let _ = stream.write_all(body).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    format!("http://{address}/logo.png")
}

fn headers(pairs: &[(header::HeaderName, &str)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        map.insert(name.clone(), value.parse().unwrap());
    }
    map
}

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-logo-cache-")
        .tempdir()
        .unwrap()
}

#[test]
fn only_an_https_logo_is_asked_for() {
    let uri = |text: &str| text.parse::<tauri::http::Uri>().unwrap();
    assert_eq!(
        requested(&uri("misty-logo://x/?u=https%3A%2F%2Fexample.test%2Fa.png")).as_deref(),
        Some("https://example.test/a.png")
    );
    assert_eq!(
        requested(&uri("misty-logo://x/?u=http%3A%2F%2Fexample.test%2Fa.png")),
        None
    );
    assert_eq!(
        requested(&uri("misty-logo://x/?v=https%3A%2F%2Fexample.test")),
        None
    );
    assert_eq!(requested(&uri("misty-logo://x/")), None);
    assert_eq!(requested(&uri("misty-logo://x/?u=not%20a%20url")), None);
}

#[test]
fn a_logo_is_known_by_its_bytes_never_its_name() {
    assert_eq!(image_mime(PNG), Some("image/png"));
    assert_eq!(image_mime(b"\xff\xd8\xff\xe0"), Some("image/jpeg"));
    assert_eq!(image_mime(b"GIF89a..."), Some("image/gif"));
    assert_eq!(image_mime(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
    assert_eq!(image_mime(b"\0\0\0\x1cftypavif"), Some("image/avif"));
    assert_eq!(image_mime(b"\x00\x00\x01\x00icon"), Some("image/x-icon"));
    assert_eq!(image_mime(b"<?xml?><SVG xmlns=''/>"), Some("image/svg+xml"));
    assert_eq!(image_mime(b"<html>not a logo</html>"), None);
    assert_eq!(image_mime(b""), None);
}

#[test]
fn how_long_a_logo_stays_fresh_follows_the_server() {
    assert_eq!(
        fresh_for(&headers(&[(header::CACHE_CONTROL, "no-store")])),
        None
    );
    assert_eq!(
        fresh_for(&headers(&[(header::CACHE_CONTROL, "no-cache, max-age=50")])),
        Some(0)
    );
    assert_eq!(
        fresh_for(&headers(&[
            (header::CACHE_CONTROL, "public, max-age=\"600\""),
            (header::AGE, "100"),
        ])),
        Some(500)
    );
    assert_eq!(
        fresh_for(&headers(&[
            (header::DATE, "Sun, 06 Nov 1994 08:49:37 GMT"),
            (header::EXPIRES, "Sun, 06 Nov 1994 09:49:37 GMT"),
        ])),
        Some(3600)
    );
    assert_eq!(
        fresh_for(&headers(&[
            (header::DATE, "Sun, 06 Nov 1994 09:49:37 GMT"),
            (header::EXPIRES, "Sun, 06 Nov 1994 08:49:37 GMT"),
        ])),
        Some(0)
    );
    assert_eq!(
        fresh_for(&headers(&[
            (header::DATE, "Sun, 06 Nov 1994 10:00:00 GMT"),
            (header::LAST_MODIFIED, "Sun, 06 Nov 1994 09:00:00 GMT"),
        ])),
        Some(360)
    );
    assert_eq!(fresh_for(&HeaderMap::new()), Some(0));
}

#[test]
fn a_kept_logo_carries_its_validators_and_a_server_that_forbids_keeping_drops_it() {
    let dir = scratch();
    let kept = kept_path(dir.path(), "https://example.test/a.png");
    assert_eq!(kept.parent().unwrap(), dir.path());
    assert_eq!(kept.file_name().unwrap().len(), 64);
    let fetched = Fetched {
        status: reqwest::StatusCode::OK,
        headers: headers(&[
            (header::CACHE_CONTROL, "max-age=10"),
            (header::ETAG, "\"v1\""),
        ]),
        body: PNG.to_vec(),
    };
    keep(dir.path(), &kept, &fetched, Kept::default());
    assert_eq!(std::fs::read(&kept).unwrap(), PNG);
    let meta = Kept::read(&kept);
    assert_eq!(meta.etag.as_deref(), Some("\"v1\""));
    assert!(meta.fresh_until >= now() + CHECK_AT_MOST_EVERY_SECS - 5);
    keep_meta(
        &kept,
        &headers(&[(header::LAST_MODIFIED, "Sun, 06 Nov 1994 08:49:37 GMT")]),
        meta,
    );
    let again = Kept::read(&kept);
    assert_eq!(again.etag.as_deref(), Some("\"v1\""));
    assert!(again.last_modified.is_some());
    keep_meta(
        &kept,
        &headers(&[(header::CACHE_CONTROL, "no-store")]),
        again,
    );
    assert!(!kept.exists() && !kept.with_extension("json").exists());
    let unkept = Fetched {
        status: reqwest::StatusCode::OK,
        headers: headers(&[(header::CACHE_CONTROL, "no-store")]),
        body: PNG.to_vec(),
    };
    keep(dir.path(), &kept, &unkept, Kept::default());
    assert!(!kept.exists());
    assert_eq!(Kept::read(&dir.path().join("absent")).fresh_until, 0);
    assert!(!write_whole(&dir.path().join("no/such/folder/file"), b"x"));
}

#[test]
fn a_served_logo_is_sandboxed_and_a_refusal_is_empty() {
    let response = served(PNG.to_vec(), "image/png", "tauri://localhost");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
    assert_eq!(
        response.headers()[header::CONTENT_SECURITY_POLICY],
        CONTENT_CSP
    );
    assert_eq!(
        response.headers()[header::X_CONTENT_TYPE_OPTIONS],
        "nosniff"
    );
    assert_eq!(response.body().len(), PNG.len());
    let refused = status(StatusCode::FORBIDDEN, "tauri://localhost");
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    assert!(refused.body().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_logo_is_fetched_once_kept_and_then_served_from_the_cache() {
    let dir = scratch();
    let remote = serve(
        "200 OK\r\nCache-Control: max-age=600\r\nContent-Type: text/plain",
        PNG,
    )
    .await;
    let (body, mime) = logo(dir.path(), &remote).await.unwrap();
    assert_eq!((body.as_slice(), mime), (PNG, "image/png"));
    let kept = kept_path(dir.path(), &remote);
    assert!(kept.exists());
    let (again, _) = logo(dir.path(), &remote).await.unwrap();
    assert_eq!(again, PNG);

    let page = serve("200 OK\r\nCache-Control: max-age=600", b"<html>nope</html>").await;
    assert!(logo(dir.path(), &page).await.is_none());
    let missing = serve("404 Not Found", b"").await;
    assert!(logo(dir.path(), &missing).await.is_none());
    let broken = kept_path(dir.path(), &missing);
    std::fs::write(&broken, b"not a picture").unwrap();
    assert!(logo(dir.path(), &missing).await.is_none());
    assert!(!broken.exists());
}
