use tauri::Manager;

use super::*;
use crate::app::runtime::MistyRuntime;

const ORIGIN: &str = "misty://localhost";

fn request(path: &std::path::Path, account: Option<&str>) -> Request<Vec<u8>> {
    let encoded: String =
        url::form_urlencoded::byte_serialize(path.to_string_lossy().as_bytes()).collect();
    let query = account
        .map(|account| format!("?account={account}"))
        .unwrap_or_default();
    Request::builder()
        .uri(format!("misty-file://localhost/{encoded}{query}"))
        .body(Vec::new())
        .unwrap()
}

#[tokio::test]
async fn only_pictures_in_a_linked_folder_are_served() {
    let data = tempfile::tempdir().unwrap();
    let app = tauri::test::mock_app();
    app.manage(MistyRuntime::new_with_data_root(Some(
        data.path().to_path_buf(),
    )));
    let folder = data.path().join("linked");
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.canonicalize().unwrap();
    let store = app.state::<MistyRuntime>().environment.store();
    crate::engines::store::add_project(&store, "acct-protocol", &folder.to_string_lossy()).unwrap();
    std::fs::write(folder.join("dot.png"), b"\x89PNG\r\n\x1a\nrest").unwrap();
    std::fs::write(folder.join("notes.txt"), b"words").unwrap();
    let handle = app.handle().clone();

    let served = serve(
        &handle,
        &request(&folder.join("dot.png"), Some("acct-protocol")),
        ORIGIN,
    )
    .await
    .unwrap();
    assert_eq!(served.status(), StatusCode::OK);
    assert_eq!(
        served.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/png"
    );
    assert_eq!(served.body().len(), 12);

    for (path, account, code) in [
        (
            folder.join("notes.txt"),
            Some("acct-protocol"),
            StatusCode::FORBIDDEN,
        ),
        (
            folder.join("gone.png"),
            Some("acct-protocol"),
            StatusCode::NOT_FOUND,
        ),
        (
            folder.join("dot.png"),
            Some("acct-stranger"),
            StatusCode::FORBIDDEN,
        ),
        (folder.join("dot.png"), None, StatusCode::FORBIDDEN),
    ] {
        assert_eq!(
            serve(&handle, &request(&path, account), ORIGIN)
                .await
                .unwrap_err(),
            code
        );
    }
    let refused = status(StatusCode::FORBIDDEN, ORIGIN);
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        refused
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        ORIGIN
    );
}
