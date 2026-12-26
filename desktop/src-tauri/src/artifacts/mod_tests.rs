use std::collections::{BTreeMap, HashMap};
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

#[derive(Default)]
pub(crate) struct Held {
    pub(crate) name: String,
    pub(crate) mime: String,
    pub(crate) path: String,
    pub(crate) versions: BTreeMap<u64, Vec<u8>>,
    pub(crate) current: u64,
    pub(crate) last: u64,
    pub(crate) agent: String,
    pub(crate) thread: String,
}

#[derive(Default)]
pub(crate) struct Storage {
    pub(crate) uploads: HashMap<String, Vec<u8>>,
    pub(crate) next_upload: u64,
    pub(crate) artifacts: BTreeMap<String, Held>,
    pub(crate) conflicts: u32,
}

fn wire(id: &str, held: &Held) -> Value {
    json!({
        "id": id,
        "space_id": "sp",
        "name": held.name,
        "mime": held.mime,
        "path": held.path,
        "size": held.versions.get(&held.current).map_or(0, Vec::len),
        "current_version": held.current,
        "last_version": held.last,
        "version_count": held.versions.len(),
        "agent_id": held.agent,
        "thread_id": held.thread,
    })
}

fn answer(storage: &mut Storage, multipart: Option<u64>, seen: &Seen, origin: &str) -> Reply {
    let decoded = seen.decoded_path();
    let (path, query) = decoded.split_once('?').unwrap_or((decoded.as_str(), ""));
    let parts: Vec<&str> = path.trim_start_matches("/v1/spaces/").split('/').collect();
    match (seen.method.as_str(), parts.as_slice()) {
        ("PUT", _) if path.starts_with("/blob/") => {
            let upload = path[6..].split('-').next().unwrap_or("").to_owned();
            storage
                .uploads
                .entry(upload)
                .or_default()
                .extend_from_slice(&seen.body);
            Reply::bytes(200, b"").with("etag", &format!("etag-{}", &path[6..]))
        }
        ("POST", ["full", "artifacts", "uploads"]) => {
            Reply::json(413, json!({ "error": "storage_limit" }))
        }
        ("POST", ["none", "artifacts", "uploads"]) => Reply::json(200, json!({})),
        ("POST", ["sp", "artifacts", "uploads"]) => {
            storage.next_upload += 1;
            let upload = format!("up{}", storage.next_upload);
            storage.uploads.insert(upload.clone(), Vec::new());
            match multipart {
                Some(part_size) => Reply::json(
                    200,
                    json!({ "upload_id": upload, "multipart": { "part_size": part_size, "parts": [
                        { "number": 1, "url": format!("{origin}/blob/{upload}-1") },
                        { "number": 2, "url": format!("{origin}/blob/{upload}-2") },
                        { "number": 3, "url": format!("{origin}/blob/{upload}-3") },
                    ] } }),
                ),
                None => Reply::json(
                    200,
                    json!({ "upload_id": upload, "single": { "url": format!("{origin}/blob/{upload}"), "method": "PUT" } }),
                ),
            }
        }
        ("POST", ["sp", "artifacts", "uploads", _, "complete"]) => Reply::json(200, json!({})),
        ("POST", ["sp", "artifacts"]) => {
            let body = seen.json();
            if body.get("agent_id").is_some() || body.get("thread_id").is_some() {
                return Reply::json(400, json!({ "code": "invalid_json" }));
            }
            let id = body["id"].as_str().unwrap_or("").to_owned();
            let bytes = storage
                .uploads
                .remove(body["upload_id"].as_str().unwrap_or(""))
                .unwrap_or_default();
            let held = Held {
                name: body["name"].as_str().unwrap_or("").to_owned(),
                mime: body["mime"].as_str().unwrap_or("").to_owned(),
                path: body["path"].as_str().unwrap_or("").to_owned(),
                versions: BTreeMap::from([(1, bytes)]),
                current: 1,
                last: 1,
                agent: String::new(),
                thread: String::new(),
            };
            let made = wire(&id, &held);
            storage.artifacts.insert(id, held);
            Reply::json(201, made)
        }
        ("GET", ["sp", "artifacts"]) => {
            let all: Vec<Value> = storage
                .artifacts
                .iter()
                .map(|(id, held)| wire(id, held))
                .collect();
            if query.contains("cursor=page2") {
                Reply::json(200, json!({ "artifacts": all[1..].to_vec() }))
            } else {
                Reply::json(
                    200,
                    json!({ "artifacts": all[..1].to_vec(), "next_cursor": "page2" }),
                )
            }
        }
        ("POST", ["sp", "artifacts", id, "versions"]) => {
            let body = seen.json();
            if body.get("agent_id").is_some() || body.get("thread_id").is_some() {
                return Reply::json(400, json!({ "code": "invalid_json" }));
            }
            let bytes = storage
                .uploads
                .remove(body["upload_id"].as_str().unwrap_or(""))
                .unwrap_or_default();
            let raced = storage.conflicts > 0;
            let Some(held) = storage.artifacts.get_mut(*id) else {
                return Reply::json(404, json!({ "code": "not_found" }));
            };
            if raced {
                held.last += 1;
                held.versions.insert(held.last, b"someone else's".to_vec());
                held.current = held.last;
                storage.conflicts -= 1;
                return Reply::json(409, json!({ "code": "version_conflict" }));
            }
            let version = body["version"].as_u64().unwrap_or(0);
            if version != held.last + 1 {
                return Reply::json(409, json!({ "code": "version_conflict" }));
            }
            held.versions.insert(version, bytes);
            held.current = version;
            held.last = version;
            Reply::json(200, wire(id, held))
        }
        ("PATCH", ["sp", "artifacts", id]) => {
            let Some(held) = storage.artifacts.get_mut(*id) else {
                return Reply::json(404, json!({ "code": "not_found" }));
            };
            let body = seen.json();
            if let Some(name) = body["name"].as_str() {
                held.name = name.to_owned();
            }
            Reply::json(200, wire(id, held))
        }
        ("GET", ["sp", "artifacts", id]) => match storage.artifacts.get(*id) {
            Some(held) => Reply::json(200, wire(id, held)),
            None => Reply::json(404, json!({ "code": "not_found" })),
        },
        ("GET", ["sp", "artifacts", id, "content"]) => {
            let Some(held) = storage.artifacts.get(*id) else {
                return Reply::json(404, json!({ "code": "not_found" }));
            };
            let version: u64 = query
                .trim_start_matches("version=")
                .parse()
                .unwrap_or(held.current);
            match held.versions.get(&version) {
                Some(bytes) => Reply::bytes(200, bytes),
                None => Reply::json(404, json!({ "code": "not_found" })),
            }
        }
        _ => Reply::json(404, json!({ "code": "not_found" })),
    }
}

