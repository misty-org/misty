use std::sync::{Arc, Mutex};

use serde_json::json;

use super::*;
use crate::server_api::fake_server::{self, Fake, Reply, Seen};

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-artifacts-")
        .tempdir()
        .unwrap()
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn artifact(id: &str, version: u64, body: &Value) -> Value {
    json!({
        "id": id,
        "space_id": "sp",
        "name": body["name"].as_str().unwrap_or("report.pdf"),
        "mime": body["mime"].as_str().unwrap_or(""),
        "current_version": version,
        "version_count": version,
        "agent_id": body["agent_id"].as_str().unwrap_or(""),
        "thread_id": body["thread_id"].as_str().unwrap_or(""),
        "project_id": body["project_id"].as_str().unwrap_or(""),
        "path": body["path"].as_str().unwrap_or(""),
    })
}

struct Storage {
    present: Vec<String>,
    blobs: Vec<(String, Vec<u8>)>,
}

async fn space_server(multipart: Option<u64>) -> (Fake, Arc<Mutex<Storage>>) {
    let storage = Arc::new(Mutex::new(Storage {
        present: Vec::new(),
        blobs: Vec::new(),
    }));
    let held = storage.clone();
    let fake = fake_server::start(move |seen: &Seen, origin: &str| {
        let mut storage = held.lock().unwrap();
        let decoded = seen.decoded_path();
        let path = decoded.as_str();
        match (seen.method.as_str(), path) {
            ("POST", "/v1/spaces/sp/artifacts/uploads") => {
                let asked = seen.json();
                let wanted = asked["sha256"].as_str().unwrap_or("").to_owned();
                if storage.present.contains(&wanted) {
                    return Reply::json(200, json!({ "upload_id": "up-1", "present": true }));
                }
                match multipart {
                    Some(part_size) => Reply::json(
                        200,
                        json!({
                            "upload_id": "up-1",
                            "multipart": {
                                "part_size": part_size,
                                "parts": [
                                    { "number": 1, "url": format!("{origin}/blob/1") },
                                    { "number": 2, "url": format!("{origin}/blob/2") },
                                    { "number": 9, "url": format!("{origin}/blob/9") },
                                ],
                            },
                        }),
                    ),
                    None => Reply::json(
                        200,
                        json!({
                            "upload_id": "up-1",
                            "single": { "url": format!("{origin}/blob/whole"), "method": "PUT" },
                        }),
                    ),
                }
            }
            ("PUT", blob) if blob.starts_with("/blob/") => {
                storage.blobs.push((blob.to_owned(), seen.body.clone()));
                Reply::bytes(200, b"").with("etag", &format!("etag-{}", &blob[6..]))
            }
            ("POST", "/v1/spaces/sp/artifacts/uploads/up-1/complete") => {
                let all: Vec<u8> = storage
                    .blobs
                    .iter()
                    .flat_map(|(_, body)| body.clone())
                    .collect();
                let digest = sha(&all);
                storage.present.push(digest);
                Reply::json(200, json!({}))
            }
            ("POST", "/v1/spaces/sp/artifacts") => {
                Reply::json(201, artifact("art_1", 1, &seen.json()))
            }
            ("POST", "/v1/spaces/sp/artifacts/art_1/versions") => {
                Reply::json(201, artifact("art_1", 2, &seen.json()))
            }
            ("POST", "/v1/spaces/sp/artifacts/art_1/versions/1/restore") => {
                Reply::json(200, artifact("art_1", 3, &json!({})))
            }
            ("GET", "/v1/spaces/sp/artifacts/art_1") => Reply::json(
                200,
                artifact("art_1", 2, &json!({ "name": "../Report: final.pdf" })),
            ),
            ("GET", "/v1/spaces/sp/artifacts/art_1/content") => Reply::bytes(200, b"newest"),
            ("GET", "/v1/spaces/sp/artifacts/art_1/content?version=1") => {
                Reply::bytes(200, b"first")
            }
            ("POST", "/v1/spaces/bad/artifacts/uploads") => {
                Reply::json(200, json!({ "upload_id": "up-2", "weird": true }))
            }
            ("POST", "/v1/spaces/none/artifacts/uploads") => Reply::json(200, json!({})),
            ("POST", "/v1/spaces/full/artifacts/uploads") => {
                Reply::json(413, json!({ "error": "storage_limit" }))
            }
            _ => Reply::json(404, json!({ "error": "not_found" })),
        }
    })
    .await;
    (fake, storage)
}

