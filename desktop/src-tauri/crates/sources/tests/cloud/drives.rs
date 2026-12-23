use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use serde_json::{json, Value};
use sources::{
    bytes::ByteProvider,
    cloud::CloudProvider,
    sums::{Sum, SumKind},
    SourceError,
};

use crate::fake::{self, Answer, Request};

const DATE: &str = "2024-01-01T00:00:00Z";
const DATE_MS: i64 = 1_704_067_200_000;
/// Where the services keep what was deleted: no folder has this number.
const BIN: usize = usize::MAX;
const PIECE: usize = 10 * 1024 * 1024;

#[derive(Clone, Default)]
pub(crate) struct Item {
    id: usize,
    parent: usize,
    name: String,
    folder: bool,
    /// A Google Doc, a notebook: listed, with nothing to download.
    cloud_only: bool,
    bytes: Vec<u8>,
}

/// What all three stand-ins keep: items by id, 0 being the top, and one upload at a time.
#[derive(Default)]
pub(crate) struct Shelf {
    base: String,
    items: Vec<Item>,
    upload: Vec<u8>,
    upload_to: (usize, String),
    asked: Vec<String>,
    /// Asked for a token on an address that carries its own permission.
    leaked: bool,
}

impl Shelf {
    pub(crate) fn put(&mut self, path: &str, bytes: Option<&[u8]>) -> usize {
        let mut parent = 0;
        let mut names: Vec<&str> = path.split('/').collect();
        let last = names.pop().unwrap();
        for name in names {
            parent = self
                .child(parent, name)
                .unwrap_or_else(|| self.add(parent, name, None));
        }
        self.add(parent, last, bytes)
    }

    fn add(&mut self, parent: usize, name: &str, bytes: Option<&[u8]>) -> usize {
        let id = self.items.len() + 1;
        self.items.push(Item {
            id,
            parent,
            name: name.into(),
            folder: bytes.is_none(),
            cloud_only: false,
            bytes: bytes.unwrap_or_default().to_vec(),
        });
        id
    }

    fn trash(&mut self, id: usize) {
        self.items[id - 1].parent = BIN;
    }

    fn child(&self, parent: usize, name: &str) -> Option<usize> {
        self.items
            .iter()
            .find(|item| item.parent == parent && item.name == name)
            .map(|item| item.id)
    }

    pub(crate) fn find(&self, path: &str) -> Option<usize> {
        path.split('/')
            .filter(|name| !name.is_empty())
            .try_fold(0, |parent, name| self.child(parent, name))
    }

    fn children(&self, parent: usize) -> Vec<Item> {
        let mut found: Vec<Item> = self.items.clone();
        found.retain(|item| item.parent == parent);
        found
    }

    fn item(&self, id: usize) -> &Item {
        &self.items[id - 1]
    }

    pub(crate) fn bytes(&self, path: &str) -> &[u8] {
        &self
            .item(self.find(path).unwrap_or_else(|| panic!("no {path}")))
            .bytes
    }

    pub(crate) fn is_folder(&self, path: &str) -> bool {
        self.find(path).is_some_and(|id| self.item(id).folder)
    }

    pub(crate) fn paths(&self) -> Vec<String> {
        let mut found: Vec<String> = self
            .items
            .iter()
            .filter_map(|item| {
                let mut path = item.name.clone();
                let mut at = item.parent;
                while at != 0 {
                    if at == BIN {
                        return None;
                    }
                    path = format!("{}/{path}", self.item(at).name);
                    at = self.item(at).parent;
                }
                Some(path)
            })
            .collect();
        found.sort();
        found
    }
}

pub(crate) type Shared = Arc<Mutex<Shelf>>;

