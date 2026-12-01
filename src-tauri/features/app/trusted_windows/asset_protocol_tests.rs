use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use tauri::Manager as _;

use super::*;

const ORIGIN: &str = "tauri://localhost";

fn request(path: &std::path::Path, range: Option<&str>) -> Request<Vec<u8>> {
    let encoded = utf8_percent_encode(&path.to_string_lossy(), NON_ALPHANUMERIC).to_string();
    let mut builder = Request::builder().uri(format!("asset://localhost/{encoded}"));
    if let Some(range) = range {
        builder = builder.header(header::RANGE, range);
    }
    builder.body(Vec::new()).unwrap()
}

fn header_of(response: &Response<Cow<'static, [u8]>>, name: header::HeaderName) -> String {
    response
        .headers()
        .get(name)
        .map(|value| value.to_str().unwrap().to_owned())
        .unwrap_or_default()
}

struct Fixture {
    _app: tauri::App<tauri::test::MockRuntime>,
    scope: tauri::scope::fs::Scope,
    folder: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let app = tauri::test::mock_app();
    let scope = app.asset_protocol_scope();
    let folder = tempfile::tempdir().unwrap();
    let real = std::fs::canonicalize(folder.path()).unwrap();
    scope.allow_directory(&real, true).unwrap();
    Fixture {
        _app: app,
        scope,
        folder,
    }
}

impl Fixture {
    fn path(&self, name: &str) -> std::path::PathBuf {
        std::fs::canonicalize(self.folder.path())
            .unwrap()
            .join(name)
    }
}

#[tokio::test]
async fn a_whole_file_is_served_with_its_type() {
    let fixture = fixture();
    let path = fixture.path("note.txt");
    std::fs::write(&path, "hello there").unwrap();
    let response = serve(&request(&path, None), &fixture.scope, ORIGIN)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.body().as_ref(), b"hello there");
    assert_eq!(
        header_of(&response, header::ACCESS_CONTROL_ALLOW_ORIGIN),
        ORIGIN
    );
    assert_eq!(
        header_of(&response, header::X_CONTENT_TYPE_OPTIONS),
        "nosniff"
    );
    assert_eq!(header_of(&response, header::CONTENT_LENGTH), "11");
    assert!(header_of(&response, header::CONTENT_TYPE).starts_with("text/"));
}

#[tokio::test]
async fn a_large_file_is_read_past_its_first_bytes() {
    let fixture = fixture();
    let path = fixture.path("big.bin");
    let bytes: Vec<u8> = (0..20_000u32).map(|n| (n % 251) as u8).collect();
    std::fs::write(&path, &bytes).unwrap();
    let response = serve(&request(&path, None), &fixture.scope, ORIGIN)
        .await
        .unwrap();
    assert_eq!(response.body().as_ref(), bytes.as_slice());
}

#[tokio::test]
async fn a_range_is_served_as_part_of_the_file() {
    let fixture = fixture();
    let path = fixture.path("clip.bin");
    std::fs::write(&path, b"0123456789").unwrap();
    let response = serve(&request(&path, Some("bytes=2-5")), &fixture.scope, ORIGIN)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.body().as_ref(), b"2345");
    assert_eq!(header_of(&response, header::CONTENT_RANGE), "bytes 2-5/10");
    let past = serve(&request(&path, Some("bytes=20-30")), &fixture.scope, ORIGIN)
        .await
        .unwrap();
    assert_eq!(past.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(header_of(&past, header::CONTENT_RANGE), "bytes */10");
}

#[tokio::test]
async fn only_files_in_scope_that_exist_are_served() {
    let fixture = fixture();
    let outside = tempfile::tempdir().unwrap();
    let elsewhere = std::fs::canonicalize(outside.path()).unwrap().join("x.txt");
    std::fs::write(&elsewhere, "x").unwrap();
    assert_eq!(
        serve(&request(&elsewhere, None), &fixture.scope, ORIGIN)
            .await
            .unwrap_err(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        serve(
            &request(&fixture.path("missing.txt"), None),
            &fixture.scope,
            ORIGIN
        )
        .await
        .unwrap_err(),
        StatusCode::NOT_FOUND
    );
    std::fs::create_dir(fixture.path("inner")).unwrap();
    assert_eq!(
        serve(
            &request(&fixture.path("inner"), None),
            &fixture.scope,
            ORIGIN
        )
        .await
        .unwrap_err(),
        StatusCode::FORBIDDEN
    );
    let sneaky = Request::builder()
        .uri("asset://localhost/%2Fa%2F..%2Fetc%2Fpasswd")
        .body(Vec::new())
        .unwrap();
    assert_eq!(
        serve(&sneaky, &fixture.scope, ORIGIN).await.unwrap_err(),
        StatusCode::FORBIDDEN
    );
}

#[test]
fn a_refusal_carries_the_origin_and_no_body() {
    let refused = status(StatusCode::FORBIDDEN, ORIGIN);
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    assert!(refused.body().is_empty());
    assert_eq!(
        header_of(&refused, header::ACCESS_CONTROL_ALLOW_ORIGIN),
        ORIGIN
    );
}

#[test]
fn the_app_origin_is_tauri_s_own_or_the_dev_server() {
    let app = tauri::test::mock_app();
    let origin = app_origin(app.handle());
    assert!(
        origin == "tauri://localhost"
            || origin == "http://tauri.localhost"
            || origin.starts_with("http"),
        "{origin}"
    );
}