fn tags<'a>(path: &'a str) -> Tags<'a> {
    Tags {
        agent_id: "scout",
        thread_id: "th_1",
        project_id: "",
        path,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_artifact_uploads_its_bytes_then_names_itself() {
    let (fake, storage) = space_server(None).await;
    let server = fake.signed_in("ada");
    let dir = scratch();
    let file = dir.path().join("report.pdf");
    std::fs::write(&file, b"the report").unwrap();

    let saved = create(&server, "sp", &file, "report.pdf", &tags("out/report.pdf"))
        .await
        .unwrap();

    assert_eq!(saved.id, "art_1");
    assert_eq!(saved.current_version, 1);
    assert_eq!(
        storage.lock().unwrap().blobs,
        vec![("/blob/whole".to_owned(), b"the report".to_vec())]
    );
    let seen = fake.seen();
    let started = seen
        .iter()
        .find(|one| one.path.ends_with("/uploads"))
        .unwrap();
    assert_eq!(
        started.json(),
        json!({ "sha256": sha(b"the report"), "size": 10 })
    );
    let made = seen.last().unwrap().json();
    assert_eq!(made["upload_id"], "up-1");
    assert_eq!(made["mime"], "application/pdf");
    assert_eq!(made["agent_id"], "scout");
    assert_eq!(made["thread_id"], "th_1");
    assert_eq!(made["path"], "out/report.pdf");
    assert!(made.get("project_id").is_none(), "empty tags are left out");
    assert!(made["id"].as_str().unwrap().starts_with("art_"));
}

#[tokio::test(flavor = "multi_thread")]
async fn bytes_the_server_already_has_are_not_sent_again() {
    let (fake, storage) = space_server(None).await;
    let server = fake.signed_in("ada");
    let dir = scratch();
    let file = dir.path().join("same.png");
    std::fs::write(&file, b"pixels").unwrap();
    storage.lock().unwrap().present.push(sha(b"pixels"));

    let saved = add_version(&server, "sp", "art_1", &file, "scout", "")
        .await
        .unwrap();

    assert_eq!(saved.current_version, 2);
    assert!(storage.lock().unwrap().blobs.is_empty());
    let seen = fake.seen();
    assert!(!seen.iter().any(|one| one.path.contains("/complete")));
    let versioned = seen.last().unwrap().json();
    assert_eq!(
        versioned,
        json!({ "upload_id": "up-1", "agent_id": "scout" })
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_file_goes_up_in_parts_that_cover_it_exactly() {
    let (fake, storage) = space_server(Some(4)).await;
    let server = fake.signed_in("ada");
    let dir = scratch();
    let file = dir.path().join("clip.mp4");
    std::fs::write(&file, b"abcdefg").unwrap();

    create(&server, "sp", &file, "clip.mp4", &tags(""))
        .await
        .unwrap();

    let blobs = storage.lock().unwrap().blobs.clone();
    assert_eq!(
        blobs,
        vec![
            ("/blob/1".to_owned(), b"abcd".to_vec()),
            ("/blob/2".to_owned(), b"efg".to_vec()),
        ],
        "a part past the end of the file is never sent"
    );
    let complete = fake
        .seen()
        .into_iter()
        .find(|one| one.path.ends_with("/complete"))
        .unwrap();
    assert_eq!(
        complete.json(),
        json!({ "parts": [
            { "number": 1, "etag": "etag-1" },
            { "number": 2, "etag": "etag-2" },
        ] })
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upload_the_server_did_not_start_fails_plainly() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let dir = scratch();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, b"a").unwrap();

    let odd = create(&server, "bad", &file, "a.txt", &tags(""))
        .await
        .unwrap_err();
    assert_eq!(odd, "The server sent an upload Misty can't make.");
    let none = create(&server, "none", &file, "a.txt", &tags(""))
        .await
        .unwrap_err();
    assert_eq!(none, "The server didn't start the upload.");
    let full = create(&server, "full", &file, "a.txt", &tags(""))
        .await
        .unwrap_err();
    assert_eq!(full, "This Space has no room left for that.");
    let missing = create(&server, "sp", &dir.path().join("gone.txt"), "x", &tags(""))
        .await
        .unwrap_err();
    assert!(missing.starts_with("Misty couldn't read"), "{missing}");
}

#[tokio::test(flavor = "multi_thread")]
async fn listing_follows_every_page_with_its_filter() {
    let fake = fake_server::start(|seen, _| {
        if seen.path.contains("cursor=page2") {
            Reply::json(200, json!({ "artifacts": [{ "id": "b", "name": "b" }] }))
        } else {
            Reply::json(
                200,
                json!({ "artifacts": [{ "id": "a", "name": "a" }], "next_cursor": "page2" }),
            )
        }
    })
    .await;
    let server = fake.signed_in("ada");

    let filter = Filter {
        agent_id: Some("scout"),
        thread_id: Some(""),
        project_id: None,
    };
    let found = list(&server, "my space", &filter).await.unwrap();

    let ids: Vec<&str> = found.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(ids, vec!["a", "b"]);
    let seen = fake.seen();
    assert_eq!(seen.len(), 2);
    assert_eq!(
        seen[0].path,
        "/v1/spaces/my%20space/artifacts?limit=200&agent_id=scout"
    );
    assert_eq!(
        seen[1].path,
        "/v1/spaces/my%20space/artifacts?limit=200&agent_id=scout&cursor=page2"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_version_is_restored_and_any_version_downloads() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let dir = scratch();

    assert_eq!(
        restore(&server, "sp", "art_1", 1)
            .await
            .unwrap()
            .current_version,
        3
    );
    let to = dir.path().join("out");
    assert_eq!(
        download(&server, "sp", "art_1", None, &to, 100)
            .await
            .unwrap(),
        6
    );
    assert_eq!(std::fs::read(&to).unwrap(), b"newest");
    download(&server, "sp", "art_1", Some(1), &to, 100)
        .await
        .unwrap();
    assert_eq!(std::fs::read(&to).unwrap(), b"first");
    assert_eq!(get(&server, "sp", "missing").await.unwrap_err().status, 404);
}

#[test]
fn kinds_are_told_by_their_ending() {
    assert_eq!(mime_of("Photo.JPG"), "image/jpeg");
    assert_eq!(mime_of("talk.m4a"), "audio/mp4");
    assert_eq!(mime_of("deck.pptx"), mime_of("x.pptx"));
    assert_eq!(mime_of("notes"), "application/octet-stream");
    assert_eq!(mime_of("archive.tar.zip"), "application/zip");
    assert!(new_id().starts_with("art_"));
    assert_ne!(new_id(), new_id());
    assert_eq!(
        artifact_path("a/b", "c d", "/content"),
        "/spaces/a%2Fb/artifacts/c%20d/content"
    );
}