pub(crate) fn start(
    service: &str,
    answer: fn(&mut Shelf, &Request) -> Answer,
) -> (Shared, CloudProvider) {
    let shelf = Shared::default();
    let held = shelf.clone();
    let base = fake::serve(move |request| {
        let mut shelf = held.lock().unwrap();
        shelf.asked.push(format!(
            "{} {}",
            request.method,
            fake::decode(&request.path)
        ));
        let own = request.place().starts_with("/session");
        let token = request.header("authorization");
        if own {
            shelf.leaked |= token.is_some();
        } else if token != Some("Bearer t0ken") {
            return Answer::new(401, "");
        }
        answer(&mut shelf, request)
    });
    shelf.lock().unwrap().base = base.clone();
    (shelf, provider(service, &base, "", "t0ken"))
}

fn provider(service: &str, base: &str, root: &str, token: &str) -> CloudProvider {
    CloudProvider::from_parts(
        service,
        root,
        &BTreeMap::from([("test_base".to_owned(), base.to_owned())]),
        &BTreeMap::from([("access_token".to_owned(), token.to_owned())]),
    )
    .unwrap()
}

fn span(request: &Request) -> (usize, usize) {
    let range = request.header("content-range").unwrap_or("");
    let (span, size) = range
        .strip_prefix("bytes ")
        .unwrap()
        .split_once('/')
        .unwrap();
    let start = span
        .split_once('-')
        .map_or(0, |(start, _)| start.parse().unwrap());
    (start, size.parse().unwrap())
}

fn sum(kind: SumKind, bytes: &[u8]) -> String {
    let mut sum = Sum::new(kind);
    sum.update(bytes);
    sum.finish()
}

/// Files the services treat badly, by their names: "spoiled" arrives with a byte wrong, and
/// "stuck" can't be moved.
fn arrived(name: &str, mut bytes: Vec<u8>) -> Vec<u8> {
    if name.contains("spoiled") {
        bytes[0] ^= 1;
    }
    bytes
}

fn google(shelf: &mut Shelf, request: &Request) -> Answer {
    let show = |item: &Item| {
        json!({
            "id": item.id.to_string(),
            "name": item.name,
            "mimeType": if item.folder {
                "application/vnd.google-apps.folder"
            } else if item.cloud_only {
                "application/vnd.google-apps.document"
            } else {
                "text/plain"
            },
            "size": (!item.folder && !item.cloud_only).then(|| item.bytes.len().to_string()),
            "modifiedTime": DATE,
            "md5Checksum": sum(SumKind::Md5, &item.bytes),
        })
    };
    let id = |text: &str| text.parse::<usize>().unwrap_or(0);
    let place = request.place();
    match (request.method.as_str(), place.as_str()) {
        ("GET", "/drive/v3/files") => {
            let query = request.query("q").unwrap();
            let parent = id(query.split('\'').nth(1).unwrap());
            let name = query
                .split_once("name = '")
                .and_then(|(_, rest)| rest.split_once("' and"))
                .map(|(name, _)| name.replace("\\'", "'"));
            let mut found = shelf.children(parent);
            found.retain(|item| name.as_ref().is_none_or(|name| &item.name == name));
            // Two items a page, so paging is walked too.
            let from = request
                .query("pageToken")
                .map_or(0, |token| token.parse::<usize>().unwrap());
            let files: Vec<Value> = found.iter().skip(from).take(2).map(show).collect();
            let next = (from + 2 < found.len()).then(|| (from + 2).to_string());
            Answer::json(200, json!({ "files": files, "nextPageToken": next }))
        }
        ("POST", "/drive/v3/files") => {
            let body = request.json();
            let parent = id(body["parents"][0].as_str().unwrap());
            shelf.add(parent, body["name"].as_str().unwrap(), None);
            Answer::json(200, json!({}))
        }
        ("POST", "/upload/drive/v3/files") => {
            let body = request.json();
            shelf.upload.clear();
            shelf.upload_to = (
                id(body["parents"][0].as_str().unwrap()),
                body["name"].as_str().unwrap().to_owned(),
            );
            Answer::new(200, "").with("Location", format!("{}/session", shelf.base))
        }
        ("PUT", "/session") => {
            let (start, size) = span(request);
            assert_eq!(start, shelf.upload.len());
            shelf.upload.extend_from_slice(&request.body);
            if shelf.upload.len() < size {
                assert_eq!(request.body.len() % (256 * 1024), 0);
                return Answer::new(308, "")
                    .with("Range", format!("bytes=0-{}", shelf.upload.len() - 1));
            }
            let (parent, name) = shelf.upload_to.clone();
            let bytes = arrived(&name, std::mem::take(&mut shelf.upload));
            shelf.add(parent, &name, Some(&bytes));
            Answer::json(200, json!({}))
        }
        ("PATCH", place) => {
            let at = id(place.rsplit('/').next().unwrap());
            if shelf.item(at).name.contains("stuck") {
                return Answer::new(400, "");
            }
            if request.json()["trashed"] == true {
                shelf.trash(at);
                return Answer::json(200, json!({}));
            }
            if let Some(name) = request.json()["name"].as_str() {
                shelf.items[at - 1].name = name.to_owned();
            }
            if let Some(parent) = request.query("addParents") {
                assert_eq!(
                    request.query("removeParents").map(|old| id(&old)),
                    Some(shelf.item(at).parent)
                );
                shelf.items[at - 1].parent = id(&parent);
            }
            Answer::json(200, json!({}))
        }
        ("GET", "/drive/v3/files/root") => Answer::json(200, json!({ "id": "0" })),
        ("GET", place) => {
            let item = shelf.item(id(place.rsplit('/').next().unwrap()));
            Answer::file(request, &item.bytes)
        }
        ("DELETE", "/session") => {
            shelf.upload.clear();
            Answer::new(499, "")
        }
        _ => Answer::new(400, ""),
    }
}

