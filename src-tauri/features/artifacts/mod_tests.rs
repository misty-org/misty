use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use serde_json::json;

use super::*;
use crate::project_repo::seal::{ProjectKey, ARTIFACT_MAGIC};
use crate::server_api::fake_server::{self, Fake, Reply, Seen};

struct FixedKeys;

impl KeySource for FixedKeys {
    fn ring(&self, project_id: &str) -> Result<EpochKeys, String> {
        if project_id != "prj" {
            return Err("This computer isn't in the Project's key group yet.".into());
        }
        let mut ring = EpochKeys(BTreeMap::new());
        ring.insert(&ProjectKey::new(1, [3; 32]));
        ring.insert(&ProjectKey::new(2, [7; 32]));
        Ok(ring)
    }
}

pub(crate) fn keys() -> Keys {
    Keys::new(Arc::new(FixedKeys))
}

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-artifacts-")
        .tempdir()
        .unwrap()
}

#[derive(Default)]
pub(crate) struct Held {
    pub(crate) project: String,
    pub(crate) meta: String,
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
    pub(crate) swap: bool,
}

fn wire(id: &str, held: &Held) -> Value {
    json!({
        "id": id,
        "space_id": "sp",
        "project_id": held.project,
        "meta": held.meta,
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
            storage.uploads.entry(upload).or_default().extend_from_slice(&seen.body);
            Reply::bytes(200, b"").with("etag", &format!("etag-{}", &path[6..]))
        }
        ("POST", ["full", "artifacts", "uploads"]) => Reply::json(413, json!({ "error": "storage_limit" })),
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
            let id = body["id"].as_str().unwrap_or("").to_owned();
            let bytes = storage.uploads.remove(body["upload_id"].as_str().unwrap_or("")).unwrap_or_default();
            let held = Held {
                project: body["project_id"].as_str().unwrap_or("").to_owned(),
                meta: body["meta"].as_str().unwrap_or("").to_owned(),
                versions: BTreeMap::from([(1, bytes)]),
                current: 1,
                last: 1,
                agent: body["agent_id"].as_str().unwrap_or("").to_owned(),
                thread: body["thread_id"].as_str().unwrap_or("").to_owned(),
            };
            let made = wire(&id, &held);
            storage.artifacts.insert(id, held);
            Reply::json(201, made)
        }
        ("GET", ["sp", "artifacts"]) => {
            let all: Vec<Value> = storage.artifacts.iter().map(|(id, held)| wire(id, held)).collect();
            if query.contains("cursor=page2") {
                Reply::json(200, json!({ "artifacts": all[1..].to_vec() }))
            } else {
                Reply::json(200, json!({ "artifacts": all[..1].to_vec(), "next_cursor": "page2" }))
            }
        }
        ("POST", ["sp", "artifacts", id, "versions"]) => {
            let body = seen.json();
            let bytes = storage.uploads.remove(body["upload_id"].as_str().unwrap_or("")).unwrap_or_default();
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
            held.meta = seen.json()["meta"].as_str().unwrap_or("").to_owned();
            Reply::json(200, wire(id, held))
        }
        ("GET", ["sp", "artifacts", id]) => match storage.artifacts.get(*id) {
            Some(held) => Reply::json(200, wire(id, held)),
            None => Reply::json(404, json!({ "code": "not_found" })),
        },
        ("GET", ["sp", "artifacts", id, "content"]) => {
            let swap = storage.swap;
            let Some(held) = storage.artifacts.get(*id) else {
                return Reply::json(404, json!({ "code": "not_found" }));
            };
            let mut version: u64 = query.trim_start_matches("version=").parse().unwrap_or(held.current);
            if swap {
                version = 1;
            }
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

fn tags<'a>(project: &'a str, path: &'a str) -> Tags<'a> {
    Tags {
        agent_id: "scout",
        thread_id: "th_1",
        project_id: project,
        path,
    }
}

fn bytes(text: &[u8]) -> Source {
    Source::Bytes(Arc::new(text.to_vec()))
}

#[tokio::test(flavor = "multi_thread")]
async fn an_artifact_reaches_the_server_only_sealed_and_opens_again() {
    let (fake, storage) = space_server(None).await;
    let server = fake.signed_in("ada");
    let keys = keys();
    let dir = scratch();
    let file = dir.path().join("report.pdf");
    std::fs::write(&file, b"the secret report").unwrap();

    let saved = create(&server, &keys, "sp", &Source::File(file), "Q3 report.pdf", "", &tags("prj", "out/report.pdf"))
        .await
        .unwrap();

    assert!(saved.id.starts_with("art_"));
    assert_eq!(saved.name, "Q3 report.pdf");
    assert_eq!(saved.mime, "application/pdf");
    assert_eq!(saved.path, "out/report.pdf");
    assert_eq!(saved.size, 17);
    assert_eq!(saved.current_version, 1);
    {
        let storage = storage.lock().unwrap();
        let held = &storage.artifacts[&saved.id];
        let stored = &held.versions[&1];
        assert_eq!(&stored[..4], ARTIFACT_MAGIC);
        assert_eq!(u64::from_be_bytes(stored[4..12].try_into().unwrap()), 2, "sealed with the newest key");
        assert!(!stored.windows(6).any(|window| window == b"secret"));
        let meta = STANDARD.decode(&held.meta).unwrap();
        assert_eq!(&meta[..4], b"MSD1");
        assert!(!String::from_utf8_lossy(&meta).contains("report"));
    }
    let made = fake
        .seen()
        .into_iter()
        .find(|one| one.method == "POST" && one.decoded_path() == "/v1/spaces/sp/artifacts")
        .unwrap()
        .json();
    for leaked in ["name", "mime", "path"] {
        assert!(made.get(leaked).is_none(), "{leaked} went to the server in the clear");
    }
    assert_eq!(made["project_id"], "prj");
    assert_eq!(made["agent_id"], "scout");
    assert_eq!(made["thread_id"], "th_1");

    assert_eq!(get(&server, &keys, "sp", &saved.id).await.unwrap().name, "Q3 report.pdf");
    assert_eq!(content(&server, &keys, "sp", &saved.id, None, 100).await.unwrap(), b"the secret report");
    let to = dir.path().join("back.pdf");
    assert_eq!(download(&server, &keys, "sp", &saved.id, Some(1), &to, 100).await.unwrap(), 17);
    assert_eq!(std::fs::read(&to).unwrap(), b"the secret report");
    assert_eq!(
        download(&server, &keys, "sp", &saved.id, Some(1), &dir.path().join("small"), 5)
            .await
            .unwrap_err()
            .code,
        "sealed"
    );
    assert!(!dir.path().join("small").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_version_is_sealed_for_its_number_and_a_race_seals_again() {
    let (fake, storage) = space_server(None).await;
    let server = fake.signed_in("ada");
    let keys = keys();
    let made = create(&server, &keys, "sp", &bytes(b"first"), "notes.md", "", &tags("prj", ""))
        .await
        .unwrap();
    storage.lock().unwrap().conflicts = 1;

    let saved = add_version(&server, &keys, "sp", &made.id, &bytes(b"third"), "scout", "")
        .await
        .unwrap();

    assert_eq!(saved.current_version, 3);
    assert_eq!(content(&server, &keys, "sp", &made.id, Some(3), 100).await.unwrap(), b"third");
    assert_eq!(content(&server, &keys, "sp", &made.id, Some(1), 100).await.unwrap(), b"first");
    let asked: Vec<Value> = fake
        .seen()
        .into_iter()
        .filter(|one| one.path.ends_with("/versions"))
        .map(|one| one.json())
        .collect();
    assert_eq!(asked[0]["version"], 2);
    assert_eq!(asked[1]["version"], 3);
    assert_eq!(asked[1]["agent_id"], "scout");
    assert!(asked[1].get("thread_id").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn bytes_the_server_moves_between_versions_do_not_open() {
    let (fake, storage) = space_server(None).await;
    let server = fake.signed_in("ada");
    let keys = keys();
    let made = create(&server, &keys, "sp", &bytes(b"first"), "notes.md", "", &tags("prj", ""))
        .await
        .unwrap();
    add_version(&server, &keys, "sp", &made.id, &bytes(b"second"), "", "")
        .await
        .unwrap();
    let other = create(&server, &keys, "sp", &bytes(b"other"), "other.md", "", &tags("prj", ""))
        .await
        .unwrap();
    storage.lock().unwrap().swap = true;
    assert_eq!(content(&server, &keys, "sp", &made.id, Some(2), 100).await.unwrap_err().code, "sealed");
    storage.lock().unwrap().swap = false;
    {
        let mut storage = storage.lock().unwrap();
        let moved = storage.artifacts[&made.id].versions[&1].clone();
        let meta = storage.artifacts[&made.id].meta.clone();
        let other = storage.artifacts.get_mut(&other.id).unwrap();
        other.versions.insert(1, moved);
        other.meta = meta;
    }
    assert_eq!(content(&server, &keys, "sp", &other.id, Some(1), 100).await.unwrap_err().code, "sealed");
    assert_eq!(get(&server, &keys, "sp", &other.id).await.unwrap_err().code, "sealed");
}

#[tokio::test(flavor = "multi_thread")]
async fn renaming_seals_a_new_description() {
    let (fake, storage) = space_server(None).await;
    let server = fake.signed_in("ada");
    let keys = keys();
    let made = create(&server, &keys, "sp", &bytes(b"x"), "plan.md", "", &tags("prj", "out/plan.md"))
        .await
        .unwrap();
    let before = storage.lock().unwrap().artifacts[&made.id].meta.clone();

    let renamed = rename(&server, &keys, "sp", &made.id, "  final plan.md ").await.unwrap();

    assert_eq!(renamed.name, "final plan.md");
    assert_eq!(renamed.path, "out/plan.md");
    assert_eq!(renamed.mime, "text/markdown");
    assert_ne!(storage.lock().unwrap().artifacts[&made.id].meta, before);
    assert!(rename(&server, &keys, "sp", &made.id, "a/b").await.is_err());
    assert!(rename(&server, &keys, "sp", &made.id, " ").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_artifact_goes_up_in_parts_that_cover_its_sealed_bytes_exactly() {
    let (fake, storage) = space_server(Some(64)).await;
    let server = fake.signed_in("ada");
    let keys = keys();

    let made = create(&server, &keys, "sp", &bytes(b"abcdefg"), "clip.mp4", "", &tags("prj", ""))
        .await
        .unwrap();

    let sealed_len = crate::project_repo::seal::ARTIFACT_HEADER + 7 + 16;
    assert_eq!(storage.lock().unwrap().artifacts[&made.id].versions[&1].len(), sealed_len);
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
    assert_eq!(content(&server, &keys, "sp", &made.id, None, 100).await.unwrap(), b"abcdefg");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_save_that_cannot_happen_fails_plainly() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let keys = keys();
    let none = create(&server, &keys, "none", &bytes(b"a"), "a.txt", "", &tags("prj", ""))
        .await
        .unwrap_err();
    assert_eq!(none, "The server didn't start the upload.");
    let full = create(&server, &keys, "full", &bytes(b"a"), "a.txt", "", &tags("prj", ""))
        .await
        .unwrap_err();
    assert_eq!(full, "This Space has no room left for that.");
    let projectless = create(&server, &keys, "sp", &bytes(b"a"), "a.txt", "", &tags("", ""))
        .await
        .unwrap_err();
    assert!(projectless.contains("Project"), "{projectless}");
    let keyless = create(&server, &keys, "sp", &bytes(b"a"), "a.txt", "", &tags("elsewhere", ""))
        .await
        .unwrap_err();
    assert!(keyless.contains("key group"), "{keyless}");
    let missing = create(&server, &keys, "sp", &Source::File(scratch().path().join("gone")), "x", "", &tags("prj", ""))
        .await
        .unwrap_err();
    assert!(missing.starts_with("Misty couldn't read"), "{missing}");
}

#[tokio::test(flavor = "multi_thread")]
async fn listing_follows_every_page_and_opens_each_description() {
    let (fake, _) = space_server(None).await;
    let server = fake.signed_in("ada");
    let keys = keys();
    for name in ["a.md", "b.md"] {
        create(&server, &keys, "sp", &bytes(b"x"), name, "", &tags("prj", "")).await.unwrap();
    }

    let filter = Filter {
        agent_id: Some("scout"),
        thread_id: Some(""),
        project_id: None,
    };
    let mut names: Vec<String> = list(&server, &keys, "sp", &filter).await.unwrap().into_iter().map(|one| one.name).collect();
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
