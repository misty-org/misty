use std::sync::{Arc, Mutex};

use sha2::{Digest as _, Sha256};
use tauri::Listener;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;

async fn serve(body: Vec<u8>, name: &str) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let body = body.clone();
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request).await;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    format!("http://{address}/{name}")
}

fn checksum(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn body(tag: &str) -> Vec<u8> {
    let mut bytes = format!("speech model {tag}\n").into_bytes();
    bytes.extend((0..4096u32).map(|n| (n % 253) as u8));
    bytes
}

async fn package_for(bytes: Vec<u8>, name: &str, kind: &str, folder: Option<&str>) -> Package {
    Package {
        sha256: checksum(&bytes),
        size: bytes.len() as u64,
        url: serve(bytes, name).await,
        kind: kind.into(),
        folder: folder.map(str::to_string),
        mirror: None,
    }
}

fn heard(app: &tauri::App<tauri::test::MockRuntime>) -> Arc<Mutex<Vec<serde_json::Value>>> {
    let events = Arc::new(Mutex::new(Vec::new()));
    let noted = events.clone();
    app.listen_any(INSTALL_EVENT, move |event| {
        if let Ok(value) = serde_json::from_str(event.payload()) {
            noted.lock().unwrap().push(value);
        }
    });
    events
}

fn partial(package: &Package) -> std::path::PathBuf {
    package_dir(package)
        .unwrap()
        .parent()
        .unwrap()
        .join(format!("{}.partial", package_key(package)))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_single_file_model_lands_in_its_folder_once_its_checksum_matches() {
    let app = tauri::test::mock_app();
    let events = heard(&app);
    let bytes = body("single");
    let package = package_for(bytes.clone(), "silero.onnx", "file", None).await;
    assert!(!installed(&package));
    install_package(app.handle(), "window-1", "test-single", &package, true)
        .await
        .unwrap();
    assert!(installed(&package));
    let dir = package_dir(&package).unwrap();
    assert_eq!(std::fs::read(dir.join("silero.onnx")).unwrap(), bytes);
    assert_eq!(
        std::fs::read_to_string(dir.join(COMPLETE)).unwrap(),
        package.sha256
    );
    assert!(!partial(&package).exists());
    let events = events.lock().unwrap();
    let last_progress = events
        .iter()
        .rev()
        .find(|event| event.get("received").is_some())
        .unwrap();
    assert_eq!(last_progress["id"], "test-single");
    assert_eq!(last_progress["received"], bytes.len() as u64);
    assert_eq!(events.last().unwrap()["phase"], "unpacking");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_that_doesnt_match_its_checksum_is_thrown_away() {
    let app = tauri::test::mock_app();
    let events = heard(&app);
    let mut package = package_for(body("tampered"), "model.onnx", "file", None).await;
    package.sha256 = checksum(b"what the registry pinned");
    let error = install_package(app.handle(), "window-1", "test-tampered", &package, false)
        .await
        .unwrap_err();
    assert!(error.contains("didn't match its published checksum"));
    assert!(!installed(&package));
    assert!(!partial(&package).exists());
    assert!(!package_dir(&package).unwrap().exists());
    assert!(events.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_address_without_a_file_name_is_refused_before_downloading() {
    let app = tauri::test::mock_app();
    for url in ["http://127.0.0.1:9/models/", "http://127.0.0.1:9/.."] {
        let package = Package {
            url: url.into(),
            sha256: checksum(url.as_bytes()),
            size: 1,
            kind: "file".into(),
            folder: None,
            mirror: None,
        };
        let error = install_package(app.handle(), "window-1", "test-address", &package, false)
            .await
            .unwrap_err();
        assert_eq!(error, "That model's address isn't one Misty can use.");
        assert!(!installed(&package));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unreachable_download_leaves_nothing_behind() {
    let app = tauri::test::mock_app();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let package = Package {
        url: format!("http://{address}/gone.onnx"),
        sha256: checksum(b"unreachable"),
        size: 10,
        kind: "file".into(),
        folder: None,
        mirror: None,
    };
    assert!(
        install_package(app.handle(), "window-1", "test-gone", &package, false)
            .await
            .is_err()
    );
    assert!(!partial(&package).exists());
    assert!(!installed(&package));
}

fn archive(tag: &str) -> Vec<u8> {
    let scratch = tempfile::tempdir().unwrap();
    let source = scratch.path().join("src").join("whisper-tiny");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("tokens.txt"), format!("tokens {tag}")).unwrap();
    let file = scratch.path().join("model.tar.bz2");
    let made = std::process::Command::new("tar")
        .arg("-cjf")
        .arg(&file)
        .arg("-C")
        .arg(scratch.path().join("src"))
        .arg("whisper-tiny")
        .status()
        .unwrap();
    assert!(made.success());
    std::fs::read(file).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_archive_is_unpacked_into_its_folder_and_the_download_removed() {
    let app = tauri::test::mock_app();
    let package = package_for(
        archive("unpacked"),
        "whisper.tar.bz2",
        "tar.bz2",
        Some("whisper-tiny"),
    )
    .await;
    let stale = package_dir(&package).unwrap().join("left-over");
    std::fs::create_dir_all(&stale).unwrap();
    install_package(app.handle(), "window-1", "test-archive", &package, false)
        .await
        .unwrap();
    assert!(installed(&package));
    assert!(!stale.exists());
    let tokens = files_dir(&package).unwrap().join("tokens.txt");
    assert_eq!(std::fs::read_to_string(tokens).unwrap(), "tokens unpacked");
    assert!(!partial(&package).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_archive_that_wont_unpack_leaves_no_model() {
    let app = tauri::test::mock_app();
    let package = package_for(
        body("not an archive"),
        "broken.tar.bz2",
        "tar.bz2",
        Some("whisper-tiny"),
    )
    .await;
    assert!(
        install_package(app.handle(), "window-1", "test-broken", &package, false)
            .await
            .is_err()
    );
    assert!(!installed(&package));
    assert!(!package_dir(&package).unwrap().exists());
    assert!(!partial(&package).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_newer_model_replaces_the_one_pinned_before_unless_another_still_uses_it() {
    let app = tauri::test::mock_app();
    let first = package_for(body("pin one"), "one.onnx", "file", None).await;
    let second = package_for(body("pin two"), "two.onnx", "file", None).await;
    let third = package_for(body("pin three"), "three.onnx", "file", None).await;
    let id = "test-pinned-model";
    install_all(app.handle(), "window-1", id, &first)
        .await
        .unwrap();
    assert_eq!(pins().get(id), Some(&first.sha256));
    install_all(app.handle(), "window-1", id, &second)
        .await
        .unwrap();
    assert_eq!(pins().get(id), Some(&second.sha256));
    assert!(installed(&second));
    assert!(!package_dir(&first).unwrap().exists());
    set_pin("test-pinned-other", Some(&second.sha256));
    install_all(app.handle(), "window-1", id, &third)
        .await
        .unwrap();
    assert!(installed(&second));
    assert!(installed(&third));
    set_pin("test-pinned-other", None);
    set_pin(id, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_already_in_place_isnt_downloaded_again() {
    let app = tauri::test::mock_app();
    let events = heard(&app);
    let package = Package {
        url: "http://127.0.0.1:9/never.onnx".into(),
        sha256: checksum(b"already here"),
        size: 1,
        kind: "file".into(),
        folder: None,
        mirror: None,
    };
    let dir = package_dir(&package).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(COMPLETE), &package.sha256).unwrap();
    install_all(app.handle(), "window-1", "test-in-place", &package)
        .await
        .unwrap();
    assert_eq!(pins().get("test-in-place"), Some(&package.sha256));
    assert!(events.lock().unwrap().is_empty());
    set_pin("test-in-place", None);
}