fn onedrive(shelf: &mut Shelf, request: &Request) -> Answer {
    let show = |item: &Item| {
        let mut shown = json!({
            "id": item.id.to_string(),
            "name": item.name,
            "size": item.bytes.len(),
            "lastModifiedDateTime": DATE,
            "eTag": format!("e{}", blake3::hash(&item.bytes).to_hex()),
        });
        let kind = if item.folder {
            "folder"
        } else if item.cloud_only {
            "package"
        } else {
            "file"
        };
        shown[kind] = json!({});
        if kind == "file" {
            shown[kind] =
                json!({ "hashes": { "quickXorHash": sum(SumKind::QuickXor, &item.bytes) } });
        }
        shown
    };
    let place = request.place();
    if let Some(rest) = place.strip_prefix("/session") {
        assert!(rest.is_empty());
        if request.method == "DELETE" {
            shelf.upload.clear();
            return Answer::new(204, "");
        }
        let (start, size) = span(request);
        assert_eq!(start, shelf.upload.len());
        shelf.upload.extend_from_slice(&request.body);
        if shelf.upload.len() < size {
            assert_eq!(request.body.len() % (320 * 1024), 0);
            return Answer::json(202, json!({}));
        }
        let (parent, name) = shelf.upload_to.clone();
        let bytes = arrived(&name, std::mem::take(&mut shelf.upload));
        if shelf.child(parent, &name).is_some() {
            return Answer::json(409, json!({ "error": { "code": "nameAlreadyExists" } }));
        }
        shelf.add(parent, &name, Some(&bytes));
        return Answer::json(201, json!({}));
    }
    let rest = place.strip_prefix("/me/drive/root").unwrap();
    let (path, what) = match rest.strip_prefix(":/") {
        Some(rest) => rest.rsplit_once(":/").unwrap_or((rest, "")),
        None => ("", rest.trim_start_matches('/')),
    };
    let fails = request
        .query("@microsoft.graph.conflictBehavior")
        .as_deref()
        == Some("fail");
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let found = shelf.find(path);
    match (request.method.as_str(), what) {
        ("GET", "") => match found {
            Some(0) => Answer::json(200, json!({ "id": "0", "name": "root", "folder": {} })),
            Some(id) => Answer::json(200, show(shelf.item(id))),
            None => Answer::json(404, json!({})),
        },
        ("GET", "children") => {
            let Some(id) = found else {
                return Answer::json(404, json!({}));
            };
            let children = shelf.children(id);
            let from = request
                .query("from")
                .map_or(0, |from| from.parse::<usize>().unwrap());
            let mut page = json!({
                "value": children.iter().skip(from).take(2).map(show).collect::<Vec<_>>()
            });
            if from + 2 < children.len() {
                let here = request.path.split('?').next().unwrap();
                page["@odata.nextLink"] = json!(format!("{}{here}?from={}", shelf.base, from + 2));
            }
            Answer::json(200, page)
        }
        ("GET", "content") => Answer::file(request, &shelf.item(found.unwrap()).bytes),
        ("POST", "children") => {
            let body = request.json();
            assert_eq!(body["@microsoft.graph.conflictBehavior"], "fail");
            let name = body["name"].as_str().unwrap();
            let parent = found.unwrap();
            if shelf.child(parent, name).is_some() {
                return Answer::json(409, json!({}));
            }
            shelf.add(parent, name, None);
            Answer::json(201, json!({}))
        }
        ("POST", "createUploadSession") => {
            assert_eq!(
                request.json()["item"]["@microsoft.graph.conflictBehavior"],
                "fail"
            );
            shelf.upload.clear();
            shelf.upload_to = (shelf.find(folder).unwrap(), name.to_owned());
            Answer::json(
                200,
                json!({ "uploadUrl": format!("{}/session", shelf.base) }),
            )
        }
        ("PUT", "content") => {
            assert!(fails && request.body.is_empty());
            let parent = shelf.find(folder).unwrap();
            shelf.add(parent, name, Some(b""));
            Answer::json(201, json!({}))
        }
        ("PATCH", "") => {
            assert!(fails);
            let at = found.unwrap();
            if name.contains("stuck") {
                return Answer::json(400, json!({}));
            }
            let body = request.json();
            let parent = body["parentReference"]["id"]
                .as_str()
                .map_or(shelf.item(at).parent, |id| id.parse().unwrap());
            let name = body["name"].as_str().unwrap().to_owned();
            if shelf.child(parent, &name).is_some() {
                return Answer::json(409, json!({}));
            }
            shelf.items[at - 1].parent = parent;
            shelf.items[at - 1].name = name;
            Answer::json(200, json!({}))
        }
        ("DELETE", "") => match found {
            Some(id) => {
                shelf.trash(id);
                Answer::new(204, "")
            }
            None => Answer::json(404, json!({})),
        },
        _ => Answer::new(400, ""),
    }
}