pub(crate) async fn space_server(multipart: Option<u64>) -> (Fake, Arc<Mutex<Storage>>) {
    let storage = Arc::new(Mutex::new(Storage::default()));
    let held = storage.clone();
    let fake = fake_server::start(move |seen: &Seen, origin: &str| {
        answer(&mut held.lock().unwrap(), multipart, seen, origin)
    })
    .await;
    (fake, storage)
}

fn tags(path: &str) -> Tags<'_> {
    Tags {
        agent_id: "scout",
        thread_id: "th_1",
        path,
        place: Default::default(),
    }
}

fn bytes(text: &[u8]) -> Source {
    Source::Bytes(Arc::new(text.to_vec()))
}

#[tokio::test(flavor = "multi_thread")]
async fn an_artifact_goes_up_as_its_own_bytes_and_comes_back() {
    let (fake, storage) = space_server(None).await;
    let server = fake.signed_in("ada");
    let dir = scratch();
    let file = dir.path().join("report.pdf");
    std::fs::write(&file, b"the report").unwrap();

    let saved = create(
        &server,
        "sp",
        &Source::File(file),
        "Q3 report.pdf",
        "",
        &tags("out/report.pdf"),
    )
    .await
    .unwrap();

    assert!(saved.id.starts_with("art_"));
    assert_eq!(saved.name, "Q3 report.pdf");
    assert_eq!(saved.mime, "application/pdf");
    assert_eq!(saved.path, "out/report.pdf");
    assert_eq!(saved.size, 10);
    assert_eq!(saved.current_version, 1);
    assert_eq!(
        storage.lock().unwrap().artifacts[&saved.id].versions[&1],
        b"the report"
    );
    let made = fake
        .seen()
        .into_iter()
        .find(|one| one.method == "POST" && one.decoded_path() == "/v1/spaces/sp/artifacts")
        .unwrap()
        .json();
    assert_eq!(made["name"], "Q3 report.pdf");
    assert_eq!(made["mime"], "application/pdf");
    assert_eq!(made["path"], "out/report.pdf");
    assert!(made.get("project_id").is_none());
    assert!(made.get("agent_id").is_none());
    assert!(made.get("thread_id").is_none());
    assert!(made.get("meta").is_none());

    assert_eq!(
        get(&server, "sp", &saved.id).await.unwrap().name,
        "Q3 report.pdf"
    );
    assert_eq!(
        content(&server, "sp", &saved.id, None, 100).await.unwrap(),
        b"the report"
    );
    let to = dir.path().join("back.pdf");
    assert_eq!(
        download(&server, "sp", &saved.id, Some(1), &to, 100)
            .await
            .unwrap(),
        10
    );
    assert_eq!(std::fs::read(&to).unwrap(), b"the report");
    assert_eq!(
        download(
            &server,
            "sp",
            &saved.id,
            Some(1),
            &dir.path().join("small"),
            5
        )
        .await
        .unwrap_err()
        .code,
        "too_big"
    );
    assert!(!dir.path().join("small").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_version_fails_on_conflict_instead_of_silently_bumping() {
    let (fake, storage) = space_server(None).await;
    let server = fake.signed_in("ada");
    let made = create(&server, "sp", &bytes(b"first"), "notes.md", "", &tags(""))
        .await
        .unwrap();
    storage.lock().unwrap().conflicts = 1;

    let err = add_version(&server, "sp", &made.id, &bytes(b"stale"), Some(1))
        .await
        .unwrap_err();
    assert!(err.contains("Version conflict"), "{err}");

    let saved = add_version(&server, "sp", &made.id, &bytes(b"third"), Some(2))
        .await
        .unwrap();

    assert_eq!(saved.current_version, 3);
    assert_eq!(
        content(&server, "sp", &made.id, Some(3), 100)
            .await
            .unwrap(),
        b"third"
    );
    assert_eq!(
        content(&server, "sp", &made.id, Some(1), 100)
            .await
            .unwrap(),
        b"first"
    );
    let asked: Vec<Value> = fake
        .seen()
        .into_iter()
        .filter(|one| one.path.ends_with("/versions"))
        .map(|one| one.json())
        .collect();
    assert_eq!(asked[0]["version"], 2);
    assert_eq!(asked[1]["version"], 3);
    assert!(asked[1].get("agent_id").is_none());
    assert!(asked[1].get("thread_id").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn renaming_sends_the_new_name() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let made = create(
        &server,
        "sp",
        &bytes(b"x"),
        "plan.md",
        "",
        &tags("out/plan.md"),
    )
    .await
    .unwrap();

    let renamed = rename(&server, "sp", &made.id, "  final plan.md ")
        .await
        .unwrap();

    assert_eq!(renamed.name, "final plan.md");
    assert_eq!(renamed.path, "out/plan.md");
    assert_eq!(renamed.mime, "text/markdown");
    let patch = fake
        .seen()
        .into_iter()
        .find(|one| one.method == "PATCH")
        .unwrap()
        .json();
    assert_eq!(patch, json!({ "name": "final plan.md" }));
    assert!(rename(&server, "sp", &made.id, "a/b").await.is_err());
    assert!(rename(&server, "sp", &made.id, " ").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_artifact_goes_up_in_parts_that_cover_its_bytes_exactly() {
    let (fake, storage) = space_server(Some(4)).await;
    let server = fake.signed_in("ada");

    let made = create(&server, "sp", &bytes(b"abcdefg"), "clip.mp4", "", &tags(""))
        .await
        .unwrap();

    assert_eq!(
        storage.lock().unwrap().artifacts[&made.id].versions[&1],
        b"abcdefg"
    );
    let complete = fake
        .seen()
        .into_iter()
        .find(|one| one.path.ends_with("/complete"))
        .unwrap();
    assert_eq!(
        complete.json(),
        json!({ "parts": [
            { "number": 1, "etag": "etag-up1-1" },
            { "number": 2, "etag": "etag-up1-2" },
        ] }),
        "a part past the end is never sent"
    );
    assert_eq!(
        content(&server, "sp", &made.id, None, 100).await.unwrap(),
        b"abcdefg"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_save_that_cannot_happen_fails_plainly() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let none = create(&server, "none", &bytes(b"a"), "a.txt", "", &tags(""))
        .await
        .unwrap_err();
    assert_eq!(none, "The server didn't start the upload.");
    let full = create(&server, "full", &bytes(b"a"), "a.txt", "", &tags(""))
        .await
        .unwrap_err();
    assert_eq!(full, "This Space has no room left for that.");
    let missing = create(
        &server,
        "sp",
        &Source::File(scratch().path().join("gone")),
        "x",
        "",
        &tags(""),
    )
    .await
    .unwrap_err();
    assert!(missing.starts_with("Misty couldn't read"), "{missing}");
}

#[test]
fn a_row_with_a_bad_name_is_refused_and_a_missing_kind_is_told_by_its_ending() {
    let wire = |name: &str, mime: &str| Wire {
        id: "art_1".into(),
        name: name.into(),
        mime: mime.into(),
        size: 9,
        ..Wire::default()
    };
    assert!(open_wire(wire("a/b", "")).is_err());
    let opened = open_wire(wire("deck.pptx", "")).unwrap();
    assert_eq!(opened.mime, mime_of("deck.pptx"));
    assert_eq!(opened.size, 9);
    assert_eq!(
        open_wire(wire("x.bin", "image/png")).unwrap().mime,
        "image/png"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn listing_follows_every_page_and_opens_each_description() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    for name in ["a.md", "b.md"] {
        create(&server, "sp", &bytes(b"x"), name, "", &tags(""))
            .await
            .unwrap();
    }

    let filter = Filter {
        agent_id: Some("scout"),
        thread_id: Some(""),
        trash: false,
    };
    let mut names: Vec<String> = list(&server, "sp", &filter)
        .await
        .unwrap()
        .into_iter()
        .map(|one| one.name)
        .collect();
    names.sort();
    assert_eq!(names, vec!["a.md", "b.md"]);
    let listed: Vec<String> = fake
        .seen()
        .into_iter()
        .filter(|one| one.method == "GET")
        .map(|one| one.path)
        .collect();
    assert_eq!(
        listed,
        vec![
            "/v1/spaces/sp/artifacts?limit=200&agent_id=scout".to_owned(),
            "/v1/spaces/sp/artifacts?limit=200&agent_id=scout&cursor=page2".to_owned(),
        ]
    );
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
    assert!(good_name("plan.md"));
    for bad in ["", " ", ".", "..", "a/b", "a\\b", "a\nb"] {
        assert!(!good_name(bad), "{bad:?}");
    }
}
