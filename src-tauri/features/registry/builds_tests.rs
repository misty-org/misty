use std::collections::HashMap;
use std::io::Write;
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use super::*;
use crate::server_api::fake_server::{self, Fake, Reply};

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn tar_gz(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    {
        let mut builder = tar::Builder::new(&mut encoder);
        for (name, body) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append_data(&mut header, name, *body).unwrap();
        }
        builder.finish().unwrap();
    }
    encoder.flush().unwrap();
    encoder.finish().unwrap()
}

async fn hosting(files: Vec<(&'static str, Vec<u8>)>) -> Fake {
    let files: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::new(Mutex::new(
        files
            .into_iter()
            .map(|(name, body)| (format!("/files/{name}"), body))
            .collect(),
    ));
    fake_server::start(move |seen, _| match files.lock().unwrap().get(&seen.path) {
        Some(body) => Reply::bytes(200, body),
        None => Reply::bytes(404, b""),
    })
    .await
}

fn build(url: String, body: &[u8], bin: &str) -> Build {
    Build {
        url,
        sha256: sha(body),
        size: body.len() as u64,
        bin: bin.to_owned(),
    }
}

fn root(stem: &str) -> std::path::PathBuf {
    file_access::paths::misty_shared_dir("tools")
        .unwrap()
        .join(format!("builds-{stem}-{}", std::process::id()))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bare_program_is_placed_runnable_and_marked_complete() {
    let program = b"#!/bin/sh\necho hi\n".to_vec();
    let fake = hosting(vec![("tool", program.clone())]).await;
    let root = root("bare");
    let listed = build(format!("{}/files/tool", fake.origin), &program, "tool");
    let seen = Arc::new(Mutex::new(0u64));
    let progress = {
        let seen = seen.clone();
        move |received: u64, _: u64| *seen.lock().unwrap() = received
    };
    let unpacked = Arc::new(Mutex::new(false));
    let unpacking = {
        let unpacked = unpacked.clone();
        move || *unpacked.lock().unwrap() = true
    };

    let path = place(&root, "bare", "Tool", "1.0.0", &listed, &progress, &unpacking)
        .await
        .unwrap();

    assert_eq!(path, root.join("bare").join("tool"));
    assert_eq!(std::fs::read(&path).unwrap(), program);
    assert_eq!(*seen.lock().unwrap(), program.len() as u64);
    assert!(*unpacked.lock().unwrap());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }
    assert_eq!(program_in(&root.join("bare")), Some(path));
    assert_eq!(installed_in(&root.join("bare")).unwrap().version, "1.0.0");
    std::fs::remove_dir_all(&root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_that_does_not_match_its_checksum_is_thrown_away() {
    let fake = hosting(vec![("tool", b"tampered".to_vec())]).await;
    let root = root("tampered");
    let listed = build(format!("{}/files/tool", fake.origin), b"original", "tool");

    let error = place(&root, "tampered", "Tool", "1.0.0", &listed, &|_, _| {}, &|| {
        panic!("nothing is unpacked")
    })
    .await
    .unwrap_err();

    assert!(
        error.contains("didn't match its published checksum"),
        "{error}"
    );
    assert!(installed_in(&root.join("tampered")).is_none());
    let left: Vec<String> = std::fs::read_dir(&root)
        .unwrap()
        .flatten()
        .map(|item| item.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_archive_is_unpacked_and_must_hold_its_program() {
    let archive = tar_gz(&[("pkg/bin/tool", b"binary"), ("pkg/README", b"read")]);
    let fake = hosting(vec![("tool.tar.gz", archive.clone())]).await;
    let root = root("archive");
    let url = format!("{}/files/tool.tar.gz", fake.origin);

    let path = place(
        &root,
        "archive",
        "Tool",
        "1.0.0",
        &build(url.clone(), &archive, "pkg/bin/tool"),
        &|_, _| {},
        &|| {},
    )
    .await
    .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"binary");
    assert!(root.join("archive/pkg/README").is_file());

    let error = place(
        &root,
        "missing",
        "Tool",
        "1.0.0",
        &build(url, &archive, "pkg/bin/other"),
        &|_, _| {},
        &|| {},
    )
    .await
    .unwrap_err();
    assert!(error.contains("doesn't hold its program"), "{error}");
    assert!(!root.join("missing").exists());
    std::fs::remove_dir_all(&root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_listing_misty_cannot_use_is_refused_before_downloading() {
    let fake = hosting(Vec::new()).await;
    let root = root("odd");
    for (url, bin) in [
        (format!("{}/files/tool.dmg", fake.origin), "tool"),
        (format!("{}/files/tool.zip", fake.origin), "../tool"),
    ] {
        let error = place(&root, "odd", "Tool", "1.0.0", &build(url, b"x", bin), &|_, _| {}, &|| {})
            .await
            .unwrap_err();
        assert!(error.contains("isn't one Misty can use"), "{error}");
    }
    assert!(fake.seen().is_empty());

    let listed = build(format!("{}/files/tool", fake.origin), b"x", "tool");
    let gone = place(&root, "odd", "Tool", "1.0.0", &listed, &|_, _| {}, &|| {})
        .await
        .unwrap_err();
    assert!(gone.contains("404"), "{gone}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_far_larger_than_listed_is_stopped() {
    let big = vec![7u8; 8 * 1024];
    let fake = hosting(vec![("tool", big)]).await;
    let root = root("big");
    let listed = build(format!("{}/files/tool", fake.origin), b"tiny", "tool");
    let error = place(&root, "big", "Tool", "1.0.0", &listed, &|_, _| {}, &|| {})
        .await
        .unwrap_err();
    assert!(error.contains("larger than"), "{error}");
    assert!(installed_in(&root.join("big")).is_none());
}