fn dropbox(shelf: &mut Shelf, request: &Request) -> Answer {
    let show = |item: &Item| {
        json!({
            ".tag": if item.folder { "folder" } else { "file" },
            "name": item.name,
            "size": item.bytes.len(),
            "server_modified": DATE,
            "rev": blake3::hash(&item.bytes).to_hex().to_string(),
            "is_downloadable": !item.cloud_only,
            "content_hash": (!item.folder).then(|| sum(SumKind::Blocks, &item.bytes)),
        })
    };
    let refuse = |why: &str| Answer::json(409, json!({ "error_summary": why }));
    let about: Value = match request.header("dropbox-api-arg") {
        Some(text) => {
            assert!(text.is_ascii());
            serde_json::from_str(text).unwrap()
        }
        None => request.json(),
    };
    let text = |value: &Value| value.as_str().unwrap_or("").to_owned();
    let path = text(&about["path"]);
    assert!(path.is_empty() || path.starts_with('/'));
    let page = |shelf: &Shelf, id: usize, from: usize| {
        let children = shelf.children(id);
        Answer::json(
            200,
            json!({
                "entries": children.iter().skip(from).take(2).map(show).collect::<Vec<_>>(),
                "cursor": format!("{id}:{}", from + 2),
                "has_more": from + 2 < children.len(),
            }),
        )
    };
    let split = |path: &str| {
        let (folder, name) = path.rsplit_once('/').unwrap();
        (folder.to_owned(), name.to_owned())
    };
    match request.place().as_str() {
        "/users/get_current_account" => Answer::json(200, json!({ "account_id": "0" })),
        "/files/get_metadata" => match shelf.find(&path) {
            Some(id) => Answer::json(200, show(shelf.item(id))),
            None => refuse("path/not_found/.."),
        },
        "/files/list_folder" => match shelf.find(&path) {
            Some(id) => page(shelf, id, 0),
            None => refuse("path/not_found/.."),
        },
        "/files/list_folder/continue" => {
            let cursor = text(&about["cursor"]);
            let (id, from) = cursor.split_once(':').unwrap();
            page(shelf, id.parse().unwrap(), from.parse().unwrap())
        }
        "/files/download" => {
            let id = shelf.find(&path).unwrap();
            Answer::file(request, &shelf.item(id).bytes)
        }
        "/files/create_folder_v2" => {
            assert_eq!(about["autorename"], false);
            if shelf.find(&path).is_some() {
                return refuse("path/conflict/folder/..");
            }
            let (folder, name) = split(&path);
            let parent = shelf.find(&folder).unwrap();
            shelf.add(parent, &name, None);
            Answer::json(200, json!({}))
        }
        "/files/delete_v2" => match shelf.find(&path) {
            Some(id) => {
                shelf.trash(id);
                Answer::json(200, json!({}))
            }
            None => refuse("path_lookup/not_found/.."),
        },
        "/files/move_v2" => {
            assert_eq!(about["autorename"], false);
            let to = text(&about["to_path"]);
            let Some(at) = shelf.find(&text(&about["from_path"])) else {
                return refuse("from_lookup/not_found/..");
            };
            if shelf.find(&to).is_some() {
                return refuse("to/conflict/file/..");
            }
            if shelf.item(at).name.contains("stuck") {
                return refuse("from_lookup/restricted_content/..");
            }
            let (folder, name) = split(&to);
            shelf.items[at - 1].parent = shelf.find(&folder).unwrap();
            shelf.items[at - 1].name = name;
            Answer::json(200, json!({}))
        }
        "/files/upload_session/start" => {
            shelf.upload = request.body.clone();
            Answer::json(200, json!({ "session_id": "s" }))
        }
        "/files/upload_session/append_v2" => {
            assert_eq!(about["cursor"]["offset"], shelf.upload.len());
            shelf.upload.extend_from_slice(&request.body);
            Answer::json(200, Value::Null)
        }
        "/files/upload_session/finish" => {
            assert_eq!(about["cursor"]["offset"], shelf.upload.len());
            let commit = &about["commit"];
            assert_eq!(
                (
                    &commit["mode"],
                    &commit["strict_conflict"],
                    &commit["autorename"]
                ),
                (&json!("add"), &json!(true), &json!(false))
            );
            let path = text(&commit["path"]);
            shelf.upload.extend_from_slice(&request.body);
            let bytes = std::mem::take(&mut shelf.upload);
            if shelf.find(&path).is_some() {
                return refuse("path/conflict/file/..");
            }
            let (folder, name) = split(&path);
            let parent = shelf.find(&folder).unwrap();
            let bytes = arrived(&name, bytes);
            shelf.add(parent, &name, Some(&bytes));
            Answer::json(200, json!({}))
        }
        _ => Answer::new(400, ""),
    }
}

