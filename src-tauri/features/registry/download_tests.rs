use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;

async fn serve(status: &'static str, body: Vec<u8>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let body = body.clone();
            tokio::spawn(async move {
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request).await;
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    format!("http://{address}/model.bin")
}

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-model-install-")
        .tempdir()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_lands_whole_with_the_checksum_of_what_arrived() {
    let body: Vec<u8> = (0..200_000u32).map(|n| (n % 251) as u8).collect();
    let url = serve("200 OK", body.clone()).await;
    let dir = scratch();
    let path = dir.path().join("model.bin");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let noted = seen.clone();
    let checksum = download_to(
        &url,
        &path,
        body.len() as u64,
        &move |got, total| {
            noted.lock().unwrap().push((got, total));
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(checksum, hex::encode(Sha256::digest(&body)));
    assert_eq!(std::fs::read(&path).unwrap(), body);
    let last = *seen.lock().unwrap().last().unwrap();
    assert_eq!(last, (body.len() as u64, body.len() as u64));
    assert_ne!(checksum, hex::encode(Sha256::digest(b"something else")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_that_answers_badly_or_runs_long_is_refused() {
    let dir = scratch();
    let missing = serve("404 Not Found", b"no".to_vec()).await;
    let refused = download_to(&missing, &dir.path().join("a"), 10, &|_, _| {}, None)
        .await
        .unwrap_err();
    assert!(refused.contains("404"), "{refused}");
    let large = serve("200 OK", vec![1u8; 10_000]).await;
    let refused = download_to(&large, &dir.path().join("b"), 100, &|_, _| {}, None)
        .await
        .unwrap_err();
    assert!(refused.contains("larger than the model"), "{refused}");
    let closed = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        format!("http://{address}/gone")
    };
    let refused = download_to(&closed, &dir.path().join("c"), 10, &|_, _| {}, None)
        .await
        .unwrap_err();
    assert!(refused.contains("couldn't reach"), "{refused}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_archive_is_unpacked_and_a_broken_one_is_refused() {
    let dir = scratch();
    let packed = dir.path().join("packed");
    std::fs::create_dir_all(packed.join("tool")).unwrap();
    std::fs::write(packed.join("tool/bin.dat"), b"weights").unwrap();
    let archive = dir.path().join("tool.tar");
    let made = std::process::Command::new(system_tar())
        .arg("-cf")
        .arg(&archive)
        .arg("-C")
        .arg(&packed)
        .arg("tool")
        .status()
        .unwrap();
    assert!(made.success());
    let into = dir.path().join("into");
    std::fs::create_dir_all(&into).unwrap();
    unpack(&archive, &into).await.unwrap();
    assert_eq!(
        std::fs::read(into.join("tool/bin.dat")).unwrap(),
        b"weights"
    );
    let broken = dir.path().join("broken.tar");
    std::fs::write(&broken, b"this is not an archive at all").unwrap();
    assert!(unpack(&broken, &into).await.is_err());
    assert!(system_tar().is_absolute() || system_tar() == std::path::Path::new("tar"));
}