pub(crate) type Service = (&'static str, fn(&mut Shelf, &Request) -> Answer);
pub(crate) const SERVICES: [Service; 3] = [
    ("gdrive", google),
    ("onedrive", onedrive),
    ("dropbox", dropbox),
];

#[tokio::test(flavor = "multi_thread")]
async fn each_drive_lists_every_page_and_reads_parts_of_a_file() {
    for (service, answer) in SERVICES {
        let (shelf, provider) = start(service, answer);
        {
            let mut shelf = shelf.lock().unwrap();
            shelf.put("Work/It's a plan.txt", Some(b"the plan"));
            shelf.put("Work/b.txt", Some(b"bb"));
            shelf.put("Work/Caf\u{e9} #1.txt", Some(b"c"));
            shelf.put("Work/deep/inside.txt", Some(b"in"));
            let doc = shelf.put("Work/Minutes", Some(b""));
            shelf.items[doc - 1].cloud_only = true;
        }
        provider.check().await.unwrap();
        assert_eq!(provider.account().await.unwrap().as_deref(), Some("0"));
        let mut listed = provider.list("Work").await.unwrap();
        listed.sort_by(|a, b| a.name.cmp(&b.name));
        let names: Vec<_> = listed.iter().map(|item| item.path.as_str()).collect();
        assert_eq!(
            names,
            [
                "Work/Caf\u{e9} #1.txt",
                "Work/It's a plan.txt",
                "Work/Minutes",
                "Work/b.txt",
                "Work/deep"
            ],
            "{service}"
        );
        let plan = provider.stat("Work/It's a plan.txt").await.unwrap();
        assert_eq!((plan.size, plan.modified), (8, DATE_MS), "{service}");
        assert!(plan.etag.is_some() && !plan.folder && !plan.online_only);
        assert!(provider.stat("Work/deep").await.unwrap().folder);
        assert!(provider.stat("Work/Minutes").await.unwrap().online_only);
        assert!(provider.read_range("Work/Minutes", 0, 9).await.is_err());
        assert_eq!(
            provider
                .read_range("Work/It's a plan.txt", 4, 100)
                .await
                .unwrap(),
            b"plan",
            "{service}"
        );
        assert_eq!(
            provider
                .read_range("Work/Caf\u{e9} #1.txt", 0, 1)
                .await
                .unwrap(),
            b"c"
        );
        assert!(provider
            .read_range("Work/b.txt", 2, 5)
            .await
            .unwrap()
            .is_empty());
        assert!(matches!(
            provider.stat("Work/none").await,
            Err(SourceError::Missing)
        ));
        let mut walked: Vec<_> = provider
            .walk()
            .await
            .unwrap()
            .into_iter()
            .map(|item| item.path)
            .collect();
        walked.sort();
        assert_eq!(walked, shelf.lock().unwrap().paths(), "{service}");

        let base = shelf.lock().unwrap().base.clone();
        let inside = self::provider(service, &base, "/Work/", "t0ken");
        assert_eq!(
            inside.read_range("deep/inside.txt", 0, 9).await.unwrap(),
            b"in"
        );
        let stranger = self::provider(service, &base, "", "wrong");
        assert!(matches!(
            stranger.check().await,
            Err(SourceError::SignedOut)
        ));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_drive_takes_files_of_any_size_in_order_and_whole() {
    for (service, answer) in SERVICES {
        let (shelf, provider) = start(service, answer);
        for (name, size) in [
            ("empty", 0),
            ("small", 5),
            ("exact", PIECE),
            ("big", 2 * PIECE + 12_345),
        ] {
            let bytes: Vec<u8> = (0..size).map(|n| (n / 7) as u8).collect();
            let path = format!("New/{name}.bin");
            let mut upload = provider.upload(&path, size as u64).await.unwrap();
            for chunk in bytes.chunks(3_000_001) {
                upload.put(chunk.to_vec()).await.unwrap();
            }
            upload.finish().await.unwrap();
            assert!(
                shelf.lock().unwrap().bytes(&path) == bytes,
                "{service} {name}"
            );
        }
        let mut long = provider.upload("New/long.bin", 3).await.unwrap();
        assert!(long.put(b"four".to_vec()).await.is_err(), "{service}");
        long.abandon().await;
        let mut short = provider.upload("New/short.bin", 9).await.unwrap();
        short.put(b"four".to_vec()).await.unwrap();
        assert!(matches!(short.finish().await, Err(SourceError::Changed)));
        let shelf = shelf.lock().unwrap();
        assert!(shelf.find("New/long.bin").is_none() && shelf.find("New/short.bin").is_none());
        assert!(!shelf.leaked, "{service}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn no_drive_ever_writes_over_what_is_there() {
    for (service, answer) in SERVICES {
        let (shelf, provider) = start(service, answer);
        shelf.lock().unwrap().put("Work/plan.txt", Some(b"theirs"));
        shelf.lock().unwrap().put("Work/mine.txt", Some(b"mine"));
        assert!(matches!(
            provider.upload("Work/plan.txt", 4).await,
            Err(SourceError::Taken(name)) if name == "plan.txt"
        ));
        assert!(matches!(
            provider.rename("Work/mine.txt", "plan.txt").await,
            Err(SourceError::Taken(_))
        ));
        assert!(provider.create("Work", "plan.txt", false).await.is_err());
        assert!(provider.create("", "Work", true).await.is_err());

        // Someone takes the name while the file is on its way.
        let mut late = provider.upload("Work/late.txt", 4).await.unwrap();
        shelf.lock().unwrap().put("Work/late.txt", Some(b"theirs"));
        late.put(b"mine".to_vec()).await.unwrap();
        assert!(
            matches!(late.finish().await, Err(SourceError::Taken(_))),
            "{service}"
        );
        let shelf = shelf.lock().unwrap();
        assert_eq!(
            shelf.paths(),
            ["Work", "Work/late.txt", "Work/mine.txt", "Work/plan.txt"],
            "{service}"
        );
        assert_eq!(shelf.bytes("Work/late.txt"), b"theirs");
        assert_eq!(shelf.bytes("Work/plan.txt"), b"theirs");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_drive_makes_moves_trashes_and_replaces() {
    for (service, answer) in SERVICES {
        let (shelf, provider) = start(service, answer);
        provider.make_folder("a/b/c").await.unwrap();
        provider.make_folder("a/b").await.unwrap();
        assert_eq!(shelf.lock().unwrap().paths(), ["a", "a/b", "a/b/c"]);
        provider.create("a/b", "note.txt", false).await.unwrap();
        assert_eq!(
            provider.rename("a/b/note.txt", "done.txt").await.unwrap(),
            "a/b/done.txt"
        );
        assert_eq!(provider.rename("a", "z").await.unwrap(), "z");
        provider.stat("z/b/done.txt").await.unwrap();
        assert!(provider.keeps_trash());
        provider.delete("z/b/done.txt").await.unwrap();
        assert!(!provider.taken("z/b/done.txt").await.unwrap());
        assert!(matches!(
            provider.delete("z/b/done.txt").await,
            Err(SourceError::Missing)
        ));
        provider.delete("z/b").await.unwrap();
        assert!(!provider.taken("z/b").await.unwrap());
        for top in ["", "/", "../z"] {
            assert!(provider.delete(top).await.is_err());
        }
        let binned = |name: &str| {
            let shelf = shelf.lock().unwrap();
            shelf
                .items
                .iter()
                .any(|item| item.parent == BIN && item.name.ends_with(name))
        };
        assert!(binned("done.txt") && binned("b"), "{service}");

        shelf.lock().unwrap().put("z/plan.txt", Some(b"old"));
        let was = provider.stat("z/plan.txt").await.unwrap();
        let (part, mut upload) = provider.upload_beside("z/plan.txt", 3).await.unwrap();
        upload.put(b"new".to_vec()).await.unwrap();
        upload.finish().await.unwrap();
        provider.replace("z/plan.txt", &part, &was).await.unwrap();
        assert_eq!(shelf.lock().unwrap().bytes("z/plan.txt"), b"new");
        assert!(binned("-plan.txt"), "{service}");
        assert_eq!(shelf.lock().unwrap().paths(), ["z", "z/plan.txt"]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_google_items_of_one_name_are_never_guessed_between() {
    let (shelf, provider) = start("gdrive", google);
    shelf.lock().unwrap().put("Work/same.txt", Some(b"one"));
    let parent = shelf.lock().unwrap().find("Work").unwrap();
    shelf.lock().unwrap().add(parent, "same.txt", Some(b"two"));
    shelf.lock().unwrap().add(parent, "a/b.txt", Some(b"slash"));
    for refused in [
        provider.delete("Work/same.txt").await,
        provider.rename("Work/same.txt", "x").await.map(drop),
        provider.read_range("Work/same.txt", 0, 3).await.map(drop),
    ] {
        assert!(refused.unwrap_err().to_string().contains("Two items"));
    }
    assert_eq!(
        provider.read_range("Work/a%2Fb.txt", 0, 9).await.unwrap(),
        b"slash"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_is_never_sent_to_a_page_on_another_host() {
    let stranger = Arc::new(Mutex::new(0));
    let count = stranger.clone();
    let elsewhere = fake::serve(move |_| {
        *count.lock().unwrap() += 1;
        Answer::json(200, json!({ "value": [] }))
    });
    let base = fake::serve(move |_| {
        Answer::json(
            200,
            json!({ "value": [], "@odata.nextLink": format!("{elsewhere}/next") }),
        )
    });
    let provider = provider("onedrive", &base, "", "t0ken");
    assert!(provider.list("").await.is_err());
    assert_eq!(*stranger.lock().unwrap(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn two_google_folders_of_one_name_leave_only_themselves_out_of_a_walk() {
    let (shelf, provider) = start("gdrive", google);
    {
        let mut shelf = shelf.lock().unwrap();
        shelf.put("Trips/one.txt", Some(b"1"));
        let twin = shelf.add(0, "Trips", None);
        shelf.add(twin, "two.txt", Some(b"2"));
        shelf.put("Work/plan.txt", Some(b"plan"));
    }
    let walked = provider.walk().await.unwrap();
    let mut paths: Vec<_> = walked.iter().map(|item| item.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(paths, ["Trips", "Trips", "Work", "Work/plan.txt"]);
    let said = provider.list("Trips").await.unwrap_err().to_string();
    assert!(said.contains("Two items there are named Trips"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn google_asking_too_often_is_waited_out_and_not_taken_for_a_refusal() {
    let (shelf, provider) = start("gdrive", |shelf, request| {
        let busy = shelf.asked.len() == 1;
        if shelf.upload_to.1 == "never" || busy {
            let reason = if busy {
                "userRateLimitExceeded"
            } else {
                "rateLimitExceeded"
            };
            return Answer::json(
                403,
                json!({ "error": { "code": 403, "errors": [{ "reason": reason }] } }),
            );
        }
        if shelf.upload_to.1 == "closed" {
            return Answer::json(
                403,
                json!({ "error": { "errors": [{ "reason": "insufficientFilePermissions" }] } }),
            );
        }
        google(shelf, request)
    });
    shelf.lock().unwrap().put("a.txt", Some(b"a"));
    assert_eq!(provider.list("").await.unwrap().len(), 1);
    assert_eq!(shelf.lock().unwrap().asked.len(), 2);
    shelf.lock().unwrap().upload_to.1 = "closed".into();
    assert!(matches!(provider.list("").await, Err(SourceError::Refused)));
    shelf.lock().unwrap().upload_to.1 = "never".into();
    let said = provider.list("").await.unwrap_err().to_string();
    assert_eq!(said, "The storage is busy. Try again shortly.");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_google_name_that_says_percent_2f_is_not_the_one_with_a_slash() {
    let (shelf, provider) = start("gdrive", google);
    {
        let mut shelf = shelf.lock().unwrap();
        shelf.put("Work", None);
        let work = shelf.find("Work").unwrap();
        shelf.add(work, "a/b.txt", Some(b"slash"));
        shelf.add(work, "a%2Fb.txt", Some(b"percent"));
    }
    let mut paths: Vec<_> = provider
        .list("Work")
        .await
        .unwrap()
        .into_iter()
        .map(|item| item.path)
        .collect();
    paths.sort();
    assert_eq!(paths, ["Work/a%252Fb.txt", "Work/a%2Fb.txt"]);
    assert_eq!(
        provider.read_range(&paths[0], 0, 9).await.unwrap(),
        b"percent"
    );
    assert_eq!(
        provider.read_range(&paths[1], 0, 9).await.unwrap(),
        b"slash"
    );
    provider.delete(&paths[0]).await.unwrap();
    assert_eq!(shelf.lock().unwrap().paths(), ["Work", "Work/a/b.txt"]);
}
